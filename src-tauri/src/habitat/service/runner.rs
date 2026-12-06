//! 서식지 메인 루프 한 틱의 처리. 모니터 구성과 창 목록/Dock 갱신, 포인터 입력, 시뮬레이션 진행, 스냅샷 배포를 담당한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::core::interval::Interval;
use crate::habitat::adapter::{DisplayPort, OverlayInput, PointerSource, PopulationListener, SnapshotSink, TalkPort};
use crate::habitat::model::config::HabitatConfig;
use crate::habitat::model::dto::{OverlayBinding, OverlaySnapshot, PopulationView};
use crate::habitat::model::input::PointerState;
use crate::habitat::service::display_service::LayoutWatcher;
use crate::habitat::service::pointer_service::{self, PointerTracker};
use crate::habitat::service::snapshot_service;
use crate::habitat::HabitatState;
use crate::utils::geometry::Rect;
use crate::world::adapter::{DockSource, WindowSource};
use crate::world::model::config::WorldConfig;
use crate::world::model::dto::MonitorArea;
use crate::world::service::{layout_service, surface_service};

/// 루프가 사용하는 OS/프레임워크 입출력 모음.
pub struct RunnerPorts {
    pub windows: Box<dyn WindowSource>,
    pub dock: Box<dyn DockSource>,
    pub pointer: Box<dyn PointerSource>,
    pub sink: Arc<dyn SnapshotSink>,
    pub input: Box<dyn OverlayInput>,
    pub population: Box<dyn PopulationListener>,
    pub talk: Box<dyn TalkPort>,
    pub display: Box<dyn DisplayPort>,
}

pub struct Runner {
    state: Arc<HabitatState>,
    ports: RunnerPorts,
    overlays: Vec<OverlayBinding>,
    world_config: WorldConfig,
    window_poll: Interval,
    dock_poll: Interval,
    monitor_poll: Interval,
    /// 읽은 모니터 구성이 지금 구성과 달라졌는지 지켜본다.
    layout: LayoutWatcher,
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
        let layout = LayoutWatcher::new(state.colony().monitors().to_vec(), config.monitor_settle_reads);
        Self {
            state,
            ports,
            overlays,
            world_config,
            window_poll: Interval::new(config.window_poll_interval),
            dock_poll: Interval::new(config.dock_poll_interval),
            monitor_poll: Interval::new(config.monitor_poll_interval),
            layout,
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
        // 모니터 구성은 메인 스레드가 읽어 준다. 맡겨 두고, 읽힌 것이 있으면 바뀌었는지 본다.
        if self.monitor_poll.advance(dt)
        {
            self.ports.display.request_monitors();
        }
        let layout = self.ports.display.take_monitors().and_then(|monitors| self.layout.observe(monitors));
        if let Some(monitors) = &layout
        {
            self.rearrange(monitors);
        }
        // 모니터 구성이 바뀐 틱에는 창 목록도 새 구성에서 바로 다시 읽어, 옮긴 펫과 발판이 같은 틱에 맞게 한다.
        let windows_due = self.window_poll.advance(dt);
        let windows = if windows_due || layout.is_some()
        {
            Some(self.ports.windows.visible_windows())
        }
        else
        {
            None
        };
        let pointer = self.ports.pointer.read();

        let talk_enabled = self.ports.talk.enabled();
        let show_surfaces = self.state.show_surfaces.load(Ordering::Relaxed);
        let (snapshots, hovering, menu): (Vec<(String, OverlaySnapshot)>, bool, PopulationView) = {
            let mut colony = self.state.colony();
            if let Some(monitors) = layout
            {
                let matches = layout_service::match_monitors(colony.monitors(), &monitors);
                colony.set_monitors(monitors, &matches);
            }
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
            let hovering = self.tracker.update(&mut colony, pointer, dt, talk_enabled);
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
        // 대화창을 여는 일은 무리 잠금을 쓰므로 잠금을 푼 뒤에 한다.
        if let Some(id) = self.tracker.take_talk_request()
        {
            self.ports.talk.open(id);
        }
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

    /// 바뀐 모니터 구성을 창 쪽(오버레이, 좌표 변환, Dock)에 반영한다. 무리의 펫과 발판은 이어지는 틱 처리에서 잠금 안에서 바꾼다.
    /// 오버레이를 만들고 닫는 일은 메인 스레드를 기다리므로 무리 잠금 밖에서 한다.
    fn rearrange(&mut self, monitors: &[MonitorArea]) {
        log::info!("모니터 구성이 바뀌었다. 모니터 {}개", monitors.len());
        for monitor in monitors
        {
            log::info!("모니터 {}: bounds={:?} work={:?}", monitor.index, monitor.bounds, monitor.work);
        }
        // 입력을 받던 오버레이는 닫히거나 다른 화면으로 옮겨질 수 있다. 통과로 되돌리고 다음 틱에 다시 정한다.
        if let Some(label) = self.interactive.take()
        {
            self.ports.input.set_interactive(&label, false);
        }
        self.ports.windows.set_monitors(monitors);
        self.ports.pointer.set_monitors(monitors);
        self.overlays = self.ports.display.arrange(monitors);
        self.dock = self.ports.dock.dock_frame();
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::pet::model::config::SimConfig;
    use crate::pet::service::colony_service::Colony;
    use crate::world::model::dto::{SurfaceKey, WindowInfo};

    /// 가짜 입출력이 불린 순서를 적어 두는 기록.
    type Record = Arc<Mutex<Vec<String>>>;

    fn note(record: &Record, line: String) {
        record.lock().unwrap().push(line);
    }

    struct FakeWindows(Record);

    impl WindowSource for FakeWindows {
        fn visible_windows(&mut self) -> Vec<WindowInfo> {
            Vec::new()
        }

        fn set_monitors(&mut self, monitors: &[MonitorArea]) {
            note(&self.0, format!("windows {}", monitors.len()));
        }
    }

    struct NoDock;

    impl DockSource for NoDock {
        fn dock_frame(&mut self) -> Option<Rect> {
            None
        }
    }

    struct FakePointer(Record);

    impl PointerSource for FakePointer {
        fn read(&mut self) -> Option<PointerState> {
            None
        }

        fn set_monitors(&mut self, monitors: &[MonitorArea]) {
            note(&self.0, format!("pointer {}", monitors.len()));
        }
    }

    struct FakeSink(Record);

    impl SnapshotSink for FakeSink {
        fn publish(&self, overlay: &str, _snapshot: OverlaySnapshot) {
            note(&self.0, format!("publish {}", overlay));
        }
    }

    struct NoInput;

    impl OverlayInput for NoInput {
        fn set_interactive(&self, _overlay: &str, _interactive: bool) {}
    }

    struct NoPopulation;

    impl PopulationListener for NoPopulation {
        fn population_changed(&self, _view: &PopulationView) {}
    }

    struct NoTalk;

    impl TalkPort for NoTalk {
        fn enabled(&self) -> bool {
            false
        }

        fn open(&self, _pet_id: u64) {}
    }

    /// 읽을 때마다 reads의 다음 구성을 돌려주는 가짜 화면. 다 쓰면 마지막 구성을 되풀이한다.
    struct FakeDisplay {
        reads: VecDeque<Vec<MonitorArea>>,
        ready: Option<Vec<MonitorArea>>,
        record: Record,
    }

    impl DisplayPort for FakeDisplay {
        fn request_monitors(&mut self) {
            self.ready = if self.reads.len() > 1 { self.reads.pop_front() } else { self.reads.front().cloned() };
        }

        fn take_monitors(&mut self) -> Option<Vec<MonitorArea>> {
            self.ready.take()
        }

        fn arrange(&mut self, monitors: &[MonitorArea]) -> Vec<OverlayBinding> {
            note(&self.record, format!("arrange {}", monitors.len()));
            monitors.iter().map(binding).collect()
        }
    }

    fn monitor(index: usize, x: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, 0.0, 1000.0, 800.0), work: Rect::new(x, 25.0, 1000.0, 700.0), scale: 1.0 }
    }

    fn binding(monitor: &MonitorArea) -> OverlayBinding {
        OverlayBinding { label: format!("overlay-{}", monitor.index), monitor: monitor.clone() }
    }

    /// 모니터 하나로 시작하고, 구성을 읽을 때마다 reads를 차례로 받는 루프.
    fn runner(reads: Vec<Vec<MonitorArea>>) -> (Runner, Arc<HabitatState>, Record) {
        let start = reads[0].clone();
        let record = Record::default();
        let state = Arc::new(HabitatState::new(Colony::new(SimConfig { initial_population: 1, ..SimConfig::default() }, start.clone(), 42)));
        let ports = RunnerPorts {
            windows: Box::new(FakeWindows(record.clone())),
            dock: Box::new(NoDock),
            pointer: Box::new(FakePointer(record.clone())),
            sink: Arc::new(FakeSink(record.clone())),
            input: Box::new(NoInput),
            population: Box::new(NoPopulation),
            talk: Box::new(NoTalk),
            display: Box::new(FakeDisplay { reads: reads.into(), ready: None, record: record.clone() }),
        };
        let config = HabitatConfig { monitor_poll_interval: Duration::from_millis(50), monitor_settle_reads: 2, ..HabitatConfig::default() };
        let overlays = start.iter().map(binding).collect();
        (Runner::new(state.clone(), ports, overlays, WorldConfig::default(), &config), state, record)
    }

    /// 한 틱을 돌리고 그 틱에 적힌 기록을 돌려준다.
    fn tick(runner: &mut Runner, record: &Record) -> Vec<String> {
        record.lock().unwrap().clear();
        runner.on_tick(0.05);
        record.lock().unwrap().clone()
    }

    #[test]
    fn a_monitor_that_is_plugged_in_gets_an_overlay_and_a_ground_once_the_layout_settles() {
        let one = vec![monitor(0, 0.0)];
        let two = vec![monitor(0, 0.0), monitor(1, 1000.0)];
        let (mut runner, state, record) = runner(vec![one.clone(), two.clone()]);

        // 구성이 그대로인 동안과, 바뀐 구성을 처음 읽은 틱에는 아무것도 바꾸지 않는다.
        assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0"]);
        assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0"]);
        assert_eq!(state.colony().monitors(), &one[..]);

        // 같은 구성이 한 번 더 읽히면 받아들인다. 좌표 변환과 오버레이를 먼저 맞추고 그 틱부터 새 화면에도 스냅샷을 보낸다.
        assert_eq!(tick(&mut runner, &record), vec!["windows 2", "pointer 2", "arrange 2", "publish overlay-0", "publish overlay-1"]);
        assert_eq!(state.colony().monitors(), &two[..]);
        assert!(state.colony().surfaces().iter().any(|surface| surface.key == SurfaceKey::Ground(1)));

        // 받아들인 구성은 다시 맞추지 않는다.
        assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0", "publish overlay-1"]);
    }

    #[test]
    fn a_monitor_that_is_unplugged_loses_its_overlay_and_its_ground() {
        let one = vec![monitor(0, 0.0)];
        let two = vec![monitor(0, 0.0), monitor(1, 1000.0)];
        let (mut runner, state, record) = runner(vec![two.clone(), one.clone()]);
        assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0", "publish overlay-1"]);
        assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0", "publish overlay-1"]);
        assert_eq!(tick(&mut runner, &record), vec!["windows 1", "pointer 1", "arrange 1", "publish overlay-0"]);
        assert_eq!(state.colony().monitors(), &one[..]);
        assert!(!state.colony().surfaces().iter().any(|surface| surface.key == SurfaceKey::Ground(1)));
    }

    /// 꽂는 순간 잠깐 다르게 읽혔다가 원래대로 돌아오는 구성은 따라가지 않는다.
    #[test]
    fn a_layout_that_flickers_is_not_followed() {
        let one = vec![monitor(0, 0.0)];
        let two = vec![monitor(0, 0.0), monitor(1, 1000.0)];
        let (mut runner, state, record) = runner(vec![one.clone(), two, one.clone()]);
        for _ in 0..5
        {
            assert_eq!(tick(&mut runner, &record), vec!["publish overlay-0"]);
        }
        assert_eq!(state.colony().monitors(), &one[..]);
    }
}
