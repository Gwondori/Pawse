//! OS 의존 입출력. 서비스는 WindowSource 인터페이스만 사용한다.

pub mod monitor_source;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod noop;

use crate::world::model::dto::WindowInfo;

/// 화면의 창 목록을 제공하는 인터페이스.
pub trait WindowSource: Send {
    /// 현재 화면에 보이는 일반 창 목록을 앞에서 뒤 순서로 반환한다. 자기 프로세스의 창은 제외한다.
    fn visible_windows(&mut self) -> Vec<WindowInfo>;
}

/// 현재 플랫폼에 맞는 WindowSource를 만든다.
#[cfg(target_os = "macos")]
pub fn create_window_source() -> Box<dyn WindowSource> {
    Box::new(macos::MacWindowSource::new())
}

/// 현재 플랫폼에 맞는 WindowSource를 만든다.
#[cfg(not(target_os = "macos"))]
pub fn create_window_source() -> Box<dyn WindowSource> {
    log::warn!("이 플랫폼용 창 목록 어댑터가 아직 없어 바닥 발판만 사용한다.");
    Box::new(noop::NoopWindowSource)
}
