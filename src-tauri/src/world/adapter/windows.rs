//! Windows 창 목록 어댑터. EnumWindows로 맨 앞 창부터 훑는다.
//!
//! 창의 위치/크기만 읽고 창 제목이나 내용은 읽지 않는다. 좌표는 Win32 물리 px라서 시뮬레이션 좌표로 바꾼다.

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT};

use super::WindowSource;
use crate::utils::geometry::Rect;
use crate::world::model::dto::{physical_rect_to_logical, MonitorArea, WindowInfo};

/// 발판으로 쓰지 않는 셸 창의 클래스 이름. 바탕화면(Progman, WorkerW)과 작업 표시줄이다.
/// 작업 표시줄 윗변은 작업 영역 아랫변(바닥 발판)과 같다.
const SHELL_CLASSES: [&str; 4] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
/// 클래스 이름을 읽을 버퍼 길이. Win32 창 클래스 이름은 256자를 넘지 않는다.
const CLASS_NAME_CAPACITY: usize = 256;

pub struct WinWindowSource {
    own_pid: u32,
    monitors: Vec<MonitorArea>,
}

impl WinWindowSource {
    pub fn new(monitors: &[MonitorArea]) -> Self {
        Self { own_pid: std::process::id(), monitors: monitors.to_vec() }
    }

    fn parse_window(&self, hwnd: HWND) -> Option<WindowInfo> {
        // SAFETY: EnumWindows가 넘겨준 창 핸들로 조회만 한다. 그 사이 창이 닫히면 각 함수가 실패를 돌려준다.
        unsafe {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0
            {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == self.own_pid
            {
                return None;
            }
            // 툴팁·떠 있는 도구 창과 클릭이 통과하는 오버레이(다른 앱의 펫, 화면 녹화 표시 등)는 발판이 아니다.
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if ex_style & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) != 0
            {
                return None;
            }
            if is_shell_window(hwnd) || is_cloaked(hwnd)
            {
                return None;
            }
            let frame = frame_bounds(hwnd)?;
            Some(WindowInfo { id: hwnd as usize as u64, frame: physical_rect_to_logical(&self.monitors, &frame) })
        }
    }
}

impl WindowSource for WinWindowSource {
    fn visible_windows(&mut self) -> Vec<WindowInfo> {
        let mut handles: Vec<HWND> = Vec::new();
        // SAFETY: 콜백은 EnumWindows가 돌아오기 전에만 불리고, lparam은 그동안 살아 있는 handles를 가리킨다.
        let ok = unsafe { EnumWindows(Some(collect_window), &mut handles as *mut Vec<HWND> as LPARAM) };
        if ok == 0
        {
            log::warn!("EnumWindows 호출이 실패했다.");
            return Vec::new();
        }
        handles.into_iter().filter_map(|hwnd| self.parse_window(hwnd)).collect()
    }

    fn set_monitors(&mut self, monitors: &[MonitorArea]) {
        self.monitors = monitors.to_vec();
    }
}

/// EnumWindows 콜백. 창 핸들을 Z 순서(맨 앞부터)대로 모은다.
unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let handles = &mut *(lparam as *mut Vec<HWND>);
    handles.push(hwnd);
    1
}

/// 바탕화면이나 작업 표시줄 창인지 확인한다.
unsafe fn is_shell_window(hwnd: HWND) -> bool {
    let mut buffer = [0u16; CLASS_NAME_CAPACITY];
    let length = GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if length <= 0
    {
        return false;
    }
    let class = String::from_utf16_lossy(&buffer[..length as usize]);
    SHELL_CLASSES.contains(&class.as_str())
}

/// 다른 가상 데스크톱에 있거나 시스템이 숨겨 둔(UWP 등) 창인지 확인한다. 이런 창은 보이는 것으로 나오지만 화면에 없다.
unsafe fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let result = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, std::mem::size_of::<u32>() as u32);
    result >= 0 && cloaked != 0
}

/// 그림자와 보이지 않는 크기 조절 테두리를 뺀 실제 창 테두리(물리 px).
unsafe fn frame_bounds(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let result = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut rect as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32);
    if result < 0 || rect.right <= rect.left || rect.bottom <= rect.top
    {
        return None;
    }
    Some(Rect::new(f64::from(rect.left), f64::from(rect.top), f64::from(rect.right - rect.left), f64::from(rect.bottom - rect.top)))
}
