//! 모니터별 투명 오버레이 창을 만든다.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use super::OverlayInput;
use crate::habitat::model::dto::OverlayBinding;
use crate::world::model::dto::MonitorArea;

/// 오버레이 창 label 접두어. capabilities/overlay.json 의 "overlay-*" 와 일치해야 한다.
pub const OVERLAY_LABEL_PREFIX: &str = "overlay-";
/// 오버레이 화면 경로. 프론트엔드 routers/AppRouter.tsx 의 OVERLAY_PATH 와 일치해야 한다.
pub const OVERLAY_ROUTE: &str = "/overlay";

/// 모니터마다 화면 전체를 덮는 투명 오버레이를 연다. 처음에는 모든 마우스 입력을 아래 창으로 통과시킨다.
pub fn open_overlays(app: &AppHandle, monitors: &[MonitorArea]) -> tauri::Result<Vec<OverlayBinding>> {
    let mut overlays = Vec::with_capacity(monitors.len());
    for monitor in monitors
    {
        let label = format!("{}{}", OVERLAY_LABEL_PREFIX, monitor.index);
        let bounds = &monitor.bounds;
        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(OVERLAY_ROUTE.into()))
            .title(&label)
            .position(bounds.x, bounds.y)
            .inner_size(bounds.width, bounds.height)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false)
            .focusable(false)
            .build()?;
        window.set_ignore_cursor_events(true)?;
        overlays.push(OverlayBinding { label, monitor: monitor.clone() });
    }
    Ok(overlays)
}

/// 창의 마우스 통과 설정으로 오버레이의 입력 수신 여부를 바꾸는 OverlayInput 구현.
pub struct WindowOverlayInput {
    app: AppHandle,
}

impl WindowOverlayInput {
    pub fn new(app: &AppHandle) -> Self {
        Self { app: app.clone() }
    }
}

impl OverlayInput for WindowOverlayInput {
    fn set_interactive(&self, overlay: &str, interactive: bool) {
        let Some(window) = self.app.get_webview_window(overlay) else {
            return;
        };
        if let Err(error) = window.set_ignore_cursor_events(!interactive)
        {
            log::warn!("오버레이 {} 의 입력 설정을 바꾸지 못했다: {}", overlay, error);
        }
    }
}
