//! 발판 도메인의 외부 노출 모델.

use crate::utils::geometry::{Rect, Span};

/// OS에서 읽은 창 정보. 목록은 앞(위)에서 뒤(아래) 순서로 정렬되어 있어야 한다.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub id: u64,
    pub frame: Rect,
}

/// 모니터 영역. bounds는 화면 전체, work는 메뉴바/Dock/작업표시줄을 제외한 영역이다.
/// 좌표는 시뮬레이션 좌표(논리 pt)이며, 모니터마다 OS의 물리 px 위치를 그 모니터의 배율로 나눈 값이다.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorArea {
    pub index: usize,
    pub bounds: Rect,
    pub work: Rect,
    /// 화면 배율. 물리 px = 논리 pt x scale 이다.
    pub scale: f64,
}

impl MonitorArea {
    /// 이 모니터가 차지하는 OS 전역 물리 px 영역.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn physical_bounds(&self) -> Rect {
        Rect::new(self.bounds.x * self.scale, self.bounds.y * self.scale, self.bounds.width * self.scale, self.bounds.height * self.scale)
    }
}

/// 물리 px 점 (x, y)가 속한 모니터를 찾는다. 어느 모니터에도 없으면 가장 가까운 모니터이다.
#[cfg(any(target_os = "windows", test))]
fn monitor_at_physical(monitors: &[MonitorArea], x: f64, y: f64) -> Option<&MonitorArea> {
    let distance = |monitor: &MonitorArea| {
        let area = monitor.physical_bounds();
        let dx = (area.left() - x).max(x - area.right()).max(0.0);
        let dy = (area.top() - y).max(y - area.bottom()).max(0.0);
        dx.hypot(dy)
    };
    monitors.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// OS가 주는 물리 px 전역 좌표 (x, y)를 시뮬레이션 좌표로 바꾼다. 점이 속한 모니터의 배율로 나눈다.
/// 모니터가 없으면 그대로 돌려준다.
#[cfg(any(target_os = "windows", test))]
pub fn physical_to_logical(monitors: &[MonitorArea], x: f64, y: f64) -> (f64, f64) {
    let scale = monitor_at_physical(monitors, x, y).map_or(1.0, |monitor| monitor.scale);
    (x / scale, y / scale)
}

/// OS가 주는 물리 px 사각형(창 테두리 등)을 시뮬레이션 좌표로 바꾼다.
/// 펫이 서는 윗변 가운데가 속한 모니터의 배율을 쓴다. 배율이 다른 모니터에 걸친 창은 그 모니터 기준으로 맞춘다.
#[cfg(any(target_os = "windows", test))]
pub fn physical_rect_to_logical(monitors: &[MonitorArea], rect: &Rect) -> Rect {
    let top_center = (rect.x + rect.width / 2.0, rect.y);
    let scale = monitor_at_physical(monitors, top_center.0, top_center.1).map_or(1.0, |monitor| monitor.scale);
    Rect::new(rect.x / scale, rect.y / scale, rect.width / scale, rect.height / scale)
}

/// 발판 식별자. 창 발판은 창 ID로, 바닥 발판은 모니터 인덱스로 구분한다. Dock은 하나뿐이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceKey {
    Window(u64),
    Ground(usize),
    Dock,
}

/// 펫이 설 수 있는 수평 발판.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub key: SurfaceKey,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 왼쪽은 배율 2인 4K 모니터, 오른쪽은 배율 1인 FHD 모니터. 물리 px로 나란히 붙어 있다.
    fn mixed_monitors() -> Vec<MonitorArea> {
        vec![
            MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0), work: Rect::new(0.0, 0.0, 1920.0, 1040.0), scale: 2.0 },
            MonitorArea { index: 1, bounds: Rect::new(3840.0, 0.0, 1920.0, 1080.0), work: Rect::new(3840.0, 0.0, 1920.0, 1040.0), scale: 1.0 },
        ]
    }

    #[test]
    fn physical_bounds_undo_the_scale() {
        let monitors = mixed_monitors();
        assert_eq!(monitors[0].physical_bounds(), Rect::new(0.0, 0.0, 3840.0, 2160.0));
        assert_eq!(monitors[1].physical_bounds(), Rect::new(3840.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn points_use_the_scale_of_their_own_monitor() {
        let monitors = mixed_monitors();
        assert_eq!(physical_to_logical(&monitors, 1000.0, 500.0), (500.0, 250.0));
        assert_eq!(physical_to_logical(&monitors, 4000.0, 500.0), (4000.0, 500.0));
        // 모니터 밖(아래)은 가장 가까운 모니터를 따른다.
        assert_eq!(physical_to_logical(&monitors, 4000.0, 1200.0), (4000.0, 1200.0));
        assert_eq!(physical_to_logical(&[], 10.0, 20.0), (10.0, 20.0));
    }

    #[test]
    fn rects_use_the_monitor_under_their_top_edge() {
        let monitors = mixed_monitors();
        let window = Rect::new(200.0, 400.0, 1000.0, 600.0);
        assert_eq!(physical_rect_to_logical(&monitors, &window), Rect::new(100.0, 200.0, 500.0, 300.0));
        // 윗변 가운데가 오른쪽 모니터에 있으면 오른쪽 배율을 쓴다.
        let straddling = Rect::new(3700.0, 100.0, 600.0, 300.0);
        assert_eq!(physical_rect_to_logical(&monitors, &straddling), straddling);
    }
}
