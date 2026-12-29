//! User-initiated setup only. The polling loop has no access to the installer
//! or the browser. All protocol messages stay in the native process.
mod install;
use super::{changed, exit_if_idle, run_check, sync_power, Desktop};
use crate::{
    cli::{
        login::{cancelled, Cancel},
        Client, Failure,
    },
    engine::Engine,
    model::{now, ClaudeIssue, ConnectionIssue, Service, Settings, Status},
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tokio::sync::watch;
use url::Url;

const BUSY: &str = "진행 중인 조회나 연결을 마친 후 다시 시도하세요.";
const CHANGED: &str = "도구 경로나 설정이 변경되었습니다. 연결 정보를 다시 확인하세요.";
const CANCEL: &str = "연결을 취소했습니다.";
const INVALID: &str = "사용량과 전송 가능 여부를 먼저 확인하고 조회된 한도를 선택하세요.";

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Preview {
    service: Service,
    revision: u64,
    executable: Option<String>,
    version: Option<String>,
    bytes: Option<u64>,
    resuming: bool,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(super) enum Stage {
    Downloading,
    Verifying,
    SigningIn,
    Checking,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(super) struct Progress {
    service: Service,
    stage: Stage,
    percent: Option<u64>,
}

struct Attempt {
    progress: Progress,
    cancel: watch::Sender<bool>,
}

#[derive(Default)]
pub(super) struct Connection(Mutex<Option<Attempt>>);

impl Connection {
    pub(super) fn progress(&self) -> Option<Progress> {
        self.0.lock().unwrap().as_ref().map(|a| a.progress)
    }
    pub(super) fn cancel(&self) {
        if let Some(active) = self.0.lock().unwrap().as_ref() {
            let _ = active.cancel.send(true);
        }
    }
    fn start(&self, service: Service, install: bool) -> Result<Cancel, String> {
        let mut slot = self.0.lock().unwrap();
        if slot.is_some() {
            return Err(BUSY.into());
        }
        let (cancel, rx) = watch::channel(false);
        *slot = Some(Attempt {
            progress: Progress {
                service,
                stage: if install {
                    Stage::Downloading
                } else {
                    Stage::SigningIn
                },
                percent: None,
            },
            cancel,
        });
        Ok(rx)
    }
    fn update(&self, app: &AppHandle, stage: Stage, percent: Option<u64>) {
        {
            let mut slot = self.0.lock().unwrap();
            if let Some(a) = slot.as_mut() {
                a.progress.stage = stage;
                a.progress.percent = percent;
            }
        }
        // A download should not rebuild the native tray on every chunk.
        use tauri::Emitter;
        let _ = app.emit("watcher:changed", ());
    }
    fn finish(&self) {
        *self.0.lock().unwrap() = None;
    }
}

fn preview(
    engine: &Engine,
    service: Service,
    workspace: &std::path::Path,
) -> Result<Preview, String> {
    let settings = &engine.data.settings;
    let rule = settings.services.get(service);
    if engine.stopping || *engine.busy.get(service) || settings.paused || !rule.monitor {
        return Err(BUSY.into());
    }
    let mut info = Preview {
        service,
        revision: engine.revision,
        executable: None,
        version: None,
        bytes: None,
        resuming: rule.auto_send,
    };
    match Client::resolve(service, &rule.executable, workspace) {
        Ok(client) => info.executable = Some(client.path().to_str().ok_or(CHANGED)?.to_owned()),
        Err(Failure::Missing(_)) if rule.executable.is_empty() => {
            let pkg = install::package(service)?;
            info.version = Some(pkg.version.clone());
            info.bytes = Some(pkg.bytes);
        }
        Err(e) => return Err(e.to_string()),
    }
    Ok(info)
}

// Newly enabled rules need a supported, authenticated reading. Existing
// settings stay editable if a service temporarily goes offline.
pub(super) fn check_activation(e: &Engine, settings: &Settings) -> Result<(), String> {
    for service in Service::ALL {
        let before = e.data.settings.services.get(service);
        let after = settings.services.get(service);
        if !after.auto_send
            || (before.auto_send
                && before.five_hour == after.five_hour
                && before.weekly == after.weekly)
        {
            continue;
        }
        let s = &e.data.trackers.get(service).status;
        let sample = s.sample.as_ref().ok_or(INVALID)?;
        if s.error.is_some()
            || s.connection.is_some()
            || e.data.trackers.get(service).account.is_none()
            || !(0..=e.data.settings.interval.max(300) + 60)
                .contains(&now().saturating_sub(sample.checked_at))
            || sample.available.is_none()
            || !before.monitor
            || !after.monitor
            || after.executable != before.executable
            || (after.five_hour
                && !sample
                    .windows
                    .iter()
                    .any(|w| w.period == crate::model::Period::FiveHour))
            || (after.weekly
                && !sample
                    .windows
                    .iter()
                    .any(|w| w.period == crate::model::Period::Weekly))
            || sample.windows.is_empty()
            || (service == Service::Claude && (sample.windows.len() != 2 || after.weekly))
        {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

#[tauri::command]
pub(super) fn preview_connection(app: AppHandle, service: Service) -> Result<Preview, String> {
    let desktop = app.state::<Desktop>();
    let engine = desktop.lock();
    preview(&engine, service, &desktop.workspace)
}

fn needs_reauth(service: Service, status: &Status) -> bool {
    status.connection == Some(ConnectionIssue::Login)
        && (service == Service::Codex || status.claude_issue == Some(ClaudeIssue::Expired))
}

async fn run(
    app: &AppHandle,
    desktop: &Desktop,
    info: &Preview,
    cancel: &mut Cancel,
) -> Result<(), String> {
    let service = info.service;
    let reauth;
    let path = if let Some(file) = &info.executable {
        let engine = desktop.lock();
        reauth = needs_reauth(service, &engine.data.trackers.get(service).status);
        file.to_owned()
    } else {
        let total = info.bytes.ok_or(CHANGED)?;
        let conn = &desktop.connection;
        let download = install::fetch(desktop.base.join("tools"), service, |done| {
            if done == total {
                conn.update(app, Stage::Verifying, None)
            } else {
                conn.update(app, Stage::Downloading, Some(done * 100 / total))
            }
        });
        let stage = tokio::select! {
            biased;
            _=cancelled(cancel)=>return Err(CANCEL.into()),
            value=download=>value?,
        };
        let path = stage.executable.to_str().ok_or(CHANGED)?.to_owned();
        let mut e = desktop.lock();
        if e.stopping || *cancel.borrow() {
            return Err(CANCEL.into());
        }
        if e.revision != info.revision {
            return Err(CHANGED.into());
        }
        let mut settings = e.data.settings.clone();
        settings.services.get_mut(service).executable = path.clone();
        e.save(settings, info.revision)?;
        stage.commit();
        reauth = false;
        path
    };
    if *cancel.borrow() {
        return Err(CANCEL.into());
    }
    {
        let e = desktop.lock();
        if e.stopping || e.data.settings.paused || !e.data.settings.services.get(service).monitor {
            return Err(CANCEL.into());
        }
        if info.executable.is_some() && info.revision != e.revision {
            return Err(CHANGED.into());
        }
    }
    let client = Client::resolve(service, &path, &desktop.workspace).map_err(|e| e.to_string())?;
    desktop.connection.update(app, Stage::SigningIn, None);
    client
        .sign_in(reauth, cancel, open_browser)
        .await
        .map_err(|e| e.to_string())?;
    if *cancel.borrow() {
        return Err(CANCEL.into());
    }
    desktop.connection.update(app, Stage::Checking, None);
    let check = {
        let mut e = desktop.lock();
        *e.busy.get_mut(service) = false;
        e.begin(service, true, false, now()).ok_or(CHANGED)?
    };
    // Login is not proof of eligibility. Follow the ordinary verified
    // read path, including account-change detection and folder consent.
    run_check(app, check).await
}

#[tauri::command]
pub(super) async fn connect_service(
    app: AppHandle,
    service: Service,
    revision: u64,
    executable: Option<String>,
    install_version: Option<String>,
) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let (info, mut cancel) = {
        let mut engine = desktop.lock();
        if desktop.updates.busy() {
            return Err(BUSY.into());
        }
        // The renderer cannot specify a download, command, argument or URL.
        let info = preview(&engine, service, &desktop.workspace)?;
        if info.revision != revision
            || info.executable != executable
            || info.version != install_version
        {
            return Err(CHANGED.into());
        }
        let cancel = desktop
            .connection
            .start(service, info.executable.is_none())?;
        *engine.busy.get_mut(service) = true;
        (info, cancel)
    };
    changed(&app);
    sync_power(&app);
    let res = run(&app, &desktop, &info, &mut cancel).await;
    {
        let mut e = desktop.lock();
        if info.executable.is_none()
            && res.is_err()
            && !e.data.settings.services.get(service).executable.is_empty()
        {
            e.data.trackers.get_mut(service).status.next_check = None;
        }
        e.release(service, None);
        desktop.connection.finish();
    }
    changed(&app);
    sync_power(&app);
    exit_if_idle(&app);
    res
}

#[tauri::command]
pub(super) fn cancel_connection(app: AppHandle, service: Service) {
    let desktop = app.state::<Desktop>();
    let slot = desktop.connection.0.lock().unwrap();
    if let Some(active) = slot.as_ref() {
        if active.progress.service == service && !matches!(active.progress.stage, Stage::Checking) {
            let _ = active.cancel.send(true);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Help {
    ClaudeTerms,
    CodexTerms,
    ClaudeUsage,
    CodexUsage,
}
#[tauri::command]
pub(super) fn connection_help(page: Help) -> Result<(), String> {
    let dest=match page{
        Help::ClaudeTerms=>"https://code.claude.com/docs/en/legal-and-compliance",
        Help::CodexTerms=>"https://openai.com/policies/terms-of-use/",
        Help::ClaudeUsage=>"https://claude.ai/settings/usage",
        Help::CodexUsage=>"https://help.openai.com/en/articles/20001625-understanding-chatgpt-and-codex-shared-usage-limits",
    };
    if open_browser(&Url::parse(dest).expect("fixed help link")) {
        Ok(())
    } else {
        Err(Failure::Browser.to_string())
    }
}

fn setup_client(
    engine: &Engine,
    workspace: &std::path::Path,
    revision: u64,
    executable: &str,
) -> Result<Client, String> {
    let preview = preview(engine, Service::Claude, workspace)?;
    if engine.data.trackers.claude.status.connection != Some(ConnectionIssue::Setup)
        || preview.revision != revision
        || preview.executable.as_deref() != Some(executable)
    {
        return Err(CHANGED.into());
    }
    Client::resolve(Service::Claude, executable, workspace).map_err(|e| e.to_string())
}

/// Only a user-approved, currently detected Claude executable can launch.
/// Scheduled checks have no path to this command.
#[tauri::command]
pub(super) fn open_claude_setup(
    app: AppHandle,
    revision: u64,
    executable: String,
) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let client = {
        let e = desktop.lock();
        if desktop.updates.busy() || desktop.connection.progress().is_some() {
            return Err(BUSY.into());
        }
        setup_client(&e, &desktop.workspace, revision, &executable)?
    };
    client.open_setup().map_err(|e| e.to_string())
}

/// Fallback when the user's desktop cannot launch a terminal.
#[tauri::command]
pub(super) fn show_claude_tool(app: AppHandle) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let client = {
        let engine = desktop.lock();
        if engine.stopping
            || engine.busy.claude
            || engine.data.trackers.claude.status.connection != Some(ConnectionIssue::Setup)
        {
            return Err(CHANGED.into());
        }
        Client::resolve(
            Service::Claude,
            &engine.data.settings.services.claude.executable,
            &desktop.workspace,
        )
        .map_err(|e| e.to_string())?
    };
    if reveal(client.path()) {
        Ok(())
    } else {
        Err("공식 도구가 있는 폴더를 열 수 없습니다. 환경설정에서 경로를 확인하세요.".into())
    }
}

#[cfg(target_os = "macos")]
fn reveal(path: &std::path::Path) -> bool {
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .is_ok_and(|s| s.success())
}
#[cfg(windows)]
fn reveal(path: &std::path::Path) -> bool {
    path.parent()
        .and_then(|p| p.to_str())
        .is_some_and(open_target)
}
#[cfg(not(any(target_os = "macos", windows)))]
fn reveal(_: &std::path::Path) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn open_browser(url: &Url) -> bool {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    NSURL::URLWithString(&NSString::from_str(url.as_str()))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}
#[cfg(windows)]
fn open_browser(url: &Url) -> bool {
    open_target(url.as_str())
}
#[cfg(windows)]
fn open_target(value: &str) -> bool {
    use std::ptr::null;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let verb = wide("open");
    let target = wide(value);
    // SAFETY: all buffers are live, NUL-terminated strings. ShellExecute
    // receives only a validated HTTPS URL or a resolved local directory.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
fn open_browser(_: &Url) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Period, Sample, Window};
    use std::fs;

    #[test]
    fn terminal_login_outside_watcher_does_not_force_a_second_browser_login() {
        let mut status = Status {
            connection: Some(ConnectionIssue::Login),
            ..Default::default()
        };
        assert!(!needs_reauth(Service::Claude, &status));
        status.claude_issue = Some(ClaudeIssue::SignedOut);
        assert!(!needs_reauth(Service::Claude, &status));
        assert!(needs_reauth(Service::Codex, &status));
        status.claude_issue = Some(ClaudeIssue::Expired);
        assert!(needs_reauth(Service::Claude, &status));
        status.connection = None;
        assert!(!needs_reauth(Service::Claude, &status));
    }

    #[test]
    fn setup_handoff_requires_the_current_path_revision_and_setup_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Engine::open(&dir.path().join("state.sqlite3")).unwrap();
        let path = dir.path().join(if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        });
        fs::write(&path, b"never executed").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let expected = path.to_str().unwrap();
        let mut settings = e.data.settings.clone();
        settings.services.claude.executable = expected.to_owned();
        e.save(settings, 0).unwrap();
        assert!(setup_client(&e, dir.path(), 1, expected).is_err());
        e.data.trackers.claude.status.connection = Some(ConnectionIssue::Setup);
        assert!(setup_client(&e, dir.path(), 1, expected).is_ok());
        assert!(setup_client(&e, dir.path(), 0, expected).is_err());
        assert!(setup_client(&e, dir.path(), 1, "/different/claude").is_err());
        e.busy.claude = true;
        assert!(setup_client(&e, dir.path(), 1, expected).is_err());
        e.busy.claude = false;
        e.toggle_pause().unwrap();
        assert!(setup_client(&e, dir.path(), e.revision, expected).is_err());
    }

    #[test]
    fn user_consent_is_serialized_and_cancel_is_scoped_to_one_attempt() {
        let c = Connection::default();
        let rx = c.start(Service::Claude, true).unwrap();
        assert!(matches!(c.progress().unwrap().stage, Stage::Downloading));
        assert!(c.start(Service::Codex, false).is_err());
        c.cancel();
        assert!(*rx.borrow());
        c.finish();
        let next = c.start(Service::Codex, false).unwrap();
        assert!(!*next.borrow());
        assert!(matches!(c.progress().unwrap().stage, Stage::SigningIn));
        c.finish();
        assert!(c.progress().is_none());
    }

    #[test]
    fn preview_reuses_explicit_tools_and_never_replaces_a_missing_custom_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Engine::open(&dir.path().join("state.sqlite3")).unwrap();
        let exe = dir
            .path()
            .join(if cfg!(windows) { "codex.exe" } else { "codex" });
        let mut cfg = e.data.settings.clone();
        cfg.services.codex.executable = exe.to_string_lossy().into_owned();
        e.save(cfg, 0).unwrap();
        assert!(preview(&e, Service::Codex, dir.path()).is_err());
        fs::write(&exe, b"placeholder").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let p = preview(&e, Service::Codex, dir.path()).unwrap();
        assert_eq!(p.revision, 1);
        assert_eq!(p.executable.unwrap(), exe.to_string_lossy());
        assert!(p.version.is_none() && p.bytes.is_none() && !p.resuming);
        assert_eq!(fs::read(&exe).unwrap(), b"placeholder");
        e.toggle_pause().unwrap();
        assert_eq!(preview(&e, Service::Codex, dir.path()).unwrap_err(), BUSY);
    }

    #[test]
    fn consent_requires_fresh_auth_and_reported_windows_but_preserves_existing_rules() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Engine::open(&dir.path().join("state.sqlite3")).unwrap();
        let at = now();
        for svc in Service::ALL {
            let mut next = e.data.settings.clone();
            let rule = next.services.get_mut(svc);
            rule.auto_send = true;
            rule.message = "hello".into();
            rule.five_hour = svc == Service::Claude;
            rule.weekly = svc == Service::Codex;
            assert!(check_activation(&e, &next).is_err());
            let tracker = e.data.trackers.get_mut(svc);
            tracker.account = Some("verified".into());
            let mut sample = Sample {
                plan: "example".into(),
                version: "1".into(),
                checked_at: at,
                available: Some(true),
                windows: vec![Window {
                    period: Period::Weekly,
                    used: 50,
                    resets_at: Some(at + 2400),
                }],
            };
            tracker.status.sample = Some(sample.clone());
            if svc == Service::Claude {
                assert!(check_activation(&e, &next).is_err());
                sample.windows.insert(
                    0,
                    Window {
                        period: Period::FiveHour,
                        used: 50,
                        resets_at: Some(at + 90),
                    },
                );
                e.data.trackers.claude.status.sample = Some(sample.clone());
            } else {
                let mut wrong = next.clone();
                wrong.services.codex.five_hour = true;
                assert!(check_activation(&e, &wrong).is_err());
            }
            assert!(check_activation(&e, &next).is_ok());
            for bad in ["unknown", "stale", "future", "login"] {
                let mut copy = sample.clone();
                match bad {
                    "unknown" => copy.available = None,
                    "stale" => copy.checked_at -= 601,
                    "future" => copy.checked_at += 300,
                    _ => {
                        e.data.trackers.get_mut(svc).status.connection =
                            Some(ConnectionIssue::Login)
                    }
                }
                e.data.trackers.get_mut(svc).status.sample = Some(copy);
                assert!(check_activation(&e, &next).is_err());
            }
            e.data.trackers.get_mut(svc).status.connection = None;
            e.save(next, e.revision).unwrap();
            e.data.trackers.get_mut(svc).status.error = Some("offline".into());
            let mut edit = e.data.settings.clone();
            edit.notifications = true;
            assert!(check_activation(&e, &edit).is_ok());
            edit.services.get_mut(svc).auto_send = false;
            assert!(check_activation(&e, &edit).is_ok());
        }
    }
}
