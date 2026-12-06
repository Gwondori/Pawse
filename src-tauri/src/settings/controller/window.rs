//! 설정 창을 연다.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// 설정 창 label. capabilities/settings.json 의 windows 와 일치해야 한다.
const SETTINGS_WINDOW_LABEL: &str = "settings";
/// 설정 화면 경로. 프론트엔드 routers/AppRouter.tsx 의 SETTINGS_PATH 와 일치해야 한다.
const SETTINGS_ROUTE: &str = "/settings";

/// 트레이 메뉴에서 설정 창을 연다. 이미 열려 있으면 앞으로 가져온다.
/// Windows에서는 동기 컨텍스트에서 창을 만들면 멈출 수 있어(wry#583) 비동기 작업으로 넘긴다.
pub fn request(app: &AppHandle) {
    request_tab(app, "");
}

/// 설정 창을 열면서 tab 탭을 먼저 보인다(빈 값이면 첫 탭). 이미 열려 있는 창은 탭을 바꾸지 않고 앞으로만 가져온다.
pub fn request_tab(app: &AppHandle, tab: &'static str) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = open(&handle, tab)
        {
            log::warn!("설정 창을 열지 못했다: {}", error);
        }
    });
}

/// 창을 닫으면 없앤다. 다시 열 때 새로 만들어 OS의 자동 실행 상태도 다시 읽는다.
fn open(app: &AppHandle, tab: &str) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW_LABEL)
    {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let route = if tab.is_empty() { SETTINGS_ROUTE.to_string() } else { format!("{}?tab={}", SETTINGS_ROUTE, tab) };
    let window = WebviewWindowBuilder::new(app, SETTINGS_WINDOW_LABEL, WebviewUrl::App(route.into()))
        .title(format!("{} 설정", app.package_info().name))
        .inner_size(600.0, 720.0)
        .min_inner_size(440.0, 400.0)
        .build()?;
    window.set_focus()
}
