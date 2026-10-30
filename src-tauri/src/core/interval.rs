//! 루프 안에서 일정 주기마다 작업 시점을 알려주는 타이머.

use std::time::Duration;

pub struct Interval {
    period: f64,
    elapsed: f64,
}

impl Interval {
    /// 첫 호출에서 바로 신호를 주도록 경과 시간을 주기만큼 채워 둔다.
    pub fn new(period: Duration) -> Self {
        let period = period.as_secs_f64();
        Self { period, elapsed: period }
    }

    /// 시간을 dt초만큼 진행하고, 주기가 지났으면 true를 반환한다.
    pub fn advance(&mut self, dt: f64) -> bool {
        self.elapsed += dt;
        if self.elapsed >= self.period
        {
            self.elapsed = 0.0;
            true
        }
        else
        {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_immediately_then_once_per_period() {
        let mut interval = Interval::new(Duration::from_millis(100));
        assert!(interval.advance(0.016));
        assert!(!interval.advance(0.05));
        assert!(interval.advance(0.05));
    }
}
