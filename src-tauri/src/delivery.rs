//! One delivery path for the tray and the optional always-on host.
//! Neither the power scheduler nor the headless loop can inject a prompt.
use crate::{
    cli::{Client, Failure},
    engine::{Check, Engine},
    model::now,
};
use std::{fs, path::Path, sync::Mutex};

fn fresh(started: i64, at: i64) -> bool {
    (0..=60).contains(&at.saturating_sub(started))
}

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
            let started = now();
            let result = if check.consent {
                c.connect_claude().await
            } else {
                c.read().await
            };
            // A process can resume and return output already buffered before
            // sleep. Do not let it reset a baseline or qualify a delivery.
            let result = if !fresh(started, now())
                && !matches!(result, Err(Failure::Login | Failure::TrustRequired))
            {
                Err(Failure::Interrupted)
            } else {
                result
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
        let mut claim = None;
        let mut stale = false;
        let result = match (&client, &area) {
            (Some(client), Some(area)) => {
                client
                    .send(
                        &job.account,
                        &job.expected_periods,
                        &check.rule.message,
                        area,
                        || {
                            let mut e = lock();
                            // Wall time can advance by hours while a subprocess
                            // is suspended. Never dispatch from a stale sample.
                            let at = now();
                            if job.resets.iter().any(|r| {
                                !(0..r.period.seconds()).contains(&at.saturating_sub(r.at))
                            }) || !e.data.trackers.get(svc).status.sample.as_ref().is_some_and(
                                |s| {
                                    fresh(s.checked_at, at)
                                        && s.windows
                                            .iter()
                                            .all(|w| w.resets_at.is_none_or(|t| t > at))
                                },
                            ) {
                                stale = true;
                                return false;
                            }
                            claim = Some(e.claim(&check, &job));
                            matches!(claim, Some(Ok(true)))
                        },
                    )
                    .await
            }
            _ => Err(Failure::Isolation),
        };
        let mut engine = lock();
        if !matches!(claim, Some(Ok(true))) {
            engine.abandon(area)?;
            match claim {
                Some(Err(error)) => return Err(error),
                None if engine.still_current(&check) => {
                    // No child received a prompt. Record the problem, keep
                    // the pending reset, and retry a fresh read on schedule.
                    let failure = if stale {
                        Failure::Interrupted
                    } else {
                        result.err().unwrap_or(Failure::Changed)
                    };
                    engine.complete(&check, Err(failure))?;
                }
                _ => {}
            }
            return Ok(notification);
        }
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

#[test]
fn a_suspended_or_time_shifted_read_is_not_fresh() {
    assert!(fresh(1000, 1000));
    assert!(fresh(1000, 1060));
    assert!(!fresh(1000, 1061));
    assert!(!fresh(1000, 999));
    assert!(!fresh(0, i64::MAX));
}
