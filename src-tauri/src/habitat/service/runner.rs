//! 서식지 메인 루프 한 틱의 처리. 창 목록 갱신, 시뮬레이션 진행, 스냅샷 배포를 담당한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::habitat::adapter::SnapshotSink;
use crate::habitat::model::config::HabitatConfig;
use crate::habitat::model::dto::{OverlayBinding, OverlaySnapshot};
use crate::habitat::service::snapshot_service;
use crate::habitat::HabitatState;
use crate::world::adapter::WindowSource;
use crate::world::model::config::WorldConfig;
use crate::world::service::surface_service;

pub struct Runner {
    state: Arc<HabitatState>,
    source: Box<dyn WindowSource>,
    sink: Arc<dyn SnapshotSink>,
    overlays: Vec<OverlayBinding>,
    world_config: WorldConfig,
    poll_interval: f64,
    since_poll: f64,
}

impl Runner {
    pub fn new(state: Arc<HabitatState>, source: Box<dyn WindowSource>, sink: Arc<dyn SnapshotSink>, overlays: Vec<OverlayBinding>, world_config: WorldConfig, config: &HabitatConfig) -> Self {
        let poll_interval = config.window_poll_interval.as_secs_f64();
        // 첫 틱에서 바로 창 목록을 읽도록 경과 시간을 주기만큼 채워 둔다.
        Self { state, source, sink, overlays, world_config, poll_interval, since_poll: poll_interval }
    }

    pub fn on_tick(&mut self, dt: f64) {
        self.since_poll += dt;
        // 창 목록 조회는 OS 호출이므로 무리 잠금 밖에서 수행한다.
        let windows = if self.since_poll >= self.poll_interval
        {
            self.since_poll = 0.0;
            Some(self.source.visible_windows())
        }
        else
        {
            None
        };

        let show_surfaces = self.state.show_surfaces.load(Ordering::Relaxed);
        let snapshots: Vec<(String, OverlaySnapshot)> = {
            let mut colony = self.state.colony();
            if let Some(windows) = windows
            {
                let surfaces = surface_service::build_surfaces(&windows, colony.monitors(), &self.world_config);
                colony.set_surfaces(surfaces);
            }
            colony.tick(dt);
            self.overlays
                .iter()
                .map(|overlay| {
                    let snapshot = snapshot_service::build(colony.rabbits(), colony.surfaces(), &overlay.monitor, colony.config(), show_surfaces);
                    (overlay.label.clone(), snapshot)
                })
                .collect()
        };

        for (label, snapshot) in snapshots
        {
            self.sink.publish(&label, snapshot);
        }
    }
}
