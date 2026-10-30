//! 서식지 메인 루프 한 틱의 처리. 창 목록/Dock 갱신, 시뮬레이션 진행, 스냅샷 배포를 담당한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::core::interval::Interval;
use crate::habitat::adapter::SnapshotSink;
use crate::habitat::model::config::HabitatConfig;
use crate::habitat::model::dto::{OverlayBinding, OverlaySnapshot};
use crate::habitat::service::snapshot_service;
use crate::habitat::HabitatState;
use crate::utils::geometry::Rect;
use crate::world::adapter::{DockSource, WindowSource};
use crate::world::model::config::WorldConfig;
use crate::world::service::surface_service;

/// 루프가 사용하는 OS/프레임워크 입출력 모음.
pub struct RunnerPorts {
    pub windows: Box<dyn WindowSource>,
    pub dock: Box<dyn DockSource>,
    pub sink: Arc<dyn SnapshotSink>,
}

pub struct Runner {
    state: Arc<HabitatState>,
    ports: RunnerPorts,
    overlays: Vec<OverlayBinding>,
    world_config: WorldConfig,
    window_poll: Interval,
    dock_poll: Interval,
    /// 마지막으로 읽은 Dock 영역. 창 목록보다 드물게 읽으므로 보관해 두고 발판 계산에 쓴다.
    dock: Option<Rect>,
}

impl Runner {
    pub fn new(state: Arc<HabitatState>, ports: RunnerPorts, overlays: Vec<OverlayBinding>, world_config: WorldConfig, config: &HabitatConfig) -> Self {
        Self {
            state,
            ports,
            overlays,
            world_config,
            window_poll: Interval::new(config.window_poll_interval),
            dock_poll: Interval::new(config.dock_poll_interval),
            dock: None,
        }
    }

    pub fn on_tick(&mut self, dt: f64) {
        // 창 목록과 Dock 조회는 OS 호출이므로 무리 잠금 밖에서 수행한다.
        if self.dock_poll.advance(dt)
        {
            self.dock = self.ports.dock.dock_frame();
        }
        let windows = if self.window_poll.advance(dt)
        {
            Some(self.ports.windows.visible_windows())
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
                let surfaces = surface_service::build_surfaces(&windows, colony.monitors(), self.dock.as_ref(), &self.world_config);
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
            self.ports.sink.publish(&label, snapshot);
        }
    }
}
