//! 설정 도메인. 설정 파일을 읽고 쓰고, 설정 창에서 바꾼 수치를 서식지에 바로 적용한다.

pub mod adapter;
pub mod controller;
pub mod model;
pub mod service;

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Manager};

use crate::pet::model::config::SimConfig;
use adapter::settings_file::SettingsFileStore;
use service::settings_service::{self, Settings};

/// 앱 설정 폴더(macOS는 ~/Library/Application Support/<identifier>, Windows는 %APPDATA%\<identifier>) 아래의 설정 파일 이름.
const SETTINGS_FILE_NAME: &str = "settings.json";

/// 설정 창 커맨드가 함께 쓰는 상태.
pub struct SettingsState {
    settings: Mutex<Settings>,
    store: SettingsFileStore,
    /// 마지막 저장이 실패했으면 그 이유.
    save_error: Mutex<Option<String>>,
}

impl SettingsState {
    /// 설정에 대한 잠금을 얻는다. 다른 스레드가 패닉으로 잠금을 오염시켜도 상태를 계속 사용한다.
    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 설정을 파일에 쓴다. 실패하면 이유를 남겨 설정 창에 보여 준다. 값은 이미 적용돼 있어 이번 실행 동안은 유지된다.
    pub fn save(&self, settings: &Settings) {
        let result = self.store.write(&settings_service::to_text(&settings.to_file()));
        let error = result.err().map(|error| error.to_string());
        if let Some(error) = &error
        {
            log::error!("설정 파일을 저장하지 못했다({}): {}", self.store.path().display(), error);
        }
        *self.save_error.lock().unwrap_or_else(PoisonError::into_inner) = error;
    }

    pub fn save_error(&self) -> Option<String> {
        self.save_error.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn file_path(&self) -> String {
        self.store.path().display().to_string()
    }
}

/// 설정 파일을 읽어 상태로 등록하고, 서식지가 쓸 시뮬레이션 수치를 반환한다.
/// 파일이 없거나 읽을 수 없으면 기본값을 쓴다. 읽지 못한 파일은 사용자가 값을 바꿀 때 새 내용으로 덮어쓴다.
pub fn load(app: &AppHandle) -> tauri::Result<SimConfig> {
    let store = SettingsFileStore::new(app.path().app_config_dir()?.join(SETTINGS_FILE_NAME));
    let settings = match store.read()
    {
        Ok(Some(text)) => match settings_service::parse(&text)
        {
            Ok(file) => Settings::from_file(&file),
            Err(error) =>
            {
                log::warn!("설정 파일을 해석하지 못해 기본값을 쓴다({}): {}", store.path().display(), error);
                Settings::default()
            }
        },
        Ok(None) => Settings::default(),
        Err(error) =>
        {
            log::warn!("설정 파일을 읽지 못해 기본값을 쓴다({}): {}", store.path().display(), error);
            Settings::default()
        }
    };
    log::info!("설정 파일: {}", store.path().display());
    let config = settings.sim_config();
    app.manage(SettingsState { settings: Mutex::new(settings), store, save_error: Mutex::new(None) });
    Ok(config)
}
