//! 펫 옆에 뜨는 반투명 대화창.

use std::sync::Arc;

use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::ai::AiState;
use crate::habitat::HabitatState;
use crate::pet::service::lifecycle_service;
use crate::utils::geometry::Rect;

/// 대화창 label 접두어. 뒤에 실행 중 펫 ID가 붙는다. capabilities/settings.json 의 windows("pet-chat-*")와 일치해야 한다.
const CHAT_WINDOW_PREFIX: &str = "pet-chat-";
/// 대화창 경로. 프론트엔드 routers/AppRouter.tsx 의 PET_CHAT_PATH 와 일치해야 한다.
const CHAT_ROUTE: &str = "/pet-chat";
/// 설정 창의 AI 탭 이름. 프론트엔드 pages/Settings.tsx 의 탭 값과 일치해야 한다.
const SETTINGS_AI_TAB: &str = "ai";
/// 대화창 크기(point). 접힌 높이는 입력란만, 펼친 높이는 지난 대화까지 보인다. 프론트엔드 styles/Chat.css 와 맞춘다.
const CHAT_WIDTH: f64 = 360.0;
const CHAT_HEIGHT: f64 = 76.0;
const CHAT_EXPANDED_HEIGHT: f64 = 320.0;
/// 펫의 몸과 대화창 사이의 틈(point).
const CHAT_GAP: f64 = 6.0;

/// 펫의 대화창을 연다. 루프 스레드와 메뉴 콜백에서 부르므로 창 만들기는 비동기 작업으로 넘긴다(Windows의 wry#583).
/// 키나 모델이 아직 없으면 대화창 대신 설정 창의 AI 탭을 연다.
pub fn request_chat(app: &AppHandle, pet_id: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = open(&app, pet_id)
        {
            log::warn!("대화창을 열지 못했다: {}", error);
        }
    });
}

fn open(app: &AppHandle, pet_id: u64) -> tauri::Result<()> {
    let (Some(ai), Some(habitat)) = (app.try_state::<Arc<AiState>>(), app.try_state::<Arc<HabitatState>>()) else {
        return Ok(());
    };
    if !ai.ready()
    {
        crate::settings::controller::window::request_tab(app, SETTINGS_AI_TAB);
        return Ok(());
    }
    let label = format!("{}{}", CHAT_WINDOW_PREFIX, pet_id);
    // 대화는 하나로 이어지므로 대화창도 하나만 둔다.
    for (other, window) in app.webview_windows()
    {
        if other.starts_with(CHAT_WINDOW_PREFIX) && other != label
        {
            let _ = window.close();
        }
    }
    let position = {
        let mut colony = habitat.colony();
        let Some(pet) = colony.pets().iter().find(|pet| pet.id == pet_id) else {
            return Ok(());
        };
        let body = lifecycle_service::body_rect(pet, colony.config());
        let work = colony.monitors().iter().find(|monitor| monitor.bounds.contains(pet.x, pet.y - body.height / 2.0)).or(colony.monitors().first()).map(|monitor| monitor.work);
        let position = work.map(|work| place(&body, &work));
        // 사용자가 말을 적는 동안 펫이 돌아다니지 않고 기다린다.
        colony.attend(pet_id, ai.config.attend_seconds);
        position
    };
    if let Some(window) = app.get_webview_window(&label)
    {
        window.show()?;
        return window.set_focus();
    }
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(format!("{}?id={}", CHAT_ROUTE, pet_id).into()))
        .title("펫에게 말 걸기")
        .inner_size(CHAT_WIDTH, CHAT_HEIGHT)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true);
    if let Some((x, y)) = position
    {
        builder = builder.position(x, y);
    }
    builder.build()?.set_focus()
}

/// 대화창의 왼쪽 위 위치. 펫의 오른쪽에 발 높이를 맞춰 두고, 오른쪽에 자리가 없으면 왼쪽에 둔다. 작업 영역을 벗어나지 않게 한다.
fn place(body: &Rect, work: &Rect) -> (f64, f64) {
    let right = body.right() + CHAT_GAP;
    let x = if right + CHAT_WIDTH <= work.right() { right } else { body.left() - CHAT_GAP - CHAT_WIDTH };
    let x = x.min(work.right() - CHAT_WIDTH).max(work.left());
    let y = (body.bottom() - CHAT_HEIGHT).min(work.bottom() - CHAT_HEIGHT).max(work.top());
    (x, y)
}

/// 대화창을 펼치거나 접는다. 아랫변은 그대로 두고 위로 늘인다. 화면 위쪽을 넘으면 그만큼 아래로 내린다.
#[tauri::command]
pub fn set_chat_expanded(window: WebviewWindow, expanded: bool) -> Result<(), String> {
    resize(&window, if expanded { CHAT_EXPANDED_HEIGHT } else { CHAT_HEIGHT }).map_err(|error| error.to_string())
}

fn resize(window: &WebviewWindow, height: f64) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    let position = window.outer_position()?.to_logical::<f64>(scale);
    let size = window.inner_size()?.to_logical::<f64>(scale);
    let top = window.current_monitor()?.map(|monitor| f64::from(monitor.position().y) / monitor.scale_factor()).unwrap_or(f64::NEG_INFINITY);
    let y = (position.y + size.height - height).max(top);
    window.set_size(LogicalSize::new(size.width, height))?;
    window.set_position(LogicalPosition::new(position.x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_window_sits_beside_the_pet_inside_the_work_area() {
        let work = Rect::new(0.0, 25.0, 1000.0, 700.0);
        // 오른쪽에 자리가 있으면 오른쪽, 발 높이에 맞춘다.
        let body = Rect::new(200.0, 400.0, 80.0, 60.0);
        assert_eq!(place(&body, &work), (286.0, 460.0 - CHAT_HEIGHT));
        // 오른쪽 끝에서는 왼쪽에 둔다.
        let body = Rect::new(900.0, 400.0, 80.0, 60.0);
        assert_eq!(place(&body, &work), (900.0 - CHAT_GAP - CHAT_WIDTH, 460.0 - CHAT_HEIGHT));
        // Dock 위처럼 작업 영역 아래에 선 펫은 작업 영역 아랫변에 맞춘다.
        let body = Rect::new(200.0, 720.0, 80.0, 60.0);
        assert_eq!(place(&body, &work).1, 725.0 - CHAT_HEIGHT);
        // 화면 맨 위의 펫은 작업 영역 윗변 아래로 내린다.
        let body = Rect::new(200.0, 0.0, 80.0, 40.0);
        assert_eq!(place(&body, &work).1, 25.0);
        // 좁은 화면에서는 왼쪽 끝에 붙인다.
        assert_eq!(place(&Rect::new(100.0, 400.0, 80.0, 60.0), &Rect::new(0.0, 0.0, 300.0, 700.0)).0, 0.0);
    }
}
