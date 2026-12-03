//! 기하 연산 유틸리티.
//!
//! 좌표계는 전역 point 단위이며 메인 디스플레이 좌상단이 원점, y는 아래 방향이다.

/// 축 정렬 사각형.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn left(&self) -> f64 {
        self.x
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn top(&self) -> f64 {
        self.y
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// y가 사각형의 세로 범위 [top, bottom) 안에 있는지 확인한다.
    pub fn contains_y(&self, y: f64) -> bool {
        self.top() <= y && y < self.bottom()
    }

    /// 점 (x, y)가 사각형 안에 있는지 확인한다. 왼쪽/위 변은 포함하고 오른쪽/아래 변은 제외한다.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.left() <= x && x < self.right() && self.contains_y(y)
    }

    /// 두 사각형이 겹치는 영역이 있는지 확인한다.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.left() < other.right() && other.left() < self.right() && self.top() < other.bottom() && other.top() < self.bottom()
    }

    /// 사각형의 가로 범위를 구간으로 반환한다.
    pub fn horizontal_span(&self) -> Span {
        Span::new(self.left(), self.right())
    }

    /// 점 (x, y)에서 사각형까지의 거리. 점이 사각형 안에 있으면 0이다.
    pub fn distance_to(&self, x: f64, y: f64) -> f64 {
        let dx = (self.left() - x).max(x - self.right()).max(0.0);
        let dy = (self.top() - y).max(y - self.bottom()).max(0.0);
        dx.hypot(dy)
    }
}

/// 수평 구간 [start, end].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    pub fn new(start: f64, end: f64) -> Self {
        Self { start, end }
    }

    pub fn width(&self) -> f64 {
        self.end - self.start
    }

    /// x가 구간 안에 있는지 확인한다. 양 끝점을 포함한다.
    pub fn contains(&self, x: f64) -> bool {
        self.start <= x && x <= self.end
    }

    /// 두 구간의 교집합을 반환한다. 겹치지 않으면 None이다.
    pub fn intersect(&self, other: &Span) -> Option<Span> {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);
        if start < end
        {
            Some(Span::new(start, end))
        }
        else
        {
            None
        }
    }

    /// x를 구간 범위 안으로 제한한다.
    pub fn clamp(&self, x: f64) -> f64 {
        x.clamp(self.start, self.end)
    }
}

/// 각 구간에서 cut 구간을 제거한 결과를 반환한다.
pub fn subtract_span(spans: &[Span], cut: &Span) -> Vec<Span> {
    let mut result = Vec::with_capacity(spans.len() + 1);
    for span in spans
    {
        if span.intersect(cut).is_none()
        {
            result.push(*span);
            continue;
        }
        if span.start < cut.start
        {
            result.push(Span::new(span.start, cut.start));
        }
        if cut.end < span.end
        {
            result.push(Span::new(cut.end, span.end));
        }
    }
    result
}

/// 각 구간을 mask 구간 집합과 교차시킨 결과를 반환한다.
pub fn intersect_spans(spans: &[Span], mask: &[Span]) -> Vec<Span> {
    let mut result = Vec::new();
    for span in spans
    {
        for area in mask
        {
            if let Some(overlap) = span.intersect(area)
            {
                result.push(overlap);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtract_splits_span_in_the_middle() {
        let result = subtract_span(&[Span::new(0.0, 100.0)], &Span::new(40.0, 60.0));
        assert_eq!(result, vec![Span::new(0.0, 40.0), Span::new(60.0, 100.0)]);
    }

    #[test]
    fn subtract_removes_fully_covered_span() {
        let result = subtract_span(&[Span::new(10.0, 20.0)], &Span::new(0.0, 30.0));
        assert!(result.is_empty());
    }

    #[test]
    fn subtract_keeps_disjoint_span() {
        let result = subtract_span(&[Span::new(0.0, 10.0)], &Span::new(20.0, 30.0));
        assert_eq!(result, vec![Span::new(0.0, 10.0)]);
    }

    #[test]
    fn subtract_trims_one_side() {
        let result = subtract_span(&[Span::new(0.0, 100.0)], &Span::new(80.0, 150.0));
        assert_eq!(result, vec![Span::new(0.0, 80.0)]);
    }

    #[test]
    fn intersect_spans_clips_to_mask() {
        let result = intersect_spans(&[Span::new(-50.0, 150.0)], &[Span::new(0.0, 100.0)]);
        assert_eq!(result, vec![Span::new(0.0, 100.0)]);
    }

    #[test]
    fn intersect_spans_crosses_two_monitors() {
        let mask = [Span::new(0.0, 100.0), Span::new(100.0, 200.0)];
        let result = intersect_spans(&[Span::new(50.0, 150.0)], &mask);
        assert_eq!(result, vec![Span::new(50.0, 100.0), Span::new(100.0, 150.0)]);
    }

    #[test]
    fn rect_contains_point_is_half_open() {
        let rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert!(rect.contains(10.0, 10.0));
        assert!(!rect.contains(30.0, 20.0));
        assert!(!rect.contains(20.0, 30.0));
    }

    #[test]
    fn rect_distance_is_zero_inside_and_grows_outside() {
        let rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert_eq!(rect.distance_to(15.0, 25.0), 0.0);
        assert_eq!(rect.distance_to(40.0, 15.0), 10.0);
        assert_eq!(rect.distance_to(15.0, 0.0), 10.0);
        assert_eq!(rect.distance_to(33.0, 34.0), 5.0);
    }

    #[test]
    fn rect_contains_y_is_half_open() {
        let rect = Rect::new(0.0, 10.0, 100.0, 20.0);
        assert!(rect.contains_y(10.0));
        assert!(!rect.contains_y(30.0));
    }
}
