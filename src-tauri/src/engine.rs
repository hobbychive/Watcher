use crate::{
    cli::{Failure, Result as CliResult},
    model::{
        now, Activity, ClaudeIssue, ConnectionIssue, Pair, Period, Reading, Rule, Service,
        Settings, Status, TimerObservation,
    },
    store::{Data, Delivery, Entry, Store},
};
use std::path::Path;

pub struct Engine {
    store: Store,
    pub data: Data,
    pub revision: u64,
    pub busy: Pair<bool>,
    generations: Pair<u64>,
    observations: Pair<Option<(i64, TimerObservation)>>,
    pub fault: Option<String>,
    pub cleanup_warning: Option<String>,
    pub stopping: bool,
}

#[derive(Debug)]
pub struct Check {
    pub service: Service,
    pub rule: Rule,
    pub consent: bool,
    generation: u64,
}

pub struct Outcome {
    pub delivery: Option<Delivery>,
    pub notification: Option<String>,
}

fn claude_issue(error: &Failure) -> ClaudeIssue {
    match error {
        Failure::Missing(_) => ClaudeIssue::Missing,
        Failure::Start => ClaudeIssue::Start,
        Failure::Login => ClaudeIssue::SignedOut,
        Failure::ClaudeExpired => ClaudeIssue::Expired,
        Failure::ClaudeAuth => ClaudeIssue::AuthStatus,
        Failure::OtherLogin => ClaudeIssue::LoginMethod,
        Failure::ClaudeProfile => ClaudeIssue::Profile,
        Failure::Interactive => ClaudeIssue::Setup,
        Failure::TrustRequired => ClaudeIssue::Trust,
        Failure::ClaudeWorkspace => ClaudeIssue::Workspace,
        Failure::ClaudeScreen => ClaudeIssue::Prompt,
        Failure::ClaudeMenu => ClaudeIssue::UsageMenu,
        Failure::Cached => ClaudeIssue::Cached,
        Failure::Format | Failure::NoLimits => ClaudeIssue::UsageFormat,
        Failure::Timeout => ClaudeIssue::Timeout,
        _ => ClaudeIssue::Read,
    }
}

impl Engine {
    pub fn open(db: &Path) -> Result<Self, String> {
        let (store, data) = Store::open(db)?;
        Ok(Self {
            store,
            data,
            revision: 0,
            generations: Pair::default(),
            observations: Pair::default(),
            busy: Pair::default(),
            fault: None,
            cleanup_warning: None,
            stopping: false,
        })
    }
    pub fn history(&self) -> Result<Vec<Activity>, String> {
        self.store.history()
    }
    pub fn clear_history(&self) -> Result<(), String> {
        self.store.clear()
    }

    pub fn status(&self, service: Service) -> Status {
        let mut s = self.data.trackers.get(service).status.clone();
        s.timer_observation = self
            .observations
            .get(service)
            .filter(|(at, _)| (0..900).contains(&now().saturating_sub(*at)))
            .map(|(_, obs)| obs);
        s.busy = *self.busy.get(service);
        if self.data.settings.paused || !self.data.settings.services.get(service).monitor {
            s.next_check = None;
        }
        s
    }
    pub fn save(&mut self, mut settings: Settings, revision: u64) -> Result<(), String> {
        if self.revision != revision {
            return Err("설정이 변경됐습니다. 최신 설정을 확인한 뒤 다시 저장하세요.".into());
        }
        settings.validate()?;
        let mut next = self.data.clone();
        let old = &self.data.settings;
        if *old == settings {
            return Ok(());
        }
        let mut entries = Vec::new();
        for svc in Service::ALL {
            let a = old.services.get(svc);
            let b = settings.services.get_mut(svc);
            let t = next.trackers.get_mut(svc);
            if a.executable != b.executable {
                *t = Default::default();
                // A different executable may use a different account.
                if a.auto_send && b.auto_send {
                    b.auto_send = false;
                }
            }
            if a.monitor != b.monitor
                || old.paused != settings.paused
                || a.auto_send != b.auto_send
                || a.exhausted_only != b.exhausted_only
                || a.weekly != b.weekly
                || a.five_hour != b.five_hour
                || a.message != b.message
            {
                t.disarm();
            }
            if a != b || old.interval != settings.interval || old.paused != settings.paused {
                t.status.next_check = None;
            }
            if a.monitor != b.monitor {
                entries.push(Entry::new(
                    svc,
                    "settings",
                    if b.monitor {
                        "사용량 감시 시작"
                    } else {
                        "사용량 감시 중지"
                    },
                ));
            }
            if a.auto_send != b.auto_send {
                entries.push(Entry::new(
                    svc,
                    "settings",
                    if b.auto_send {
                        "자동 전송 켜짐"
                    } else {
                        "자동 전송 꺼짐"
                    },
                ));
            }
        }
        if old.paused != settings.paused {
            entries.push(Entry::new(
                None,
                "settings",
                if settings.paused {
                    "전체 감시 일시 정지됨"
                } else {
                    "전체 감시 재시작"
                },
            ));
        }
        if entries.is_empty() {
            entries.push(Entry::new(None, "settings", "설정 변경"));
        }
        next.settings = settings;
        self.store.commit(&mut next, &entries, None)?;
        for service in Service::ALL {
            if old.services.get(service) != next.settings.services.get(service)
                || old.paused != next.settings.paused
            {
                *self.observations.get_mut(service) = None;
                *self.generations.get_mut(service) += 1;
            }
        }
        self.data = next;
        self.revision += 1;
        Ok(())
    }
    #[cfg(any(feature = "desktop", test))]
    pub fn toggle_pause(&mut self) -> Result<(), String> {
        let mut settings = self.data.settings.clone();
        settings.paused = !settings.paused;
        self.save(settings, self.revision)
    }
    pub fn begin(
        &mut self,
        service: Service,
        manual: bool,
        consent: bool,
        at: i64,
    ) -> Option<Check> {
        let cfg = &self.data.settings;
        let rule = cfg.services.get(service);
        if self.stopping || cfg.paused || !rule.monitor || *self.busy.get(service) {
            return None;
        }
        let tracker = self.data.trackers.get_mut(service);
        if !manual {
            tracker.poll_after_gap(rule, at);
        }
        let state = &tracker.status;
        if consent && (service != Service::Claude || !state.needs_trust) {
            return None;
        }
        if !manual
            && (state.needs_trust
                || state
                    .next_check
                    .is_some_and(|next| next > at && next - at <= 1800))
        {
            return None;
        }
        *self.busy.get_mut(service) = true;
        Some(Check {
            service,
            rule: rule.clone(),
            generation: *self.generations.get(service),
            consent,
        })
    }
    pub fn still_current(&self, job: &Check) -> bool {
        !self.stopping
            && job.generation == *self.generations.get(job.service)
            && !self.data.settings.paused
            && *self.busy.get(job.service)
    }
    pub fn complete(&mut self, job: &Check, read: CliResult<Reading>) -> Result<Outcome, String> {
        let mut result = Outcome {
            delivery: None,
            notification: None,
        };
        let svc = job.service;
        if !self.still_current(job) {
            self.data.trackers.get_mut(svc).status.next_check = None;
            return Ok(result);
        }
        let mut next = self.data.clone();
        let tracker = next.trackers.get_mut(svc);
        let mut observed = *self.observations.get(svc);
        let mut entries = Vec::new();
        match read {
            Ok(reading) => {
                let mut active = job.rule.clone();
                active.auto_send &= self.cleanup_warning.is_none();
                let changes = tracker.observe(svc, reading, &active, next.settings.interval);
                tracker.status.needs_trust = false;
                if changes.switched {
                    observed = None;
                    entries.push(Entry::new(
                        svc,
                        "settings",
                        "계정 변경 감지 · 한도 기준을 다시 저장했습니다.",
                    ));
                    if job.rule.auto_send {
                        next.settings.services.get_mut(svc).auto_send = false;
                        entries.push(Entry::new(
                            svc,
                            "settings",
                            "계정이 변경되어 자동 전송을 껐습니다.",
                        ));
                    }
                } else if changes.initial || changes.recovered {
                    entries.push(Entry::new(
                        svc,
                        "connected",
                        if changes.initial {
                            "CLI 연결 및 한도 확인"
                        } else {
                            "한도 조회 정상화"
                        },
                    ));
                }
                if !changes.resets.is_empty() {
                    let labels = changes
                        .resets
                        .iter()
                        .map(|w| w.period.label())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let detail = if tracker.status.pending {
                        format!("{labels} 한도 초기화 · 사용 가능 여부 확인 대기")
                    } else {
                        format!("{labels} 한도 초기화 확인")
                    };
                    entries.push(Entry::new(svc, "reset", &detail));
                    if next.settings.notifications {
                        result.notification = Some(detail);
                    }
                }
                if changes.expired {
                    entries.push(Entry::new(
                        svc,
                        "info",
                        "전송 가능 시간이 지나 해당 자동 전송을 건너뛰었습니다.",
                    ));
                }
                if !changes.ready.is_empty() {
                    tracker.stage(&changes.ready);
                    result.delivery = Some(Delivery {
                        service: svc,
                        account: tracker
                            .account
                            .clone()
                            .ok_or("계정을 확인하지 못했습니다.")?,
                        expected_periods: tracker
                            .status
                            .sample
                            .iter()
                            .flat_map(|sample| sample.windows.iter().map(|w| w.period))
                            .collect(),
                        resets: changes.ready,
                    });
                }
            }
            Err(error) => {
                let text = error.to_string();
                if matches!(error, Failure::AccountChanged) {
                    observed = None;
                    tracker.disarm();
                    next.settings.services.get_mut(svc).auto_send = false;
                    entries.push(Entry::new(
                        svc,
                        "settings",
                        "계정이 변경되어 자동 전송을 껐습니다.",
                    ));
                }
                let initial_setup = tracker.account.is_none()
                    && (matches!(error, Failure::Login)
                        || (matches!(error, Failure::Missing(_))
                            && job.rule.executable.is_empty()));
                if !initial_setup && tracker.status.error.as_ref() != Some(&text) {
                    entries.push(Entry::new(svc, "error", &text));
                }
                tracker.status.needs_trust = matches!(error, Failure::TrustRequired);
                tracker.status.claude_issue =
                    (svc == Service::Claude).then(|| claude_issue(&error));
                tracker.status.connection = match error {
                    Failure::Missing(_) => Some(ConnectionIssue::Missing),
                    Failure::Login | Failure::ClaudeExpired => Some(ConnectionIssue::Login),
                    Failure::ClaudeProfile
                    | Failure::OtherLogin
                    | Failure::ClaudeAuth
                    | Failure::ClaudeMenu
                    | Failure::ClaudeWorkspace => Some(ConnectionIssue::Unsupported),
                    Failure::NoLimits | Failure::Format => Some(ConnectionIssue::Unsupported),
                    Failure::Interactive | Failure::ClaudeScreen => Some(ConnectionIssue::Setup),
                    Failure::TrustRequired => Some(ConnectionIssue::Trust),
                    // A network error after an expired sign-in is not
                    // evidence that the account has recovered.
                    _ if tracker.status.connection == Some(ConnectionIssue::Login) => {
                        Some(ConnectionIssue::Login)
                    }
                    _ => None,
                };
                tracker.failure(now(), text, next.settings.interval);
                if tracker.status.needs_trust {
                    tracker.status.next_check = None;
                } else if matches!(error, Failure::Interrupted) {
                    tracker.status.next_check = Some(now() + 5);
                }
            }
        }
        if let Some((sent, TimerObservation::Checking)) = observed {
            let at = tracker.status.last_attempt.unwrap_or_else(now);
            let delay = at.saturating_sub(sent);
            let next_timer = tracker
                .status
                .sample
                .as_ref()
                .filter(|s| tracker.status.error.is_none() && s.checked_at >= sent)
                .and_then(|s| s.windows.iter().find(|w| w.period == Period::FiveHour))
                .and_then(|w| w.resets_at);
            if !(0..=180).contains(&delay) || tracker.status.connection.is_some() {
                observed = Some((sent, TimerObservation::Unconfirmed));
            } else if next_timer.is_some_and(|d| d > at && d > sent) {
                observed = Some((sent, TimerObservation::Observed));
            } else if delay >= 90 {
                observed = Some((sent, TimerObservation::Unconfirmed));
            } else {
                let early = at + 30;
                tracker.status.next_check =
                    Some(tracker.status.next_check.unwrap_or(early).min(early));
            }
        }
        // A sleeping host can wake before its network or the provider is ready.
        // Retry only the read for a bounded interval, never an attempted send.
        #[cfg(feature = "desktop")]
        if next.settings.wake_for_send && result.delivery.is_none() {
            let at = tracker.status.last_attempt.unwrap_or_else(now);
            tracker.shorten_wake_retry(&job.rule, at);
        }
        self.store.commit(&mut next, &entries, None)?;
        if next.settings != self.data.settings {
            self.revision += 1;
        }
        self.data = next;
        *self.observations.get_mut(svc) = observed;
        self.fault = None;
        Ok(result)
    }

    /// The only transition from an eligible reset to a possible outgoing
    /// request. Persist the unique claim *after* preflight and *before* stdin.
    pub fn claim(&mut self, check: &Check, delivery: &Delivery) -> Result<bool, String> {
        let svc = delivery.service;
        if check.service != svc
            || !self.still_current(check)
            || self.cleanup_warning.is_some()
            || !self.data.settings.services.get(svc).auto_send
        {
            return Ok(false);
        }
        let mut next = self.data.clone();
        if !next
            .trackers
            .get_mut(svc)
            .take_staged(&delivery.account, &delivery.resets)
        {
            return Ok(false);
        }
        let reserved = self.store.commit(&mut next, &[], Some(delivery))?;
        if next.settings != self.data.settings {
            self.revision += 1;
        }
        self.data = next;
        Ok(reserved)
    }

    pub fn abandon(&mut self, area: Option<crate::private_run::PrivateRun>) -> Result<(), String> {
        if let Some(area) = area {
            if let Err(error) = self.store.cleanup(area) {
                self.cleanup_warning = Some(error.clone());
                return Err(error);
            }
        }
        Ok(())
    }
    pub fn prepare(&self, base: &Path) -> Result<crate::private_run::PrivateRun, String> {
        if self.cleanup_warning.is_some() || self.stopping {
            return Err(crate::private_run::CLEANUP_WARNING.into());
        }
        self.store.prepare(base)
    }
    pub fn recover_runs(&mut self, base: &Path) {
        // A live, in-flight send also has a valid receipt. Never recover it.
        if self.busy.claude || self.busy.codex {
            return;
        }
        self.cleanup_warning = self.store.recover_runs(base).err();
    }
    pub fn finish(
        &mut self,
        check: &Check,
        delivery: &Delivery,
        area: Option<crate::private_run::PrivateRun>,
        send: &CliResult<crate::cli::SendReceipt>,
    ) -> Result<(), String> {
        let mut error = send.as_ref().err().map(ToString::to_string);
        if let Err(e) = self.abandon(area) {
            error = Some(e);
        }
        let mut next = None;
        let svc = delivery.service;
        let tracker = self.data.trackers.get(svc);
        let last = tracker
            .status
            .sample
            .as_ref()
            .and_then(|s| s.windows.iter().find(|w| w.period == Period::FiveHour));
        let before = send
            .as_ref()
            .ok()
            .and_then(|receipt| receipt.five_hour_before_send.as_ref().or(last))
            .cloned();
        let finished = now();
        // Never clean a template edited after dispatch began, including a change made from the tray.
        let mut consumed = check.rule.clone();
        consumed.auto_send = false;
        if check.rule.forget_after_send
            && send.is_ok()
            && self.generations.get(svc) == &check.generation
            && self.data.settings.services.get(svc) == &consumed
        {
            let mut data = self.data.clone();
            let rule = data.settings.services.get_mut(svc);
            rule.message.clear();
            data.trackers.get_mut(svc).disarm();
            next = Some(data);
        } else if svc == Service::Claude
            && error.is_none()
            && check.rule.auto_send
            && check.rule.five_hour
            && !check.rule.forget_after_send
            && !check.rule.exhausted_only
            && self.still_current(check)
            && tracker.account.as_ref() == Some(&delivery.account)
            && before
                .as_ref()
                .is_some_and(|w| w.used == 0 && w.resets_at.is_none())
        {
            // Persist the eligibility evidence atomically with the success
            // receipt. A crash or an unknown delivery cannot arm a new timer.
            let started = self.store.claude_dispatch_time(delivery)?;
            if let Some(sent) = started.filter(|started| {
                (0..Period::FiveHour.seconds()).contains(&finished.saturating_sub(*started))
            }) {
                let mut data = self.data.clone();
                data.trackers.claude.note_claude_send(sent);
                next = Some(data);
            }
        }
        self.store.finish(
            delivery,
            error.as_deref(),
            check.rule.record_success,
            next.as_ref(),
        )?;
        if let Some(data) = next {
            if data.settings != self.data.settings {
                self.revision += 1;
            }
            self.data = data;
        }
        // A successful CLI reply is not proof of a fresh usage window. Keep
        // this status in memory only, even when activity recording is off.
        if let (Some(w), true) = (before, self.still_current(check)) {
            let status = &mut self.data.trackers.get_mut(svc).status;
            let obs = if w.resets_at.is_some() {
                TimerObservation::AlreadyRunning
            } else if w.used > 0 {
                TimerObservation::Unconfirmed
            } else {
                let early = finished + 15;
                status.next_check = Some(status.next_check.unwrap_or(early).min(early));
                TimerObservation::Checking
            };
            *self.observations.get_mut(svc) = Some((finished, obs));
        }
        Ok(())
    }
    pub fn release(&mut self, service: Service, err: Option<String>) {
        *self.busy.get_mut(service) = false;
        if let Some(msg) = err {
            self.fault = Some(msg.clone());
            self.data
                .trackers
                .get_mut(service)
                .failure(now(), msg, self.data.settings.interval);
        }
    }
}
