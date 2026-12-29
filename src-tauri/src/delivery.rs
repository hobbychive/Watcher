//! One delivery path for the tray and the optional always-on host.
//! Neither the power scheduler nor the headless loop can inject a prompt.
use crate::{
    cli::{Client, Failure},
    engine::{Check, Engine},
};
use std::{fs, path::Path, sync::Mutex};

pub(crate) async fn run_check(
    engine: &Mutex<Engine>,
    base: &Path,
    workspace: &Path,
    check: Check,
) -> Result<Option<String>, String> {
    let lock = || engine.lock().expect("Watcher engine lock poisoned");
    let svc = check.service;
    let client = Client::resolve(svc, &check.rule.executable, workspace);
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
    let outcome = lock().complete(&check, read)?;
    let mut notification = outcome.notification;
    if let Some(job) = outcome.delivery {
        #[cfg(all(feature = "desktop", any(target_os = "macos", windows)))]
        let _awake = lock()
            .data
            .settings
            .wake_for_send
            .then(crate::wake::Hold::acquire);
        let area = lock().prepare(base).ok();
        let result = match (&client, &area) {
            (Some(client), Some(area)) => {
                client
                    .send(
                        &job.account,
                        &job.expected_periods,
                        &check.rule.message,
                        area,
                        || {
                            let e = lock();
                            e.still_current(&check) && e.cleanup_warning.is_none()
                        },
                    )
                    .await
            }
            _ => Err(Failure::Isolation),
        };
        let mut engine = lock();
        engine.finish(&check, &job, area, &result)?;
        if engine.data.settings.notifications {
            notification = Some(if result.is_ok() {
                "한도 회복 후 새 메시지를 보냈습니다.".into()
            } else {
                "전송 결과를 활동 기록에서 확인하세요.".into()
            });
        }
    }
    Ok(notification)
}

pub(crate) fn private_dir(path: &Path) -> std::io::Result<()> {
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
