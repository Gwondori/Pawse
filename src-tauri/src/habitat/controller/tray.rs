//! 트레이 아이콘과 메뉴. 창이 없는 앱이므로 데려오기/돌려보내기/표시 설정/설정 창/종료는 모두 여기서 한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Wry};

use crate::habitat::adapter::PopulationListener;
use crate::habitat::HabitatState;

const TRAY_ID: &str = "main-tray";
/// 메뉴와 로그에 쓰는 동물 이름. 그림 에셋(public/sprites)을 다른 동물로 바꾸면 함께 바꾼다.
const PET_NAME: &str = "토끼";
const MENU_ADOPT: &str = "adopt";
const MENU_SEND_AWAY: &str = "send-away";
const MENU_SURFACES: &str = "surfaces";
const MENU_SETTINGS: &str = "settings";
const MENU_LOG: &str = "log";
const MENU_QUIT: &str = "quit";

/// 트레이 메뉴가 여는 창. 창은 다른 도메인이 관리하므로 여는 함수만 받는다.
#[derive(Clone, Copy)]
pub struct TrayActions {
    pub open_settings: fn(&AppHandle),
    pub open_log_viewer: fn(&AppHandle),
}

/// 트레이의 돌려보내기 항목을 펫 수에 맞춰 켜고 끈다. 마지막 한 마리는 돌려보내지 않는다.
pub struct TrayPopulation {
    send_away: MenuItem<Wry>,
}

impl PopulationListener for TrayPopulation {
    fn population_changed(&self, present: usize) {
        if let Err(error) = self.send_away.set_enabled(present > 1)
        {
            log::warn!("트레이 돌려보내기 항목을 바꾸지 못했다: {}", error);
        }
    }
}

/// 트레이 아이콘을 설치한다. 펫 수에 따라 메뉴를 바꾸는 데 쓰는 TrayPopulation을 반환한다.
pub fn install(app: &AppHandle, state: Arc<HabitatState>, actions: TrayActions) -> tauri::Result<TrayPopulation> {
    let adopt = MenuItem::with_id(app, MENU_ADOPT, format!("{} 데려오기", PET_NAME), true, None::<&str>)?;
    // 펫 수를 알기 전에는 꺼 둔다. 루프의 첫 틱이 펫 수를 알려 준다.
    let send_away = MenuItem::with_id(app, MENU_SEND_AWAY, format!("{} 한 마리 돌려보내기", PET_NAME), false, None::<&str>)?;
    let surfaces = CheckMenuItem::with_id(app, MENU_SURFACES, "발판 표시", true, state.show_surfaces.load(Ordering::Relaxed), None::<&str>)?;
    let settings = MenuItem::with_id(app, MENU_SETTINGS, "설정", true, None::<&str>)?;
    let log_viewer = MenuItem::with_id(app, MENU_LOG, "로그 뷰어", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&adopt, &send_away, &surfaces, &settings, &log_viewer, &separator, &quit])?;

    // 툴팁은 tauri.conf.json의 productName을 쓴다. 프로젝트 이름을 바꿔도 따라간다.
    let mut builder = TrayIconBuilder::with_id(TRAY_ID).tooltip(&app.package_info().name).menu(&menu).show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon()
    {
        builder = builder.icon(icon.clone());
    }
    let surfaces_item = surfaces.clone();
    builder
        .on_menu_event(move |app, event| {
            handle_menu(app, &event, &state, &surfaces_item, actions);
        })
        .build(app)?;
    Ok(TrayPopulation { send_away })
}

fn handle_menu(app: &AppHandle, event: &MenuEvent, state: &HabitatState, surfaces_item: &CheckMenuItem<tauri::Wry>, actions: TrayActions) {
    match event.id().as_ref()
    {
        MENU_ADOPT => match state.colony().adopt()
        {
            Some(id) => log::info!("{} {} 를 데려왔다.", PET_NAME, id),
            None => log::warn!("모니터가 없어 {}를 데려오지 못했다.", PET_NAME),
        },
        // 가장 늦게 온 펫을 돌려보낸다. 펫 메뉴(pet_menu.rs)와 달리 고를 수 없으므로 정해진 순서를 쓴다.
        MENU_SEND_AWAY => match state.colony().send_away_newest()
        {
            Some(id) => log::info!("{} {} 를 돌려보낸다.", PET_NAME, id),
            None => log::info!("마지막 {}라 돌려보내지 않았다.", PET_NAME),
        },
        MENU_SURFACES =>
        {
            // 체크 상태는 메뉴가 스스로 토글하므로 현재 값을 읽어 반영한다.
            let checked = surfaces_item.is_checked().unwrap_or(false);
            state.show_surfaces.store(checked, Ordering::Relaxed);
        }
        MENU_SETTINGS => (actions.open_settings)(app),
        MENU_LOG => (actions.open_log_viewer)(app),
        MENU_QUIT => app.exit(0),
        _ => {}
    }
}
