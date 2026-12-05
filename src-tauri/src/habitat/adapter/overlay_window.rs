//! 모니터별 투명 오버레이 창을 만들고, 모니터 구성이 바뀌면 그 구성에 맞춰 다시 놓는다.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::channel_sink::ChannelSink;
use super::{DisplayPort, OverlayInput};
use crate::habitat::model::dto::OverlayBinding;
use crate::world::adapter::monitor_source;
use crate::world::model::dto::MonitorArea;

/// 오버레이 창 label 접두어. capabilities/overlay.json 의 "overlay-*" 와 일치해야 한다.
pub const OVERLAY_LABEL_PREFIX: &str = "overlay-";
/// 오버레이 화면 경로. 프론트엔드 routers/AppRouter.tsx 의 OVERLAY_PATH 와 일치해야 한다.
pub const OVERLAY_ROUTE: &str = "/overlay";

/// 모니터마다 오버레이 창 하나를 잇는다. label은 모니터 순서로 정한다.
fn bindings(monitors: &[MonitorArea]) -> Vec<OverlayBinding> {
    monitors.iter().map(|monitor| OverlayBinding { label: format!("{}{}", OVERLAY_LABEL_PREFIX, monitor.index), monitor: monitor.clone() }).collect()
}

/// 모니터 구성을 읽고 오버레이 창을 그 구성에 맞추는 DisplayPort 구현.
pub struct OverlayDisplay {
    app: AppHandle,
    sink: Arc<ChannelSink>,
    /// 메인 스레드가 읽은 모니터 구성이 들어오는 통로.
    sender: Sender<Vec<MonitorArea>>,
    receiver: Receiver<Vec<MonitorArea>>,
    /// 맡긴 읽기가 아직 끝나지 않았다. 메인 스레드가 바쁠 때 요청이 쌓이지 않게 한다.
    reading: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    frames: FrameGuards,
}

impl OverlayDisplay {
    pub fn new(app: &AppHandle, sink: Arc<ChannelSink>) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            app: app.clone(),
            sink,
            sender,
            receiver,
            reading: Arc::new(AtomicBool::new(false)),
            #[cfg(target_os = "windows")]
            frames: FrameGuards::default(),
        }
    }

    /// 모니터마다 오버레이를 연다. 앱을 시작할 때 쓴다. 하나라도 열지 못하면 오류다.
    pub fn open(&self, monitors: &[MonitorArea]) -> tauri::Result<Vec<OverlayBinding>> {
        let overlays = bindings(monitors);
        for overlay in &overlays
        {
            self.fit(overlay)?;
        }
        Ok(overlays)
    }

    /// 오버레이 창을 담당 모니터에 맞춘다. 창이 없으면 만든다.
    fn fit(&self, overlay: &OverlayBinding) -> tauri::Result<()> {
        match self.app.get_webview_window(&overlay.label)
        {
            Some(window) => self.place(&window, &overlay.monitor),
            None => self.create(overlay),
        }
    }

    /// 화면 전체를 덮는 투명 오버레이를 만든다. 처음에는 모든 마우스 입력을 아래 창으로 통과시킨다.
    fn create(&self, overlay: &OverlayBinding) -> tauri::Result<()> {
        let bounds = &overlay.monitor.bounds;
        let window = WebviewWindowBuilder::new(&self.app, &overlay.label, WebviewUrl::App(OVERLAY_ROUTE.into()))
            .title(&overlay.label)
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
        {
            // NSWindow는 메인 스레드에서만 다룬다. 실행 중에 여는 창은 루프 스레드가 만든다.
            let created = window.clone();
            self.app.run_on_main_thread(move || prevent_activation(&created))?;
        }
        #[cfg(target_os = "windows")]
        self.frames.watch(&window, &overlay.monitor)?;
        log::info!("오버레이 {} 를 열었다.", overlay.label);
        Ok(())
    }

    /// 이미 있는 오버레이를 모니터 영역으로 옮긴다. 영역이 그대로면 달라지는 것이 없다.
    /// 크기를 먼저 맞추고 위치를 나중에 맞춘다. macOS는 화면보다 작은 창을 화면 맨 위로 옮기면 메뉴 막대 아래에 놓는다.
    /// 그 뒤에 크기를 키우면 창이 왼쪽 위를 그대로 둔 채 아래로 커져, 메뉴 막대 높이만큼 내려앉은 채로 남는다.
    /// 화면과 크기가 같은 창은 맨 위에 그대로 놓인다.
    #[cfg(not(target_os = "windows"))]
    fn place(&self, window: &WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
        use tauri::{LogicalPosition, LogicalSize};

        let bounds = &monitor.bounds;
        window.set_size(LogicalSize::new(bounds.width, bounds.height))?;
        window.set_position(LogicalPosition::new(bounds.x, bounds.y))
    }

    /// 이미 있는 오버레이를 모니터의 물리 px 영역으로 옮긴다.
    #[cfg(target_os = "windows")]
    fn place(&self, window: &WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
        self.frames.retarget(window, monitor)
    }
}

impl DisplayPort for OverlayDisplay {
    fn request_monitors(&mut self) {
        if self.reading.swap(true, Ordering::AcqRel)
        {
            return;
        }
        let app = self.app.clone();
        let sender = self.sender.clone();
        let reading = self.reading.clone();
        // 모니터 정보는 메인 스레드가 읽는다. 루프가 메인 스레드를 기다리지 않도록 맡겨만 두고 돌아온다.
        let asked = self.app.run_on_main_thread(move || {
            match monitor_source::read_monitors(&app)
            {
                // 받는 쪽(루프)이 이미 끝났으면 버린다.
                Ok(monitors) => drop(sender.send(monitors)),
                Err(error) => log::warn!("모니터 구성을 읽지 못했다: {}", error),
            }
            reading.store(false, Ordering::Release);
        });
        if let Err(error) = asked
        {
            self.reading.store(false, Ordering::Release);
            // 앱이 끝나는 중이면 맡길 수 없다.
            log::debug!("모니터 구성 읽기를 맡기지 못했다: {}", error);
        }
    }

    fn take_monitors(&mut self) -> Option<Vec<MonitorArea>> {
        self.receiver.try_recv().ok()
    }

    fn arrange(&mut self, monitors: &[MonitorArea]) -> Vec<OverlayBinding> {
        let overlays = bindings(monitors);
        for (label, window) in self.app.webview_windows()
        {
            if !label.starts_with(OVERLAY_LABEL_PREFIX) || overlays.iter().any(|overlay| overlay.label == label)
            {
                continue;
            }
            self.sink.forget(&label);
            #[cfg(target_os = "windows")]
            self.frames.forget(&label);
            match window.close()
            {
                Ok(()) => log::info!("오버레이 {} 를 닫았다.", label),
                Err(error) => log::warn!("오버레이 {} 를 닫지 못했다: {}", label, error),
            }
        }
        for overlay in &overlays
        {
            if let Err(error) = self.fit(overlay)
            {
                log::error!("오버레이 {} 를 모니터에 맞추지 못했다: {}", overlay.label, error);
            }
        }
        overlays
    }
}

/// Windows: 오버레이마다 맞춰야 할 물리 px 영역을 기억하고, 창이 그 영역을 벗어나면 다시 맞춘다.
/// 빌더에 준 논리 위치는 창마다 한 배율로 물리 px로 바뀌어서, 배율이 다른 보조 모니터에서는 엉뚱한 곳에 놓일 수 있다.
/// 띄운 뒤에도 OS가 창을 옮기거나 크기를 바꿀 수 있으므로(배율 변경, 모니터 절전·재연결 등) 창이 옮겨지거나 크기가 바뀔 때마다 확인한다.
/// 배율이 바뀔 때 tao는 ScaleFactorChanged를 보낸 뒤 Windows가 제안한 영역으로 창을 놓으므로, 그 이벤트에서 맞추면 덮어써진다.
#[cfg(target_os = "windows")]
#[derive(Clone, Default)]
struct FrameGuards(Arc<std::sync::Mutex<std::collections::HashMap<String, FrameGuard>>>);

#[cfg(target_os = "windows")]
struct FrameGuard {
    target: PhysicalArea,
    /// 다시 맞춘 뒤에도 목표와 다르게 남은 영역. 창이 이 영역에 있는 동안은 다시 맞추지 않아 OS와 서로 되돌리기를 반복하지 않는다.
    stuck_at: Option<PhysicalArea>,
}

#[cfg(target_os = "windows")]
impl FrameGuards {
    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, FrameGuard>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 새 오버레이를 모니터의 물리 영역에 맞추고, 그 뒤로 창이 옮겨지거나 크기가 바뀔 때마다 확인한다.
    fn watch(&self, window: &WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
        use tauri::WindowEvent;

        let guards = self.clone();
        let overlay = window.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_))
            {
                guards.restore(&overlay);
            }
        });
        self.retarget(window, monitor)
    }

    /// 오버레이가 맞춰야 할 영역을 모니터의 물리 영역으로 바꾸고 창을 그리로 옮긴다.
    /// 창 옮기기는 메인 스레드가 하고 그때 restore가 잠금을 쓰므로, 잠금을 푼 뒤에 옮긴다.
    fn retarget(&self, window: &WebviewWindow, monitor: &MonitorArea) -> tauri::Result<()> {
        let target = PhysicalArea::covering(monitor);
        self.lock().insert(window.label().to_string(), FrameGuard { target, stuck_at: None });
        target.apply(window)
    }

    fn forget(&self, label: &str) {
        self.lock().remove(label);
    }

    /// 창이 맞춰야 할 영역을 벗어났으면 다시 맞춘다. 창 이벤트를 받는 메인 스레드에서 부른다.
    fn restore(&self, overlay: &WebviewWindow) {
        let Ok(current) = PhysicalArea::of(overlay) else {
            return;
        };
        let mut guards = self.lock();
        let Some(guard) = guards.get_mut(overlay.label()) else {
            return;
        };
        let target = guard.target;
        if current == target || guard.stuck_at == Some(current)
        {
            return;
        }
        log::warn!("오버레이 {} 가 {} 로 옮겨져 모니터 영역 {} 에 다시 맞춘다.", overlay.label(), current, target);
        if let Err(error) = target.apply(overlay)
        {
            log::warn!("오버레이 {} 를 다시 맞추지 못했다: {}", overlay.label(), error);
        }
        // 같은 스레드의 창이라 위치·크기 변경은 바로 반영되고, 그 사이 생긴 창 이벤트는 이 처리가 끝난 뒤에 들어온다.
        guard.stuck_at = PhysicalArea::of(overlay).ok().filter(|placed| *placed != target);
        if let Some(placed) = guard.stuck_at
        {
            log::warn!("오버레이 {} 가 모니터 영역에 맞지 않고 {} 에 남았다.", overlay.label(), placed);
        }
    }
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
    /// 모니터 전체를 덮는 영역.
    fn covering(monitor: &MonitorArea) -> Self {
        let area = monitor.physical_bounds();
        Self {
            position: tauri::PhysicalPosition::new(area.x.round() as i32, area.y.round() as i32),
            size: tauri::PhysicalSize::new(area.width.round() as u32, area.height.round() as u32),
        }
    }

    fn of(window: &WebviewWindow) -> tauri::Result<Self> {
        Ok(Self { position: window.outer_position()?, size: window.inner_size()? })
    }

    fn apply(&self, window: &WebviewWindow) -> tauri::Result<()> {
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
fn prevent_activation(window: &WebviewWindow) {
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
