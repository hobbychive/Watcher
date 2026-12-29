use super::{quit_watcher, schedule, show, Desktop};
use crate::{
    engine::Engine,
    i18n::Language,
    model::{ConnectionIssue, Service, UsageView},
};
use muda::{Menu, MenuItem, PredefinedMenuItem};
use std::cell::OnceCell;
use tauri::{tray::TrayIconBuilder, AppHandle, Emitter, Manager};

#[cfg(target_os = "macos")]
mod macos;

// Tauri exposes plain menu labels. Keep its native menu items on the UI thread
// so we can also set attributed titles without sending AppKit objects to workers.
thread_local! {
    static ITEMS: OnceCell<Items> = const { OnceCell::new() };
}

struct Items {
    open: MenuItem,
    quit: MenuItem,
    services: [MenuItem; 2],
    pause: MenuItem,
    refresh: MenuItem,
}

impl Items {
    fn new() -> muda::Result<(Self, Menu)> {
        let item = |id: &str, title: &str| MenuItem::with_id(id, title, true, None);
        let open = item("open", "Watcher 열기");
        let [claude, codex] = Service::ALL.map(|s| item(s.id(), s.name()));
        let pause = item("pause", "전체 감시 일시 정지");
        let refresh = item("refresh", "지금 새로고침");
        let quit = item("quit", "Watcher 종료");
        let sep = PredefinedMenuItem::separator;
        let menu = Menu::with_items(&[
            &open,
            &sep(),
            &claude,
            &codex,
            &sep(),
            &refresh,
            &pause,
            &sep(),
            &quit,
        ])?;
        Ok((
            Self {
                open,
                quit,
                services: [claude, codex],
                pause,
                refresh,
            },
            menu,
        ))
    }

    fn update(&self, rows: [(&str, &str); 2], language: Language, paused: bool, enabled: bool) {
        for (item, (name, usage)) in self.services.iter().zip(rows) {
            // Win32's right-aligned MENUITEM delimiter (\a in an RC file) is
            // encoded as U+0008 in the UTF-16 menu resource.
            let separator = if cfg!(windows) { "\u{8}" } else { "  " };
            item.set_text(format!("{name}{separator}{usage}"));
        }
        #[cfg(target_os = "macos")]
        for (item, title) in self.services.iter().zip(macos::titles(rows)) {
            item.set_attributed_title(Some(&title));
        }
        self.open.set_text(language.tr("Watcher 열기"));
        self.refresh.set_text(language.tr("지금 새로고침"));
        self.quit.set_text(language.tr("Watcher 종료"));
        self.pause.set_text(language.tr(if paused {
            "감시 재시작"
        } else {
            "전체 감시 일시 정지"
        }));
        self.refresh.set_enabled(!paused && enabled);
    }
}

fn detail(e: &Engine, service: Service) -> String {
    let cfg = &e.data.settings;
    let s = e.status(service);
    let detail = if e.stopping {
        "종료 준비 중".to_owned()
    } else if cfg.paused {
        "일시 정지".to_owned()
    } else if !cfg.services.get(service).monitor {
        "감시 꺼짐".to_owned()
    } else if s.busy && s.sample.is_none() {
        "조회 중…".to_owned()
    } else if s.sample.is_none()
        && (s.connection == Some(ConnectionIssue::Login)
            || (s.connection == Some(ConnectionIssue::Missing)
                && cfg.services.get(service).executable.is_empty()))
    {
        "연결 안 됨".to_owned()
    } else if s.connection == Some(ConnectionIssue::Login) {
        "다시 로그인".to_owned()
    } else if s.error.is_some() {
        "확인 필요".to_owned()
    } else if let Some(mut reading) = s.sample {
        let view = *cfg.usage_view.get(service);
        let unit = cfg.language.tr(match view {
            UsageView::Used => "사용",
            UsageView::Remaining => "남음",
        });
        reading.windows.sort_by_key(|w| w.period.seconds());
        reading
            .windows
            .iter()
            .map(|w| {
                format!(
                    "{} {}% {unit}",
                    cfg.language.tr(w.period.label()),
                    view.percent(w.used)
                )
            })
            .collect::<Vec<_>>()
            .join("  ·  ")
    } else {
        "대기 중".to_owned()
    };
    cfg.language.tr(&detail).to_owned()
}

pub(super) fn changed(app: &AppHandle) {
    let _ = app.emit("watcher:changed", ());
    let Some(tray) = app.tray_by_id("watcher") else {
        return;
    };
    let handle = app.clone();
    let _ = tray.with_inner_tray_icon(move |icon| {
        let (details, paused, enabled, language) = {
            let desktop = handle.state::<Desktop>();
            let e = desktop.lock();
            let cfg = &e.data.settings;
            (
                Service::ALL.map(|s| detail(&e, s)),
                cfg.paused,
                Service::ALL
                    .iter()
                    .any(|s| cfg.services.get(*s).monitor && !*e.busy.get(*s)),
                cfg.language,
            )
        };
        let rows = [
            (Service::Claude.name(), details[0].as_str()),
            (Service::Codex.name(), details[1].as_str()),
        ];
        ITEMS.with(|slot| {
            if let Some(items) = slot.get() {
                items.update(rows, language, paused, enabled);
            }
        });
        let [claude, codex] = rows.map(|(name, usage)| format!("{name}  {usage}"));
        let _ = icon.set_tooltip(Some(format!("Watcher\n{claude}\n{codex}")));
    });
}

pub(super) fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../../icons/tray.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../../icons/32x32.png"))?;
    let tray = TrayIconBuilder::with_id("watcher")
        .icon_templated(icon)
        .tooltip("Watcher")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" | "claude" | "codex" => {
                let _ = show(app);
            }
            "refresh" => {
                schedule(app, None, true, false);
            }
            "pause" => {
                let desktop = app.state::<Desktop>();
                {
                    let mut e = desktop.lock();
                    if let Err(msg) = e.toggle_pause() {
                        e.fault = Some(msg);
                    }
                    if e.data.settings.paused {
                        desktop.connection.cancel();
                    }
                }
                changed(app);
                super::sync_power(app);
                schedule(app, None, false, false);
            }
            "quit" => quit_watcher(app.clone()),
            _ => {}
        })
        .build(app)?;
    tray.with_inner_tray_icon(|icon| -> muda::Result<()> {
        let (items, menu) = Items::new()?;
        icon.set_menu(Some(Box::new(menu)));
        ITEMS.with(|slot| {
            let _ = slot.set(items);
        });
        Ok(())
    })??;
    changed(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Period, Sample, Window};

    #[test]
    fn localized_usage_shows_both_limits_for_each_service_and_yields_to_status() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Engine::open(&dir.path().join("test.sqlite3")).unwrap();
        e.data.settings.language = Language::Ko;
        for service in Service::ALL {
            e.data.trackers.get_mut(service).status.sample = Some(Sample {
                checked_at: 1,
                version: String::new(),
                plan: String::new(),
                available: Some(true),
                windows: vec![
                    Window {
                        period: Period::FiveHour,
                        used: 7,
                        resets_at: Some(20),
                    },
                    Window {
                        period: Period::Weekly,
                        used: 97,
                        resets_at: Some(30),
                    },
                ],
            });
        }
        assert_eq!(
            detail(&e, Service::Claude),
            "5시간 7% 사용  ·  주간 97% 사용"
        );
        assert_eq!(
            detail(&e, Service::Codex),
            "5시간 7% 사용  ·  주간 97% 사용"
        );
        e.data.settings.usage_view.codex = UsageView::Remaining;
        assert_eq!(
            detail(&e, Service::Codex),
            "5시간 93% 남음  ·  주간 3% 남음"
        );
        assert_eq!(
            detail(&e, Service::Claude),
            "5시간 7% 사용  ·  주간 97% 사용"
        );
        e.data.settings.language = Language::En;
        assert_eq!(
            detail(&e, Service::Claude),
            "5-hour 7% used  ·  Weekly 97% used"
        );
        e.data.settings.usage_view.claude = UsageView::Remaining;
        let sample = e.data.trackers.claude.status.sample.as_mut().unwrap();
        sample.windows.reverse();
        assert_eq!(
            detail(&e, Service::Claude),
            "5-hour 93% left  ·  Weekly 3% left"
        );
        e.data
            .trackers
            .claude
            .status
            .sample
            .as_mut()
            .unwrap()
            .windows
            .pop();
        assert_eq!(detail(&e, Service::Claude), "Weekly 3% left");
        assert_eq!(
            detail(&e, Service::Codex),
            "5-hour 93% left  ·  Weekly 3% left"
        );
        e.data.settings.services.codex.monitor = false;
        assert_eq!(detail(&e, Service::Codex), "Monitoring off");
        e.data.settings.paused = true;
        assert_eq!(detail(&e, Service::Claude), "Paused");
        assert_eq!(detail(&e, Service::Codex), "Paused");
    }
}
