//! 서식지 도메인. 발판/펫 도메인을 묶어 루프를 돌리고, 모니터별 오버레이 창과 트레이를 관리한다.

pub mod adapter;
pub mod controller;
pub mod model;
pub mod service;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use rand::Rng;
use tauri::{AppHandle, Manager};

use crate::core::ticker::{self, Ticker};
use crate::pet::model::config::SimConfig;
use crate::pet::service::colony_service::Colony;
use crate::world::adapter::{create_dock_source, create_window_source, monitor_source};
use crate::world::model::config::WorldConfig;
use adapter::channel_sink::ChannelSink;
use adapter::{create_pointer_source, TalkPort};
use adapter::overlay_window::{OverlayDisplay, WindowOverlayInput};
use controller::tray::TrayActions;
use model::config::HabitatConfig;
use service::runner::{Runner, RunnerPorts};

/// 루프 스레드와 트레이, 설정 창이 함께 쓰는 상태.
pub struct HabitatState {
    colony: Mutex<Colony>,
    /// 발판 디버그 표시 여부.
    pub show_surfaces: AtomicBool,
}

impl HabitatState {
    pub fn new(colony: Colony) -> Self {
        Self { colony: Mutex::new(colony), show_surfaces: AtomicBool::new(false) }
    }

    /// 무리에 대한 잠금을 얻는다. 다른 스레드가 패닉으로 잠금을 오염시켜도 상태를 계속 사용한다.
    pub fn colony(&self) -> MutexGuard<'_, Colony> {
        match self.colony.lock()
        {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// 앱 수명 동안 루프 스레드를 유지하기 위한 관리 상태. drop되면 루프가 멈춘다.
struct HabitatLoop(#[allow(dead_code)] Ticker);

/// 서식지를 시작한다. 모니터마다 오버레이를 띄우고, 트레이를 설치하고, 시뮬레이션 루프를 돌린다.
/// 모니터 구성은 루프가 계속 지켜보다가 바뀌면 오버레이와 펫을 새 구성에 맞춘다(service/runner.rs).
/// 상태는 Arc<HabitatState>로 등록해 설정 창이 바꾼 수치를 적용할 수 있게 한다.
pub fn start(app: &AppHandle, config: SimConfig, actions: TrayActions, talk: Box<dyn TalkPort>) -> tauri::Result<()> {
    let monitors = monitor_source::read_monitors(app)?;
    if monitors.is_empty()
    {
        log::error!("모니터를 찾지 못해 서식지를 시작하지 않는다.");
        return Ok(());
    }
    for monitor in &monitors
    {
        log::info!("모니터 {}: bounds={:?} work={:?}", monitor.index, monitor.bounds, monitor.work);
    }

    let mut habitat_config = HabitatConfig::default();
    // 두 번 누르기는 OS에 설정된 더블클릭 간격으로 판별한다. 읽을 수 없으면 기본값을 쓴다.
    if let Some(interval) = adapter::double_click_interval()
    {
        habitat_config.double_click_time = interval;
    }
    log::info!("더블클릭 간격: {:?}", habitat_config.double_click_time);
    // 처음 펫들은 루프가 발판을 읽은 뒤 데려온다(runner.rs).
    let mut colony = Colony::new(config, monitors.clone(), rand::thread_rng().gen());
    let family_file = crate::settings::adapter::settings_file::SettingsFileStore::new(app.path().app_config_dir()?.join("family.json"));
    let (family_store, family) = crate::settings::adapter::family_file::FamilyStore::load(family_file);
    colony.set_family(family);
    app.manage(family_store);
    let state = Arc::new(HabitatState::new(colony));
    app.manage(state.clone());

    let sink = Arc::new(ChannelSink::default());
    app.manage(sink.clone());

    let display = OverlayDisplay::new(app, sink.clone());
    let overlays = display.open(&monitors)?;
    let population = controller::tray::install(app, state.clone(), actions)?;
    controller::pet_menu::install(app, state.clone());

    let ports = RunnerPorts {
        windows: create_window_source(&monitors),
        dock: create_dock_source(),
        pointer: create_pointer_source(&monitors),
        sink,
        input: Box::new(WindowOverlayInput::new(app)),
        population: Box::new(population),
        talk,
        display: Box::new(display),
    };
    let mut runner = Runner::new(state, ports, overlays, WorldConfig::default(), &habitat_config);
    let ticker = ticker::spawn("habitat-loop", habitat_config.tick_interval, habitat_config.max_step, move |dt| runner.on_tick(dt))?;
    app.manage(HabitatLoop(ticker));
    log::info!("서식지를 시작했다. 오버레이 {}개", monitors.len());
    Ok(())
}
