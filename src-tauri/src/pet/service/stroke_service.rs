//! 커서가 펫의 머리 위를 왔다 갔다 하는 몸짓(쓰다듬기)을 알아본다.

use crate::pet::model::config::SimConfig;

/// 커서가 이보다 적게 움직이면 멈춰 있는 것으로 본다(point).
const STILL_DISTANCE: f64 = 0.5;

/// 한 축(가로 또는 세로)의 왕복 기록.
#[derive(Debug, Clone, Copy, Default)]
struct Axis {
    /// 지금 움직이는 방향(-1, 0, 1).
    direction: f64,
    /// 지금 방향으로 움직인 거리.
    travel: f64,
    /// min_travel 넘게 움직였다가 방향을 바꾼 횟수.
    turns: u32,
}

impl Axis {
    fn track(&mut self, delta: f64, min_travel: f64) {
        if delta == 0.0
        {
            return;
        }
        let direction = delta.signum();
        if direction == self.direction
        {
            self.travel += delta.abs();
            return;
        }
        if self.direction != 0.0 && self.travel >= min_travel
        {
            self.turns += 1;
        }
        self.direction = direction;
        self.travel = delta.abs();
    }
}

/// 한 펫의 머리 위에서 커서가 움직인 기록.
#[derive(Debug, Clone, Copy)]
struct Stroke {
    id: u64,
    last: (f64, f64),
    x: Axis,
    y: Axis,
    /// 커서가 마지막으로 움직인 뒤 지난 시간(초).
    still: f64,
}

impl Stroke {
    fn new(id: u64, x: f64, y: f64) -> Self {
        Self { id, last: (x, y), x: Axis::default(), y: Axis::default(), still: 0.0 }
    }

    fn turns(&self) -> u32 {
        self.x.turns.max(self.y.turns)
    }
}

/// 커서가 한 펫의 머리 위에서 왔다 갔다 하는지 판별한다. 가로든 세로든 한 방향으로 왕복하면 된다.
#[derive(Debug, Default)]
pub struct StrokeTracker {
    stroke: Option<Stroke>,
}

impl StrokeTracker {
    /// 이번 틱에 커서가 머리 위에 있는 펫의 ID와 커서 위치를 알린다(없으면 None).
    /// stroke_turns번 넘게 왕복했고 아직 stroke_pause 넘게 멈추지 않았으면 쓰다듬는 중으로 보고 그 펫의 ID를 반환한다.
    /// 머리를 벗어나거나 다른 펫으로 옮기거나 오래 멈추면 처음부터 다시 센다.
    pub fn update(&mut self, target: Option<(u64, f64, f64)>, dt: f64, config: &SimConfig) -> Option<u64> {
        let Some((id, x, y)) = target else {
            self.stroke = None;
            return None;
        };
        let mut stroke = match self.stroke
        {
            Some(stroke) if stroke.id == id => stroke,
            _ => Stroke::new(id, x, y),
        };
        let (dx, dy) = (x - stroke.last.0, y - stroke.last.1);
        if dx.hypot(dy) > STILL_DISTANCE
        {
            stroke.still = 0.0;
        }
        else
        {
            stroke.still += dt;
        }
        if stroke.still > config.stroke_pause
        {
            stroke = Stroke::new(id, x, y);
        }
        stroke.x.track(dx, config.stroke_min_travel);
        stroke.y.track(dy, config.stroke_min_travel);
        stroke.last = (x, y);
        self.stroke = Some(stroke);
        (stroke.turns() >= config.stroke_turns).then_some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    /// 펫 1의 머리 위에서 커서를 points 순서대로 한 틱씩 옮기고, 마지막 결과를 반환한다.
    fn trace(tracker: &mut StrokeTracker, points: &[(f64, f64)]) -> Option<u64> {
        let config = SimConfig::default();
        let mut result = None;
        for &(x, y) in points
        {
            result = tracker.update(Some((1, x, y)), DT, &config);
        }
        result
    }

    /// x 사이를 step 간격으로 한 번 지나가는 커서 경로.
    fn sweep(from: f64, to: f64, step: f64) -> Vec<(f64, f64)> {
        let count = ((to - from).abs() / step).round() as usize;
        (0..=count).map(|index| (from + (to - from).signum() * step * index as f64, 100.0)).collect()
    }

    #[test]
    fn going_back_and_forth_over_the_head_is_stroking() {
        let mut tracker = StrokeTracker::default();
        assert_eq!(trace(&mut tracker, &sweep(0.0, 20.0, 2.0)), None);
        assert_eq!(trace(&mut tracker, &sweep(20.0, 0.0, 2.0)), None);
        // 두 번째로 방향을 바꾸는 순간부터 쓰다듬기다.
        assert_eq!(trace(&mut tracker, &sweep(0.0, 4.0, 2.0)), Some(1));
    }

    #[test]
    fn up_and_down_strokes_count_too() {
        let mut tracker = StrokeTracker::default();
        let path: Vec<(f64, f64)> = [0.0, 10.0, 20.0, 10.0, 0.0, 10.0].iter().map(|&y| (50.0, y)).collect();
        assert_eq!(trace(&mut tracker, &path), Some(1));
    }

    #[test]
    fn resting_or_passing_once_is_not_stroking() {
        let mut tracker = StrokeTracker::default();
        assert_eq!(trace(&mut tracker, &vec![(10.0, 100.0); 120]), None);
        assert_eq!(trace(&mut tracker, &sweep(0.0, 60.0, 3.0)), None);
    }

    #[test]
    fn tiny_jiggles_are_not_strokes() {
        let mut tracker = StrokeTracker::default();
        let path: Vec<(f64, f64)> = (0..60).map(|tick| (10.0 + (tick % 2) as f64 * 2.0, 100.0)).collect();
        assert_eq!(trace(&mut tracker, &path), None);
    }

    #[test]
    fn stopping_or_leaving_the_head_starts_the_count_over() {
        let config = SimConfig::default();
        let mut tracker = StrokeTracker::default();
        let mut path = sweep(0.0, 20.0, 2.0);
        path.extend(sweep(20.0, 0.0, 2.0));
        path.extend(sweep(0.0, 4.0, 2.0));
        assert_eq!(trace(&mut tracker, &path), Some(1));

        let pause = vec![(4.0, 100.0); (config.stroke_pause / DT).ceil() as usize + 2];
        assert_eq!(trace(&mut tracker, &pause), None);
        assert_eq!(trace(&mut tracker, &sweep(4.0, 10.0, 2.0)), None);

        assert_eq!(trace(&mut tracker, &path), Some(1));
        assert_eq!(tracker.update(None, DT, &config), None);
        assert_eq!(trace(&mut tracker, &sweep(0.0, 4.0, 2.0)), None);
    }
}
