use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

// Messages saved by the engine remain language-independent from the user's
// perspective. The tray, notifications and WebView all use the same catalog.
static ENGLISH: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/native.json")).expect("invalid translations")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ko,
    En,
}

impl Default for Language {
    fn default() -> Self {
        if sys_locale::get_locale().is_some_and(|locale| {
            locale
                .split(['-', '_'])
                .next()
                .is_some_and(|l| l.eq_ignore_ascii_case("ko"))
        }) {
            Self::Ko
        } else {
            Self::En
        }
    }
}
impl Language {
    pub fn tr(self, ko: &str) -> &str {
        if self == Self::En {
            ENGLISH.get(ko).map(String::as_str).unwrap_or(ko)
        } else {
            ko
        }
    }
}

#[test]
fn tray_and_notification_text_switches_without_altering_records() {
    assert_eq!(Language::Ko.tr("주간"), "주간");
    assert_eq!(Language::En.tr("주간"), "Weekly");
    assert_eq!(
        Language::En.tr("5시간 · 주간 한도 초기화 확인"),
        "5-hour and weekly limits reset"
    );
    assert_eq!(Language::En.tr("Watcher 종료"), "Quit Watcher");
}
