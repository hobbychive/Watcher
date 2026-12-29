use crate::model::{now, Settings};
use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

const KEY: Option<&str> = option_env!("WATCHER_UPDATE_PUBLIC_KEY");
const URL: Option<&str> = option_env!("WATCHER_UPDATE_URL");

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub signed: bool,
    pub configured: bool,
    pub checking: bool,
    pub version: Option<String>,
    pub error: Option<String>,
    pub last_checked: Option<i64>,
}

#[derive(Default)]
pub struct Updates(Mutex<UpdateInfo>);

fn endpoint(settings: &Settings) -> Option<&str> {
    if settings.update_url.is_empty() {
        URL.filter(|s| !s.is_empty())
    } else {
        Some(&settings.update_url)
    }
}
impl Updates {
    pub fn info(&self, settings: &Settings) -> UpdateInfo {
        let mut info = self.0.lock().unwrap().clone();
        info.signed = KEY.is_some_and(|s| !s.trim().is_empty());
        info.configured = info.signed && endpoint(settings).is_some();
        info
    }
    pub fn reset(&self) {
        *self.0.lock().unwrap() = UpdateInfo::default();
    }
    pub fn busy(&self) -> bool {
        self.0.lock().unwrap().checking
    }
    pub fn due(&self, settings: &Settings) -> bool {
        let state = self.info(settings);
        state.configured
            && !state.checking
            && settings.auto_update
            && now() - state.last_checked.unwrap_or(0) > 86400
    }
    pub fn begin(&self, settings: &Settings) -> Result<(), String> {
        if !self.info(settings).configured {
            return Err("업데이트용 공개키와 HTTPS 배포 주소가 필요합니다.".into());
        }
        let mut info = self.0.lock().unwrap();
        if info.checking {
            return Err("이미 업데이트를 확인 중입니다.".into());
        }
        info.error = None;
        info.checking = true;
        Ok(())
    }
    pub async fn run(
        &self,
        app: &AppHandle,
        settings: &Settings,
        install: bool,
    ) -> Result<(), String> {
        let result = check(app, settings, install).await;
        let mut info = self.0.lock().unwrap();
        info.last_checked = Some(now());
        info.checking = false;
        match result {
            Ok(version) => {
                info.version = version;
                Ok(())
            }
            Err(detail) => {
                info.error = Some(detail.clone());
                Err(detail)
            }
        }
    }
}
async fn check(
    app: &AppHandle,
    settings: &Settings,
    install: bool,
) -> Result<Option<String>, String> {
    let url = tauri::Url::parse(endpoint(settings).ok_or("업데이트 주소가 없습니다.")?)
        .map_err(|_| "업데이트 주소가 잘못되었습니다.")?;
    if url.scheme() != "https" {
        return Err("업데이트에는 HTTPS 주소가 필요합니다.".into());
    }
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|_| "주소를 확인하세요.")?
        .pubkey(KEY.ok_or("업데이트 서명 키가 없습니다.")?.trim())
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| "업데이트를 구성할 수 없습니다.")?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|_| "배포 주소에 연결하지 못했습니다. 주소와 네트워크를 확인하세요.")?
    else {
        return Ok(None);
    };
    if update.download_url.scheme() != "https" {
        return Err("안전한 다운로드 주소가 필요합니다.".into());
    }
    if install {
        update
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(|_| "다운로드, 서명 확인 또는 설치가 실패했습니다.")?;
        app.restart();
    }
    Ok(Some(update.version))
}
