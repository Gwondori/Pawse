//! OS/프레임워크 의존 입출력.

pub mod channel_sink;
#[cfg(target_os = "macos")]
mod macos_pointer;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod noop;
pub mod overlay_window;
#[cfg(target_os = "windows")]
mod windows_pointer;

use crate::habitat::model::dto::{OverlayBinding, OverlaySnapshot, PopulationView};
use crate::habitat::model::input::PointerState;
use crate::world::model::dto::MonitorArea;

/// 스냅샷을 오버레이 화면으로 내보내는 인터페이스.
pub trait SnapshotSink: Send + Sync {
    fn publish(&self, overlay: &str, snapshot: OverlaySnapshot);
}

/// 마우스 커서 상태를 제공하는 인터페이스.
pub trait PointerSource: Send {
    /// 현재 커서 위치(전역 point)와 왼쪽 버튼 상태를 반환한다. 읽을 수 없으면 None이다.
    fn read(&mut self) -> Option<PointerState>;

    /// 모니터 구성이 바뀌었음을 알린다. 커서 좌표를 모니터 배율로 바꾸는 플랫폼만 구현한다.
    fn set_monitors(&mut self, _monitors: &[MonitorArea]) {}
}

/// 모니터 구성을 읽고 오버레이 창을 그 구성에 맞추는 인터페이스.
pub trait DisplayPort: Send {
    /// 지금의 모니터 구성을 읽어 달라고 맡긴다. 기다리지 않는다. 결과는 뒤에 take_monitors로 받는다.
    fn request_monitors(&mut self);
    /// 읽기가 끝난 모니터 구성이 있으면 가져간다.
    fn take_monitors(&mut self) -> Option<Vec<MonitorArea>>;
    /// 오버레이 창을 모니터 구성에 맞추고 창과 모니터의 연결을 돌려준다.
    /// 없는 창은 만들고, 남는 창은 닫고, 자리나 크기가 바뀐 창은 옮긴다.
    fn arrange(&mut self, monitors: &[MonitorArea]) -> Vec<OverlayBinding>;
}

/// 오버레이 창이 마우스 입력을 받을지 정하는 인터페이스.
pub trait OverlayInput: Send {
    /// interactive가 true면 overlay 창이 마우스 입력을 받고, false면 아래 창으로 통과시킨다.
    fn set_interactive(&self, overlay: &str, interactive: bool);
}

/// 펫 목록이나 식구, 이름이 바뀐 것을 트레이 메뉴 같은 바깥 화면에 알리는 인터페이스.
pub trait PopulationListener: Send {
    fn population_changed(&self, view: &PopulationView);
}

/// 펫에게 말을 거는 창을 여는 인터페이스. 대화는 다른 도메인(ai)이 맡는다.
pub trait TalkPort: Send {
    /// 대화를 쓸 수 있는지. 쓸 수 없으면 루프는 두 번째 클릭을 기다리지 않는다.
    fn enabled(&self) -> bool;
    /// 펫의 대화창을 연다.
    fn open(&self, pet_id: u64);
}

/// OS에 설정된 더블클릭 간격. 읽을 수 없는 플랫폼에서는 None이다.
#[cfg(target_os = "macos")]
pub fn double_click_interval() -> Option<std::time::Duration> {
    macos_pointer::double_click_interval()
}

/// OS에 설정된 더블클릭 간격. 읽을 수 없는 플랫폼에서는 None이다.
#[cfg(target_os = "windows")]
pub fn double_click_interval() -> Option<std::time::Duration> {
    windows_pointer::double_click_interval()
}

/// OS에 설정된 더블클릭 간격. 읽을 수 없는 플랫폼에서는 None이다.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn double_click_interval() -> Option<std::time::Duration> {
    None
}

/// 현재 플랫폼에 맞는 PointerSource를 만든다. macOS 커서 좌표는 이미 시뮬레이션 좌표라 모니터 정보를 쓰지 않는다.
#[cfg(target_os = "macos")]
pub fn create_pointer_source(_monitors: &[MonitorArea]) -> Box<dyn PointerSource> {
    Box::new(macos_pointer::MacPointerSource)
}

/// 현재 플랫폼에 맞는 PointerSource를 만든다. 물리 px 커서 좌표를 monitors의 배율로 바꾼다.
#[cfg(target_os = "windows")]
pub fn create_pointer_source(monitors: &[MonitorArea]) -> Box<dyn PointerSource> {
    Box::new(windows_pointer::WinPointerSource::new(monitors))
}

/// 현재 플랫폼에 맞는 PointerSource를 만든다.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn create_pointer_source(_monitors: &[MonitorArea]) -> Box<dyn PointerSource> {
    log::warn!("이 플랫폼용 포인터 어댑터가 아직 없어 개체를 잡을 수 없다.");
    Box::new(noop::NoopPointerSource)
}
