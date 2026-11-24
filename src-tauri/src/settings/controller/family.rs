//! 식구 목록과 이름 입력창. 파일에 쓴 뒤에만 실행 중 이름을 바꾼다.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::habitat::model::dto::SpeciesView;
use crate::habitat::service::snapshot_service::species_view;
use crate::habitat::HabitatState;
use crate::pet::model::family::{checked_name, MAX_NAME_CHARS};
use crate::pet::service::colony_service::Colony;
use crate::settings::adapter::family_file::FamilyStore;

/// 이름 입력창 label 접두어. 뒤에 실행 중 펫 ID가 붙는다. capabilities/settings.json 의 windows("pet-name-*")와 일치해야 한다.
const PET_NAME_WINDOW_PREFIX: &str = "pet-name-";
/// 이름 입력창 경로. 프론트엔드 routers/AppRouter.tsx 의 PET_NAME_PATH 와 일치해야 한다.
const PET_NAME_ROUTE: &str = "/pet-name";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    id: u64,
    name: String,
    species: SpeciesView,
    present: bool,
    departing: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FamilyView {
    members: Vec<MemberView>,
    file_path: String,
    load_error: Option<String>,
    max_name_chars: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetNameView {
    name: Option<String>,
    family_id: Option<u64>,
    species: SpeciesView,
    max_name_chars: usize,
}

#[tauri::command]
pub fn get_family(state: State<'_, Arc<HabitatState>>, store: State<'_, FamilyStore>) -> FamilyView {
    let colony = state.colony();
    let members = colony.family().iter().map(|member| {
        let pet = colony.pets().iter().find(|pet| pet.family_id == Some(member.id));
        MemberView { id: member.id, name: member.name.clone(), species: species_view(member.species), present: pet.is_some(), departing: pet.is_some_and(|pet| pet.departing) }
    }).collect();
    FamilyView { members, file_path: store.path(), load_error: store.load_error.clone(), max_name_chars: MAX_NAME_CHARS }
}

#[tauri::command]
pub fn get_pet_name(state: State<'_, Arc<HabitatState>>, id: u64) -> Result<PetNameView, String> {
    let colony = state.colony();
    let pet = colony.pets().iter().find(|pet| pet.id == id).ok_or("펫이 이미 돌아갔다.")?;
    Ok(PetNameView { name: colony.pet_name(id).map(str::to_string), family_id: pet.family_id, species: species_view(pet.species), max_name_chars: MAX_NAME_CHARS })
}

#[tauri::command]
pub fn name_pet(state: State<'_, Arc<HabitatState>>, store: State<'_, FamilyStore>, id: u64, name: String) -> Result<(), String> {
    let mut colony = state.colony();
    save_name(&mut colony, &store, id, &name)
}

fn save_name(colony: &mut Colony, store: &FamilyStore, id: u64, name: &str) -> Result<(), String> {
    let (family, family_id) = colony.named_family(id, name)?;
    store.save(&family)?;
    colony.bind_family(id, family_id, family);
    Ok(())
}

#[tauri::command]
pub fn rename_family(state: State<'_, Arc<HabitatState>>, store: State<'_, FamilyStore>, id: u64, name: String) -> Result<(), String> {
    let name = checked_name(&name)?;
    let mut colony = state.colony();
    let mut family = colony.family().to_vec();
    family.iter_mut().find(|member| member.id == id).ok_or("이미 기억에서 지운 식구다.")?.name = name;
    store.save(&family)?;
    colony.set_family(family);
    Ok(())
}

#[tauri::command]
pub fn forget_family(state: State<'_, Arc<HabitatState>>, store: State<'_, FamilyStore>, id: u64) -> Result<(), String> {
    let mut colony = state.colony();
    let family: Vec<_> = colony.family().iter().filter(|member| member.id != id).cloned().collect();
    if family.len() == colony.family().len()
    {
        return Err("이미 기억에서 지운 식구다.".to_string());
    }
    store.save(&family)?;
    colony.set_family(family);
    Ok(())
}

/// Windows에서 메뉴 콜백 안의 동기 창 생성을 피한다. 펫마다 한 창만 연다.
pub fn request_name(app: &AppHandle, id: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = open_name(&app, id)
        {
            log::warn!("이름 입력창을 열지 못했다: {}", error);
        }
    });
}

fn open_name(app: &AppHandle, id: u64) -> tauri::Result<()> {
    let label = format!("{}{}", PET_NAME_WINDOW_PREFIX, id);
    if let Some(window) = app.get_webview_window(&label)
    {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("{}?id={}", PET_NAME_ROUTE, id).into()))
        .title("펫 이름 짓기")
        .inner_size(400.0, 280.0)
        .min_inner_size(360.0, 260.0)
        .resizable(false)
        .build()?;
    window.set_focus()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::config::SimConfig;
    use crate::pet::model::species::Species;
    use crate::settings::adapter::settings_file::SettingsFileStore;
    use crate::utils::geometry::Rect;
    use crate::world::model::dto::MonitorArea;

    #[test]
    fn a_failed_save_keeps_the_pet_unnamed_and_a_success_survives_reload() {
        let store = FamilyStore::test_store("transaction");
        let monitor = MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 0.0, 1000.0, 800.0), scale: 1.0 };
        let mut colony = Colony::new(SimConfig::default(), vec![monitor], 42);
        let id = colony.adopt(Species::Rabbit).unwrap();
        std::fs::create_dir(store.path()).unwrap();
        assert!(save_name(&mut colony, &store, id, "솜이").is_err());
        assert!(colony.family().is_empty());
        assert_eq!(colony.pet_name(id), None);
        std::fs::remove_dir(store.path()).unwrap();
        save_name(&mut colony, &store, id, "솜이 🐇").unwrap();
        let (reloaded, family) = FamilyStore::load(SettingsFileStore::new(store.path().into()));
        assert!(reloaded.load_error.is_none());
        assert_eq!(family, colony.family());
        std::fs::remove_file(store.path()).unwrap();
    }
}
