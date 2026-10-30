//! 포인터 어댑터가 없는 플랫폼용 빈 구현.

use super::PointerSource;
use crate::habitat::model::input::PointerState;

pub struct NoopPointerSource;

impl PointerSource for NoopPointerSource {
    fn read(&mut self) -> Option<PointerState> {
        None
    }
}
