//! The power policy applies only to the OS alarm. A wake never authorizes
//! sending, alters the next ordinary check or delays a return to sleep.
use crate::{engine::Engine, model::Service};
use serde::Serialize;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as native;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as native;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerSource {
    #[default]
    Unknown,
    External,
    #[cfg(any(target_os = "macos", windows, test))]
    Battery,
    #[cfg(any(target_os = "macos", test))]
    Ups,
}

// Only an explicit online AC line is sufficient. Battery flags and percentages
// can be absent on desktops and need not change when a charger is connected.
#[cfg(any(windows, test))]
fn windows_power(ac_line: Option<u8>) -> PowerSource {
    match ac_line {
        Some(1) => PowerSource::External,
        Some(0) => PowerSource::Battery,
        _ => PowerSource::Unknown,
    }
}

#[cfg(any(windows, test))]
fn file_time(epoch: i64) -> Option<i64> {
    epoch
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)
        .filter(|v| *v > 0)
}

pub(crate) trait Scheduler {
    fn power_source(&self) -> PowerSource;
    fn authorized(&mut self) -> bool;
    fn set(&mut self, at: Option<i64>) -> bool;
    fn stop(&mut self);
}

#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use super::{PowerSource, Scheduler};
    #[derive(Default)]
    pub struct Platform;
    impl Scheduler for Platform {
        fn power_source(&self) -> PowerSource {
            PowerSource::Unknown
        }
        fn authorized(&mut self) -> bool {
            false
        }
        fn set(&mut self, _: Option<i64>) -> bool {
            false
        }
        fn stop(&mut self) {}
    }
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub mac: bool,
    pub authorized: bool,
    pub scheduled_at: Option<i64>,
    // None means scheduling is disabled or the first check is still pending.
    pub power_source: Option<PowerSource>,
    pub waiting_for_ac: bool,
    pub failed: bool,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            mac: cfg!(target_os = "macos"),
            authorized: cfg!(windows),
            scheduled_at: None,
            power_source: None,
            waiting_for_ac: false,
            failed: false,
        }
    }
}

#[derive(Default)]
pub struct Manager<P = native::Platform> {
    native: P,
    last: Status,
    // Back off only for the same failed alarm. An unplug or a new deadline
    // must take effect on the next check, even during that backoff.
    retry: Option<(i64, i64)>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    enabled: bool,
    ac_only: bool,
    alarm: Option<i64>,
}

pub fn plan(e: &Engine, at: i64) -> Plan {
    let s = &e.data.settings;
    if !s.wake_for_send || e.stopping {
        return Plan::default();
    }
    let mut p = Plan {
        enabled: true,
        ac_only: s.wake_only_on_ac,
        alarm: None,
    };
    if s.paused || e.cleanup_warning.is_some() || e.fault.is_some() {
        return p;
    }
    p.alarm = Service::ALL
        .into_iter()
        .filter_map(|service| {
            let t = e.data.trackers.get(service);
            let reset = t.wake_deadline(s.services.get(service), at)?;
            reset.checked_add(crate::detector::RESET_DELAY)
        })
        .min();
    p
}

impl<P: Scheduler> Manager<P> {
    pub fn sync(&mut self, plan: Plan, at: i64) -> Status {
        if !plan.enabled {
            self.stop();
            return self.last;
        }
        // The desktop loop calls this on its existing four-second tick and
        // after settings/reading changes. Check the source even when the
        // deadline is unchanged. Cancelling keeps the macOS session alive.
        let source = self.native.power_source();
        let waiting_for_ac = plan.ac_only && source != PowerSource::External;
        let alarm = plan.alarm.filter(|t| !waiting_for_ac && *t > at);
        let mut status = Status {
            authorized: self.native.authorized(),
            power_source: Some(source),
            waiting_for_ac,
            ..Status::default()
        };
        if !status.authorized {
            self.retry = None;
        } else if !self.last.failed && self.last.scheduled_at == alarm {
            status.scheduled_at = alarm;
        } else if self
            .retry
            .is_some_and(|(target, until)| alarm == Some(target) && at < until)
        {
            status.failed = true;
        } else if self.native.set(alarm) {
            self.retry = None;
            status.scheduled_at = alarm;
        } else {
            self.retry = alarm.map(|target| (target, at.saturating_add(60)));
            status.failed = true;
        }
        self.last = status;
        status
    }
    pub fn stop(&mut self) {
        self.native.stop();
        self.last = Status::default();
        self.retry = None;
    }
}
#[cfg(target_os = "macos")]
impl Manager {
    pub fn attach(&mut self, session: Session) {
        self.stop();
        self.native.attach(session)
    }
}
#[cfg(target_os = "macos")]
pub use macos::Session;

#[cfg(test)]
mod tests;
