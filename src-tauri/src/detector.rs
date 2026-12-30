//! Reset detection is driven by independent, fresh CLI reads. A timer only schedules a new read.
use crate::model::{Period, Reading, Rule, Sample, Service, Status, Window};
use serde::{Deserialize, Serialize};

/// Give the provider a moment to make the reset visible.
pub const RESET_DELAY: i64 = 5;

// A gap in the four-second scheduler can justify a new read, never a send.
const POLL_GAP: i64 = 30;
const RETRY_FOR: i64 = 180;
const RETRY_EVERY: i64 = 20;

/// Upper bound on the next wake requested from the OS.
#[cfg(feature = "desktop")]
const MAX_WAKE_AHEAD: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reset {
    pub period: Period,
    pub at: i64,
    // The original provider deadline remains the deduplication key. An
    // unused five-hour allowance has no next deadline until the first turn.
    #[serde(default)]
    pub requires_idle: bool,
}

impl Reset {
    pub fn valid_for(&self, sample: &Sample, now: i64) -> bool {
        if self.requires_idle {
            self.period == Period::FiveHour && now >= self.at && sample.idle_five_hour()
        } else {
            (0..self.period.seconds()).contains(&now.saturating_sub(self.at))
        }
    }
}

// A short Claude turn can start a timer while /usage still shows 0%.
// A successful, idle-window send can establish evidence for exactly one
// observed deadline. Never schedule from the time of the send itself.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum ClaudeUse {
    AwaitingTimer(i64),
    Timed(i64),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Tracker {
    pub status: Status,
    pub account: Option<String>,
    anchors: Vec<Window>,
    waiting: Vec<Reset>,
    last_periods: Vec<Period>,
    // Explicit null distinguishes a disarmed tracker from v1.1.2 data.
    claude_use: Option<ClaudeUse>,
    #[serde(skip)]
    last_tick: Option<i64>,
    #[serde(skip)]
    recovery_until: Option<i64>,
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
    pub fn note_claude_send(&mut self, sent: i64) {
        self.claude_use = Some(ClaudeUse::AwaitingTimer(sent));
    }

    // v1.1.2 kept the 0% timer as an anchor even after it disappeared.
    // Only recover an observed deadline consistent with a successful turn.
    // A new read on the same account is still required before any action.
    pub fn restore_claude_timer(&mut self, sent: i64) {
        let Some(deadline) = self
            .anchors
            .iter()
            .find(|w| w.period == Period::FiveHour && w.used == 0)
            .and_then(|w| w.resets_at)
        else {
            return;
        };
        if deadline > sent
            && deadline <= sent.saturating_add(Period::FiveHour.seconds())
            && self.status.sample.as_ref().is_some_and(|s| {
                s.checked_at >= sent
                    && s.windows.iter().any(|w| w.period == Period::Weekly)
                    && s.windows.iter().any(|w| {
                        w.period == Period::FiveHour
                            && w.used == 0
                            && (w.resets_at == Some(deadline)
                                || (w.resets_at.is_none() && s.checked_at >= deadline))
                    })
            })
        {
            self.claude_use = Some(ClaudeUse::Timed(deadline));
        }
    }

    fn has_usage(&self, w: &Window) -> bool {
        w.used > 0
            || (w.period == Period::FiveHour
                && matches!(self.claude_use, Some(ClaudeUse::Timed(t)) if Some(t) == w.resets_at))
    }

    fn confirmed(&self, old: &Window, current: &Window, now: i64) -> Option<i64> {
        let at = old.resets_at?;
        if now < at || !self.has_usage(old) {
            return None;
        }
        match current.resets_at {
            // A different running timer still requires a measured decrease.
            Some(next) if next > now && current.used < old.used => Some(at),
            None if current.used == 0 => Some(at),
            _ => None,
        }
    }

    fn track_claude_timer(&mut self, current: &Window, sample: &Sample) {
        let at = sample.checked_at;
        self.claude_use = match self.claude_use {
            Some(ClaudeUse::AwaitingTimer(sent))
                if (0..Period::FiveHour.seconds()).contains(&at.saturating_sub(sent)) =>
            {
                // Missing rows or a delay publishing the timer are not
                // evidence. Wait for a complete read of both limits.
                if sample.available.is_none()
                    || !sample.windows.iter().any(|w| w.period == Period::Weekly)
                {
                    return;
                }
                match current.resets_at {
                    None if current.used == 0 => self.claude_use,
                    Some(end)
                        if end > at && end <= sent.saturating_add(Period::FiveHour.seconds()) =>
                    {
                        Some(ClaudeUse::Timed(end))
                    }
                    _ => None,
                }
            }
            Some(ClaudeUse::Timed(end)) if current.resets_at == Some(end) => self.claude_use,
            _ => None,
        };
    }

    #[cfg(feature = "desktop")]
    fn monitored_sample(&self, rule: &Rule) -> Option<&Sample> {
        if !rule.monitor
            || !rule.auto_send
            || self.account.is_none()
            || self.status.needs_trust
            || self.status.connection.is_some()
        {
            return None;
        }
        self.status.sample.as_ref()
    }

    #[cfg(feature = "desktop")]
    fn selected_deadlines<'a>(
        &'a self,
        rule: &'a Rule,
        sample: &'a Sample,
        at: i64,
    ) -> impl Iterator<Item = i64> + 'a {
        // Disarming a rule clears its anchors even when an old sample is displayed.
        self.anchors
            .iter()
            .filter(move |w| {
                rule.selected(w.period)
                    && self.has_usage(w)
                    && (!rule.exhausted_only || w.used == 100)
                    && sample.windows.iter().any(|s| {
                        s.period == w.period
                            && (s.resets_at == w.resets_at
                                || (s.resets_at.is_none() && w.resets_at.is_some_and(|d| at >= d)))
                    })
            })
            .filter_map(|w| w.resets_at)
    }

    /// Only the next selected, still-upcoming wake can arm an OS timer.
    /// A pending job, unselected limit or post-send check never adds one.
    #[cfg(feature = "desktop")]
    pub fn wake_deadline(&self, rule: &Rule, at: i64) -> Option<i64> {
        let sample = self.monitored_sample(rule)?;
        sample.available?;
        self.selected_deadlines(rule, sample, at)
            .filter(|t| {
                t.saturating_add(RESET_DELAY) > at && *t <= at.saturating_add(MAX_WAKE_AHEAD)
            })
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
        self.claude_use = None;
        self.recovery_until = None;
        self.last_tick = None;
        self.status.pending = false;
    }

    // A failed check before sleep may have left the next read minutes
    // away. Give the first poll after a gap a chance to verify an overdue
    // window even when OS wake requests are disabled or running on battery.
    pub fn poll_after_gap(&mut self, rule: &Rule, at: i64) {
        let previous = self.last_tick.replace(at);
        if previous.is_some_and(|t| at.saturating_sub(t) < POLL_GAP)
            || self
                .status
                .last_attempt
                .is_some_and(|t| at.saturating_sub(t) < POLL_GAP)
            || !rule.monitor
            || !rule.auto_send
            || !rule.five_hour
            || self.status.needs_trust
            || self.status.connection.is_some()
            || self.account.is_none()
        {
            return;
        }
        let overdue = self.anchors.iter().any(|w| {
            w.period == Period::FiveHour
                && self.has_usage(w)
                && (!rule.exhausted_only || w.used == 100)
                && w.resets_at
                    .is_some_and(|t| at >= t.saturating_add(RESET_DELAY))
        });
        if overdue || self.waiting.iter().any(|r| r.requires_idle && at >= r.at) {
            self.status.next_check = Some(at);
            self.recovery_until = Some(at.saturating_add(RETRY_FOR));
        }
    }
    #[cfg(feature = "desktop")]
    pub fn shorten_wake_retry(&mut self, rule: &Rule, at: i64) {
        // Read retries only run while awake. They may check a previously
        // blocked reset, but must never feed back into the OS wake planner.
        let Some(sample) = self.monitored_sample(rule) else {
            return;
        };
        if sample.available.is_none() && !self.status.pending {
            return;
        }
        let next_read = self
            .selected_deadlines(rule, sample, at)
            .chain(
                sample
                    .windows
                    .iter()
                    .filter(|w| {
                        w.used == 100
                            && w.resets_at.is_some_and(|deadline| {
                                self.waiting.iter().any(|event| {
                                    let expires = event.at.saturating_add(event.period.seconds());
                                    event.requires_idle
                                        || (at < expires
                                            && deadline.saturating_add(RESET_DELAY) < expires)
                                })
                            })
                    })
                    .filter_map(|w| w.resets_at),
            )
            .chain(
                self.waiting
                    .iter()
                    .filter(|_| self.status.error.is_some())
                    .map(|r| r.at),
            )
            .filter(|t| {
                *t > at.saturating_sub(RETRY_FOR) && *t <= at.saturating_add(MAX_WAKE_AHEAD)
            })
            .map(|reset| {
                let due = reset.saturating_add(RESET_DELAY);
                if due > at {
                    due
                } else {
                    at.saturating_add(RETRY_EVERY)
                        .min(reset.saturating_add(RETRY_FOR))
                }
            })
            .min();
        if let Some(soon) = next_read {
            self.status.next_check = Some(self.status.next_check.unwrap_or(soon).min(soon));
        }
    }
    pub fn failure(&mut self, at: i64, detail: String, interval: i64) {
        let s = &mut self.status;
        s.error = Some(detail);
        s.last_attempt = Some(at);
        s.failures = s.failures.saturating_add(1);
        let delay = (60i64 << (s.failures - 1).min(5)).clamp(interval.min(300), 1800);
        let next = at.saturating_add(delay);
        s.next_check = Some(match self.recovery_until {
            Some(until)
                if s.connection.is_none()
                    && !s.needs_trust
                    && (1..=RETRY_FOR).contains(&until.saturating_sub(at)) =>
            {
                next.min(at.saturating_add(RETRY_EVERY)).min(until)
            }
            _ => next,
        });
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
        // A partial reading cannot prove that the user started a window.
        // As soon as another request starts it, withdraw the idle send.
        self.waiting.retain(|r| {
            if r.requires_idle && now >= r.at {
                return sample
                    .windows
                    .iter()
                    .find(|w| w.period == Period::FiveHour)
                    .is_none_or(Window::is_idle_five_hour);
            }
            let valid = r.valid_for(&sample, now);
            changes.expired |= !valid;
            valid
        });
        for current in &sample.windows {
            if service == Service::Claude && current.period == Period::Weekly {
                continue;
            }
            let previous = self.anchors.iter().find(|w| w.period == current.period);
            if let Some(old) = previous {
                if let Some(at) = self.confirmed(old, current, now) {
                    let reset = Reset {
                        period: current.period,
                        at,
                        requires_idle: current.is_idle_five_hour(),
                    };
                    changes.resets.push(reset.clone());
                    if rule.auto_send
                        && rule.monitor
                        && rule.selected(reset.period)
                        && (!rule.exhausted_only || old.used == 100)
                    {
                        self.waiting.retain(|w| w.period != reset.period);
                        if reset.valid_for(&sample, now) {
                            self.waiting.push(reset);
                        } else {
                            changes.expired = true;
                        }
                    }
                } else if old.resets_at.is_some_and(|t| now >= t)
                    && (current.resets_at.is_none() || current.resets_at == old.resets_at)
                {
                    // A delayed API response may still carry the exhausted window, or omit its deadline.
                    continue;
                }
            }
            if service == Service::Claude && current.period == Period::FiveHour {
                self.track_claude_timer(current, &sample);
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
        if rule.monitor
            && rule.auto_send
            && !changes.switched
            && complete
            && available(&sample)
            && self.waiting.iter().all(|r| r.valid_for(&sample, now))
        {
            changes.ready = std::mem::take(&mut self.waiting);
        }
        let next = sample
            .windows
            .iter()
            .filter_map(|w| w.resets_at)
            .filter(|t| *t >= now)
            .filter_map(|t| t.checked_add(RESET_DELAY))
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
