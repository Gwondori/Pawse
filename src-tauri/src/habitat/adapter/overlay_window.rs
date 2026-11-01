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
        #[cfg(target_os = "macos")]
        prevent_activation(&window);
        #[cfg(target_os = "windows")]
        cover_monitor_physically(&window, monitor)?;
        overlays.push(OverlayBinding { label, monitor: monitor.clone() });
    }
    Ok(overlays)
}

/// Windows: 오버레이를 모니터의 물리 px 영역에 정확히 맞춘다.
/// 빌더에 준 논리 위치는 창마다 한 배율로 물리 px로 바뀌어서, 배율이 다른 보조 모니터에서는 엉뚱한 곳에 놓일 수 있다.
/// 창이 배율이 다른 모니터로 옮겨지면 Windows가 배율에 맞춰 창 크기를 바꾸므로, 배율이 바뀔 때마다 다시 맞춘다.
#[cfg(target_os = "windows")]
fn cover_monitor_physically(window: &tauri::WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
    use tauri::{PhysicalPosition, PhysicalSize, WindowEvent};

    let area = monitor.physical_bounds();
    let position = PhysicalPosition::new(area.x.round() as i32, area.y.round() as i32);
    let size = PhysicalSize::new(area.width.round() as u32, area.height.round() as u32);
    let target = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::ScaleFactorChanged { .. } = event
        {
            let _ = target.set_position(position);
            let _ = target.set_size(size);
        }
    });
    window.set_position(position)?;
    window.set_size(size)
}

/// macOS: 오버레이를 클릭하거나 끌어도 앱이 활성화되지 않게 한다. 쓰던 창의 키보드 포커스가 남는다.
/// 키 창이 될 수 없는 창(focusable(false))이라도 비활성 앱의 창을 누르면 macOS가 앱을 활성화하기 때문이다.
/// 비활성화 패널(NSPanel)이 쓰는 비공개 메서드 _setPreventsActivation: 으로 막는다. 메서드가 없는 macOS에서는 경고만 남긴다.
/// Windows는 tao가 focusable(false)인 창에 WS_EX_NOACTIVATE를 붙여 따로 할 일이 없다.
#[cfg(target_os = "macos")]
fn prevent_activation(window: &tauri::WebviewWindow) {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};

    let ns_window = match window.ns_window()
    {
        Ok(pointer) => pointer.cast::<AnyObject>(),
        Err(error) =>
        {
            log::warn!("오버레이 {} 의 NSWindow를 얻지 못했다: {}", window.label(), error);
            return;
        }
    };
    // SAFETY: tauri가 돌려준 살아 있는 NSWindow 포인터이고, 창을 만든 메인 스레드에서 부른다.
    let Some(ns_window) = (unsafe { ns_window.as_ref() }) else {
        return;
    };
    let supported: bool = unsafe { msg_send![ns_window, respondsToSelector: sel!(_setPreventsActivation:)] };
    if !supported
    {
        log::warn!("이 macOS에는 _setPreventsActivation: 이 없어 펫을 누르면 포커스가 넘어갈 수 있다.");
        return;
    }
    let _: () = unsafe { msg_send![ns_window, _setPreventsActivation: true] };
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
