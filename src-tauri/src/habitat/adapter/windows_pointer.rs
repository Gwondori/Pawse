//! Windows 포인터 어댑터. 커서 위치와 주 버튼 상태를 읽는다.
//!
//! GetCursorPos는 물리 px를 돌려주므로(앱은 모니터별 DPI 인식) 창 목록과 같은 방법으로 시뮬레이션 좌표로 바꾼다.

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetDoubleClickTime, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON};

use super::PointerSource;
use crate::habitat::model::input::PointerState;
use crate::world::model::dto::{physical_to_logical, MonitorArea};

/// 제어판의 더블클릭 간격(GetDoubleClickTime, ms).
pub fn double_click_interval() -> Option<std::time::Duration> {
    // SAFETY: 인자 없는 조회 함수이다.
    let milliseconds = unsafe { GetDoubleClickTime() };
    (milliseconds > 0).then(|| std::time::Duration::from_millis(u64::from(milliseconds)))
}

pub struct WinPointerSource {
    monitors: Vec<MonitorArea>,
}

impl WinPointerSource {
    pub fn new(monitors: &[MonitorArea]) -> Self {
        Self { monitors: monitors.to_vec() }
    }
}

impl PointerSource for WinPointerSource {
    fn read(&mut self) -> Option<PointerState> {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: 지역 변수에 커서 위치를 받아 오는 조회 함수이다.
        if unsafe { GetCursorPos(&mut point) } == 0
        {
            return None;
        }
        // GetAsyncKeyState는 물리 버튼을 본다. 왼손잡이 설정으로 좌우가 바뀌었으면 주 버튼은 물리 오른쪽 버튼이다.
        // SAFETY: 인자만 받는 조회 함수들이다.
        let primary = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
        // 최상위 비트가 켜져 있으면(음수) 지금 눌려 있다.
        let pressed = unsafe { GetAsyncKeyState(i32::from(primary)) } < 0;
        let (x, y) = physical_to_logical(&self.monitors, f64::from(point.x), f64::from(point.y));
        Some(PointerState { x, y, pressed })
    }

    fn set_monitors(&mut self, monitors: &[MonitorArea]) {
        self.monitors = monitors.to_vec();
    }
}
