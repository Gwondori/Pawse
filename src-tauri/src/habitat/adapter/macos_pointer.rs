//! macOS 포인터 어댑터. CGEvent로 커서 위치와 왼쪽 버튼 상태를 읽는다.
//!
//! CGEvent 좌표는 메인 디스플레이 좌상단 기준 전역 point이므로 창 목록(CGWindowList)과 같은 좌표계이다.

use core_graphics::event::{CGEvent, CGMouseButton};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

use super::PointerSource;
use crate::habitat::model::input::PointerState;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceButtonState(state_id: CGEventSourceStateID, button: CGMouseButton) -> bool;
}

pub struct MacPointerSource;

/// 시스템 설정의 더블클릭 간격(NSEvent.doubleClickInterval).
pub fn double_click_interval() -> Option<std::time::Duration> {
    use objc2::{class, msg_send};

    // SAFETY: 인자 없이 초 단위 실수를 돌려주는 NSEvent의 클래스 메서드다. AppKit은 tao가 이미 불러 두었다.
    let seconds: f64 = unsafe { msg_send![class!(NSEvent), doubleClickInterval] };
    (seconds.is_finite() && seconds > 0.0).then(|| std::time::Duration::from_secs_f64(seconds))
}

impl PointerSource for MacPointerSource {
    fn read(&mut self) -> Option<PointerState> {
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
        let location = CGEvent::new(source).ok()?.location();
        // Safety: 열거값만 받는 조회 함수이다.
        let pressed = unsafe { CGEventSourceButtonState(CGEventSourceStateID::CombinedSessionState, CGMouseButton::Left) };
        Some(PointerState { x: location.x, y: location.y, pressed })
    }
}
