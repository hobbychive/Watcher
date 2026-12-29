//! Reset detection is driven by independent, fresh CLI reads. A timer only schedules a new read.
use crate::model::{Period, Reading, Rule, Sample, Service, Status, Window};
use serde::{Deserialize, Serialize};

/// A missed reset can be observed after a wake or network outage. Never replay
/// a backlog of messages for windows that have already come and gone.
const MAX_PENDING_AGE: i64 = 7 * 24 * 3600;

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
    pub fn disarm(&mut self) {
        self.anchors.clear();
        self.waiting.clear();
        self.last_periods.clear();
        self.status.pending = false;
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
        self.status.last_attempt = Some(now);
        let before = self.waiting.len();
        self.waiting.retain(|r| now - r.at <= MAX_PENDING_AGE);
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
                        && now - at < reset.period.seconds()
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
