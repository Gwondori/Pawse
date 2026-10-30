//! macOS Dock 영역 어댑터. 손쉬운 사용(Accessibility) API로 Dock 아이콘 목록의 위치와 크기를 읽는다.
//!
//! CGWindowList의 Dock 창은 화면 전체 크기로 보고되어 실제 Dock 영역을 알 수 없으므로 AX API를 사용한다.
//! 손쉬운 사용 권한이 필요하며, 권한이 없으면 처음 한 번 시스템 권한 요청을 띄우고 허용될 때까지 None을 반환한다.

use std::ffi::c_void;
use std::ptr;

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::geometry::{CGPoint, CGSize};
use core_graphics::window::{copy_window_info, kCGNullWindowID, kCGWindowListOptionOnScreenOnly, kCGWindowOwnerName, kCGWindowOwnerPID};

use super::macos::{find_value, number_value};
use super::DockSource;
use crate::utils::geometry::Rect;

/// CGWindowList에서 Dock 프로세스를 찾을 때 쓰는 소유자 이름.
const DOCK_OWNER_NAME: &str = "Dock";
/// AXAttributeConstants.h / AXRoleConstants.h 의 속성·역할 이름.
const AX_CHILDREN: &str = "AXChildren";
const AX_ROLE: &str = "AXRole";
const AX_POSITION: &str = "AXPosition";
const AX_SIZE: &str = "AXSize";
const AX_LIST_ROLE: &str = "AXList";
/// AXError.h 의 kAXErrorSuccess.
const AX_ERROR_SUCCESS: i32 = 0;
/// AXValue.h 의 AXValueType 열거값.
const AX_VALUE_CG_POINT: u32 = 1;
const AX_VALUE_CG_SIZE: u32 = 2;
/// Dock이 응답하지 않을 때 시뮬레이션 루프가 오래 멈추지 않도록 AX 호출 대기 시간을 제한한다(초).
const AX_MESSAGING_TIMEOUT_SECONDS: f32 = 0.05;
/// AXList 영역과 화면에 그려지는 Dock 배경의 세로 위치 차이(point). 크기는 같고 배경이 이만큼 아래에 그려진다.
/// API로 얻을 수 없어 macOS 27.0 화면 캡처에서 측정한 값이다.
const VISIBLE_OFFSET_Y: f64 = 5.0;

type AXUIElementRef = CFTypeRef;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout_seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXValueGetValue(value: CFTypeRef, value_type: u32, value_ptr: *mut c_void) -> u8;
}

pub struct MacDockSource {
    /// Dock 프로세스 ID. 읽기에 실패하면(Dock 재시작 등) 비우고 다시 찾는다.
    dock_pid: Option<i32>,
    /// 권한 요청을 이미 띄웠는지. 실행 중 한 번만 띄운다.
    prompted: bool,
    /// 마지막으로 확인한 권한 상태. 바뀔 때만 로그를 남긴다.
    trusted: Option<bool>,
}

impl MacDockSource {
    pub fn new() -> Self {
        Self { dock_pid: None, prompted: false, trusted: None }
    }

    /// 손쉬운 사용 권한을 확인한다. 처음 확인할 때 권한이 없으면 시스템 권한 요청을 띄운다.
    fn check_trust(&mut self) -> bool {
        let trusted = if self.prompted
        {
            // Safety: 인자 없는 조회 함수이다.
            unsafe { AXIsProcessTrusted() != 0 }
        }
        else
        {
            self.prompted = true;
            request_trust()
        };
        if self.trusted != Some(trusted)
        {
            if trusted
            {
                log::info!("손쉬운 사용 권한이 있어 Dock을 발판으로 사용한다.");
            }
            else
            {
                log::warn!("손쉬운 사용 권한이 없어 Dock을 발판으로 쓰지 않는다. 시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 허용하면 적용된다.");
            }
            self.trusted = Some(trusted);
        }
        trusted
    }
}

impl DockSource for MacDockSource {
    fn dock_frame(&mut self) -> Option<Rect> {
        if !self.check_trust()
        {
            return None;
        }
        let pid = match self.dock_pid
        {
            Some(pid) => pid,
            None =>
            {
                let pid = find_dock_pid()?;
                self.dock_pid = Some(pid);
                pid
            }
        };
        let frame = read_list_frame(pid);
        if frame.is_none()
        {
            self.dock_pid = None;
        }
        frame
    }
}

/// 권한 요청 창을 띄우면서 권한 여부를 확인한다. 이미 허용되어 있으면 창을 띄우지 않는다.
fn request_trust() -> bool {
    // Safety: ApplicationServices가 내보내는 상수 CFString 참조이다.
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    // Safety: 옵션 사전은 호출이 끝날 때까지 살아 있다.
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) != 0 }
}

/// 화면에 있는 창 목록에서 Dock 프로세스 ID를 찾는다.
fn find_dock_pid() -> Option<i32> {
    let list = copy_window_info(kCGWindowListOptionOnScreenOnly, kCGNullWindowID)?;
    // Safety: CoreGraphics가 내보내는 상수 CFString 참조이다.
    let (name_key, pid_key) = unsafe { (kCGWindowOwnerName, kCGWindowOwnerPID) };
    for raw in list.get_all_values()
    {
        // Safety: 배열이 소유한 CFDictionary이므로 get rule로 참조만 얻는다.
        let dict: CFDictionary = unsafe { CFDictionary::wrap_under_get_rule(raw as CFDictionaryRef) };
        let owner = find_value(&dict, name_key).and_then(|value| value.downcast::<CFString>());
        if owner.is_some_and(|owner| owner.to_string() == DOCK_OWNER_NAME)
        {
            return number_value(&dict, pid_key)?.to_i32();
        }
    }
    None
}

/// Dock 프로세스의 AX 트리에서 아이콘 목록(AXList)의 영역을 읽어 화면에 보이는 Dock 배경 위치로 보정한다.
fn read_list_frame(pid: i32) -> Option<Rect> {
    // Safety: 프로세스 ID로 AXUIElement를 만든다.
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null()
    {
        return None;
    }
    // Safety: Create 함수가 돌려준 참조이므로 create rule로 소유권을 넘겨받는다.
    let app = unsafe { CFType::wrap_under_create_rule(app) };
    // Safety: app은 유효한 AXUIElement이다.
    unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), AX_MESSAGING_TIMEOUT_SECONDS) };

    let children = copy_attribute(&app, AX_CHILDREN)?.downcast::<CFArray>()?;
    for raw in children.get_all_values()
    {
        // Safety: 배열이 소유한 AXUIElement이므로 get rule로 참조만 얻는다.
        let child = unsafe { CFType::wrap_under_get_rule(raw) };
        let role = copy_attribute(&child, AX_ROLE).and_then(|value| value.downcast::<CFString>());
        if role.is_some_and(|role| role.to_string() == AX_LIST_ROLE)
        {
            let position = copy_value(&child, AX_POSITION, AX_VALUE_CG_POINT, CGPoint::new(0.0, 0.0))?;
            let size = copy_value(&child, AX_SIZE, AX_VALUE_CG_SIZE, CGSize::new(0.0, 0.0))?;
            return Some(Rect::new(position.x, position.y + VISIBLE_OFFSET_Y, size.width, size.height));
        }
    }
    None
}

/// AX 속성 값을 읽는다.
fn copy_attribute(element: &CFType, attribute: &str) -> Option<CFType> {
    let name = CFString::new(attribute);
    let mut value: CFTypeRef = ptr::null();
    // Safety: element는 AXUIElement이고, value는 성공 시 채워진다.
    let error = unsafe { AXUIElementCopyAttributeValue(element.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut value) };
    if error != AX_ERROR_SUCCESS || value.is_null()
    {
        return None;
    }
    // Safety: Copy 함수가 돌려준 참조이므로 create rule로 소유권을 넘겨받는다.
    Some(unsafe { CFType::wrap_under_create_rule(value) })
}

/// AXValue 속성을 읽어 CoreGraphics 구조체로 꺼낸다. value_type은 T의 종류와 일치해야 한다.
fn copy_value<T>(element: &CFType, attribute: &str, value_type: u32, initial: T) -> Option<T> {
    let value = copy_attribute(element, attribute)?;
    let mut out = initial;
    // Safety: value_type에 맞는 구조체(CGPoint/CGSize) 메모리에 값을 복사한다.
    let copied = unsafe { AXValueGetValue(value.as_CFTypeRef(), value_type, &mut out as *mut T as *mut c_void) };
    if copied != 0
    {
        Some(out)
    }
    else
    {
        None
    }
}
