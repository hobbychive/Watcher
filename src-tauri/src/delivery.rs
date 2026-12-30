//! One delivery path for the tray and the optional always-on host.
//! Neither the power scheduler nor the headless loop can inject a prompt.
use crate::{
    cli::{Client, Failure},
    engine::{Check, Engine},
    model::{now, Reading, Sample},
};
use std::{fs, path::Path, sync::Mutex};

fn fresh(started: i64, at: i64) -> bool {
    (0..=60).contains(&at.saturating_sub(started))
}

fn guard_read<T>(result: Result<T, Failure>, started: i64, at: i64) -> Result<T, Failure> {
    // A resumed process may return a pre-sleep quota. Discard it, but keep
    // explicit auth and trust failures so they withdraw any pending alarm.
    if fresh(started, at)
        || matches!(
            result,
            Err(Failure::Login
                | Failure::ClaudeExpired
                | Failure::ClaudeAuth
                | Failure::OtherLogin
                | Failure::ClaudeProfile
                | Failure::AccountChanged
                | Failure::TrustRequired)
        )
    {
        result
    } else {
        Err(Failure::Interrupted)
    }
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
            (Some(c), guard_read(result, started, now()))
        }
        Err(err) => (None, Err(err)),
    };
    let outcome = lock().complete(&check, read)?;
    let mut notification = outcome.notification;
    if let Some(job) = outcome.delivery {
        let area = lock().prepare(base).ok();
        let mut claim = None;
        let mut stale = false;
        let mut started_elsewhere = None;
        let result = match (&client, &area) {
            (Some(client), Some(area)) => {
                client
                    .send(
                        &job.account,
                        &job.expected_periods,
                        &check.rule.message,
                        area,
                        |preflight| {
                            let mut e = lock();
                            // Wall time can advance by hours while a subprocess
                            // is suspended. Never dispatch from a stale sample.
                            let at = now();
                            let valid = |s: &Sample| {
                                fresh(s.checked_at, at)
                                    && s.available == Some(true)
                                    && s.windows.iter().all(|w| w.resets_at.is_none_or(|t| t > at))
                            };
                            let original = e.data.trackers.get(svc).status.sample.as_ref();
                            let Some(original) = original.filter(|s| {
                                valid(s) && job.resets.iter().all(|r| r.valid_for(s, at))
                            }) else {
                                stale = true;
                                return false;
                            };
                            // Codex can report another device's first turn
                            // between the normal read and the final account check.
                            if let Some(latest) = preflight {
                                if !valid(latest) || latest.checked_at < original.checked_at {
                                    stale = true;
                                    return false;
                                }
                                if !job.resets.iter().all(|r| r.valid_for(latest, at)) {
                                    let mut updated = latest.clone();
                                    updated.version.clone_from(&original.version);
                                    started_elsewhere = Some(updated);
                                    return false;
                                }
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
                    if let Some(sample) = started_elsewhere {
                        // Withdraw the idle intent durably. A separate weekly
                        // trigger, if any, needs its own fresh preflight.
                        let updated = engine.complete(
                            &check,
                            Ok(Reading {
                                account: job.account,
                                sample,
                            }),
                        )?;
                        if updated.delivery.is_some() {
                            engine.data.trackers.get_mut(svc).status.next_check = None;
                        }
                        return Ok(updated.notification.or(notification));
                    }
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

#[test]
fn stale_readings_cannot_hide_a_login_or_trust_requirement() {
    assert!(matches!(
        guard_read(Ok(()), 100, 161),
        Err(Failure::Interrupted)
    ));
    assert!(matches!(
        guard_read(Ok(()), 100, 99),
        Err(Failure::Interrupted)
    ));
    for error in [
        Failure::Login,
        Failure::ClaudeExpired,
        Failure::ClaudeAuth,
        Failure::OtherLogin,
        Failure::ClaudeProfile,
        Failure::AccountChanged,
        Failure::TrustRequired,
    ] {
        let expected = std::mem::discriminant(&error);
        let result = guard_read::<()>(Err(error), 100, 600).unwrap_err();
        assert_eq!(std::mem::discriminant(&result), expected);
    }
    assert!(matches!(
        guard_read::<()>(Err(Failure::Unavailable), 100, 600),
        Err(Failure::Interrupted)
    ));
}
