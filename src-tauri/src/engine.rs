use crate::{
    cli::{Failure, Result as CliResult},
    model::{now, Activity, Pair, Reading, Rule, Service, Settings, Status},
    store::{Data, Delivery, Entry, Store},
};
use std::path::Path;

pub struct Engine {
    store: Store,
    pub data: Data,
    pub revision: u64,
    pub busy: Pair<bool>,
    generations: Pair<u64>,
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

impl Engine {
    pub fn open(db: &Path) -> Result<Self, String> {
        let (store, data) = Store::open(db)?;
        Ok(Self {
            store,
            data,
            revision: 0,
            generations: Pair::default(),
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
        let state = &self.data.trackers.get(service).status;
        if self.stopping || cfg.paused || !rule.monitor || *self.busy.get(service) {
            return None;
        }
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
        let mut entries = Vec::new();
        match read {
            Ok(reading) => {
                let mut active = job.rule.clone();
                active.auto_send &= self.cleanup_warning.is_none();
                let changes = tracker.observe(svc, reading, &active, next.settings.interval);
                tracker.status.needs_trust = false;
                if changes.switched {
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
                if changes.expired {
                    entries.push(Entry::new(
                        svc,
                        "info",
                        "7일이 지난 전송 대기를 종료했습니다.",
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
                if !changes.ready.is_empty() {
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
                if tracker.status.error.as_ref() != Some(&text) {
                    entries.push(Entry::new(svc, "error", &text));
                }
                tracker.status.needs_trust = matches!(error, Failure::TrustRequired);
                tracker.failure(now(), text, next.settings.interval);
                if tracker.status.needs_trust {
                    tracker.status.next_check = None;
                }
            }
        }
        // A sleeping host can wake before its network or the provider is ready.
        // Retry only the read for a bounded interval, never an attempted send.
        #[cfg(feature = "desktop")]
        if next.settings.wake_for_send && result.delivery.is_none() {
            let at = tracker.status.last_attempt.unwrap_or_else(now);
            tracker.shorten_wake_retry(&job.rule, at);
        }
        let reserved = self
            .store
            .commit(&mut next, &entries, result.delivery.as_ref())?;
        if !reserved {
            result.delivery = None;
        }
        if next.settings != self.data.settings {
            self.revision += 1;
        }
        self.data = next;
        self.fault = None;
        Ok(result)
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
        send: &CliResult<()>,
    ) -> Result<(), String> {
        let mut error = send.as_ref().err().map(ToString::to_string);
        if let Some(area) = area {
            if let Err(e) = self.store.cleanup(area) {
                self.cleanup_warning = Some(e.clone());
                error = Some(e);
            }
        }
        let mut next = None;
        let svc = delivery.service;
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
        }
        self.store.finish(
            delivery,
            error.as_deref(),
            check.rule.record_success,
            next.as_ref(),
        )?;
        if let Some(data) = next {
            self.data = data;
            self.revision += 1;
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
