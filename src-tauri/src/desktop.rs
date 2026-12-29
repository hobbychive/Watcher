use crate::{
    delivery::private_dir,
    engine::{Check, Engine},
    model::{now, Activity, Pair, Service, Settings, Status},
    updates::{UpdateInfo, Updates},
    wake,
};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

mod connect;
mod tray;
use tray::{changed, setup_tray};

struct StartupFailure(String);

struct Desktop {
    engine: Mutex<Engine>,
    base: PathBuf,
    workspace: PathBuf,
    updates: Updates,
    wake: Mutex<wake::Manager>,
    power_status: Mutex<wake::Status>,
    connection: connect::Connection,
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
            wake: Mutex::new(wake::Manager::default()),
            power_status: Mutex::new(wake::Manager::initial()),
            connection: connect::Connection::default(),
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
    platform: &'static str,
    workspace: String,
    update: UpdateInfo,
    fault: Option<String>,
    cleanup_warning: Option<String>,
    wake: wake::Status,
    connection: Option<connect::Progress>,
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
    let wake = *desktop.power_status.lock().unwrap();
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
        platform: std::env::consts::OS,
        workspace: desktop.workspace.to_string_lossy().into_owned(),
        update,
        fault: engine.fault.clone(),
        cleanup_warning: engine.cleanup_warning.clone(),
        wake,
        connection: desktop.connection.progress(),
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
        if desktop.connection.progress().is_some() {
            return Err("진행 중인 조회나 연결을 마친 후 다시 시도하세요.".into());
        }
        connect::check_activation(&e, &settings)?;
        let new_feed = e.data.settings.update_url != settings.update_url;
        e.save(settings, revision)?;
        if new_feed {
            desktop.updates.reset();
        }
    }
    changed(&app);
    sync_power(&app);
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
    sync_power(&app);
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
    app.state::<Desktop>().connection.cancel();
    app.state::<Desktop>().wake.lock().unwrap().stop();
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
            sync_power(&handle);
            changed(&handle);
            exit_if_idle(&handle);
        });
    }
    true
}
async fn run_check(app: &AppHandle, check: Check) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let svc = check.service;
    let notification =
        crate::delivery::run_check(&desktop.engine, &desktop.base, &desktop.workspace, check)
            .await?;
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

// Never wait for a power service or an approval dialog with the engine locked.
fn sync_power(handle: &AppHandle) {
    let app = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let desktop = app.state::<Desktop>();
        {
            let mut manager = desktop.wake.lock().unwrap();
            let at = now();
            let plan = wake::plan(&desktop.lock(), at);
            let value = manager.sync(plan, at);
            let mut status = desktop.power_status.lock().unwrap();
            if *status == value {
                return;
            }
            *status = value;
        }
        changed(&app);
    });
}

#[tauri::command]
async fn authorize_wake(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let desktop = app.state::<Desktop>();
        let ko = {
            let e = desktop.lock();
            if e.stopping || !e.data.settings.wake_for_send {
                return Err("먼저 예약 깨우기를 켜고 저장하세요.".into());
            }
            e.data.settings.language == crate::i18n::Language::Ko
        };
        let session = tauri::async_runtime::spawn_blocking(move || wake::Session::authorize(ko))
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(
                "깨우기 권한을 얻지 못했습니다. 관리자 승인과 macOS 시스템 도구를 확인하세요.",
            )?;
        {
            let mut manager = desktop.wake.lock().unwrap();
            let engine = desktop.lock();
            if engine.stopping || !engine.data.settings.wake_for_send {
                return Ok(());
            }
            manager.attach(session)
        }
        sync_power(&app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    Ok(())
}

fn start_timer(handle: &AppHandle) {
    let app = handle.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            // Compare against wall time after sleep. Do not replay each missed timer tick.
            sync_power(&app);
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
            authorize_wake,
            clear_history,
            retry_cleanup,
            quit_watcher,
            refresh,
            connect::preview_connection,
            connect::connect_service,
            connect::cancel_connection,
            connect::connection_help,
            connect::show_claude_tool,
            connect::open_claude_setup,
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
        tauri::RunEvent::Exit => {
            if let Some(d) = app.try_state::<Desktop>() {
                d.wake.lock().unwrap().stop()
            }
        }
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
    use std::fs;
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
