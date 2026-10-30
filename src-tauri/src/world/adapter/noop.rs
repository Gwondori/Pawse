//! 창 목록/Dock 어댑터가 없는 플랫폼용 빈 구현.

use super::{DockSource, WindowSource};
use crate::utils::geometry::Rect;
use crate::world::model::dto::WindowInfo;

pub struct NoopWindowSource;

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
