//! 로그인할 때 자동 실행. tauri-plugin-autostart가 macOS는 LaunchAgent, Windows는 사용자 시작 프로그램(레지스트리 Run 키)에 등록한다.
//! 상태는 OS에 있으므로 설정 파일에 따로 저장하지 않는다.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// 자동 실행이 켜져 있는지 반환한다.
pub fn is_enabled(app: &AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|error| error.to_string())
}

/// 자동 실행을 켜거나 끈다.
pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    result.map_err(|error| error.to_string())
}
