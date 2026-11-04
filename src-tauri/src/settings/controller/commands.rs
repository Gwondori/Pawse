//! 설정 창 프론트엔드가 호출하는 IPC 커맨드. 바꾼 값은 바로 서식지에 적용하고 파일에 저장한다.

use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::habitat::HabitatState;
use crate::settings::adapter::autostart;
use crate::settings::model::dto::{AutostartView, SettingsView};
use crate::settings::service::settings_service::Settings;
use crate::settings::SettingsState;

/// 설정 창 전체 내용을 반환한다.
#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, SettingsState>) -> SettingsView {
    let settings = state.settings();
    view(&app, &state, &settings)
}

/// 수치 하나를 바꾼다. 받을 수 없는 값이면 이유를 반환하고 아무것도 바꾸지 않는다.
#[tauri::command]
pub fn update_setting(app: AppHandle, state: State<'_, SettingsState>, key: String, value: f64) -> Result<SettingsView, String> {
    let mut settings = state.settings();
    settings.set(&key, value).map_err(|error| error.to_string())?;
    log::info!("설정 {} = {}", key, value);
    apply(&app, &state, &settings);
    Ok(view(&app, &state, &settings))
}

/// 수치들을 기본값으로 되돌린다.
#[tauri::command]
pub fn reset_settings(app: AppHandle, state: State<'_, SettingsState>, keys: Vec<String>) -> Result<SettingsView, String> {
    let mut settings = state.settings();
    settings.reset(&keys).map_err(|error| error.to_string())?;
    log::info!("설정 {}개를 기본값으로 되돌렸다.", keys.len());
    apply(&app, &state, &settings);
    Ok(view(&app, &state, &settings))
}

/// 로그인할 때 자동 실행을 켜거나 끈다.
#[tauri::command]
pub fn set_autostart(app: AppHandle, state: State<'_, SettingsState>, enabled: bool) -> Result<SettingsView, String> {
    autostart::set_enabled(&app, enabled).map_err(|error| {
        log::error!("자동 실행을 {} 못했다: {}", if enabled { "켜지" } else { "끄지" }, error);
        error
    })?;
    log::info!("로그인할 때 자동 실행: {}", enabled);
    let settings = state.settings();
    Ok(view(&app, &state, &settings))
}

/// 바뀐 수치를 서식지에 적용하고 파일에 저장한다.
fn apply(app: &AppHandle, state: &SettingsState, settings: &Settings) {
    if let Some(habitat) = app.try_state::<Arc<HabitatState>>()
    {
        habitat.colony().set_config(settings.sim_config());
    }
    state.save(settings);
}

fn view(app: &AppHandle, state: &SettingsState, settings: &Settings) -> SettingsView {
    let dev_build = cfg!(debug_assertions);
    let autostart = match autostart::is_enabled(app)
    {
        Ok(enabled) => AutostartView { enabled, error: None, dev_build },
        Err(error) => AutostartView { enabled: false, error: Some(error), dev_build },
    };
    SettingsView { autostart, groups: settings.groups(), file_path: state.file_path(), save_error: state.save_error() }
}
