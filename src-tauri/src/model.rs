use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    Claude,
    Codex,
}

impl Service {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Codex];
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Pair<T> {
    pub claude: T,
    pub codex: T,
}
impl<T> Pair<T> {
    pub fn get(&self, service: Service) -> &T {
        match service {
            Service::Claude => &self.claude,
            Service::Codex => &self.codex,
        }
    }
    pub fn get_mut(&mut self, service: Service) -> &mut T {
        match service {
            Service::Claude => &mut self.claude,
            Service::Codex => &mut self.codex,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Period {
    FiveHour,
    Weekly,
}

impl Period {
    pub fn label(self) -> &'static str {
        match self {
            Self::FiveHour => "5시간",
            Self::Weekly => "주간",
        }
    }
    pub fn seconds(self) -> i64 {
        match self {
            Self::FiveHour => 18_000,
            Self::Weekly => 604_800,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rule {
    pub monitor: bool,
    pub auto_send: bool,
    pub message: String,
    pub five_hour: bool,
    pub weekly: bool,
    pub exhausted_only: bool,
    pub record_success: bool,
    pub forget_after_send: bool,
    pub executable: String,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            monitor: true,
            auto_send: false,
            message: String::new(),
            five_hour: true,
            weekly: true,
            exhausted_only: false,
            record_success: false,
            forget_after_send: false,
            executable: String::new(),
        }
    }
}
impl Rule {
    pub fn selected(&self, period: Period) -> bool {
        match period {
            Period::FiveHour => self.five_hour,
            Period::Weekly => self.weekly,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

// Presentation only. Keeping this outside Rule preserves armed baselines and
// prevents a display change from invalidating an in-flight delivery.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageView {
    #[default]
    Used,
    Remaining,
}
impl UsageView {
    pub fn percent(self, used: u8) -> u8 {
        match self {
            Self::Used => used,
            Self::Remaining => 100u8.saturating_sub(used),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub paused: bool,
    pub interval: i64,
    pub notifications: bool,
    pub theme: Theme,
    pub usage_view: Pair<UsageView>,
    pub language: crate::i18n::Language,
    pub auto_update: bool,
    pub wake_for_send: bool,
    // Only affects OS wake requests. Serde ignores the obsolete lidAssist
    // field and applies this default to all pre-existing installations.
    pub wake_only_on_ac: bool,
    pub update_url: String,
    pub services: Pair<Rule>,
}
impl Default for Settings {
    fn default() -> Self {
        let mut services = Pair::<Rule>::default();
        services.claude.weekly = false;
        Self {
            paused: false,
            interval: 300,
            notifications: false,
            theme: Theme::System,
            usage_view: Pair::default(),
            language: Default::default(),
            auto_update: false,
            wake_for_send: false,
            wake_only_on_ac: true,
            update_url: String::new(),
            services,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if ![60, 180, 300, 600, 900, 1800].contains(&self.interval) {
            return Err("조회 간격을 확인하세요.".into());
        }
        if !self.update_url.is_empty() {
            let u = url::Url::parse(&self.update_url)
                .map_err(|_| "업데이트 주소가 올바르지 않습니다.")?;
            if u.scheme() != "https"
                || !u.has_host()
                || !u.username().is_empty()
                || u.password().is_some()
                || u.fragment().is_some()
                || u.query().is_some()
                || self.update_url.len() > 1024
            {
                return Err("계정 정보나 쿼리가 없는 HTTPS 주소를 입력하세요.".into());
            }
        }
        for service in Service::ALL {
            let rule = self.services.get(service);
            if service == Service::Claude && rule.weekly {
                return Err("Claude Code는 5시간 초기화만 지원합니다.".into());
            }
            if !rule.executable.is_empty() {
                crate::cli::validate_path(&rule.executable, service)?;
            }
            if rule.message.chars().count() > 2000 || rule.message.contains('\0') {
                return Err("메시지를 2,000자 이내의 일반 텍스트로 작성하세요.".into());
            }
            if rule.auto_send {
                if !rule.five_hour && !rule.weekly {
                    return Err("전송할 한도를 선택하세요.".into());
                }
                if rule.message.trim().is_empty() || rule.message.trim_start().starts_with('/') {
                    return Err("명령어 대신 전송할 메시지를 입력하세요.".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub period: Period,
    pub used: u8,
    pub resets_at: Option<i64>,
}

impl Window {
    pub fn is_idle_five_hour(&self) -> bool {
        self.period == Period::FiveHour && self.used == 0 && self.resets_at.is_none()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub checked_at: i64,
    pub version: String,
    pub plan: String,
    pub windows: Vec<Window>,
    pub available: Option<bool>,
}

impl Sample {
    pub fn idle_five_hour(&self) -> bool {
        self.windows.iter().any(Window::is_idle_five_hour)
    }
}

// Only compare stable fingerprints. Credentials, account names and raw CLI output stay out of the DB.
pub fn account_key(service: Service, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(service.id());
    for p in parts {
        hasher.update([0]);
        hasher.update(p.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

pub struct Reading {
    pub sample: Sample,
    pub account: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionIssue {
    Missing,
    Login,
    Unsupported,
    Setup,
    Trust,
}

// Fixed, shareable diagnostics. No terminal text, paths or account metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ClaudeIssue {
    Missing,
    Start,
    AuthStatus,
    SignedOut,
    Expired,
    LoginMethod,
    Profile,
    Setup,
    Trust,
    Workspace,
    Prompt,
    UsageMenu,
    Cached,
    UsageFormat,
    Timeout,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimerObservation {
    Checking,
    Observed,
    AlreadyRunning,
    Unconfirmed,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    pub sample: Option<Sample>,
    pub error: Option<String>,
    pub last_attempt: Option<i64>,
    pub next_check: Option<i64>,
    pub failures: u8,
    pub pending: bool,
    pub needs_trust: bool,
    pub connection: Option<ConnectionIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claude_issue: Option<ClaudeIssue>,
    #[serde(skip_serializing_if = "Option::is_none", skip_deserializing)]
    pub timer_observation: Option<TimerObservation>,
    pub busy: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: i64,
    pub at: i64,
    pub service: Option<Service>,
    pub kind: String,
    pub detail: String,
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
