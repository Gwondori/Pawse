//! 펫을 오른쪽 클릭하면 띄우는 메뉴.
//!
//! 오버레이는 커서가 펫 위에 있을 때만 마우스 입력을 받으므로, 오버레이의 오른쪽 클릭은 곧 펫 위의 클릭이다.
//! 어느 펫인지는 프런트엔드 좌표 대신 루프가 읽어 둔 커서 위치로 찾는다(모니터 배율 변환이 필요 없다).

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::habitat::HabitatState;

/// 돌려보내기 항목 ID 접두어. 뒤에 펫 ID가 붙는다. 메뉴 이벤트는 트레이 메뉴와 함께 들어오므로 이것으로 가린다.
const SEND_AWAY_PREFIX: &str = "pet-send-away:";
const NAME_PREFIX: &str = "pet-name:";
const TALK_PREFIX: &str = "pet-talk:";

/// 커서 아래 펫의 메뉴를 띄운다. 펫이 없으면(그사이 지나갔으면) 아무것도 하지 않는다.
/// 메뉴가 열려 있는 동안 루프가 멈추지 않도록 무리 잠금은 메뉴를 띄우기 전에 푼다.
#[tauri::command]
pub async fn open_pet_menu(window: WebviewWindow, state: State<'_, Arc<HabitatState>>) -> Result<(), String> {
    let (id, name, can_send_away) = {
        let colony = state.colony();
        let Some(id) = colony.pet_under_cursor() else {
            return Ok(());
        };
        (id, colony.pet_name(id).map(str::to_string), colony.present_count() > 1)
    };
    let app = window.app_handle();
    let send_away = MenuItem::with_id(app, format!("{}{}", SEND_AWAY_PREFIX, id), "돌려보내기", can_send_away, None::<&str>).map_err(|error| error.to_string())?;
    // 네이티브 메뉴의 &는 단축키 표식이다. 사용자가 적은 문자는 그대로 보이도록 이스케이프한다.
    let title = MenuItem::with_id(app, "pet-title", name.as_deref().unwrap_or("이름 없는 펫").replace('&', "&&"), false, None::<&str>).map_err(|error| error.to_string())?;
    let rename_label = if name.is_some()
    {
        "이름 바꾸기…"
    }
    else
    {
        "이름 짓기…"
    };
    let rename = MenuItem::with_id(app, format!("{}{}", NAME_PREFIX, id), rename_label, true, None::<&str>).map_err(|error| error.to_string())?;
    // 키나 모델이 아직 없으면 대화창 대신 설정 창의 AI 탭이 열린다.
    let talk = MenuItem::with_id(app, format!("{}{}", TALK_PREFIX, id), "말 걸기…", true, None::<&str>).map_err(|error| error.to_string())?;
    let separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    let menu = Menu::with_items(app, &[&title, &separator, &talk, &rename, &send_away]).map_err(|error| error.to_string())?;
    window.popup_menu(&menu).map_err(|error| {
        log::warn!("펫 메뉴를 띄우지 못했다: {}", error);
        error.to_string()
    })
}

/// 펫 메뉴의 항목을 처리하는 핸들러를 설치한다.
pub fn install(app: &AppHandle, state: Arc<HabitatState>) {
    app.on_menu_event(move |app, event| {
        if let Some(id) = event.id().as_ref().strip_prefix(NAME_PREFIX).and_then(|id| id.parse::<u64>().ok())
        {
            crate::settings::controller::family::request_name(app, id);
            return;
        }
        if let Some(id) = event.id().as_ref().strip_prefix(TALK_PREFIX).and_then(|id| id.parse::<u64>().ok())
        {
            crate::ai::controller::window::request_chat(app, id);
            return;
        }
        let Some(id) = event.id().as_ref().strip_prefix(SEND_AWAY_PREFIX).and_then(|id| id.parse::<u64>().ok()) else {
            return;
        };
        if state.colony().send_away(id)
        {
            log::info!("펫 {} 를 돌려보낸다.", id);
        }
        else
        {
            log::info!("펫 {} 는 마지막 한 마리이거나 이미 떠나는 중이라 돌려보내지 않았다.", id);
        }
    });
}
