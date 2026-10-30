//! 발판 계산 설정.

/// 발판 계산에 사용하는 임계값 모음.
#[derive(Debug, Clone)]
pub struct WorldConfig {
    /// 이보다 좁은 창은 발판으로 쓰지 않는다(point).
    pub min_window_width: f64,
    /// 이보다 낮은 창은 발판으로 쓰지 않는다(point).
    pub min_window_height: f64,
    /// 가림 처리 후 이보다 짧게 남은 구간은 버린다(point).
    pub min_span_width: f64,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self { min_window_width: 80.0, min_window_height: 40.0, min_span_width: 32.0 }
    }
}
