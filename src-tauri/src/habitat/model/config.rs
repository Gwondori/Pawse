//! 서식지 루프 설정.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HabitatConfig {
    /// 시뮬레이션 진행 및 스냅샷 전송 주기.
    pub tick_interval: Duration,
    /// 창 목록을 다시 읽는 주기. 짧을수록 창을 끌 때 펫이 매끄럽게 따라오지만 CPU를 더 쓴다.
    pub window_poll_interval: Duration,
    /// Dock 영역을 다시 읽는 주기. 앱이 열리거나 닫혀 아이콘 수가 바뀌면 Dock 너비가 달라진다.
    pub dock_poll_interval: Duration,
    /// 한 번에 진행할 수 있는 최대 시간. 절전 복귀 후 펫이 순간 이동하지 않도록 제한한다.
    pub max_step: Duration,
    /// 펫을 누른 뒤 커서가 이 거리(point)보다 멀리 움직이면 끌기로 보고 펫을 잡는다.
    pub click_distance: f64,
    /// 펫을 이 시간보다 오래 누르고 있으면 끌기로 보고 펫을 잡는다. 그 전에 떼면 클릭(찔림)이다.
    pub click_time: Duration,
}

impl Default for HabitatConfig {
    fn default() -> Self {
        Self {
            tick_interval: Duration::from_millis(16),
            window_poll_interval: Duration::from_millis(33),
            dock_poll_interval: Duration::from_millis(500),
            max_step: Duration::from_millis(100),
            click_distance: 4.0,
            click_time: Duration::from_millis(250),
        }
    }
}
