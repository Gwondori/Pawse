//! macOS 창 목록 어댑터. CGWindowListCopyWindowInfo를 사용한다.
//!
//! 창의 위치/크기만 읽으므로 화면 기록 권한이 필요하지 않다(창 제목은 읽지 않는다).

use std::ffi::c_void;

use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::CFStringRef;
use core_graphics::geometry::CGRect;
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly, kCGWindowNumber, kCGWindowOwnerPID,
};

use super::WindowSource;
use crate::utils::geometry::Rect;
use crate::world::model::dto::WindowInfo;

/// CGWindowLevel.h 의 CGWindowLevelKey 열거값 kCGNormalWindowLevelKey.
const CG_NORMAL_WINDOW_LEVEL_KEY: i32 = 4;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowLevelForKey(key: i32) -> i32;
}

pub struct MacWindowSource {
    own_pid: i64,
    normal_layer: i64,
}

impl MacWindowSource {
    pub fn new() -> Self {
        // Safety: 인자만 받는 순수 조회 함수이다.
        let normal_layer = unsafe { CGWindowLevelForKey(CG_NORMAL_WINDOW_LEVEL_KEY) };
        Self { own_pid: i64::from(std::process::id()), normal_layer: i64::from(normal_layer) }
    }

    fn parse_window(&self, dict: &CFDictionary) -> Option<WindowInfo> {
        // Safety: CoreGraphics가 내보내는 상수 CFString 참조이다.
        let (layer_key, pid_key, alpha_key, number_key, bounds_key) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowAlpha, kCGWindowNumber, kCGWindowBounds) };

        let layer = number_value(dict, layer_key)?.to_i64()?;
        let owner_pid = number_value(dict, pid_key)?.to_i64()?;
        if layer != self.normal_layer || owner_pid == self.own_pid
        {
            return None;
        }
        // 완전히 투명한 창은 보이지 않으므로 발판에서 제외한다.
        let alpha = number_value(dict, alpha_key).and_then(|number| number.to_f64()).unwrap_or(1.0);
        if alpha <= 0.0
        {
            return None;
        }
        let id = number_value(dict, number_key)?.to_i64()?;
        let bounds = find_value(dict, bounds_key)?.downcast::<CFDictionary>()?;
        let rect = CGRect::from_dict_representation(&bounds)?;
        Some(WindowInfo { id: id as u64, frame: Rect::new(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height) })
    }
}

impl WindowSource for MacWindowSource {
    fn visible_windows(&mut self) -> Vec<WindowInfo> {
        let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
        let list = match copy_window_info(options, kCGNullWindowID)
        {
            Some(list) => list,
            None =>
            {
                log::warn!("CGWindowListCopyWindowInfo 호출이 실패했다.");
                return Vec::new();
            }
        };
        let mut windows = Vec::new();
        for raw in list.get_all_values()
        {
            // Safety: 배열이 소유한 CFDictionary이므로 get rule로 참조만 얻는다.
            let dict: CFDictionary = unsafe { CFDictionary::wrap_under_get_rule(raw as CFDictionaryRef) };
            if let Some(window) = self.parse_window(&dict)
            {
                windows.push(window);
            }
        }
        windows
    }
}

pub(super) fn find_value(dict: &CFDictionary, key: CFStringRef) -> Option<CFType> {
    let value = dict.find(key as *const c_void)?;
    // Safety: 사전이 소유한 값이므로 get rule로 참조만 얻는다.
    Some(unsafe { CFType::wrap_under_get_rule(*value) })
}

pub(super) fn number_value(dict: &CFDictionary, key: CFStringRef) -> Option<CFNumber> {
    find_value(dict, key)?.downcast::<CFNumber>()
}
