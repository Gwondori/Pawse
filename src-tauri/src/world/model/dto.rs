//! 발판 도메인의 외부 노출 모델.

use crate::utils::geometry::{Rect, Span};

/// OS에서 읽은 창 정보. 목록은 앞(위)에서 뒤(아래) 순서로 정렬되어 있어야 한다.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub id: u64,
    pub frame: Rect,
}

/// 모니터 영역. bounds는 화면 전체, work는 메뉴바/Dock/작업표시줄을 제외한 영역이다.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorArea {
    pub index: usize,
    pub bounds: Rect,
    pub work: Rect,
}

/// 발판 식별자. 창 발판은 창 ID로, 바닥 발판은 모니터 인덱스로 구분한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceKey {
    Window(u64),
    Ground(usize),
}

/// 토끼가 설 수 있는 수평 발판.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub key: SurfaceKey,
    /// 발판 위 토끼의 상대 위치 기준점(x). 창 발판은 창의 왼쪽 끝이므로 창이 움직이면 토끼도 따라 움직인다.
    pub anchor_x: f64,
    pub y: f64,
    /// 실제로 보이는 구간 목록(전역 x).
    pub spans: Vec<Span>,
}

impl Surface {
    /// x를 포함하는 구간을 반환한다.
    pub fn span_at(&self, x: f64) -> Option<Span> {
        self.spans.iter().copied().find(|span| span.contains(x))
    }
}
