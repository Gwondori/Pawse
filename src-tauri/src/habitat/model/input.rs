//! 입력 장치 상태.

/// 커서 위치(전역 point)와 왼쪽 버튼 눌림 여부.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerState {
    pub x: f64,
    pub y: f64,
    pub pressed: bool,
}
