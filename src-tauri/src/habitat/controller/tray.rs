//! 트레이 아이콘과 메뉴. 창이 없는 앱이므로 데려오기/번식/표시 설정/종료는 모두 여기서 한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::AppHandle;

use crate::habitat::HabitatState;

const TRAY_ID: &str = "main-tray";
/// 메뉴와 로그에 쓰는 동물 이름. 그림 에셋(public/sprites)을 다른 동물로 바꾸면 함께 바꾼다.
const PET_NAME: &str = "강아지";
const MENU_ADOPT: &str = "adopt";
const MENU_BREED: &str = "breed";
const MENU_SURFACES: &str = "surfaces";
const MENU_LOG: &str = "log";
const MENU_QUIT: &str = "quit";

/// 트레이 아이콘을 설치한다.
pub fn install(app: &AppHandle, state: Arc<HabitatState>, open_log_viewer: fn(&AppHandle)) -> tauri::Result<()> {
    let adopt = MenuItem::with_id(app, MENU_ADOPT, format!("{} 데려오기", PET_NAME), true, None::<&str>)?;
    let breed = MenuItem::with_id(app, MENU_BREED, format!("{} 번식시키기", PET_NAME), true, None::<&str>)?;
    let surfaces = CheckMenuItem::with_id(app, MENU_SURFACES, "발판 표시", true, state.show_surfaces.load(Ordering::Relaxed), None::<&str>)?;
    let log_viewer = MenuItem::with_id(app, MENU_LOG, "로그 뷰어", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&adopt, &breed, &surfaces, &log_viewer, &separator, &quit])?;

    // 툴팁은 tauri.conf.json의 productName을 쓴다. 프로젝트 이름을 바꿔도 따라간다.
    let mut builder = TrayIconBuilder::with_id(TRAY_ID).tooltip(&app.package_info().name).menu(&menu).show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon()
    {
        builder = builder.icon(icon.clone());
    }
    let surfaces_item = surfaces.clone();
    builder
        .on_menu_event(move |app, event| {
            handle_menu(app, &event, &state, &surfaces_item, open_log_viewer);
        })
        .build(app)?;
    Ok(())
}

fn handle_menu(app: &AppHandle, event: &MenuEvent, state: &HabitatState, surfaces_item: &CheckMenuItem<tauri::Wry>, open_log_viewer: fn(&AppHandle)) {
    match event.id().as_ref()
    {
        MENU_ADOPT => match state.colony().adopt()
        {
            Some(id) => log::info!("{} {} 를 데려왔다.", PET_NAME, id),
            None => log::warn!("모니터가 없어 {}를 데려오지 못했다.", PET_NAME),
        },
        MENU_BREED => match state.colony().breed()
        {
            Ok(id) => log::info!("{} {} 가 태어났다.", PET_NAME, id),
            Err(error) => log::warn!("번식하지 못했다: {}", error),
        },
        MENU_SURFACES =>
        {
            // 체크 상태는 메뉴가 스스로 토글하므로 현재 값을 읽어 반영한다.
            let checked = surfaces_item.is_checked().unwrap_or(false);
            state.show_surfaces.store(checked, Ordering::Relaxed);
        }
        MENU_LOG => open_log_viewer(app),
        MENU_QUIT => app.exit(0),
        _ => {}
    }
}
