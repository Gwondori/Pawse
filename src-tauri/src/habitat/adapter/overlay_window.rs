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
/// 띄운 뒤에도 OS가 창을 옮기거나 크기를 바꿀 수 있으므로(배율 변경, 모니터 절전·재연결 등) 창이 옮겨지거나 크기가 바뀔 때마다 확인하고 다시 맞춘다.
/// 배율이 바뀔 때 tao는 ScaleFactorChanged를 보낸 뒤 Windows가 제안한 영역으로 창을 놓으므로, 그 이벤트에서 맞추면 덮어써진다.
#[cfg(target_os = "windows")]
fn cover_monitor_physically(window: &tauri::WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
    use std::sync::{Mutex, PoisonError};
    use tauri::{PhysicalPosition, PhysicalSize, WindowEvent};

    let area = monitor.physical_bounds();
    let target = PhysicalArea {
        position: PhysicalPosition::new(area.x.round() as i32, area.y.round() as i32),
        size: PhysicalSize::new(area.width.round() as u32, area.height.round() as u32),
    };
    // 다시 맞춘 뒤에도 목표와 다르게 남은 영역. 창이 이 영역에 있는 동안은 다시 맞추지 않아 OS와 서로 되돌리기를 반복하지 않는다.
    let stuck_at: Mutex<Option<PhysicalArea>> = Mutex::new(None);
    let overlay = window.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_))
        {
            return;
        }
        let Ok(current) = PhysicalArea::of(&overlay) else {
            return;
        };
        let mut stuck_at = stuck_at.lock().unwrap_or_else(PoisonError::into_inner);
        if current == target || *stuck_at == Some(current)
        {
            return;
        }
        log::warn!("오버레이 {} 가 {} 로 옮겨져 모니터 영역 {} 에 다시 맞춘다.", overlay.label(), current, target);
        if let Err(error) = target.apply(&overlay)
        {
            log::warn!("오버레이 {} 를 다시 맞추지 못했다: {}", overlay.label(), error);
        }
        // 같은 스레드의 창이라 위치·크기 변경은 바로 반영되고, 그 사이 생긴 창 이벤트는 이 처리가 끝난 뒤에 들어온다.
        *stuck_at = PhysicalArea::of(&overlay).ok().filter(|placed| *placed != target);
        if let Some(placed) = *stuck_at
        {
            log::warn!("오버레이 {} 가 모니터 영역에 맞지 않고 {} 에 남았다.", overlay.label(), placed);
        }
    });
    target.apply(window)
}

/// Windows: 창의 바깥 위치와 안쪽 크기(물리 px). 테두리 없는 창이라 이 영역이 곧 그리는 영역이다.
#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy, PartialEq)]
struct PhysicalArea {
    position: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
}

#[cfg(target_os = "windows")]
impl PhysicalArea {
    fn of(window: &tauri::WebviewWindow) -> tauri::Result<Self> {
        Ok(Self { position: window.outer_position()?, size: window.inner_size()? })
    }

    fn apply(&self, window: &tauri::WebviewWindow) -> tauri::Result<()> {
        window.set_position(self.position)?;
        window.set_size(self.size)
    }
}

/// 로그용 표기. 예: (-8,-8) 2576x1456
#[cfg(target_os = "windows")]
impl std::fmt::Display for PhysicalArea {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "({},{}) {}x{}", self.position.x, self.position.y, self.size.width, self.size.height)
    }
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
