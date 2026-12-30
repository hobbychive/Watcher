use super::{
    cli::Failure,
    detector::Tracker,
    engine::{Check, Engine, Outcome},
    model::*,
    private_run::PrivateRun,
};
use std::{fs, path::Path};
use tempfile::TempDir;

fn quota(period: Period, used: u8, at: i64) -> Window {
    Window {
        period,
        used,
        resets_at: Some(at),
    }
}
fn five(used: u8, t: i64) -> Window {
    quota(Period::FiveHour, used, t)
}
fn weekly(used: u8, t: i64) -> Window {
    quota(Period::Weekly, used, t)
}
fn reading(at: i64, w: Vec<Window>) -> Reading {
    Reading {
        account: "owner".into(),
        sample: Sample {
            checked_at: at,
            version: "1.2.3".into(),
            plan: "sample".into(),
            available: Some(w.iter().all(|p| p.used < 100)),
            windows: w,
        },
    }
}
fn rule() -> Rule {
    Rule {
        auto_send: true,
        message: "private sample".into(),
        ..Default::default()
    }
}
fn observe(t: &mut Tracker, r: Reading) -> crate::detector::Changes {
    t.observe(Service::Codex, r, &rule(), 300)
}
fn folder() -> TempDir {
    let base = tempfile::tempdir().unwrap();
    fs::create_dir(base.path().join("deliveries")).unwrap();
    base
}
fn create_engine(base: &Path) -> Engine {
    let mut e = Engine::open(&base.join("app.sqlite3")).unwrap();
    e.recover_runs(base);
    e
}
fn configured(base: &TempDir, rule: Rule) -> Engine {
    let mut e = create_engine(base.path());
    let mut settings = e.data.settings.clone();
    settings.services.codex = rule;
    e.save(settings, e.revision).unwrap();
    e
}
fn check(e: &mut Engine) -> Check {
    e.begin(Service::Codex, true, false, 1000).unwrap()
}
fn tick(e: &mut Engine, r: Reading) -> Outcome {
    let c = check(e);
    let mut out = e.complete(&c, Ok(r)).unwrap();
    if let Some(d) = &out.delivery {
        if !e.claim(&c, d).unwrap() {
            out.delivery = None;
        }
    }
    e.release(c.service, None);
    out
}

#[test]
fn timer_is_not_a_reset() {
    let mut tracker = Tracker::default();
    assert!(observe(&mut tracker, reading(900, vec![five(100, 1000)]))
        .ready
        .is_empty());
    assert_eq!(tracker.status.next_check, Some(1005));
    assert!(observe(&mut tracker, reading(1002, vec![five(100, 1000)]))
        .ready
        .is_empty());
    assert!(observe(&mut tracker, reading(1004, vec![five(10, 1000)]))
        .ready
        .is_empty());
    let new = reading(1006, vec![five(1, 19000)]);
    assert_eq!(observe(&mut tracker, new).ready.len(), 1);
    assert!(observe(&mut tracker, reading(1009, vec![five(1, 19000)]))
        .ready
        .is_empty());
}
#[test]
fn no_send_if_a_percentage_drops_before_the_deadline() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![weekly(76, 1000)]));
    let changes = observe(&mut t, reading(950, vec![weekly(3, 1000)]));
    assert!(changes.ready.is_empty());
    assert!(changes.resets.is_empty());
}
#[test]
fn no_send_on_unused_or_disappearing_windows() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![five(0, 1000), weekly(44, 1200)]));
    assert!(observe(&mut t, reading(1050, vec![five(0, 19000)]))
        .ready
        .is_empty());
    assert!(observe(&mut t, reading(1250, vec![])).ready.is_empty());
}
#[test]
fn partial_use_can_trigger_and_100_percent_mode_is_respected() {
    for exhausted_only in [true, false] {
        let mut t = Tracker::default();
        let cfg = Rule {
            exhausted_only,
            ..rule()
        };
        t.observe(
            Service::Claude,
            reading(900, vec![five(45, 1000)]),
            &cfg,
            300,
        );
        let change = t.observe(
            Service::Claude,
            reading(1001, vec![five(0, 19000)]),
            &cfg,
            300,
        );
        assert_eq!(change.ready.is_empty(), exhausted_only);
    }
}
#[test]
fn only_selected_reset_can_trigger() {
    let mut t = Tracker::default();
    let cfg = Rule {
        weekly: false,
        ..rule()
    };
    t.observe(
        Service::Codex,
        reading(900, vec![weekly(70, 1000)]),
        &cfg,
        300,
    );
    let change = t.observe(
        Service::Codex,
        reading(1001, vec![weekly(0, 80000)]),
        &cfg,
        300,
    );
    assert_eq!(change.resets.len(), 1);
    assert!(change.ready.is_empty());
}
#[test]
fn separate_limits_must_both_be_available() {
    for reverse in [false, true] {
        let mut t = Tracker::default();
        let (first, second) = if reverse {
            (
                weekly as fn(u8, i64) -> Window,
                five as fn(u8, i64) -> Window,
            )
        } else {
            (
                five as fn(u8, i64) -> Window,
                weekly as fn(u8, i64) -> Window,
            )
        };
        observe(
            &mut t,
            reading(900, vec![first(100, 1000), second(100, 2000)]),
        );
        let changes = observe(
            &mut t,
            reading(1001, vec![second(100, 2000), first(0, 19000)]),
        );
        assert_eq!(changes.resets.len(), 1);
        assert!(changes.ready.is_empty() && t.status.pending);
        let now_ready = observe(
            &mut t,
            reading(2001, vec![first(0, 19000), second(0, 20000)]),
        );
        assert_eq!(now_ready.ready.len(), 2);
        assert!(!t.status.pending);
    }
}
#[test]
fn an_unselected_blocker_can_clear_a_waiting_delivery() {
    let mut t = Tracker::default();
    let cfg = Rule {
        weekly: false,
        ..rule()
    };
    t.observe(
        Service::Codex,
        reading(900, vec![five(60, 1000), weekly(100, 1100)]),
        &cfg,
        300,
    );
    t.observe(
        Service::Codex,
        reading(1001, vec![five(0, 19000), weekly(100, 1100)]),
        &cfg,
        300,
    );
    assert!(t.status.pending);
    let changes = t.observe(
        Service::Codex,
        reading(1102, vec![five(0, 19000), weekly(0, 90000)]),
        &cfg,
        300,
    );
    assert_eq!(changes.ready.len(), 1);
    assert_eq!(changes.ready[0].period, Period::FiveHour);
}
#[test]
fn no_recovery_inferred_from_unknown_availability_or_missing_second_window() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![five(62, 1000), weekly(12, 5000)]));
    for at in [1002, 1003, 1004] {
        let mut r = reading(at, vec![five(0, 19000), weekly(12, 5000)]);
        if at == 1002 {
            r.sample.windows.pop();
        }
        if at == 1003 {
            r.sample.available = None;
        }
        if at == 1004 {
            r.sample.available = Some(false);
        }
        assert!(observe(&mut t, r).ready.is_empty());
        assert!(t.status.pending);
    }
    assert_eq!(
        observe(
            &mut t,
            reading(1010, vec![five(0, 19000), weekly(13, 5000)])
        )
        .ready
        .len(),
        1
    );
}
#[test]
fn idle_zero_with_no_new_deadline_is_valid_after_the_old_period() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![weekly(100, 1000)]));
    let mut window = weekly(0, 1000);
    window.resets_at = None;
    assert_eq!(observe(&mut t, reading(1020, vec![window])).ready.len(), 1);
}
#[test]
fn offline_recovery_does_not_replay_old_windows() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![five(100, 1000)]));
    t.failure(1004, "offline".into(), 300);
    assert!(t.status.next_check.unwrap() > 1004);
    let changes = observe(&mut t, reading(20000, vec![five(1, 36000)]));
    assert!(changes.recovered && changes.ready.is_empty());
}
#[test]
fn preserves_ownership_across_restarts_and_network_errors() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(&mut e, reading(900, vec![weekly(99, 1000)]));
    let job = check(&mut e);
    e.complete(&job, Err(Failure::Unavailable)).unwrap();
    drop(e);
    let mut e = create_engine(base.path());
    assert!(e.status(Service::Codex).error.is_some());
    let job = tick(&mut e, reading(1020, vec![weekly(3, 600000)]));
    assert!(job.delivery.is_some());
}
#[test]
fn simultaneous_resets_claim_a_single_job_and_clear_history_does_not_rearm() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(
        &mut e,
        reading(900, vec![five(90, 1000), weekly(100, 1000)]),
    );
    let fresh = || reading(1020, vec![five(0, 19000), weekly(0, 600000)]);
    let delivery = tick(&mut e, fresh()).delivery.unwrap();
    assert_eq!(delivery.resets.len(), 2);
    drop(e); // crash between atomic claim and recording an outcome
    let mut e = create_engine(base.path());
    assert!(e
        .history()
        .unwrap()
        .iter()
        .any(|a| a.detail.contains("지난 실행")));
    e.clear_history().unwrap();
    assert!(e.history().unwrap().is_empty());
    assert!(tick(&mut e, fresh()).delivery.is_none());
    // Even a replay of the same stale window must not enqueue another job.
    tick(
        &mut e,
        reading(900, vec![weekly(80, 1000), five(100, 1000)]),
    );
    assert!(tick(&mut e, fresh()).delivery.is_none());
}
#[test]
fn toggles_and_account_switches_cancel_in_flight_work() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(&mut e, reading(900, vec![five(80, 1000)]));
    let start = check(&mut e);
    assert!(e.begin(Service::Codex, true, false, 905).is_none());
    e.toggle_pause().unwrap();
    assert!(!e.still_current(&start));
    assert!(e
        .complete(&start, Ok(reading(1001, vec![five(0, 19000)])))
        .unwrap()
        .delivery
        .is_none());
    e.release(Service::Codex, None);
    assert!(e.begin(Service::Codex, true, false, 1001).is_none());
    e.toggle_pause().unwrap();
    tick(&mut e, reading(1100, vec![five(100, 19000)]));
    let mut other = reading(19020, vec![five(0, 35000)]);
    other.account = "changed".into();
    assert!(tick(&mut e, other).delivery.is_none());
    assert!(!e.data.settings.services.codex.auto_send);
}
#[test]
fn invalid_settings_are_never_persisted() {
    let mut settings = Settings::default();
    settings.services.codex = rule();
    assert!(settings.validate().is_ok());
    for message in ["", "  ", "\n /logout", "a\0b"] {
        settings.services.codex.message = message.to_owned();
        assert!(settings.validate().is_err());
    }
    settings.services.codex.message = "a".repeat(2001);
    assert!(settings.validate().is_err());
    settings.services.codex = rule();
    settings.interval = 1;
    assert!(settings.validate().is_err());
    settings.interval = 60;
    settings.update_url = "http://untrusted.example/".into();
    assert!(settings.validate().is_err());
    settings.update_url.clear();
    settings.services.claude.executable = "relative/claude".into();
    assert!(settings.validate().is_err());
}
#[test]
fn private_run_removes_generated_contents_only() {
    let base = folder();
    let previous = base.path().join("deliveries").join("pre-existing");
    fs::create_dir(&previous).unwrap();
    fs::write(previous.join("answer.txt"), "keep").unwrap();
    let run = PrivateRun::create(base.path()).unwrap();
    let other = PrivateRun::create(base.path()).unwrap();
    let root = run.root();
    fs::write(root.join("work/answer.txt"), "discard").unwrap();
    fs::write(root.join("db/state.sqlite"), "discard").unwrap();
    fs::write(root.join("logs/transcript.jsonl"), "discard").unwrap();
    #[cfg(unix)]
    fs::hard_link(previous.join("answer.txt"), root.join("work/hardlink")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&previous, root.join("work/link")).unwrap();
        std::os::unix::fs::symlink(previous.join("answer.txt"), root.join("logs/link")).unwrap();
    }
    run.cleanup().unwrap();
    assert!(!root.exists());
    assert!(other.root().is_dir());
    assert_eq!(
        fs::read_to_string(previous.join("answer.txt")).unwrap(),
        "keep"
    );
    other.cleanup().unwrap();
}
#[test]
fn never_removes_a_replacement_or_forged_directory() {
    let base = folder();
    let run = PrivateRun::create(base.path()).unwrap();
    let dir = run.root();
    let proof = run.receipt().1.to_owned();
    fs::rename(&dir, base.path().join("moved")).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(".watcher-owner"), proof).unwrap();
    fs::write(dir.join("existing"), "keep").unwrap();
    assert!(run.cleanup().is_err());
    assert!(dir.join("existing").is_file());
    assert!(PrivateRun::recover(base.path(), "../../".into(), String::new()).is_err());
}
#[test]
fn never_removes_a_directory_missing_its_receipt() {
    let base = folder();
    let run = PrivateRun::create(base.path()).unwrap();
    let path = run.root();
    fs::write(path.join(".watcher-owner"), "replaced").unwrap();
    assert!(run.cleanup().is_err());
    assert!(path.exists());
}
#[cfg(unix)]
#[test]
fn symlink_cannot_redirect_run_cleanup() {
    let base = folder();
    let run = PrivateRun::create(base.path()).unwrap();
    let path = run.root();
    let previous = base.path().join("old");
    fs::rename(&path, &previous).unwrap();
    std::os::unix::fs::symlink(&previous, &path).unwrap();
    assert!(run.cleanup().is_err());
    assert!(previous.join(".watcher-owner").is_file());
    assert!(path.is_symlink());
}
#[test]
fn crash_recovery_only_cleans_registered_private_runs() {
    let base = folder();
    let e = create_engine(base.path());
    let area = e.prepare(base.path()).unwrap();
    let path = area.root();
    fs::write(path.join("work/reply.txt"), "confidential").unwrap();
    let unrelated = PrivateRun::create(base.path()).unwrap();
    drop(area);
    drop(e);
    let e = create_engine(base.path());
    assert!(e.cleanup_warning.is_none());
    assert!(!path.exists());
    assert!(unrelated.root().is_dir());
}
#[test]
fn forget_is_opt_in_and_never_destroys_a_revised_template() {
    for (success, changed, forget) in [
        (true, false, true),
        (true, true, true),
        (false, false, true),
        (true, false, false),
    ] {
        let base = folder();
        let mut cfg = rule();
        cfg.forget_after_send = forget;
        let mut e = configured(&base, cfg);
        tick(&mut e, reading(800, vec![weekly(72, 900)]));
        let check = check(&mut e);
        let job = e
            .complete(&check, Ok(reading(905, vec![weekly(0, 601000)])))
            .unwrap()
            .delivery
            .unwrap();
        assert!(e.claim(&check, &job).unwrap());
        let area = e.prepare(base.path()).unwrap();
        let root = area.root();
        if changed {
            let mut cfg = e.data.settings.clone();
            cfg.services.codex.message = "brand new text".into();
            e.save(cfg, e.revision).unwrap();
        }
        let outcome = if success {
            Ok(crate::cli::SendReceipt::default())
        } else {
            Err(Failure::Unconfirmed)
        };
        e.finish(&check, &job, Some(area), &outcome).unwrap();
        assert!(!root.exists());
        drop(e);
        let e = create_engine(base.path());
        let cfg = &e.data.settings.services.codex;
        if changed {
            assert_eq!(cfg.message, "brand new text");
        } else if forget && success {
            assert_eq!(cfg.message, "");
            assert!(!cfg.auto_send);
        } else {
            assert_eq!(cfg.message, "private sample");
        }
        for row in e.history().unwrap() {
            assert_ne!(row.kind, "sent");
            assert!(
                !row.detail.contains("private sample") && !row.detail.contains("brand new text")
            );
        }
    }
}

#[test]
fn protects_a_replaced_subdirectory_and_unrecognized_entries_on_recovery() {
    for replace in [false, true] {
        let base = folder();
        let e = create_engine(base.path());
        let area = e.prepare(base.path()).unwrap();
        let root = area.root();
        let old = base.path().join("preexisting");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("user.txt"), "keep").unwrap();
        let dest = if replace {
            fs::rename(root.join("work"), base.path().join("original-work")).unwrap();
            root.join("work")
        } else {
            root.join("unregistered")
        };
        fs::rename(old, &dest).unwrap();
        assert!(area.ready().is_err());
        drop(area);
        drop(e);
        let e = create_engine(base.path());
        assert!(e.cleanup_warning.is_some());
        assert_eq!(fs::read_to_string(dest.join("user.txt")).unwrap(), "keep");
    }
}

#[test]
fn crash_consumes_one_shot_permission_but_retains_unconfirmed_text() {
    let base = folder();
    let mut e = configured(
        &base,
        Rule {
            forget_after_send: true,
            ..rule()
        },
    );
    tick(&mut e, reading(900, vec![five(80, 1000)]));
    let active = check(&mut e);
    let job = e
        .complete(&active, Ok(reading(1001, vec![five(1, 19000)])))
        .unwrap()
        .delivery
        .unwrap();
    assert!(e.claim(&active, &job).unwrap());
    assert!(e.still_current(&active));
    drop(e);
    let mut e = create_engine(base.path());
    assert!(!e.data.settings.services.codex.auto_send);
    assert_eq!(e.data.settings.services.codex.message, "private sample");
    assert!(tick(&mut e, reading(19020, vec![five(0, 36000)]))
        .delivery
        .is_none());
}

#[test]
fn one_shot_does_not_clear_text_edited_and_restored_mid_send() {
    let base = folder();
    let mut e = configured(
        &base,
        Rule {
            forget_after_send: true,
            ..rule()
        },
    );
    tick(&mut e, reading(900, vec![five(80, 1000)]));
    let c = check(&mut e);
    let job = e
        .complete(&c, Ok(reading(1010, vec![five(1, 19000)])))
        .unwrap()
        .delivery
        .unwrap();
    assert!(e.claim(&c, &job).unwrap());
    for message in ["changed", "private sample"] {
        let mut next = e.data.settings.clone();
        next.services.codex.message = message.to_owned();
        e.save(next, e.revision).unwrap();
    }
    assert!(!e.still_current(&c));
    e.finish(&c, &job, None, &Ok(crate::cli::SendReceipt::default()))
        .unwrap();
    assert_eq!(e.data.settings.services.codex.message, "private sample");
}

#[test]
fn independent_services_can_both_complete_in_one_poll() {
    let base = folder();
    let mut e = configured(
        &base,
        Rule {
            forget_after_send: true,
            ..rule()
        },
    );
    let mut next = e.data.settings.clone();
    next.services.claude = Rule {
        weekly: false,
        forget_after_send: true,
        ..rule()
    };
    e.save(next, e.revision).unwrap();
    for svc in Service::ALL {
        let c = e.begin(svc, true, false, 900).unwrap();
        e.complete(&c, Ok(reading(900, vec![five(90, 1000)])))
            .unwrap();
        e.release(svc, None);
    }
    let checks = Service::ALL.map(|svc| e.begin(svc, true, false, 1001).unwrap());
    for c in checks {
        let job = e
            .complete(&c, Ok(reading(1001, vec![five(0, 18000)])))
            .unwrap()
            .delivery
            .unwrap();
        assert!(e.claim(&c, &job).unwrap());
        assert!(e.still_current(&c));
        e.finish(&c, &job, None, &Ok(crate::cli::SendReceipt::default()))
            .unwrap();
        e.release(c.service, None);
        assert_eq!(e.data.settings.services.get(c.service).message, "");
    }
    // The old message is gone from both the live database and its SQLite sidecars.
    for file in fs::read_dir(base.path())
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
    {
        let bytes = fs::read(file.path()).unwrap();
        assert!(!bytes
            .windows(b"private sample".len())
            .any(|s| s == b"private sample"));
    }
}

#[test]
fn foreign_database_and_sidecars_are_preserved_without_modification() {
    let base = folder();
    let p = base.path().join("app.sqlite3");
    let db = rusqlite::Connection::open(&p).unwrap();
    db.execute_batch(
        "CREATE TABLE activity(id INTEGER, name TEXT); INSERT INTO activity VALUES(10,'keep')",
    )
    .unwrap();
    drop(db);
    let old = fs::read(&p).unwrap();
    assert!(Engine::open(&p).is_err());
    assert_eq!(old, fs::read(&p).unwrap());
    let aux = base.path().join("other.db-wal");
    fs::write(&aux, "existing").unwrap();
    assert!(Engine::open(&base.path().join("other.db")).is_err());
    assert_eq!(fs::read_to_string(aux).unwrap(), "existing");
    #[cfg(unix)]
    {
        let user = base.path().join("my.db");
        std::os::unix::fs::symlink(&p, &user).unwrap();
        assert!(Engine::open(&user).is_err());
        assert_eq!(old, fs::read(&p).unwrap());
    }
}

#[test]
fn older_file_moved_into_owned_work_is_not_treated_as_cli_output() {
    let base = folder();
    let existing = base.path().join("existing");
    fs::write(&existing, "user data").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(25));
    let run = PrivateRun::create(base.path()).unwrap();
    let Some((file_created, started)) = existing
        .metadata()
        .unwrap()
        .created()
        .ok()
        .zip(run.root().metadata().unwrap().created().ok())
    else {
        return;
    };
    if file_created >= started {
        return;
    } // Some filesystems provide only second resolution.
    let dest = run.root().join("work/existing");
    fs::rename(existing, &dest).unwrap();
    assert!(run.cleanup().is_err());
    assert_eq!(fs::read_to_string(dest).unwrap(), "user data");
}

#[test]
fn cleanup_retry_never_touches_an_active_run_and_suspends_further_dispatch() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(&mut e, reading(900, vec![five(30, 1000)]));
    let c = check(&mut e);
    let job = e
        .complete(&c, Ok(reading(1001, vec![five(2, 19000)])))
        .unwrap()
        .delivery
        .unwrap();
    assert!(e.claim(&c, &job).unwrap());
    let area = e.prepare(base.path()).unwrap();
    let root = area.root();
    e.recover_runs(base.path());
    assert!(root.exists());
    let unknown = root.join("unknown");
    fs::write(&unknown, "leave alone").unwrap();
    e.finish(
        &c,
        &job,
        Some(area),
        &Ok(crate::cli::SendReceipt::default()),
    )
    .unwrap();
    e.release(c.service, None);
    assert!(e.cleanup_warning.is_some());
    assert!(e.prepare(base.path()).is_err());
    assert!(tick(&mut e, reading(19020, vec![five(1, 36000)]))
        .delivery
        .is_none());
    let known = base.path().join("return-to-owner");
    fs::rename(&unknown, &known).unwrap();
    e.recover_runs(base.path());
    assert!(e.cleanup_warning.is_none());
    assert!(!root.exists());
    assert_eq!(fs::read_to_string(known).unwrap(), "leave alone");
    assert!(tick(&mut e, reading(36005, vec![five(0, 54000)]))
        .delivery
        .is_some());
}
#[test]
fn graceful_stop_closes_the_dispatch_gate() {
    let base = folder();
    let mut e = configured(&base, rule());
    let c = check(&mut e);
    e.stopping = true;
    assert!(!e.still_current(&c));
    assert!(e.begin(Service::Claude, true, false, 1000).is_none());
    assert!(e.prepare(base.path()).is_err());
}

#[cfg(feature = "desktop")]
#[test]
fn wake_retry_obeys_rules_and_stops_after_three_minutes() {
    let mut t = Tracker::default();
    observe(&mut t, reading(900, vec![five(65, 1000), weekly(7, 6000)]));
    assert_eq!(t.wake_deadline(&rule(), 925), Some(1000));
    assert_eq!(
        t.wake_deadline(
            &Rule {
                exhausted_only: true,
                ..rule()
            },
            925
        ),
        None
    );
    assert_eq!(
        t.wake_deadline(
            &Rule {
                five_hour: false,
                ..rule()
            },
            925
        ),
        Some(6000)
    );
    t.failure(1002, "network".into(), 300);
    t.shorten_wake_retry(&rule(), 1002);
    assert_eq!(t.status.next_check, Some(1005));
    t.failure(1006, "network".into(), 300);
    t.shorten_wake_retry(&rule(), 1006);
    assert_eq!(t.status.next_check, Some(1026));
    assert_eq!(t.wake_deadline(&rule(), 1006), Some(6000));
    t.failure(1178, "network".into(), 300);
    t.shorten_wake_retry(&rule(), 1178);
    assert_eq!(t.status.next_check, Some(1180));
    t.failure(1190, "network".into(), 300);
    t.shorten_wake_retry(&rule(), 1190);
    assert!(t.status.next_check.unwrap() > 1210);
    assert_eq!(t.wake_deadline(&rule(), 1190), Some(6000));
    let r = reading(1200, vec![five(0, 19200), weekly(7, 6000)]);
    assert_eq!(observe(&mut t, r).ready.len(), 1);
    assert!(
        observe(&mut t, reading(1204, vec![five(0, 19200), weekly(7, 6000)]))
            .ready
            .is_empty()
    );
}

#[cfg(feature = "desktop")]
#[test]
fn a_pending_message_can_recheck_an_unselected_blocker_without_another_wake() {
    let mut t = Tracker::default();
    let c = Rule {
        weekly: false,
        ..rule()
    };
    t.observe(
        Service::Claude,
        reading(900, vec![five(100, 1000), weekly(100, 6000)]),
        &c,
        300,
    );
    let changes = t.observe(
        Service::Claude,
        reading(1005, vec![five(0, 19000), weekly(100, 6000)]),
        &c,
        300,
    );
    assert!(changes.ready.is_empty());
    assert!(t.status.pending);
    assert_eq!(t.wake_deadline(&c, 1010), None);
    t.failure(6005, "network".into(), 300);
    t.shorten_wake_retry(&c, 6005);
    assert_eq!(t.status.next_check, Some(6025));
    assert_eq!(t.wake_deadline(&c, 6005), None);
    let resumed = t.observe(
        Service::Claude,
        reading(6025, vec![idle_five(), weekly(0, 610800)]),
        &c,
        300,
    );
    assert_eq!(resumed.ready.len(), 1);
    assert_eq!(resumed.ready[0].at, 1000);
    t.disarm();
    assert_eq!(t.wake_deadline(&c, 1010), None);
}

#[test]
fn presentation_only_edits_persist_and_do_not_disarm_a_reset() {
    let root = folder();
    let mut e = configured(&root, rule());
    tick(&mut e, reading(900, vec![five(100, 1000)]));
    let c = check(&mut e);
    let mut cfg = e.data.settings.clone();
    cfg.usage_view.codex = UsageView::Remaining;
    e.save(cfg, e.revision).unwrap();
    assert!(e.still_current(&c));
    assert_eq!(
        e.status(Service::Codex).sample.unwrap().windows[0].used,
        100
    );
    assert!(e
        .complete(&c, Ok(reading(1005, vec![five(0, 19000)])))
        .unwrap()
        .delivery
        .is_some());
    drop(e);
    let views = create_engine(root.path()).data.settings.usage_view;
    assert_eq!(views.claude, UsageView::Used);
    assert_eq!(views.codex, UsageView::Remaining);
    assert_eq!(views.codex.percent(100), 0);
    assert_eq!(views.codex.percent(0), 100);
    assert_eq!(
        serde_json::from_str::<Settings>("{}").unwrap().usage_view,
        Pair::default()
    );
}

fn idle_five() -> Window {
    Window {
        period: Period::FiveHour,
        used: 0,
        resets_at: None,
    }
}

fn claude_check(engine: &mut Engine, sample: Reading) -> Option<crate::store::Delivery> {
    let svc = Service::Claude;
    let check = engine
        .begin(svc, true, false, sample.sample.checked_at)
        .unwrap();
    let result = engine.complete(&check, Ok(sample)).unwrap();
    let claimed = result
        .delivery
        .filter(|job| engine.claim(&check, job).unwrap());
    engine.release(svc, None);
    claimed
}

fn claude_sample(at: i64, short: Window) -> Reading {
    reading(at, vec![short, weekly(15, at + 200_000)])
}

fn claude_after_send(base: &TempDir, at: i64, success: bool) -> Engine {
    let mut e = create_engine(base.path());
    let mut cfg = e.data.settings.clone();
    cfg.wake_for_send = true;
    cfg.services.claude = Rule {
        weekly: false,
        ..rule()
    };
    e.save(cfg, e.revision).unwrap();
    assert!(claude_check(&mut e, claude_sample(at - 8000, five(8, at - 7500))).is_none());
    let c = e.begin(Service::Claude, true, false, at).unwrap();
    let send = e
        .complete(&c, Ok(claude_sample(at, idle_five())))
        .unwrap()
        .delivery
        .unwrap();
    assert!(e.claim(&c, &send).unwrap());
    // Match the synthetic clock used by the readings. Only the temporary
    // test database is touched. Finish may occur much later than the claim.
    let db = rusqlite::Connection::open(base.path().join("app.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE deliveries SET created=? WHERE state='started'",
            [at]
        )
        .unwrap(),
        1
    );
    drop(db);
    let receipt = if success {
        Ok(crate::cli::SendReceipt::default())
    } else {
        Err(Failure::Unconfirmed)
    };
    let revision = e.revision;
    e.finish(&c, &send, None, &receipt).unwrap();
    assert_eq!(
        e.revision, revision,
        "usage state must not invalidate the settings editor"
    );
    e.release(c.service, None);
    e
}

#[test]
fn claude_zero_percent_timer_after_a_send_can_reset_once_after_sleep() {
    let base = folder();
    let at = now();
    let reset = at + 17_700;
    let mut e = claude_after_send(&base, at, true);
    // The new window is real even though the CLI still displays 0%.
    for t in [at + 20, at + 320, reset - 60] {
        assert!(claude_check(&mut e, claude_sample(t, five(0, reset))).is_none());
        assert_eq!(e.status(Service::Claude).sample.unwrap().windows[0].used, 0);
    }
    drop(e);
    let mut e = create_engine(base.path());
    #[cfg(feature = "desktop")]
    assert_eq!(
        e.data
            .trackers
            .claude
            .wake_deadline(&e.data.settings.services.claude, reset - 10),
        Some(reset)
    );
    assert!(claude_check(&mut e, claude_sample(reset + 5, five(0, reset))).is_none());
    let delivery = claude_check(&mut e, claude_sample(reset + 360, idle_five()))
        .expect("a fresh idle reading after the observed timer ends should qualify");
    assert_eq!(delivery.resets.len(), 1);
    assert_eq!(delivery.resets[0].at, reset);
    drop(e);
    let mut e = create_engine(base.path());
    assert!(claude_check(&mut e, claude_sample(reset + 700, idle_five())).is_none());
}

#[test]
fn claude_background_polls_catch_an_overnight_reset_once_before_lid_open() {
    let svc = Service::Claude;
    let base = folder();
    let sent = now() - 17_800;
    let reset = sent + 17_400;
    let mut engine = claude_after_send(&base, sent, true);
    let mut claimed = Vec::new();
    // Use scheduled checks only. The first timer appears long after the
    // short post-send observation, then disappears during a sleep gap.
    for at in [
        sent + 1_000,
        reset - 600,
        reset + 400,
        reset + 1_400,
        reset + 17_940,
        reset + 20_320,
        reset + 20_625,
    ] {
        let short = if at < reset {
            five(0, reset)
        } else {
            idle_five()
        };
        let check = engine.begin(svc, false, false, at).unwrap();
        let result = engine
            .complete(&check, Ok(claude_sample(at, short)))
            .unwrap();
        if let Some(job) = result.delivery {
            assert_eq!(job.resets.len(), 1);
            assert_eq!(job.resets[0].at, reset);
            assert!(engine.claim(&check, &job).unwrap());
            claimed.push(at);
            engine
                .finish(&check, &job, None, &Ok(crate::cli::SendReceipt::default()))
                .unwrap();
        }
        engine.release(svc, None);
        if at >= reset + 20_320 {
            assert_eq!(engine.status(svc).next_check, Some(at + 300));
            assert!(!engine.status(svc).pending);
        }
    }
    assert_eq!(claimed, vec![reset + 400]);
}

#[test]
fn claude_zero_percent_timer_can_appear_after_sleep_and_an_incomplete_read() {
    let base = folder();
    let at = now();
    let reset = at + 17_700;
    let e = claude_after_send(&base, at, true);
    drop(e);
    let mut e = create_engine(base.path());
    assert_eq!(e.status(Service::Claude).timer_observation, None);
    assert!(e
        .history()
        .unwrap()
        .iter()
        .all(|entry| entry.kind != "sent"));
    assert!(claude_check(&mut e, claude_sample(at + 10, idle_five())).is_none());
    let mut partial = reading(at + 90, vec![five(0, reset)]);
    partial.sample.available = None;
    assert!(claude_check(&mut e, partial).is_none());
    #[cfg(feature = "desktop")]
    assert_eq!(
        e.data
            .trackers
            .claude
            .wake_deadline(&e.data.settings.services.claude, at + 100),
        None
    );
    // The first complete sample can arrive several minutes later on a sleeping host.
    assert!(claude_check(&mut e, claude_sample(at + 1200, five(0, reset))).is_none());
    #[cfg(feature = "desktop")]
    assert_eq!(
        e.data
            .trackers
            .claude
            .wake_deadline(&e.data.settings.services.claude, at + 1201),
        Some(reset)
    );
    assert!(claude_check(
        &mut e,
        reading(reset + 5, vec![idle_five(), weekly(100, reset + 60)])
    )
    .is_none());
    assert!(e.status(Service::Claude).pending);
    assert!(claude_check(&mut e, claude_sample(reset + 70, idle_five())).is_some());
    assert!(!e.status(Service::Claude).pending);
}

#[test]
fn claude_zero_percent_timer_uses_dispatch_time_when_a_reply_spans_sleep() {
    let sent = now() - 1050;
    for (until, eligible) in [(sent + 17_700, true), (sent + 18_600, false)] {
        let base = folder();
        let mut e = claude_after_send(&base, sent, true);
        assert!(claude_check(&mut e, claude_sample(sent + 1200, five(0, until))).is_none());
        assert_eq!(
            claude_check(&mut e, claude_sample(until + 60, idle_five())).is_some(),
            eligible
        );
    }
}

#[test]
fn claude_zero_percent_timer_only_uses_the_successful_same_account_window() {
    let at = now();
    let reset = at + 17_700;
    for case in [
        "new",
        "unknown",
        "disabled",
        "only full",
        "account",
        "never timed",
        "advanced",
        "early",
        "unrelated",
    ] {
        let base = folder();
        let mut e = if case == "new" {
            let mut e = create_engine(base.path());
            let mut cfg = e.data.settings.clone();
            cfg.services.claude = Rule {
                weekly: false,
                ..rule()
            };
            e.save(cfg, e.revision).unwrap();
            e
        } else {
            claude_after_send(&base, at, case != "unknown")
        };
        let deadline = if case == "unrelated" {
            at + 19_800
        } else {
            reset
        };
        if case != "never timed" {
            assert!(claude_check(&mut e, claude_sample(at + 30, five(0, deadline))).is_none());
        }
        match case {
            "disabled" => {
                e.toggle_pause().unwrap();
                e.toggle_pause().unwrap();
            }
            "only full" => {
                let mut cfg = e.data.settings.clone();
                cfg.services.claude.exhausted_only = true;
                e.save(cfg, e.revision).unwrap();
            }
            "advanced" => {
                assert!(
                    claude_check(&mut e, claude_sample(reset + 5, five(0, reset + 18_000)))
                        .is_none()
                );
            }
            "early" => {
                assert!(claude_check(&mut e, claude_sample(reset - 30, idle_five())).is_none());
            }
            "account" => {
                let mut r = claude_sample(reset - 30, five(0, reset));
                r.account = "different".into();
                assert!(claude_check(&mut e, r).is_none());
                assert!(!e.data.settings.services.claude.auto_send);
            }
            _ => {}
        }
        #[cfg(feature = "desktop")]
        assert_eq!(
            e.data
                .trackers
                .claude
                .wake_deadline(&e.data.settings.services.claude, reset - 10),
            None,
            "{case}"
        );
        let end = if case == "advanced" {
            reset + 18_000
        } else {
            deadline
        };
        let mut idle = claude_sample(end + 50, idle_five());
        if case == "account" {
            idle.account = "different".into();
        }
        assert!(claude_check(&mut e, idle).is_none(), "{case}");
        assert!(!e.status(Service::Claude).pending, "{case}");
    }
}

#[test]
fn claude_first_idle_read_after_a_long_sleep_claims_immediately_and_only_once() {
    let at = now();
    let reset = at + 17_700;
    for delay in [17_999, 18_000, 20_321, 86_400] {
        let base = folder();
        let mut e = claude_after_send(&base, at, true);
        assert!(claude_check(&mut e, claude_sample(at + 1000, five(0, reset))).is_none());
        let resumed = reset + delay;
        let c = e.begin(Service::Claude, false, false, resumed).unwrap();
        let job = e
            .complete(&c, Ok(claude_sample(resumed, idle_five())))
            .unwrap()
            .delivery
            .expect("the first fresh read is sufficient");
        assert_eq!(job.resets.len(), 1);
        assert_eq!(job.resets[0].at, reset);
        assert!(job.resets[0].requires_idle);
        assert!(e.claim(&c, &job).unwrap());
        assert!(!e.status(Service::Claude).pending);
        drop(e); // Simulate a crash with no delivery result.
        let mut e = create_engine(base.path());
        assert!(claude_check(&mut e, claude_sample(resumed + 305, idle_five())).is_none());
        assert!(!e
            .history()
            .unwrap()
            .iter()
            .any(|a| a.detail.contains("건너뛰었습니다")));
    }
}

#[test]
fn resume_checks_overdue_usage_before_the_next_poll_even_without_scheduled_wakes() {
    let svc = Service::Claude;
    let at = now();
    for wake in [false, true] {
        let base = folder();
        let mut e = create_engine(base.path());
        let mut cfg = e.data.settings.clone();
        cfg.wake_for_send = wake;
        cfg.services.claude = Rule {
            weekly: false,
            ..rule()
        };
        e.save(cfg, e.revision).unwrap();
        let old = at - 20_321;
        let check = e.begin(svc, false, false, old - 1000).unwrap();
        e.complete(&check, Ok(claude_sample(old - 1000, five(36, old))))
            .unwrap();
        e.release(svc, None);
        let tracker = &mut e.data.trackers.claude;
        tracker.failure(at - 70, "offline".into(), 300);
        assert_eq!(tracker.status.next_check, Some(at + 230));
        assert!(e.begin(svc, false, false, at - 65).is_none());
        let resumed = e
            .begin(svc, false, false, at)
            .expect("skip old network backoff");
        e.complete(&resumed, Err(Failure::Unavailable)).unwrap();
        e.release(svc, None);
        let retry = e.status(svc).next_check.unwrap();
        assert!(retry > at && retry <= at + 22);
        let check = e.begin(svc, false, false, retry).unwrap();
        let job = e
            .complete(&check, Ok(claude_sample(retry, idle_five())))
            .unwrap()
            .delivery
            .unwrap();
        assert_eq!(job.resets[0].at, old);
        assert!(e.claim(&check, &job).unwrap());
    }
}

#[test]
fn resumed_read_retries_are_bounded_and_never_override_login_or_trust() {
    let mut tracker = Tracker::default();
    observe(&mut tracker, reading(900, vec![five(52, 1000)]));
    let resumed = 22_000;
    for seconds in (0..=180).step_by(4) {
        let at = resumed + seconds;
        tracker.poll_after_gap(&rule(), at);
        if seconds % 20 == 0 {
            tracker.failure(at, "offline".into(), 300);
            if seconds < 180 {
                assert_eq!(tracker.status.next_check, Some(at + 20));
            } else {
                assert!(tracker.status.next_check.unwrap() > at + 20);
            }
        }
    }
    for trust in [false, true] {
        tracker.status.connection = Some(if trust {
            ConnectionIssue::Trust
        } else {
            ConnectionIssue::Login
        });
        tracker.status.needs_trust = trust;
        let due = tracker.status.next_check;
        tracker.poll_after_gap(&rule(), resumed + 400);
        assert_eq!(tracker.status.next_check, due);
    }
}

#[test]
fn upgrade_recovers_a_v112_zero_timer_only_from_the_latest_matching_success() {
    for case in [
        "valid",
        "unknown",
        "newer",
        "different",
        "moved",
        "explicitly cleared",
        "new user",
        "already running",
    ] {
        let base = folder();
        let sent = now();
        let end = sent + 17_700;
        let resumed = end + 20_321;
        let mut e = claude_after_send(&base, sent, true);
        assert!(claude_check(&mut e, claude_sample(sent + 900, five(0, end))).is_none());
        drop(e);
        // v1.1.2 retained the timer in anchors and replaced only the latest
        // sample as each subsequent read returned an idle 0%.
        let db = rusqlite::Connection::open(base.path().join("app.sqlite3")).unwrap();
        db.execute(
            "UPDATE app_state SET data=json_set(json_remove(data,'$.trackers.claude.claude_use'),
                '$.trackers.claude.status.sample.checkedAt',?,
                '$.trackers.claude.status.sample.windows[0].resetsAt',NULL)",
            [resumed - 300],
        )
        .unwrap();
        match case {
            "unknown" => db.execute("UPDATE deliveries SET state='unknown'", []),
            "newer" => db.execute("INSERT INTO deliveries SELECT service, account, period, ?, 'started', ? FROM deliveries", [end, end+1]),
            "different" => db.execute("UPDATE deliveries SET account='other'", []),
            "moved" => db.execute("UPDATE deliveries SET created=?", [end-18_001]),
            "explicitly cleared" => db.execute("UPDATE app_state SET data=json_set(data,'$.trackers.claude.claude_use',NULL)", []),
            "new user" => db.execute("DELETE FROM deliveries", []),
            _ => Ok(1),
        }.unwrap();
        drop(db);
        let mut e = create_engine(base.path());
        assert!(!e.status(Service::Claude).pending, "{case}");
        let w = if case == "already running" {
            five(0, resumed + 16_000)
        } else {
            idle_five()
        };
        let job = claude_check(&mut e, claude_sample(resumed, w));
        assert_eq!(job.is_some(), case == "valid", "{case}");
        if let Some(job) = job {
            assert_eq!(job.resets[0].at, end);
            drop(e);
            let mut e = create_engine(base.path());
            assert!(claude_check(&mut e, claude_sample(resumed + 300, idle_five())).is_none());
        }
    }
}

#[test]
fn a_confirmed_send_and_a_new_timer_are_distinct_transient_signals() {
    let at = now();
    for mode in [
        "started",
        "unchanged",
        "running",
        "started elsewhere",
        "unknown",
        "weekly",
        "different account",
        "late",
    ] {
        let base = folder();
        let mut e = configured(&base, rule());
        let previous = if mode == "weekly" {
            weekly(100, at - 3)
        } else {
            five(75, at - 3)
        };
        tick(&mut e, reading(at - 300, vec![previous]));
        let c = check(&mut e);
        let before = match mode {
            "weekly" => weekly(0, at + 604790),
            "running" => five(2, at + 17990),
            _ => idle_five(),
        };
        let j = e
            .complete(&c, Ok(reading(at, vec![before])))
            .unwrap()
            .delivery
            .unwrap();
        assert!(e.claim(&c, &j).unwrap());
        let result = if mode == "unknown" {
            Err(Failure::Unconfirmed)
        } else if mode == "started elsewhere" {
            Ok(crate::cli::SendReceipt {
                five_hour_before_send: Some(five(0, at + 18000)),
            })
        } else {
            Ok(crate::cli::SendReceipt::default())
        };
        e.finish(&c, &j, None, &result).unwrap();
        e.release(c.service, None);
        let state = e.status(c.service);
        match mode {
            "weekly" | "unknown" => assert_eq!(state.timer_observation, None),
            "running" | "started elsewhere" => assert_eq!(
                state.timer_observation,
                Some(TimerObservation::AlreadyRunning)
            ),
            _ => {
                assert_eq!(state.timer_observation, Some(TimerObservation::Checking));
                assert!(state.next_check.unwrap() <= now() + 15);
                let mut r = reading(
                    at + if mode == "late" { 400 } else { 20 },
                    vec![if mode == "unchanged" {
                        idle_five()
                    } else {
                        five(1, at + 18000)
                    }],
                );
                if mode == "different account" {
                    r.account = "different".into();
                }
                assert!(tick(&mut e, r).delivery.is_none());
                if mode == "unchanged" {
                    assert_eq!(
                        e.status(c.service).timer_observation,
                        Some(TimerObservation::Checking)
                    );
                    assert!(tick(&mut e, reading(at + 100, vec![idle_five()]))
                        .delivery
                        .is_none());
                }
                let expected = match mode {
                    "started" => Some(TimerObservation::Observed),
                    "different account" => None,
                    _ => Some(TimerObservation::Unconfirmed),
                };
                assert_eq!(e.status(c.service).timer_observation, expected);
            }
        }
        assert!(!serde_json::to_string(&e.data)
            .unwrap()
            .contains("timerObservation"));
        drop(e);
        assert_eq!(
            create_engine(base.path())
                .status(c.service)
                .timer_observation,
            None
        );
    }
}

#[test]
fn pending_active_resets_expire_individually_and_do_not_cross_clock_rollbacks() {
    for at in [999, 19000, 604900] {
        let mut tracker = Tracker::default();
        observe(
            &mut tracker,
            reading(900, vec![five(90, 1000), weekly(100, 450000)]),
        );
        let r = reading(1005, vec![five(1, 19000), weekly(100, 450000)]);
        assert!(observe(&mut tracker, r).ready.is_empty());
        assert!(tracker.status.pending);
        let mut r = reading(at, vec![five(1, at + 12_000), weekly(0, 700000)]);
        r.sample.available = Some(true);
        let changes = observe(&mut tracker, r);
        assert!(changes.expired);
        assert!(!changes
            .ready
            .iter()
            .any(|reset| reset.period == Period::FiveHour));
    }
}

#[test]
fn a_verified_idle_reset_survives_a_blocker_only_while_the_window_is_unused() {
    for service in Service::ALL {
        for mode in [
            "idle", "started", "usage", "rollback", "disarmed", "switched",
        ] {
            let mut t = Tracker::default();
            let cfg = Rule {
                weekly: false,
                ..rule()
            };
            let poll = |t: &mut Tracker, r| t.observe(service, r, &cfg, 300);
            poll(
                &mut t,
                reading(900, vec![five(90, 1000), weekly(100, 25_000)]),
            );
            assert!(poll(
                &mut t,
                reading(1005, vec![idle_five(), weekly(100, 25_000)])
            )
            .ready
            .is_empty());
            assert!(t.status.pending);
            // A missing limit and an unknown availability flag are not permission.
            let mut partial = reading(21_000, vec![weekly(100, 25_000)]);
            partial.sample.available = None;
            assert!(poll(&mut t, partial).ready.is_empty());
            let mut missing = reading(22_000, vec![idle_five(), weekly(42, 25_000)]);
            missing.sample.available = None;
            assert!(poll(&mut t, missing).ready.is_empty());
            assert!(t.status.pending);
            match mode {
                "started" => {
                    poll(&mut t, claude_sample(24_000, five(0, 35_000)));
                }
                "usage" => {
                    poll(&mut t, claude_sample(24_000, five(1, 35_000)));
                }
                "rollback" => {
                    poll(&mut t, claude_sample(999, idle_five()));
                }
                "disarmed" => t.disarm(),
                _ => {}
            }
            let mut latest = claude_sample(25_010, idle_five());
            if mode == "switched" {
                latest.account = "other".into();
            }
            let changes = poll(&mut t, latest);
            assert_eq!(
                changes.ready.len(),
                usize::from(mode == "idle"),
                "{service:?} {mode}"
            );
            assert!(!t.status.pending);
            if mode == "idle" {
                assert_eq!(changes.ready[0].at, 1000);
                assert!(changes.ready[0].requires_idle);
                assert!(!changes.expired);
            }
        }
    }
}

#[test]
fn an_interrupted_preflight_can_resume_once_only_for_the_same_account() {
    let svc = Service::Codex;
    let at = now();
    for switched in [false, true] {
        let base = folder();
        let mut e = configured(
            &base,
            Rule {
                forget_after_send: true,
                ..rule()
            },
        );
        tick(&mut e, reading(at - 60, vec![five(80, at - 2)]));
        let c = check(&mut e);
        let out = e.complete(&c, Ok(reading(at, vec![idle_five()]))).unwrap();
        assert!(out.delivery.is_some());
        assert!(e.status(svc).pending);
        drop(e); // crashed during a read, before a durable claim
        let mut e = create_engine(base.path());
        assert!(e.data.settings.services.codex.auto_send);
        let c = check(&mut e);
        e.complete(&c, Err(Failure::Login)).unwrap();
        e.release(svc, None);
        let c = check(&mut e);
        e.complete(&c, Err(Failure::Unavailable)).unwrap();
        e.release(svc, None);
        assert_eq!(e.status(svc).connection, Some(ConnectionIssue::Login));
        #[cfg(feature = "desktop")]
        assert!(e.data.trackers.codex.wake_deadline(&rule(), at).is_none());
        let mut current = reading(at + 60, vec![idle_five()]);
        if switched {
            current.account = "another".into();
        }
        let c = check(&mut e);
        let out = e.complete(&c, Ok(current)).unwrap();
        assert!(e.status(svc).connection.is_none());
        if switched {
            assert!(out.delivery.is_none());
        } else {
            let j = out.delivery.unwrap();
            assert!(e.claim(&c, &j).unwrap());
            assert!(!e.claim(&c, &j).unwrap());
        }
        assert!(!e.data.settings.services.codex.auto_send);
        assert!(!e.status(svc).pending);
    }
}

#[test]
fn pause_while_preflighting_cancels_the_claim() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(&mut e, reading(900, vec![five(100, 1000)]));
    let c = check(&mut e);
    let job = e
        .complete(&c, Ok(reading(1005, vec![idle_five()])))
        .unwrap()
        .delivery
        .unwrap();
    e.toggle_pause().unwrap();
    assert!(!e.claim(&c, &job).unwrap());
    assert!(!e.data.trackers.codex.status.pending);
}

#[test]
fn legacy_lid_preference_is_ignored_and_wake_choice_and_pending_work_survive() {
    for wake_enabled in [false, true] {
        let base = folder();
        let mut e = configured(&base, rule());
        let mut preferences = e.data.settings.clone();
        preferences.wake_for_send = wake_enabled;
        preferences.auto_update = true;
        preferences.theme = Theme::Dark;
        preferences.interval = 600;
        preferences.usage_view.claude = UsageView::Remaining;
        preferences.services.claude = Rule {
            weekly: false,
            ..rule()
        };
        e.save(preferences.clone(), e.revision).unwrap();
        tick(
            &mut e,
            reading(900, vec![five(90, 1000), weekly(100, 5000)]),
        );
        tick(&mut e, reading(1005, vec![idle_five(), weekly(100, 5000)]));
        assert!(e.status(Service::Codex).pending);
        drop(e);

        // Model the exact serialized shape used before the power policy changed.
        let db = rusqlite::Connection::open(base.path().join("app.sqlite3")).unwrap();
        assert_eq!(
            db.execute(
                "UPDATE app_state SET data = json_set(json_remove(data, '$.settings.wakeOnlyOnAc'),
            '$.settings.lidAssist', json('true')) WHERE id=1",
                []
            )
            .unwrap(),
            1
        );
        drop(db);
        let mut upgraded = create_engine(base.path());
        let settings = &upgraded.data.settings;
        assert_eq!(settings, &preferences);
        assert!(settings.wake_only_on_ac);
        assert_eq!(settings.wake_for_send, wake_enabled);
        let json = serde_json::to_value(settings).unwrap();
        assert!(json.get("lidAssist").is_none());
        assert_eq!(json["wakeOnlyOnAc"], true);
        assert!(upgraded.status(Service::Codex).pending);
        // A change to wake power must not discard the waiting reset.
        let mut edited = settings.clone();
        edited.wake_only_on_ac = false;
        upgraded.save(edited.clone(), upgraded.revision).unwrap();
        drop(upgraded);
        let mut e = create_engine(base.path());
        assert_eq!(e.data.settings, edited);
        assert!(e.status(Service::Codex).pending);
        let reset = tick(&mut e, reading(5005, vec![idle_five(), weekly(0, 605000)]));
        let delivery = reset.delivery.unwrap();
        assert!(delivery.resets.iter().any(|r| r.at == 1000));
        assert!(
            tick(&mut e, reading(5010, vec![idle_five(), weekly(0, 605000)]))
                .delivery
                .is_none()
        );
    }
}

#[test]
fn upgrade_from_1_0_1_keeps_update_preferences_and_an_armed_rule_without_enabling_wake() {
    let base = folder();
    let mut e = configured(&base, rule());
    let mut settings = e.data.settings.clone();
    settings.auto_update = true;
    settings.update_url = "https://updates.example.com/latest.json".into();
    e.save(settings.clone(), e.revision).unwrap();
    assert!(tick(&mut e, reading(900, vec![five(60, 1000)]))
        .delivery
        .is_none());
    drop(e);

    // Reopen a temporary SQLite store without any fields introduced in 1.1.
    let db = rusqlite::Connection::open(base.path().join("app.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE app_state SET data = json_remove(data,
            '$.settings.usageView', '$.settings.wakeForSend', '$.settings.wakeOnlyOnAc',
            '$.trackers.claude.status.connection', '$.trackers.codex.status.connection',
            '$.trackers.claude.status.timerObservation', '$.trackers.codex.status.timerObservation')
         WHERE id=1",
            [],
        )
        .unwrap(),
        1
    );
    drop(db);

    let mut upgraded = create_engine(base.path());
    assert_eq!(upgraded.data.settings, settings);
    assert!(!upgraded.data.settings.wake_for_send && upgraded.data.settings.wake_only_on_ac);
    assert!(tick(&mut upgraded, reading(1010, vec![idle_five()]))
        .delivery
        .is_some());
    drop(upgraded);
    let mut restarted = create_engine(base.path());
    assert!(tick(&mut restarted, reading(1020, vec![idle_five()]))
        .delivery
        .is_none());
}

#[test]
fn unconfigured_services_are_invitations_and_legacy_settings_survive() {
    let base = folder();
    let mut e = create_engine(base.path());
    for err in [Failure::Missing("Codex"), Failure::Login] {
        let c = check(&mut e);
        e.complete(&c, Err(err)).unwrap();
        e.release(c.service, None);
    }
    assert!(e.history().unwrap().is_empty());
    let mut saved = serde_json::to_value(&e.data).unwrap();
    let s = saved["trackers"]["codex"]["status"]
        .as_object_mut()
        .unwrap();
    s.remove("connection");
    s.remove("timerObservation");
    let old: crate::store::Data = serde_json::from_value(saved).unwrap();
    assert_eq!(old.settings, e.data.settings);
    assert_eq!(old.trackers.codex.status.connection, None);
    assert!(!old.settings.services.claude.auto_send && !old.settings.services.codex.auto_send);
}

#[test]
fn an_account_switch_in_the_last_check_disables_immediately_and_is_durable() {
    let base = folder();
    let mut e = configured(&base, rule());
    tick(&mut e, reading(900, vec![five(50, 1000)]));
    let c = check(&mut e);
    let job = e
        .complete(&c, Ok(reading(1010, vec![idle_five()])))
        .unwrap()
        .delivery
        .unwrap();
    e.complete(&c, Err(Failure::AccountChanged)).unwrap();
    assert!(!e.claim(&c, &job).unwrap());
    drop(e);
    let e = create_engine(base.path());
    assert!(!e.data.settings.services.codex.auto_send && !e.status(Service::Codex).pending);
    assert!(e.history().unwrap().iter().all(|a| a.kind != "sent"));
}

#[cfg(feature = "desktop")]
#[test]
fn interrupted_reads_retry_without_waking_for_a_login_or_unknown_allowance() {
    let base = folder();
    let mut e = configured(&base, rule());
    let svc = Service::Codex;
    let mut cfg = e.data.settings.clone();
    cfg.wake_for_send = true;
    e.save(cfg, e.revision).unwrap();
    let at = now();
    tick(&mut e, reading(at - 50, vec![five(90, at - 2)]));
    let c = check(&mut e);
    e.complete(&c, Err(Failure::Interrupted)).unwrap();
    assert!(e.status(svc).next_check.unwrap() <= now() + 5);
    let d = e
        .complete(&c, Ok(reading(at + 1, vec![idle_five()])))
        .unwrap()
        .delivery
        .unwrap();
    e.complete(&c, Err(Failure::Unavailable)).unwrap();
    assert!(e.status(svc).next_check.unwrap() <= now() + 20);
    assert!(!e.claim(&c, &d).unwrap());
    e.complete(&c, Err(Failure::Login)).unwrap();
    assert!(e.data.trackers.codex.wake_deadline(&rule(), at).is_none());
    assert!(e.status(svc).next_check.unwrap() > now() + 20);
    let mut tracker = Tracker::default();
    let mut r = reading(at, vec![five(90, at + 50)]);
    r.sample.available = None;
    observe(&mut tracker, r);
    assert!(tracker.wake_deadline(&rule(), at).is_none());
}

#[cfg(feature = "desktop")]
#[test]
fn no_wake_for_a_weekly_blocker_after_a_five_hour_job_has_expired() {
    let mut tracker = Tracker::default();
    let cfg = Rule {
        weekly: false,
        ..rule()
    };
    tracker.observe(
        Service::Claude,
        reading(900, vec![five(60, 1000), weekly(100, 25000)]),
        &cfg,
        300,
    );
    tracker.observe(
        Service::Claude,
        reading(1005, vec![idle_five(), weekly(100, 25000)]),
        &cfg,
        300,
    );
    assert!(tracker.status.pending);
    assert_eq!(tracker.wake_deadline(&cfg, 1050), None);
}
