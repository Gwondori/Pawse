//! OS/프레임워크 의존 입출력.

pub mod channel_sink;
pub mod overlay_window;

use crate::habitat::model::dto::OverlaySnapshot;

/// 스냅샷을 오버레이 화면으로 내보내는 인터페이스.
pub trait SnapshotSink: Send + Sync {
    fn publish(&self, overlay: &str, snapshot: OverlaySnapshot);
}
