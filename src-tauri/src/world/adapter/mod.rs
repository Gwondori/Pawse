//! OS 의존 입출력. 서비스는 WindowSource/DockSource 인터페이스만 사용한다.

pub mod monitor_source;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_dock;
#[cfg(not(target_os = "macos"))]
mod noop;
#[cfg(target_os = "windows")]
mod windows;

use crate::utils::geometry::Rect;
use crate::world::model::dto::{MonitorArea, WindowInfo};

/// 화면의 창 목록을 제공하는 인터페이스.
pub trait WindowSource: Send {
    /// 현재 화면에 보이는 일반 창 목록을 앞에서 뒤 순서로 반환한다. 자기 프로세스의 창은 제외한다.
    fn visible_windows(&mut self) -> Vec<WindowInfo>;

    /// 모니터 구성이 바뀌었음을 알린다. 창 좌표를 모니터 배율로 바꾸는 플랫폼만 구현한다.
    fn set_monitors(&mut self, _monitors: &[MonitorArea]) {}
}

/// Dock 영역을 제공하는 인터페이스.
pub trait DockSource: Send {
    /// 현재 Dock 아이콘 목록 영역(전역 point)을 반환한다. Dock이 없거나 읽을 수 없으면 None이다.
    fn dock_frame(&mut self) -> Option<Rect>;
}

/// 현재 플랫폼에 맞는 WindowSource를 만든다. macOS 창 좌표는 이미 시뮬레이션 좌표라 모니터 정보를 쓰지 않는다.
#[cfg(target_os = "macos")]
pub fn create_window_source(_monitors: &[MonitorArea]) -> Box<dyn WindowSource> {
    Box::new(macos::MacWindowSource::new())
}

/// 현재 플랫폼에 맞는 WindowSource를 만든다. 물리 px 창 좌표를 monitors의 배율로 바꾼다.
#[cfg(target_os = "windows")]
pub fn create_window_source(monitors: &[MonitorArea]) -> Box<dyn WindowSource> {
    Box::new(windows::WinWindowSource::new(monitors))
}

/// 현재 플랫폼에 맞는 WindowSource를 만든다.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn create_window_source(_monitors: &[MonitorArea]) -> Box<dyn WindowSource> {
    log::warn!("이 플랫폼용 창 목록 어댑터가 아직 없어 바닥 발판만 사용한다.");
    Box::new(noop::NoopWindowSource)
}

/// 현재 플랫폼에 맞는 DockSource를 만든다.
#[cfg(target_os = "macos")]
pub fn create_dock_source() -> Box<dyn DockSource> {
    Box::new(macos_dock::MacDockSource::new())
}

/// 현재 플랫폼에 맞는 DockSource를 만든다. Dock이 없는 플랫폼에서는 항상 None을 반환한다.
/// Windows 작업 표시줄은 작업 영역 밖이라 작업 영역 아랫변(바닥 발판)이 곧 작업 표시줄 윗변이다.
#[cfg(not(target_os = "macos"))]
pub fn create_dock_source() -> Box<dyn DockSource> {
    Box::new(noop::NoopDockSource)
}
