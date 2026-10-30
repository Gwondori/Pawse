//! 창 목록 어댑터가 없는 플랫폼용 빈 구현.

use super::WindowSource;
use crate::world::model::dto::WindowInfo;

pub struct NoopWindowSource;

impl WindowSource for NoopWindowSource {
    fn visible_windows(&mut self) -> Vec<WindowInfo> {
        Vec::new()
    }
}
