use super::*;

#[test]
fn absolute_windows_filetime_includes_sleep_and_rejects_overflow() {
    assert_eq!(file_time(0), Some(116_444_736_000_000_000));
    assert_eq!(file_time(1_800_000_000), Some(134_444_736_000_000_000));
    assert_eq!(file_time(i64::MAX), None);
    assert_eq!(file_time(-11_644_473_600), None);
}
#[test]
fn wake_requests_follow_armed_rules_and_only_active_deadlines() {
    use crate::model::{Period, Reading, Rule, Sample, Settings, Window};
    let tmp = tempfile::tempdir().unwrap();
    let mut engine = Engine::open(&tmp.path().join("test.sqlite3")).unwrap();
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(!old.wake_for_send && old.wake_only_on_ac);
    let rule = Rule {
        auto_send: true,
        message: "example".into(),
        ..Default::default()
    };
    let mut cfg = old;
    cfg.services.codex = rule.clone();
    cfg.services.claude = Rule {
        weekly: false,
        ..rule.clone()
    };
    engine.save(cfg.clone(), 0).unwrap();
    for (service, time) in [(Service::Codex, 1500), (Service::Claude, 1300)] {
        let tracker = engine.data.trackers.get_mut(service);
        tracker.observe(
            service,
            Reading {
                account: "test".into(),
                sample: Sample {
                    checked_at: 950,
                    version: "1".into(),
                    plan: "test".into(),
                    available: Some(true),
                    windows: vec![Window {
                        period: Period::FiveHour,
                        used: 15,
                        resets_at: Some(time),
                    }],
                },
            },
            &rule,
            300,
        );
    }
    assert_eq!(plan(&engine, 1000), Plan::default());
    cfg.wake_for_send = true;
    engine.save(cfg.clone(), engine.revision).unwrap();
    assert_eq!(plan(&engine, 1000).alarm, Some(1305));
    assert!(plan(&engine, 1000).ac_only);
    assert_eq!(plan(&engine, 1304).alarm, Some(1305));
    assert_eq!(plan(&engine, 1305).alarm, Some(1505));
    assert_eq!(plan(&engine, 1505).alarm, None);
    engine.cleanup_warning = Some("unresolved".into());
    assert_eq!(plan(&engine, 1000).alarm, None);
    engine.cleanup_warning = None;
    cfg.services.claude.auto_send = false;
    engine.save(cfg, engine.revision).unwrap();
    assert_eq!(plan(&engine, 1000).alarm, Some(1505));
    engine.toggle_pause().unwrap();
    assert_eq!(plan(&engine, 1000).alarm, None);
    engine.toggle_pause().unwrap();
    assert_eq!(plan(&engine, 1000).alarm, None);
    engine.stopping = true;
    assert_eq!(plan(&engine, 1000), Plan::default());
}

#[derive(Default)]
struct Recorder {
    source: PowerSource,
    authorized: bool,
    fail: bool,
    active: Option<i64>,
    calls: Vec<Option<i64>>,
}
impl Scheduler for Recorder {
    fn power_source(&self) -> PowerSource {
        self.source
    }
    fn authorized(&mut self) -> bool {
        self.authorized
    }
    fn set(&mut self, alarm: Option<i64>) -> bool {
        self.calls.push(alarm);
        if self.fail {
            return false;
        }
        self.active = alarm;
        true
    }
    fn stop(&mut self) {
        self.active = None;
        self.authorized = false;
    }
}

fn manager() -> Manager<Recorder> {
    let mut manager: Manager<Recorder> = Manager::default();
    manager.native.source = PowerSource::External;
    manager.native.authorized = true;
    manager
}
fn request() -> Plan {
    Plan {
        enabled: true,
        ac_only: true,
        alarm: Some(1005),
    }
}

#[test]
fn windows_uses_only_the_ac_line_and_never_infers_it_from_capacity() {
    assert_eq!(windows_power(Some(1)), PowerSource::External);
    assert_eq!(windows_power(Some(0)), PowerSource::Battery);
    for unknown in [Some(255), None, Some(2)] {
        assert_eq!(windows_power(unknown), PowerSource::Unknown);
    }
}

#[test]
fn losing_external_power_disarms_only_once_and_keeps_session_approval() {
    let mut m = manager();
    let mut plan = request();
    for at in [900, 904, 908] {
        let s = m.sync(plan, at);
        assert_eq!(s.scheduled_at, Some(1005));
        assert!(!s.waiting_for_ac && s.authorized && !s.failed);
    }
    for (at, source) in [
        (912, PowerSource::Battery),
        (916, PowerSource::Unknown),
        (920, PowerSource::Ups),
    ] {
        m.native.source = source;
        let s = m.sync(plan, at);
        assert_eq!(s.power_source, Some(source));
        assert!(s.waiting_for_ac && s.authorized && !s.failed);
        assert_eq!(s.scheduled_at, None);
        assert_eq!(m.native.active, None);
    }
    // The original alarm may be obsolete by the time AC returns.
    plan.alarm = Some(2040);
    m.native.source = PowerSource::External;
    let s = m.sync(plan, 1010);
    assert_eq!(s.scheduled_at, Some(2040));
    assert!(!s.waiting_for_ac && s.authorized);
    assert_eq!(m.native.calls, [Some(1005), None, Some(2040)]);
    m.sync(Plan::default(), 1015);
    assert_eq!(m.native.active, None);
    assert!(!m.native.authorized);
}

#[test]
fn the_power_option_gates_only_future_alarms_without_a_stale_replay() {
    for source in [PowerSource::Battery, PowerSource::Unknown, PowerSource::Ups] {
        let mut m = manager();
        let mut plan = request();
        m.native.source = source;
        assert!(m.sync(plan, 901).waiting_for_ac);
        assert!(m.native.calls.is_empty());
        plan.ac_only = false;
        let s = m.sync(plan, 905);
        assert_eq!(s.scheduled_at, plan.alarm);
        assert!(!s.waiting_for_ac);
        assert_eq!(s.power_source, Some(source));
        plan.ac_only = true;
        assert!(m.sync(plan, 909).waiting_for_ac);
        m.native.source = PowerSource::External;
        assert_eq!(m.sync(plan, 1005).scheduled_at, None);
        assert_eq!(m.sync(plan, 1030).scheduled_at, None);
        assert_eq!(m.native.calls, [Some(1005), None]);
    }
}

#[test]
fn cancellation_failure_is_visible_and_retried_until_cleared() {
    let mut m = manager();
    let plan = request();
    m.sync(plan, 900);
    m.native.fail = true;
    m.native.source = PowerSource::Unknown;
    let failed = m.sync(plan, 904);
    assert!(failed.waiting_for_ac && failed.failed);
    assert_eq!(m.native.active, Some(1005));
    m.native.fail = false;
    assert!(!m.sync(plan, 908).failed);
    assert_eq!(m.native.active, None);
    assert_eq!(m.native.calls, [Some(1005), None, None]);
}

#[test]
fn a_failed_schedule_never_delays_cancellation_or_a_new_deadline() {
    let mut m = manager();
    let mut plan = request();
    m.native.fail = true;
    assert!(m.sync(plan, 900).failed);
    assert!(m.sync(plan, 904).failed);
    assert_eq!(m.native.calls, [Some(1005)]);
    plan.alarm = Some(1505);
    assert!(m.sync(plan, 908).failed);
    m.native.source = PowerSource::Battery;
    m.native.fail = false;
    assert!(!m.sync(plan, 912).failed);
    assert_eq!(m.native.calls, [Some(1005), Some(1505), None]);
    m.native.source = PowerSource::External;
    assert_eq!(m.sync(plan, 916).scheduled_at, Some(1505));
}

#[test]
fn loss_of_authorization_never_reuses_a_previous_alarm() {
    let mut m = manager();
    let plan = request();
    assert_eq!(m.sync(plan, 900).scheduled_at, Some(1005));
    m.native.stop();
    let s = m.sync(plan, 905);
    assert!(!s.authorized && s.scheduled_at.is_none());
    assert_eq!(m.native.calls, [Some(1005)]);
    m.native.authorized = true;
    assert_eq!(m.sync(plan, 910).scheduled_at, Some(1005));
    assert_eq!(m.native.calls, [Some(1005), Some(1005)]);
}

fn reading(at: i64, reset: Option<i64>) -> crate::model::Reading {
    use crate::model::{Period, Reading, Sample, Window};
    Reading {
        account: "existing".into(),
        sample: Sample {
            checked_at: at,
            version: "1".into(),
            plan: "test".into(),
            available: Some(true),
            windows: vec![Window {
                period: Period::FiveHour,
                used: if reset.is_some() { 75 } else { 0 },
                resets_at: reset,
            }],
        },
    }
}

fn armed_engine(dir: &tempfile::TempDir, reset: i64) -> Engine {
    let mut e = Engine::open(&dir.path().join("awake.sqlite3")).unwrap();
    let mut settings = e.data.settings.clone();
    settings.wake_for_send = true;
    settings.services.codex.auto_send = true;
    settings.services.codex.message = "test".into();
    e.save(settings, 0).unwrap();
    let c = e.begin(Service::Codex, false, false, reset - 120).unwrap();
    let baseline = reading(reset - 120, Some(reset));
    assert!(e.complete(&c, Ok(baseline)).unwrap().delivery.is_none());
    e.release(c.service, None);
    e
}

#[test]
fn ordinary_resume_on_battery_allows_one_fresh_claim_but_no_wake_for_follow_up() {
    use crate::{
        cli::{Failure, SendReceipt},
        model::{now, TimerObservation},
    };
    for confirmed in [false, true] {
        let at = now();
        let dir = tempfile::tempdir().unwrap();
        let mut e = armed_engine(&dir, at - 5);
        let mut m = manager();
        let svc = Service::Codex;
        assert_eq!(m.sync(plan(&e, at - 100), at - 100).scheduled_at, Some(at));
        m.native.source = PowerSource::Battery;
        assert!(m.sync(plan(&e, at - 60), at - 60).waiting_for_ac);
        assert_eq!(m.native.active, None);
        assert_eq!(e.status(svc).next_check, Some(at));
        // Simulate the user returning after the reset, while still on battery.
        let check = e.begin(svc, false, false, at).unwrap();
        let job = e
            .complete(&check, Ok(reading(at, None)))
            .unwrap()
            .delivery
            .unwrap();
        assert_eq!(job.resets.len(), 1);
        // A power preference edit must not invalidate a pending delivery.
        let mut cfg = e.data.settings.clone();
        cfg.wake_only_on_ac = false;
        e.save(cfg, e.revision).unwrap();
        assert!(e.claim(&check, &job).unwrap());
        let reply = if confirmed {
            Ok(SendReceipt::default())
        } else {
            Err(Failure::Unconfirmed)
        };
        e.finish(&check, &job, None, &reply).unwrap();
        e.release(svc, None);
        assert_eq!(
            e.status(svc).timer_observation,
            confirmed.then_some(TimerObservation::Checking)
        );
        m.native.source = PowerSource::External;
        for t in [at, at + 15, at + 30, at + 90] {
            assert_eq!(m.sync(plan(&e, t), t).scheduled_at, None);
        }
        assert_eq!(m.native.calls, [Some(at), None]);
        drop(e);
        let mut e = Engine::open(&dir.path().join("awake.sqlite3")).unwrap();
        let c = e.begin(svc, false, false, at + 100).unwrap();
        assert!(e
            .complete(&c, Ok(reading(at + 100, None)))
            .unwrap()
            .delivery
            .is_none());
    }
}

#[test]
fn expired_login_account_switch_and_rule_or_monitor_changes_cancel_the_only_alarm() {
    use crate::cli::Failure;
    let svc = Service::Codex;
    for mode in ["login", "switch", "rule", "monitor", "pause", "quit", "off"] {
        let dir = tempfile::tempdir().unwrap();
        let mut e = armed_engine(&dir, 1000);
        let mut m = manager();
        assert_eq!(m.sync(plan(&e, 900), 900).scheduled_at, Some(1005));
        match mode {
            "login" | "switch" => {
                let c = e.begin(svc, true, false, 910).unwrap();
                let mut r = reading(910, Some(1000));
                r.account = "other".into();
                let result = if mode == "switch" {
                    Ok(r)
                } else {
                    Err(Failure::Login)
                };
                assert!(e.complete(&c, result).unwrap().delivery.is_none());
                e.release(svc, None);
                if mode == "switch" {
                    assert!(!e.data.settings.services.codex.auto_send);
                }
            }
            "quit" => e.stopping = true,
            _ => {
                let mut cfg = e.data.settings.clone();
                match mode {
                    "off" => cfg.wake_for_send = false,
                    "pause" => cfg.paused = true,
                    "rule" => cfg.services.codex.auto_send = false,
                    "monitor" => cfg.services.codex.monitor = false,
                    _ => unreachable!(),
                }
                e.save(cfg, e.revision).unwrap();
            }
        }
        let s = m.sync(plan(&e, 915), 915);
        assert_eq!(s.scheduled_at, None, "{mode}");
        assert_eq!(m.native.active, None, "{mode}");
        assert_eq!(
            m.native.authorized,
            !matches!(mode, "quit" | "off"),
            "{mode}"
        );
    }
}
