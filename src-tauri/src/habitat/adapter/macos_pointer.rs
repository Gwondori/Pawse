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

impl PointerSource for MacPointerSource {
    fn read(&mut self) -> Option<PointerState> {
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
        let location = CGEvent::new(source).ok()?.location();
        // Safety: 열거값만 받는 조회 함수이다.
        let pressed = unsafe { CGEventSourceButtonState(CGEventSourceStateID::CombinedSessionState, CGMouseButton::Left) };
        Some(PointerState { x: location.x, y: location.y, pressed })
    }
}
