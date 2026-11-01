//! 창 목록/Dock 어댑터가 없는 플랫폼용 빈 구현. Windows는 창 목록 어댑터가 있어 Dock만 빈 구현을 쓴다.

use super::DockSource;
#[cfg(not(target_os = "windows"))]
use super::WindowSource;
use crate::utils::geometry::Rect;
#[cfg(not(target_os = "windows"))]
use crate::world::model::dto::WindowInfo;

#[cfg(not(target_os = "windows"))]
pub struct NoopWindowSource;

#[cfg(not(target_os = "windows"))]
impl WindowSource for NoopWindowSource {
    fn visible_windows(&mut self) -> Vec<WindowInfo> {
        Vec::new()
    }
}

pub struct NoopDockSource;

impl DockSource for NoopDockSource {
    fn dock_frame(&mut self) -> Option<Rect> {
        None
    }
}
