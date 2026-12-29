//! Sleep is advisory. Only the normal fresh-read path can authorize a send.
use crate::{engine::Engine, model::Service};
use serde::Serialize;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as native;
#[cfg(windows)]
mod windows;
#[cfg(any(target_os = "macos", windows))]
pub use native::Hold;
#[cfg(windows)]
use windows as native;

#[cfg(any(windows, test))]
fn file_time(epoch: i64) -> Option<i64> {
    epoch
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)
        .filter(|v| *v > 0)
}
#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    #[derive(Default)]
    pub struct Platform;
    impl Platform {
        pub fn authorized(&mut self) -> bool {
            false
        }
        pub fn set(&mut self, _: Option<i64>) -> bool {
            false
        }
        pub fn hold(&mut self, _: bool, _: bool) -> bool {
            false
        }
        pub fn stop(&mut self) {}
    }
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub mac: bool,
    pub authorized: bool,
    pub scheduled_at: Option<i64>,
    pub holding: bool,
    pub failed: bool,
}
#[derive(Default)]
pub struct Manager {
    native: native::Platform,
    last: Status,
    retry_at: i64,
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    enabled: bool,
    alarm: Option<i64>,
    brief: bool,
    lid: bool,
}
pub fn plan(e: &Engine, at: i64) -> Plan {
    let s = &e.data.settings;
    if !s.wake_for_send || e.stopping {
        return Plan::default();
    }
    let mut p = Plan {
        enabled: true,
        ..Default::default()
    };
    if s.paused || e.cleanup_warning.is_some() || e.fault.is_some() {
        return p;
    }
    for service in Service::ALL {
        let t = e.data.trackers.get(service);
        let rule = s.services.get(service);
        // If a timer was absent immediately before a successful delivery,
        // allow the short follow-up read without scheduling another wake.
        p.brief |= rule.monitor && e.checking_timer(service, at);
        if let Some(reset) = t.wake_deadline(rule, at) {
            // The scheduler checks again just after the provider's deadline.
            // Waking much earlier risks an unattended laptop falling asleep again.
            let wake = reset.saturating_add(5);
            if wake > at {
                p.alarm = Some(wake.min(p.alarm.unwrap_or(wake)))
            }
            if at >= reset - 25 {
                p.brief = true
            }
            if s.lid_assist && at < reset && reset - at <= 18_000 {
                p.lid = true
            }
        }
    }
    p
}

impl Manager {
    pub fn initial() -> Status {
        Status {
            mac: cfg!(target_os = "macos"),
            authorized: cfg!(windows),
            ..Default::default()
        }
    }
    pub fn sync(&mut self, plan: Plan, at: i64) -> Status {
        if !plan.enabled {
            self.stop();
            return Self::initial();
        }
        let mut status = Self::initial();
        status.authorized = self.native.authorized();
        if status.authorized {
            if self.last.scheduled_at == plan.alarm && !self.last.failed
                || (self.last.failed && at < self.retry_at && plan.alarm.is_some())
            {
                status.scheduled_at = self.last.scheduled_at;
                status.failed = self.last.failed;
            } else if self.native.set(plan.alarm) {
                status.scheduled_at = plan.alarm;
            } else {
                self.retry_at = at + 60;
                status.failed = true;
            }
        }
        status.holding = self.native.hold(plan.brief, plan.lid);
        self.last = status;
        status
    }
    pub fn stop(&mut self) {
        self.native.stop();
        self.last = Self::initial();
    }
    #[cfg(target_os = "macos")]
    pub fn attach(&mut self, session: Session) {
        self.stop();
        self.native.attach(session)
    }
}
#[cfg(target_os = "macos")]
pub use macos::Session;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_windows_filetime_includes_sleep_and_rejects_overflow() {
        assert_eq!(file_time(0), Some(116_444_736_000_000_000));
        assert_eq!(file_time(1_800_000_000), Some(134_444_736_000_000_000));
        assert_eq!(file_time(i64::MAX), None);
        assert_eq!(file_time(-11_644_473_600), None);
    }
    #[test]
    fn power_requests_follow_armed_rules_and_only_active_deadlines() {
        use crate::model::{Period, Reading, Rule, Sample, Settings, Window};
        let tmp = tempfile::tempdir().unwrap();
        let mut engine = Engine::open(&tmp.path().join("test.sqlite3")).unwrap();
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.wake_for_send && !old.lid_assist);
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
        assert!(!plan(&engine, 1000).brief && !plan(&engine, 1000).lid);
        cfg.lid_assist = true;
        engine.save(cfg.clone(), engine.revision).unwrap();
        assert!(plan(&engine, 1200).lid && plan(&engine, 1280).brief);
        assert_eq!(plan(&engine, 1306).alarm, Some(1505));
        assert!(plan(&engine, 1306).brief);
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
}
