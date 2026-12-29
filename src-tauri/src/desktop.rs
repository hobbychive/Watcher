use crate::{
    cli::{Client, Failure},
    engine::{Check, Engine},
    model::{now, Activity, Pair, Service, Settings, Status},
    updates::{UpdateInfo, Updates},
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, WebviewWindowBuilder, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

struct StartupFailure(String);

struct Desktop {
    engine: Mutex<Engine>,
    base: PathBuf,
    workspace: PathBuf,
    updates: Updates,
}

impl Desktop {
    fn open(base: PathBuf) -> Result<Self, String> {
        let workspace = base.join("usage-workspace");
        for dir in [&base, &workspace, &base.join("deliveries")] {
            private_dir(dir).map_err(|_| crate::store::STORAGE_ERROR)?;
        }
        let mut engine = Engine::open(&base.join("watcher.sqlite3"))?;
        engine.recover_runs(&base);
        Ok(Self {
            engine: Mutex::new(engine),
            base,
            workspace,
            updates: Updates::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Engine> {
        self.engine.lock().expect("Watcher engine lock poisoned")
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Dashboard {
    settings: Settings,
    revision: u64,
    providers: Pair<Status>,
    history: Vec<Activity>,
    auto_start: Option<bool>,
    version: &'static str,
    workspace: String,
    update: UpdateInfo,
    fault: Option<String>,
    cleanup_warning: Option<String>,
    stopping: bool,
}

#[tauri::command]
fn dashboard(app: AppHandle) -> Result<Dashboard, String> {
    if let Some(error) = app.try_state::<StartupFailure>() {
        return Err(error.0.clone());
    }
    let desktop = app.state::<Desktop>();
    let auto_start = app.autolaunch().is_enabled().ok();
    let engine = desktop.lock();
    let settings = engine.data.settings.clone();
    let update = desktop.updates.info(&settings);
    Ok(Dashboard {
        settings,
        revision: engine.revision,
        providers: Pair {
            claude: engine.status(Service::Claude),
            codex: engine.status(Service::Codex),
        },
        history: engine.history()?,
        auto_start,
        version: env!("CARGO_PKG_VERSION"),
        workspace: desktop.workspace.to_string_lossy().into_owned(),
        update,
        fault: engine.fault.clone(),
        cleanup_warning: engine.cleanup_warning.clone(),
        stopping: engine.stopping,
    })
}

#[tauri::command]
fn retry_startup(app: AppHandle) {
    if app.try_state::<StartupFailure>().is_some() {
        app.restart();
    }
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings, revision: u64) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    {
        let mut e = desktop.lock();
        if desktop.updates.busy() {
            return Err("업데이트 확인을 마친 뒤 다시 시도하세요.".into());
        }
        let new_feed = e.data.settings.update_url != settings.update_url;
        e.save(settings, revision)?;
        if new_feed {
            desktop.updates.reset();
        }
    }
    changed(&app);
    schedule(&app, None, false, false);
    Ok(())
}

#[tauri::command]
fn set_auto_start(app: AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(|_| "로그인 항목을 변경하지 못했습니다. 시스템 권한을 확인하세요.".to_owned())?;
    changed(&app);
    Ok(())
}
#[tauri::command]
fn clear_history(app: AppHandle) -> Result<(), String> {
    app.state::<Desktop>().lock().clear_history()?;
    changed(&app);
    Ok(())
}
#[tauri::command]
fn retry_cleanup(app: AppHandle) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let error = {
        let mut engine = desktop.lock();
        if engine.busy.claude || engine.busy.codex || engine.stopping {
            return Err("조회나 전송이 끝나면 다시 시도하세요.".into());
        }
        engine.recover_runs(&desktop.base);
        engine.cleanup_warning.clone()
    };
    changed(&app);
    error.map_or(Ok(()), Err)
}

fn exit_if_idle(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    let ready = {
        let engine = desktop.lock();
        engine.stopping && !engine.busy.claude && !engine.busy.codex && !desktop.updates.busy()
    };
    if ready {
        app.exit(0);
    }
}

#[tauri::command]
fn quit_watcher(app: AppHandle) {
    // Stop admitting new work. A CLI that already received stdin is allowed to
    // finish so its private directory can be cleaned before process exit.
    app.state::<Desktop>().lock().stopping = true;
    changed(&app);
    exit_if_idle(&app);
}

#[tauri::command]
fn refresh(app: AppHandle, service: Option<Service>) -> Result<(), String> {
    if !schedule(&app, service, true, false) {
        return Err("감시가 꺼져 있거나 이미 조회 중입니다.".into());
    }
    Ok(())
}
#[tauri::command]
fn connect_claude(app: AppHandle) -> Result<(), String> {
    if !schedule(&app, Some(Service::Claude), true, true) {
        return Err("먼저 Claude Code 감시 상태를 확인하세요.".into());
    }
    Ok(())
}

#[tauri::command]
async fn check_updates(app: AppHandle, install: bool) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let settings = {
        let engine = desktop.lock();
        if engine.stopping || (install && (engine.busy.claude || engine.busy.codex)) {
            return Err("한도 조회나 전송이 끝난 뒤 다시 시도하세요.".into());
        }
        let settings = engine.data.settings.clone();
        desktop.updates.begin(&settings)?;
        settings
    };
    changed(&app);
    let result = desktop.updates.run(&app, &settings, install).await;
    changed(&app);
    exit_if_idle(&app);
    result
}

fn schedule(app: &AppHandle, only: Option<Service>, manual: bool, consent: bool) -> bool {
    let desktop = app.state::<Desktop>();
    let checks: Vec<Check> = {
        let mut engine = desktop.lock();
        if desktop.updates.busy() {
            return false;
        }
        Service::ALL
            .into_iter()
            .filter(|&s| only.is_none_or(|wanted| wanted == s))
            .filter_map(|s| engine.begin(s, manual, consent, now()))
            .collect()
    };
    if checks.is_empty() {
        return false;
    }
    changed(app);
    for check in checks {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let svc = check.service;
            let result = run_check(&handle, check).await;
            handle.state::<Desktop>().lock().release(svc, result.err());
            changed(&handle);
            exit_if_idle(&handle);
        });
    }
    true
}
async fn run_check(app: &AppHandle, check: Check) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let svc = check.service;
    let client = Client::resolve(svc, &check.rule.executable, &desktop.workspace);
    let (client, read) = match client {
        Ok(c) => {
            let result = if check.consent {
                c.connect_claude().await
            } else {
                c.read().await
            };
            (Some(c), result)
        }
        Err(err) => (None, Err(err)),
    };
    let outcome = desktop.lock().complete(&check, read)?;
    let mut notification = outcome.notification;
    if let Some(job) = outcome.delivery {
        let area = desktop.lock().prepare(&desktop.base).ok();
        let result = match (&client, &area) {
            (Some(client), Some(area)) => {
                client
                    .send(
                        &job.account,
                        &job.expected_periods,
                        &check.rule.message,
                        area,
                        || {
                            let e = desktop.lock();
                            e.still_current(&check) && e.cleanup_warning.is_none()
                        },
                    )
                    .await
            }
            _ => Err(Failure::Isolation),
        };
        let mut engine = desktop.lock();
        engine.finish(&check, &job, area, &result)?;
        if engine.data.settings.notifications {
            notification = Some(if result.is_ok() {
                "한도 회복 후 새 메시지를 보냈습니다.".into()
            } else {
                "전송 결과를 활동 기록에서 확인하세요.".into()
            });
        }
    }
    if let Some(text) = notification {
        let language = desktop.lock().data.settings.language;
        let _ = app
            .notification()
            .builder()
            .title(format!("Watcher · {}", svc.name()))
            .body(language.tr(&text).to_owned())
            .show();
    }
    Ok(())
}

fn start_timer(handle: &AppHandle) {
    let app = handle.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            // Compare against wall time after sleep. Do not replay each missed timer tick.
            schedule(&app, None, false, false);
            let due = {
                let desktop = app.state::<Desktop>();
                let engine = desktop.lock();
                !engine.stopping
                    && desktop.updates.due(&engine.data.settings)
                    && !engine.busy.claude
                    && !engine.busy.codex
            };
            if due {
                let _ = check_updates(app.clone(), false).await;
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    });
}

struct Tray {
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    claude: MenuItem<Wry>,
    codex: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    refresh: MenuItem<Wry>,
}

fn tray_label(e: &Engine, service: Service) -> String {
    let cfg = &e.data.settings;
    let s = e.status(service);
    let detail = if e.stopping {
        "종료 준비 중".to_owned()
    } else if cfg.paused {
        "일시 정지".to_owned()
    } else if !cfg.services.get(service).monitor {
        "감시 꺼짐".to_owned()
    } else if s.busy && s.sample.is_none() {
        "조회 중…".to_owned()
    } else if s.error.is_some() {
        "확인 필요".to_owned()
    } else if let Some(reading) = s.sample {
        reading
            .windows
            .iter()
            .filter(|w| service == Service::Codex || w.period == crate::model::Period::FiveHour)
            .map(|w| format!("{} {}%", cfg.language.tr(w.period.label()), w.used))
            .collect::<Vec<_>>()
            .join("  ·  ")
    } else {
        "대기 중".to_owned()
    };
    format!("{}    {}", service.name(), cfg.language.tr(&detail))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("watcher:changed", ());
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let (claude, codex, paused, enabled, language) = {
        let desktop = app.state::<Desktop>();
        let e = desktop.lock();
        let cfg = &e.data.settings;
        (
            tray_label(&e, Service::Claude),
            tray_label(&e, Service::Codex),
            cfg.paused,
            Service::ALL
                .iter()
                .any(|s| cfg.services.get(*s).monitor && !*e.busy.get(*s)),
            cfg.language,
        )
    };
    let _ = tray.claude.set_text(&claude);
    let _ = tray.codex.set_text(&codex);
    let _ = tray.open.set_text(language.tr("Watcher 열기"));
    let _ = tray.refresh.set_text(language.tr("지금 새로고침"));
    let _ = tray.quit.set_text(language.tr("Watcher 종료"));
    let _ = tray.pause.set_text(language.tr(if paused {
        "감시 재시작"
    } else {
        "전체 감시 일시 정지"
    }));
    let _ = tray.refresh.set_enabled(!paused && enabled);
    if let Some(icon) = app.tray_by_id("watcher") {
        let _ = icon.set_tooltip(Some(format!("Watcher\n{claude}\n{codex}")));
    }
}

fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    } else {
        let cfg = &app.config().app.windows[0];
        let window = WebviewWindowBuilder::from_config(app, cfg)?.build()?;
        window.set_focus()?;
    }
    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, title: &str| MenuItem::with_id(app, id, title, true, None::<&str>);
    let open = item("open", "Watcher 열기")?;
    let claude = item("claude", "Claude Code")?;
    let codex = item("codex", "Codex")?;
    let pause = item("pause", "전체 감시 일시 정지")?;
    let refresh = item("refresh", "지금 새로고침")?;
    let quit = item("quit", "Watcher 종료")?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &open, &sep1, &claude, &codex, &sep2, &refresh, &pause, &sep3, &quit,
        ],
    )?;
    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::with_id("watcher")
        .icon_templated(icon)
        .tooltip("Watcher")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" | "claude" | "codex" => {
                let _ = show(app);
            }
            "refresh" => {
                schedule(app, None, true, false);
            }
            "pause" => {
                let desktop = app.state::<Desktop>();
                {
                    let mut e = desktop.lock();
                    if let Err(msg) = e.toggle_pause() {
                        e.fault = Some(msg);
                    }
                }
                changed(app);
                schedule(app, None, false, false);
            }
            "quit" => quit_watcher(app.clone()),
            _ => {}
        })
        .build(app)?;
    app.manage(Tray {
        open,
        quit,
        claude,
        codex,
        pause,
        refresh,
    });
    changed(app);
    Ok(())
}

fn private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(path)?;
    let meta = fs::symlink_metadata(path)?;
    if meta.is_symlink() || !meta.is_dir() {
        return Err(std::io::Error::other(
            "Watcher requires a private local directory",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(std::io::Error::other("Watcher does not use junctions"));
        }
    }
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == "--background") {
                let _ = show(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--background")
                .app_name(if cfg!(windows) {
                    "Watcher"
                } else {
                    "app.hobbychive.watcher"
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            dashboard,
            retry_startup,
            save_settings,
            set_auto_start,
            clear_history,
            retry_cleanup,
            quit_watcher,
            refresh,
            connect_claude,
            check_updates
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let loaded = app
                .path()
                .app_local_data_dir()
                .map_err(|_| crate::store::STORAGE_ERROR.to_owned())
                .and_then(Desktop::open);
            match loaded {
                Ok(desktop) => {
                    app.manage(desktop);
                }
                Err(error) => {
                    // Preserve the original store. Do not silently start with blank state.
                    app.manage(StartupFailure(error));
                    show(app.handle())?;
                    return Ok(());
                }
            }
            setup_tray(app.handle())?;
            if !std::env::args().any(|arg| arg == "--background") {
                show(app.handle())?;
            }
            start_timer(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Watcher could not start");
    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } if app.try_state::<Desktop>().is_some() => api.prevent_exit(),
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => {
            let _ = show(app);
        }
        _ => {
            let _ = app;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_preserves_a_file_in_place_of_a_private_folder() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("usage-workspace");
        fs::write(&file, "existing").unwrap();
        assert!(Desktop::open(temp.path().to_owned()).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), "existing");
        assert!(!temp.path().join("watcher.sqlite3").exists());
    }
}
