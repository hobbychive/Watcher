//! Reset detection is driven by independent, fresh CLI reads. A timer only schedules a new read.
use crate::model::{Period, Reading, Rule, Sample, Service, Status, Window};
use serde::{Deserialize, Serialize};

/// Upper bound on the next wake requested from the OS.
#[cfg(feature = "desktop")]
const MAX_WAKE_AHEAD: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reset {
    pub period: Period,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Tracker {
    pub status: Status,
    pub account: Option<String>,
    anchors: Vec<Window>,
    waiting: Vec<Reset>,
    last_periods: Vec<Period>,
}

#[derive(Default, Debug)]
pub struct Changes {
    pub resets: Vec<Reset>,
    pub ready: Vec<Reset>,
    pub switched: bool,
    pub recovered: bool,
    pub initial: bool,
    pub expired: bool,
}

impl Tracker {
    /// Forecast a read, never a delivery. Use armed baselines, not a display
    /// sample left over from before the rule, account or pause changed.
    #[cfg(feature = "desktop")]
    pub fn wake_deadline(&self, rule: &Rule, at: i64) -> Option<i64> {
        if !rule.monitor
            || !rule.auto_send
            || self.status.needs_trust
            || self.status.connection.is_some()
        {
            return None;
        }
        let sample = self.status.sample.as_ref()?;
        if sample.available.is_none() && !self.status.pending {
            return None;
        }
        self.anchors
            .iter()
            .filter(|w| {
                rule.selected(w.period)
                    && w.used > 0
                    && (!rule.exhausted_only || w.used == 100)
                    && sample.windows.iter().any(|s| {
                        s.period == w.period
                            && (s.resets_at == w.resets_at
                                || (s.resets_at.is_none() && w.resets_at.is_some_and(|d| at >= d)))
                    })
            })
            // A pending reset can still be blocked by an unselected limit.
            .chain(sample.windows.iter().filter(|w| {
                w.used == 100
                    && w.resets_at.is_some_and(|deadline| {
                        self.waiting.iter().any(|event| {
                            let expires = event.at.saturating_add(event.period.seconds());
                            at < expires && deadline.saturating_add(5) < expires
                        })
                    })
            }))
            .filter_map(|w| w.resets_at)
            // The provider may have confirmed the reset just before the
            // connection dropped during the final read, before any prompt.
            .chain(
                self.waiting
                    .iter()
                    .filter(|_| self.status.error.is_some())
                    .map(|w| w.at),
            )
            .filter(|t| *t > at.saturating_sub(180) && *t <= at.saturating_add(MAX_WAKE_AHEAD))
            .min()
    }

    /// Keep a confirmed reset durable through the last read-only auth and
    /// quota checks. A crash here has not handed a prompt to a CLI.
    pub fn stage(&mut self, resets: &[Reset]) {
        self.waiting = resets.to_vec();
        self.status.pending = !self.waiting.is_empty();
    }

    pub fn take_staged(&mut self, account: &str, resets: &[Reset]) -> bool {
        if self.account.as_deref() != Some(account)
            || self.status.error.is_some()
            || resets.is_empty()
            || self.waiting != resets
        {
            return false;
        }
        self.waiting.clear();
        self.status.pending = false;
        true
    }

    pub fn disarm(&mut self) {
        self.anchors.clear();
        self.waiting.clear();
        self.last_periods.clear();
        self.status.pending = false;
    }
    #[cfg(feature = "desktop")]
    pub fn shorten_wake_retry(&mut self, rule: &Rule, at: i64) {
        if let Some(reset) = self.wake_deadline(rule, at) {
            let soon = if reset > at {
                reset.saturating_add(5)
            } else {
                at.saturating_add(20)
            };
            self.status.next_check = Some(self.status.next_check.unwrap_or(soon).min(soon));
        }
    }
    pub fn failure(&mut self, at: i64, detail: String, interval: i64) {
        let s = &mut self.status;
        s.error = Some(detail);
        s.last_attempt = Some(at);
        s.failures = s.failures.saturating_add(1);
        let delay = (60i64 << (s.failures - 1).min(5)).clamp(interval.min(300), 1800);
        s.next_check = Some(at + delay);
    }
    pub fn observe(
        &mut self,
        service: Service,
        reading: Reading,
        rule: &Rule,
        interval: i64,
    ) -> Changes {
        let mut changes = Changes::default();
        let sample = reading.sample;
        let now = sample.checked_at;
        changes.switched = self.account.as_ref().is_some_and(|s| *s != reading.account);
        changes.initial = self.account.is_none();
        changes.recovered = self.status.error.is_some();
        if changes.switched {
            self.disarm();
        }
        self.account = Some(reading.account);
        self.status.failures = 0;
        self.status.error = None;
        self.status.connection = None;
        self.status.claude_issue = None;
        self.status.last_attempt = Some(now);
        let before = self.waiting.len();
        // Never carry a stale five-hour trigger into a later period, even
        // when sign-in, network or a second allowance blocked the first try.
        self.waiting
            .retain(|r| (0..r.period.seconds()).contains(&now.saturating_sub(r.at)));
        changes.expired = before > self.waiting.len();
        for current in &sample.windows {
            if service == Service::Claude && current.period == Period::Weekly {
                continue;
            }
            let previous = self.anchors.iter().find(|w| w.period == current.period);
            if let Some(old) = previous {
                if let Some(at) = confirmed(old, current, now) {
                    let reset = Reset {
                        period: current.period,
                        at,
                    };
                    changes.resets.push(reset.clone());
                    if rule.auto_send
                        && rule.monitor
                        && rule.selected(reset.period)
                        && (!rule.exhausted_only || old.used == 100)
                        && now.saturating_sub(at) < reset.period.seconds()
                    {
                        self.waiting.retain(|w| w.period != reset.period);
                        self.waiting.push(reset);
                    }
                } else if old.resets_at.is_some_and(|t| now >= t)
                    && (current.resets_at.is_none() || current.resets_at == old.resets_at)
                {
                    // A delayed API response may still carry the exhausted window, or omit its deadline.
                    continue;
                }
            }
            self.anchors.retain(|w| w.period != current.period);
            self.anchors.push(current.clone());
        }
        // A previously reported, now missing second window is not evidence that it recovered.
        for w in &sample.windows {
            if !self.last_periods.contains(&w.period) {
                self.last_periods.push(w.period);
            }
        }
        let complete = self
            .last_periods
            .iter()
            .all(|p| sample.windows.iter().any(|w| w.period == *p));
        if rule.monitor && rule.auto_send && !changes.switched && complete && available(&sample) {
            changes.ready = std::mem::take(&mut self.waiting);
        }
        let next = sample
            .windows
            .iter()
            .filter_map(|w| w.resets_at)
            .filter(|t| *t >= now)
            .map(|t| t + 5)
            .min()
            .unwrap_or(now + interval);
        self.status.next_check = Some((now + interval).min(next));
        self.status.pending = !self.waiting.is_empty();
        self.status.sample = Some(sample);
        changes
    }
}

fn available(sample: &Sample) -> bool {
    sample.available == Some(true)
        && !sample.windows.is_empty()
        && sample
            .windows
            .iter()
            .all(|w| w.used < 100 && w.resets_at.is_none_or(|t| t > sample.checked_at))
}

fn confirmed(previous: &Window, current: &Window, now: i64) -> Option<i64> {
    let at = previous.resets_at?;
    if previous.used == 0 || now < at || current.used >= previous.used {
        return None;
    }
    match current.resets_at {
        Some(next) if next > now && next > at => Some(at),
        None if current.used == 0 => Some(at),
        _ => None,
    }
}
