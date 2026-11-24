//! 트레이 아이콘과 메뉴. 창이 없는 앱이므로 데려오기/돌려보내기/표시 설정/설정 창/종료는 모두 여기서 한다.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Wry};

use crate::habitat::adapter::PopulationListener;
use crate::habitat::model::dto::PopulationView;
use crate::habitat::HabitatState;
use crate::pet::model::species::Species;

const TRAY_ID: &str = "main-tray";
/// 종을 고르는 데려오기 하위 메뉴의 이름.
const MENU_ADOPT_LABEL: &str = "데려오기";
/// 데려오기 하위 메뉴 항목 ID 접두어. 뒤에 Species::ALL 안의 순서가 붙는다.
const MENU_ADOPT_PREFIX: &str = "adopt:";
/// 데려오기 하위 메뉴의 식구 항목 ID 접두어. 뒤에 식구 ID가 붙는다.
const MENU_CALL_PREFIX: &str = "call-member:";
const MENU_SEND_AWAY_PREFIX: &str = "tray-send-away:";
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

/// 펫과 식구가 바뀌면 데려오기의 식구 목록과 돌려보내기 목록을 갱신한다. 마지막 한 마리는 돌려보내지 않는다.
pub struct TrayPopulation {
    app: AppHandle,
    adopt: Submenu<Wry>,
    send_away: Submenu<Wry>,
}

impl PopulationListener for TrayPopulation {
    fn population_changed(&self, view: &PopulationView) {
        if let Err(error) = self.update_family(&view.family)
        {
            log::warn!("트레이 데려오기의 식구 항목을 바꾸지 못했다: {}", error);
        }
        if let Err(error) = self.update_send_away(&view.pets)
        {
            log::warn!("트레이 돌려보내기 항목을 바꾸지 못했다: {}", error);
        }
    }
}

/// 네이티브 메뉴의 &는 단축키 표식이다. 사용자가 적은 이름의 &가 그대로 보이도록 이스케이프한다.
fn menu_text(label: &str) -> String {
    label.replace('&', "&&")
}

impl TrayPopulation {
    /// 데려오기의 종 항목(새 손님)은 그대로 두고, 그 아래 구분선과 식구 항목만 다시 만든다. 화면에 있는 식구는 끈다.
    fn update_family(&self, family: &[(u64, String, bool)]) -> tauri::Result<()> {
        for item in self.adopt.items()?.iter().skip(Species::ALL.len())
        {
            self.adopt.remove(item)?;
        }
        if family.is_empty()
        {
            return Ok(());
        }
        self.adopt.append(&PredefinedMenuItem::separator(&self.app)?)?;
        for (id, label, away) in family
        {
            let item = MenuItem::with_id(&self.app, format!("{}{}", MENU_CALL_PREFIX, id), menu_text(label), *away, None::<&str>)?;
            self.adopt.append(&item)?;
        }
        Ok(())
    }

    fn update_send_away(&self, pets: &[(u64, String)]) -> tauri::Result<()> {
        for item in &self.send_away.items()?
        {
            self.send_away.remove(item)?;
        }
        for (id, label) in pets
        {
            let item = MenuItem::with_id(&self.app, format!("{}{}", MENU_SEND_AWAY_PREFIX, id), menu_text(label), pets.len() > 1, None::<&str>)?;
            self.send_away.append(&item)?;
        }
        self.send_away.set_enabled(pets.len() > 1)
    }
}

/// 트레이 아이콘을 설치한다. 펫 수에 따라 메뉴를 바꾸는 데 쓰는 TrayPopulation을 반환한다.
pub fn install(app: &AppHandle, state: Arc<HabitatState>, actions: TrayActions) -> tauri::Result<TrayPopulation> {
    // 데려오기 하위 메뉴에 종마다 새 손님 항목을 하나씩 둔다. 식구 항목은 루프의 첫 틱부터 그 아래에 붙는다.
    let species_items = Species::ALL
        .iter()
        .enumerate()
        .map(|(index, species)| MenuItem::with_id(app, format!("{}{}", MENU_ADOPT_PREFIX, index), species.name(), true, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let species_refs: Vec<&dyn IsMenuItem<Wry>> = species_items.iter().map(|item| item as &dyn IsMenuItem<Wry>).collect();
    let adopt = Submenu::with_items(app, MENU_ADOPT_LABEL, true, &species_refs)?;
    // 펫 수를 알기 전에는 꺼 둔다. 루프의 첫 틱이 펫 수를 알려 준다.
    let send_away = Submenu::new(app, "한 마리 돌려보내기", false)?;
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
    Ok(TrayPopulation { app: app.clone(), adopt, send_away })
}

fn handle_menu(app: &AppHandle, event: &MenuEvent, state: &HabitatState, surfaces_item: &CheckMenuItem<tauri::Wry>, actions: TrayActions) {
    let id = event.id().as_ref();
    if let Some(id) = id.strip_prefix(MENU_SEND_AWAY_PREFIX).and_then(|id| id.parse::<u64>().ok())
    {
        if state.colony().send_away(id)
        {
            log::info!("펫 {} 를 돌려보낸다.", id);
        }
        return;
    }
    if let Some(family_id) = id.strip_prefix(MENU_CALL_PREFIX).and_then(|id| id.parse::<u64>().ok())
    {
        match state.colony().call_member(family_id)
        {
            Some(pet) => log::info!("식구 {} 를 펫 {} 로 불러왔다.", family_id, pet),
            None => log::info!("식구 {} 를 부르지 않았다(이미 화면에 있거나, 지웠거나, 나타날 자리가 없다).", family_id),
        }
        return;
    }
    if let Some(species) = id.strip_prefix(MENU_ADOPT_PREFIX).and_then(|index| index.parse::<usize>().ok()).and_then(|index| Species::ALL.get(index).copied())
    {
        match state.colony().adopt(species)
        {
            Some(pet) => log::info!("{} {} 를 데려왔다.", species.name(), pet),
            None => log::warn!("모니터가 없어 {}를 데려오지 못했다.", species.name()),
        }
        return;
    }
    match id
    {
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
