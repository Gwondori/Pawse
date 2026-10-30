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
    /// 바닥을 작업 영역 대신 화면 아랫변에 둘지 여부.
    /// macOS Dock은 화면 너비 일부만 차지하는데 작업 영역은 Dock 높이만큼 전체 너비가 줄어들므로,
    /// macOS에서는 화면 아랫변을 바닥으로 쓰고 Dock은 별도 발판으로 둔다.
    pub ground_at_screen_bottom: bool,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self { min_window_width: 80.0, min_window_height: 40.0, min_span_width: 32.0, ground_at_screen_bottom: cfg!(target_os = "macos") }
    }
}
