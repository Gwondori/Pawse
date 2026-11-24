//! 서식지 메인 루프 한 틱의 처리. 창 목록/Dock 갱신, 포인터 입력, 시뮬레이션 진행, 스냅샷 배포를 담당한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::core::interval::Interval;
use crate::habitat::adapter::{OverlayInput, PointerSource, PopulationListener, SnapshotSink};
use crate::habitat::model::config::HabitatConfig;
use crate::habitat::model::dto::{OverlayBinding, OverlaySnapshot, PopulationView};
use crate::habitat::model::input::PointerState;
use crate::habitat::service::pointer_service::{self, PointerTracker};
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
    pub pointer: Box<dyn PointerSource>,
    pub sink: Arc<dyn SnapshotSink>,
    pub input: Box<dyn OverlayInput>,
    pub population: Box<dyn PopulationListener>,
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
    tracker: PointerTracker,
    /// 지금 마우스 입력을 받고 있는 오버레이 label. 바뀔 때만 창 설정을 바꾼다.
    interactive: Option<String>,
    /// 마지막으로 알린 트레이 목록(펫과 식구). 이름·개체·식구가 바뀔 때만 알린다. 처음 틱에는 늘 알린다.
    menu: Option<PopulationView>,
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
            tracker: PointerTracker::new(config),
            interactive: None,
            menu: None,
        }
    }

    pub fn on_tick(&mut self, dt: f64) {
        // 창 목록, Dock, 포인터 조회는 OS 호출이므로 무리 잠금 밖에서 수행한다.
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
        let pointer = self.ports.pointer.read();

        let show_surfaces = self.state.show_surfaces.load(Ordering::Relaxed);
        let (snapshots, hovering, menu): (Vec<(String, OverlaySnapshot)>, bool, PopulationView) = {
            let mut colony = self.state.colony();
            if let Some(windows) = windows
            {
                let surfaces = surface_service::build_surfaces(&windows, colony.monitors(), self.dock.as_ref(), &self.world_config);
                colony.set_surfaces(surfaces);
            }
            // 처음 펫들은 발판(바닥, Dock)을 안 뒤에 데려와야 화면 아래쪽 발판 위에 나타난다.
            if !colony.surfaces().is_empty()
            {
                colony.populate_if_empty();
            }
            let hovering = self.tracker.update(&mut colony, pointer, dt);
            colony.tick(dt);
            let snapshots = self
                .overlays
                .iter()
                .map(|overlay| {
                    let mut snapshot = snapshot_service::build(colony.pets(), colony.surfaces(), &overlay.monitor, colony.config(), show_surfaces);
                    let hovered = colony.pet_under_cursor();
                    for pet in &mut snapshot.pets
                    {
                        pet.name = colony.pet_name(pet.id).map(str::to_string);
                        pet.name_visible = hovered == Some(pet.id) || pet.pose == crate::habitat::model::dto::Pose::Petted;
                    }
                    (overlay.label.clone(), snapshot)
                })
                .collect();
            (snapshots, hovering, PopulationView { pets: colony.menu_pets(), family: colony.menu_family() })
        };

        self.update_interactive(pointer.filter(|_| hovering));
        // 트레이 메뉴 갱신은 메인 스레드를 기다리므로 무리 잠금을 푼 뒤에 한다. 메인 스레드의 메뉴 처리도 무리 잠금을 쓴다.
        if self.menu.as_ref() != Some(&menu)
        {
            self.ports.population.population_changed(&menu);
            self.menu = Some(menu);
        }
        for (label, snapshot) in snapshots
        {
            self.ports.sink.publish(&label, snapshot);
        }
    }

    /// 커서 아래 오버레이만 마우스 입력을 받게 한다. hover가 None이면 모든 오버레이가 입력을 통과시킨다.
    fn update_interactive(&mut self, hover: Option<PointerState>) {
        let target = hover.and_then(|pointer| pointer_service::overlay_at(&self.overlays, pointer.x, pointer.y)).map(|overlay| overlay.label.clone());
        if target == self.interactive
        {
            return;
        }
        if let Some(label) = &self.interactive
        {
            self.ports.input.set_interactive(label, false);
        }
        if let Some(label) = &target
        {
            self.ports.input.set_interactive(label, true);
        }
        self.interactive = target;
    }
}
