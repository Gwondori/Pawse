//! 설정 창의 AI 탭과 대화창이 호출하는 IPC 커맨드. 행동 지휘의 계획 요청은 director.rs가 보낸다.
//!
//! 키체인 접근은 확인 창이 떠서 오래 걸릴 수 있어 별도 스레드에서 한다. 사용자가 한 말과 펫의 답은 로그에 남기지 않는다(길이와 토큰 수만 남긴다).

use std::sync::Arc;

use tauri::State;

use crate::ai::model::dto::{AiView, ChatReplyView, ChatView, Direction, TurnView};
use crate::ai::model::llm::LlmError;
use crate::ai::service::prompt_service::{self, Scene};
use crate::ai::service::usage_service::Call;
use crate::ai::service::{chat_service, conversation_service, setup_service};
use crate::ai::{today, AiState};
use crate::habitat::service::snapshot_service::species_view;
use crate::habitat::HabitatState;
use crate::pet::model::species::Species;

/// 답을 받았지만 쓸 수 없을 때(거절, 빈 답) 말풍선에 띄우는 말.
const NO_ANSWER_BUBBLE: &str = "음… 뭐라고 해야 할지 모르겠어.";

#[tauri::command]
pub fn get_ai_settings(ai: State<'_, Arc<AiState>>) -> AiView {
    ai.view()
}

/// 키를 확인하고 키체인에 넣는다. 틀린 키면 넣지 않고 이유를 반환한다.
#[tauri::command]
pub async fn set_ai_key(ai: State<'_, Arc<AiState>>, key: String) -> Result<AiView, String> {
    let ai = ai.inner().clone();
    save_key(&ai, &key).await?;
    Ok(ai.view())
}

/// 키체인에서 키를 지운다. 고른 모델과 추가 프롬프트, 지난 대화는 그대로 둔다.
#[tauri::command]
pub async fn clear_ai_key(ai: State<'_, Arc<AiState>>) -> Result<AiView, String> {
    let ai = ai.inner().clone();
    remove_key(&ai).await?;
    Ok(ai.view())
}

/// 업체에게 모델 목록을 다시 받는다. 받지 못한 이유는 반환값의 modelsError에 담는다.
#[tauri::command]
pub async fn refresh_ai_models(ai: State<'_, Arc<AiState>>) -> Result<AiView, String> {
    let ai = ai.inner().clone();
    refresh_models(&ai).await?;
    Ok(ai.view())
}

#[tauri::command]
pub fn set_ai_model(ai: State<'_, Arc<AiState>>, id: String) -> Result<AiView, String> {
    let model = setup_service::pick_model(&ai.models(), &id)?;
    log::info!("AI 모델: {}", model.id);
    ai.update(|file| file.model = Some(model));
    Ok(ai.view())
}

#[tauri::command]
pub fn set_ai_prompt(ai: State<'_, Arc<AiState>>, text: String) -> Result<AiView, String> {
    let text = setup_service::checked_prompt(&text, ai.config.max_prompt_chars)?;
    log::info!("AI 추가 프롬프트를 바꿨다({}자).", text.chars().count());
    ai.update(|file| file.extra_prompt = text);
    Ok(ai.view())
}

/// 행동 지휘와 먼저 말 걸기 설정을 바꾼다. 켜고 끄기와 간격·상한이 다음 계획부터 쓰인다.
#[tauri::command]
pub fn set_ai_direction(ai: State<'_, Arc<AiState>>, direction: Direction) -> Result<AiView, String> {
    let direction = setup_service::checked_direction(direction, &ai.config)?;
    log::info!("AI 행동 지휘: {}, {}초마다, 하루 {}번까지, 먼저 말 걸기 {}({}분 간격)", if direction.enabled { "켬" } else { "끔" }, direction.interval_seconds, direction.daily_limit, if direction.speak_first { "켬" } else { "끔" }, direction.speak_gap_minutes);
    ai.update(|file| file.direction = direction);
    Ok(ai.view())
}

/// 지난 대화를 모두 지운다.
#[tauri::command]
pub fn clear_ai_memory(ai: State<'_, Arc<AiState>>) -> Result<AiView, String> {
    ai.forget()?;
    log::info!("지난 대화를 지웠다.");
    Ok(ai.view())
}

/// 대화창을 열 때 보일 내용.
#[tauri::command]
pub fn get_chat(ai: State<'_, Arc<AiState>>, habitat: State<'_, Arc<HabitatState>>, id: u64) -> Result<ChatView, String> {
    chat_view(&ai, &habitat, id)
}

/// 펫에게 말을 건다. 답은 펫의 말풍선과 몸짓으로 보이고, 대화창에도 돌려준다.
#[tauri::command]
pub async fn send_chat(ai: State<'_, Arc<AiState>>, habitat: State<'_, Arc<HabitatState>>, id: u64, text: String) -> Result<ChatReplyView, String> {
    let ai = ai.inner().clone();
    let habitat = habitat.inner().clone();
    talk(&ai, &habitat, id, &text).await
}

/// 키체인 작업을 별도 스레드에서 한다.
async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|error| error.to_string())?
}

/// 쓸 키를 얻는다. 이번 실행에서 이미 읽었으면 그것을 쓰고, 아니면 키체인에서 읽는다.
pub(super) async fn load_key(ai: &Arc<AiState>) -> Result<String, String> {
    if let Some(key) = ai.cached_key()
    {
        return Ok(key);
    }
    let keys = ai.keys();
    let provider = ai.settings().provider;
    match off_thread(move || keys.load(provider)).await?
    {
        Some(key) =>
        {
            ai.cache_key(Some(key.clone()));
            Ok(key)
        }
        None =>
        {
            // 키체인에서 키가 지워졌다. 다시 넣을 때까지 대화와 행동 지휘를 끈다.
            ai.update(|file| file.has_key = false);
            Err("키체인에 키가 없다. 설정의 AI 탭에서 키를 다시 넣는다.".to_string())
        }
    }
}

async fn save_key(ai: &Arc<AiState>, key: &str) -> Result<(), String> {
    let key = setup_service::checked_key(key)?;
    // 모델 목록을 받아 키가 맞는지 확인한다. 틀린 키는 넣지 않는다. 망 문제로 확인하지 못한 키는 넣어 두고 이유를 알린다.
    let listed = ai.client()?.list_models(&key).await;
    if listed == Err(LlmError::Auth)
    {
        return Err(LlmError::Auth.to_string());
    }
    let keys = ai.keys();
    let provider = ai.settings().provider;
    let stored = key.clone();
    off_thread(move || keys.save(provider, &stored)).await?;
    ai.cache_key(Some(key));
    log::info!("AI 키를 키체인에 넣었다. 모델 목록: {}", match &listed { Ok(models) => format!("{}개", models.len()), Err(error) => format!("받지 못함({})", error) });
    let models = listed.as_ref().map(Vec::as_slice).unwrap_or_default().to_vec();
    ai.set_models(listed.map_err(|error| error.to_string()));
    ai.update(|file| {
        file.has_key = true;
        setup_service::refresh_model(file, &models);
    });
    Ok(())
}

async fn remove_key(ai: &Arc<AiState>) -> Result<(), String> {
    let keys = ai.keys();
    let provider = ai.settings().provider;
    off_thread(move || keys.delete(provider)).await?;
    ai.cache_key(None);
    ai.forget_models();
    ai.update(|file| file.has_key = false);
    log::info!("AI 키를 키체인에서 지웠다.");
    Ok(())
}

async fn refresh_models(ai: &Arc<AiState>) -> Result<(), String> {
    let key = load_key(ai).await?;
    let listed = ai.client()?.list_models(&key).await;
    if let Ok(models) = &listed
    {
        log::info!("AI 모델 목록을 받았다: {}개", models.len());
        ai.update(|file| {
            setup_service::refresh_model(file, models);
        });
    }
    ai.set_models(listed.map_err(|error| error.to_string()));
    Ok(())
}

/// 요청에 적을 지금 화면과, 말을 건 펫의 종을 읽는다.
fn scene_of(habitat: &HabitatState, id: u64) -> Result<(Scene, Species), String> {
    let colony = habitat.colony();
    let pet = colony.pets().iter().find(|pet| pet.id == id && !pet.departing).ok_or("펫이 이미 돌아갔다.")?;
    let others = colony.pets().iter().filter(|other| other.id != id && !other.departing).map(|other| prompt_service::brief(other, colony.pet_name(other.id))).collect();
    let scene = Scene { addressed: prompt_service::brief(pet, colony.pet_name(id)), others, now: prompt_service::now_text(&chrono::Local::now()) };
    Ok((scene, pet.species))
}

fn chat_view(ai: &AiState, habitat: &HabitatState, id: u64) -> Result<ChatView, String> {
    let colony = habitat.colony();
    let pet = colony.pets().iter().find(|pet| pet.id == id).ok_or("펫이 이미 돌아갔다.")?;
    let turns = ai.turns();
    let recent = conversation_service::recent(&turns, ai.config.shown_turns);
    Ok(ChatView {
        pet: prompt_service::pet_label(colony.pet_name(id), pet.species),
        species: species_view(pet.species),
        ready: ai.ready(),
        max_input_chars: ai.config.max_input_chars,
        turns: recent.iter().map(|turn| TurnView { speaker: turn.speaker, pet: turn.pet.clone(), text: turn.text.clone() }).collect(),
    })
}

/// 말 한 번을 주고받는다. 답을 기다리는 동안 펫은 생각하는 말풍선을 띄우고 서 있는다.
/// 답을 받지 못하면 이유를 말풍선에 짧게 띄우고, 자세한 이유를 반환한다. 이때는 대화 기록에 아무것도 남기지 않는다.
async fn talk(ai: &Arc<AiState>, habitat: &HabitatState, id: u64, text: &str) -> Result<ChatReplyView, String> {
    let _busy = ai.begin().ok_or("아직 앞의 말에 대답하는 중이다.")?;
    let client = ai.client()?;
    let (scene, species) = scene_of(habitat, id)?;
    let exchange = chat_service::prepare(&ai.config, &ai.settings(), &ai.turns(), &scene, text, chrono::Local::now().timestamp())?;
    let key = load_key(ai).await?;
    {
        let wait = ai.config.longest_wait();
        let mut colony = habitat.colony();
        colony.attend(id, wait);
        colony.say(id, ai.config.thinking_text, wait);
    }
    log::info!("AI 요청: 모델 {}, 메시지 {}개, 이번 말 {}자", exchange.request.model.id, exchange.request.messages.len(), exchange.user.text.chars().count());
    let result = client.complete(&key, &exchange.request).await;
    ai.record_usage(&today(), Call::Chat, result.as_ref().ok());
    let outcome = match result
    {
        Ok(reply) =>
        {
            log::info!("AI 답: 모델 {}, 입력 {}토큰, 출력 {}토큰, 끝난 이유 {:?}", reply.model, reply.input_tokens, reply.output_tokens, reply.stop);
            chat_service::conclude(&ai.config, &exchange, &reply, chrono::Local::now().timestamp()).map_err(|reason| (NO_ANSWER_BUBBLE, reason))
        }
        Err(error) => Err((error.bubble_text(), error.to_string())),
    };
    match outcome
    {
        Ok((reply, turns)) =>
        {
            ai.remember(turns);
            let seconds = prompt_service::bubble_seconds(&reply.say, &ai.config);
            let mut colony = habitat.colony();
            colony.say(id, &reply.say, seconds);
            // 고른 몸짓을 할 수 없으면(일어나는 중 등) 말하는 동안 제자리에 서 있는다.
            let gesture = reply.action.and_then(|action| prompt_service::gesture_of(action, species));
            if !gesture.is_some_and(|gesture| colony.gesture(id, gesture))
            {
                colony.attend(id, seconds);
            }
            Ok(ChatReplyView { pet: exchange.pet, text: reply.say })
        }
        Err((bubble, reason)) =>
        {
            log::warn!("AI 답을 쓰지 못했다: {}", reason);
            let mut colony = habitat.colony();
            colony.say(id, bubble, ai.config.error_bubble_seconds);
            colony.attend(id, ai.config.error_bubble_seconds);
            Err(reason)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ai::adapter::{BoxFuture, KeyStore, LlmClient};
    use crate::ai::model::dto::{ModelProfile, Provider, Speaker};
    use crate::ai::model::llm::{LlmReply, LlmRequest, LlmStop};
    use crate::pet::model::config::{SecondsRange, SimConfig};
    use crate::pet::model::pet::{Behavior, Lounge};
    use crate::pet::service::colony_service::Colony;
    use crate::utils::geometry::Rect;
    use crate::world::model::config::WorldConfig;
    use crate::world::model::dto::MonitorArea;
    use crate::world::service::surface_service;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// 정해 둔 답을 차례로 돌려주는 가짜 업체. 받은 요청과 키를 모아 둔다.
    #[derive(Default)]
    pub(crate) struct FakeLlm {
        models: Mutex<Option<Result<Vec<ModelProfile>, LlmError>>>,
        pub(crate) replies: Mutex<VecDeque<Result<LlmReply, LlmError>>>,
        pub(crate) requests: Mutex<Vec<LlmRequest>>,
        keys: Mutex<Vec<String>>,
    }

    struct Shared(Arc<FakeLlm>);

    impl LlmClient for Shared {
        fn list_models<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Vec<ModelProfile>, LlmError>> {
            Box::pin(async move {
                self.0.keys.lock().unwrap().push(key.to_string());
                self.0.models.lock().unwrap().clone().unwrap_or_else(|| Ok(vec![model("model-a", true), model("model-b", false)]))
            })
        }

        fn complete<'a>(&'a self, key: &'a str, request: &'a LlmRequest) -> BoxFuture<'a, Result<LlmReply, LlmError>> {
            Box::pin(async move {
                self.0.keys.lock().unwrap().push(key.to_string());
                self.0.requests.lock().unwrap().push(request.clone());
                self.0.replies.lock().unwrap().pop_front().unwrap_or(Err(LlmError::Timeout))
            })
        }
    }

    /// 메모리에만 두는 키 저장소. 읽은 횟수를 센다.
    #[derive(Default)]
    pub(crate) struct MemoryKeys {
        key: Mutex<Option<String>>,
        loads: AtomicUsize,
    }

    impl KeyStore for MemoryKeys {
        fn load(&self, _provider: Provider) -> Result<Option<String>, String> {
            self.loads.fetch_add(1, Ordering::Relaxed);
            Ok(self.key.lock().unwrap().clone())
        }

        fn save(&self, _provider: Provider, key: &str) -> Result<(), String> {
            *self.key.lock().unwrap() = Some(key.to_string());
            Ok(())
        }

        fn delete(&self, _provider: Provider) -> Result<(), String> {
            *self.key.lock().unwrap() = None;
            Ok(())
        }
    }

    fn model(id: &str, structured_outputs: bool) -> ModelProfile {
        ModelProfile { id: id.to_string(), name: id.to_uppercase(), max_tokens: Some(64_000), low_effort: true, structured_outputs, refusal_fallback: false }
    }

    pub(crate) fn reply(text: &str, stop: LlmStop) -> Result<LlmReply, LlmError> {
        Ok(LlmReply { text: text.to_string(), stop, model: "model-a".to_string(), input_tokens: 100, output_tokens: 20, cache_read_tokens: 0, cache_write_tokens: 0 })
    }

    pub(crate) struct Fixture {
        pub(crate) ai: Arc<AiState>,
        pub(crate) llm: Arc<FakeLlm>,
        keys: Arc<MemoryKeys>,
        directory: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    fn fixture(name: &str) -> Fixture {
        let directory = std::env::temp_dir().join(format!("pawse-ai-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&directory);
        let llm = Arc::new(FakeLlm::default());
        let keys = Arc::new(MemoryKeys::default());
        let ai = Arc::new(AiState::for_test(&directory, keys.clone(), Box::new(Shared(llm.clone()))));
        Fixture { ai, llm, keys, directory }
    }

    /// 키와 모델을 다 정해 대화할 수 있는 상태.
    pub(crate) fn ready_fixture(name: &str) -> Fixture {
        let fixture = fixture(name);
        block(save_key(&fixture.ai, "sk-test-key")).unwrap();
        let chosen = setup_service::pick_model(&fixture.ai.models(), "model-a").unwrap();
        fixture.ai.update(|file| file.model = Some(chosen));
        fixture
    }

    pub(crate) fn block<T>(future: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    /// 토끼 한 마리가 바닥에 내려선 서식지와 그 토끼의 ID.
    pub(crate) fn habitat() -> (HabitatState, u64) {
        let monitors = vec![MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0), scale: 1.0 }];
        let config = SimConfig { initial_population: 1, founder_interval: SecondsRange { min: 0.0, max: 0.0 }, visiting_species: vec![Species::Rabbit], ..SimConfig::default() };
        let mut colony = Colony::new(config, monitors.clone(), 42);
        let world = WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() };
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors, None, &world));
        colony.populate_if_empty();
        for _ in 0..600
        {
            colony.tick(1.0 / 60.0);
        }
        let id = colony.pets().iter().find(|pet| pet.is_grounded()).map(|pet| pet.id).unwrap();
        // 몸짓은 서 있거나 걷는 펫만 바로 시작한다. 그런 때가 올 때까지 진행한다.
        while !colony.pets().iter().any(|pet| pet.id == id && pet.is_grounded() && matches!(pet.behavior, Behavior::Idle | Behavior::Walk))
        {
            colony.tick(1.0 / 60.0);
        }
        (HabitatState::new(colony), id)
    }

    fn speech(habitat: &HabitatState, id: u64) -> Option<String> {
        habitat.colony().pets().iter().find(|pet| pet.id == id).and_then(|pet| pet.speech.as_ref().map(|speech| speech.text.to_string()))
    }

    #[test]
    fn a_key_is_checked_before_it_is_kept_and_a_wrong_key_is_not_kept() {
        let fixture = fixture("key");
        assert!(!fixture.ai.ready());
        *fixture.llm.models.lock().unwrap() = Some(Err(LlmError::Auth));
        assert!(block(save_key(&fixture.ai, "sk-wrong")).unwrap_err().contains("키가 올바르지"));
        assert_eq!(*fixture.keys.key.lock().unwrap(), None);
        assert!(!fixture.ai.view().has_key);

        *fixture.llm.models.lock().unwrap() = None;
        block(save_key(&fixture.ai, "  sk-good \n")).unwrap();
        assert_eq!(fixture.keys.key.lock().unwrap().as_deref(), Some("sk-good"));
        assert_eq!(fixture.llm.keys.lock().unwrap().last().map(String::as_str), Some("sk-good"));
        let view = fixture.ai.view();
        assert!(view.has_key && !view.ready && view.models.len() == 2 && view.models_error.is_none());
        // 키는 화면에 보내는 값과 설정 파일 어디에도 없다.
        assert!(!serde_json::to_string(&view).unwrap().contains("sk-good"));
        assert!(!std::fs::read_to_string(fixture.directory.join("ai.json")).unwrap().contains("sk-good"));

        // 모델까지 골라야 대화할 수 있다.
        let chosen = setup_service::pick_model(&fixture.ai.models(), "model-b").unwrap();
        fixture.ai.update(|file| file.model = Some(chosen));
        assert!(fixture.ai.ready());

        block(remove_key(&fixture.ai)).unwrap();
        assert_eq!(*fixture.keys.key.lock().unwrap(), None);
        let view = fixture.ai.view();
        assert!(!view.has_key && !view.ready && view.models.is_empty());
        assert_eq!(view.model.map(|model| model.id).as_deref(), Some("model-b"));
    }

    #[test]
    fn a_key_that_could_not_be_checked_is_kept_with_the_reason() {
        let fixture = fixture("offline");
        *fixture.llm.models.lock().unwrap() = Some(Err(LlmError::Network("proxy".to_string())));
        block(save_key(&fixture.ai, "sk-good")).unwrap();
        let view = fixture.ai.view();
        assert!(view.has_key && view.models.is_empty());
        assert!(view.models_error.unwrap().contains("proxy"));
        // 망이 돌아온 뒤 목록을 다시 받는다. 키는 이번 실행에서 넣은 것을 쓰고 키체인을 다시 읽지 않는다.
        *fixture.llm.models.lock().unwrap() = None;
        block(refresh_models(&fixture.ai)).unwrap();
        assert_eq!(fixture.ai.view().models.len(), 2);
        assert_eq!(fixture.keys.loads.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_line_gets_an_answer_in_the_bubble_with_its_gesture_and_both_are_remembered() {
        let fixture = ready_fixture("talk");
        let (habitat, id) = habitat();
        fixture.llm.replies.lock().unwrap().push_back(reply(r#"{"say": "응, 졸려…", "action": "doze"}"#, LlmStop::Done));
        let answer = block(talk(&fixture.ai, &habitat, id, " 졸려? ")).unwrap();
        assert_eq!(answer, ChatReplyView { pet: "이름 없는 토끼".to_string(), text: "응, 졸려…".to_string() });
        assert_eq!(speech(&habitat, id).as_deref(), Some("응, 졸려…"));
        assert_eq!(habitat.colony().pets()[0].behavior, Behavior::Lounge(Lounge::Doze));

        let requests = fixture.llm.requests.lock().unwrap();
        assert_eq!(requests[0].model.id, "model-a");
        assert!(requests[0].system.contains("말을 건 동물: 이름 없는 토끼"));
        assert_eq!(requests[0].messages.last().unwrap().text, "(이름 없는 토끼에게) 졸려?");
        assert_eq!(fixture.llm.keys.lock().unwrap().last().map(String::as_str), Some("sk-test-key"));
        drop(requests);

        let turns = fixture.ai.turns();
        assert_eq!(turns.iter().map(|turn| (turn.speaker, turn.text.as_str())).collect::<Vec<_>>(), [(Speaker::User, "졸려?"), (Speaker::Pet, "응, 졸려…")]);
        assert!(std::fs::read_to_string(fixture.directory.join("conversation.json")).unwrap().contains("응, 졸려…"));
        let view = chat_view(&fixture.ai, &habitat, id).unwrap();
        assert!(view.ready && view.turns.len() == 2 && view.pet == "이름 없는 토끼");

        // 다음 말에는 지난 대화가 함께 간다.
        fixture.llm.replies.lock().unwrap().push_back(reply(r#"{"say": "쿨쿨", "action": "none"}"#, LlmStop::Done));
        block(talk(&fixture.ai, &habitat, id, "잘 자")).unwrap();
        assert_eq!(fixture.llm.requests.lock().unwrap()[1].messages.len(), 3);
        assert_eq!(fixture.ai.view().turn_count, 4);
        fixture.ai.forget().unwrap();
        assert_eq!(fixture.ai.view().turn_count, 0);
        // 보낸 요청과 토큰 수를 세어 설정 창에 보이고 파일에 남긴다.
        let usage = fixture.ai.view().usage;
        assert_eq!((usage.today.chats, usage.today.plans, usage.today.tokens.input, usage.total.tokens.output), (2, 0, 200, 40));
        assert!(std::fs::read_to_string(fixture.directory.join("ai-usage.json")).unwrap().contains("\"chats\": 2"));
    }

    #[test]
    fn direction_settings_are_checked_kept_in_the_file_and_shown_with_their_ranges() {
        let fixture = ready_fixture("direction");
        let view = fixture.ai.view();
        assert_eq!(view.direction.settings, Direction::default());
        assert!(!view.direction.settings.enabled && view.direction.unavailable.is_none() && view.direction.halted.is_none());
        let config = &fixture.ai.config;
        assert_eq!((view.direction.interval_range, view.direction.daily_limit_range, view.direction.speak_gap_range), (config.plan_interval_range, config.daily_limit_range, config.speak_gap_range));

        let wanted = Direction { enabled: true, interval_seconds: 180, daily_limit: 100, speak_first: false, speak_gap_minutes: 30 };
        let checked = setup_service::checked_direction(wanted.clone(), config).unwrap();
        fixture.ai.update(|file| file.direction = checked);
        assert_eq!(fixture.ai.view().direction.settings, wanted);
        let text = std::fs::read_to_string(fixture.directory.join("ai.json")).unwrap();
        assert!(text.contains("\"intervalSeconds\": 180") && text.contains("\"speakFirst\": false"), "{}", text);
        // 화면에는 설정 값과 범위가 같은 묶음 안에 나란히 간다.
        let sent = serde_json::to_value(fixture.ai.view()).unwrap();
        assert_eq!((&sent["direction"]["enabled"], &sent["direction"]["intervalSeconds"], &sent["direction"]["intervalRange"]), (&serde_json::json!(true), &serde_json::json!(180), &serde_json::json!([config.plan_interval_range.0, config.plan_interval_range.1])));

        // 구조화 출력을 받지 않는 모델을 고르면 쓸 수 없는 이유를 보인다.
        let plain = setup_service::pick_model(&fixture.ai.models(), "model-b").unwrap();
        fixture.ai.update(|file| file.model = Some(plain));
        assert!(fixture.ai.view().direction.unavailable.unwrap().contains("구조화 출력"));
    }

    #[test]
    fn a_failure_shows_a_short_reason_in_the_bubble_and_remembers_nothing() {
        let fixture = ready_fixture("failure");
        let (habitat, id) = habitat();
        fixture.llm.replies.lock().unwrap().push_back(Err(LlmError::Network("connection refused".to_string())));
        let reason = block(talk(&fixture.ai, &habitat, id, "안녕")).unwrap_err();
        assert!(reason.contains("connection refused"), "{}", reason);
        assert_eq!(speech(&habitat, id).as_deref(), Some(LlmError::Network(String::new()).bubble_text()));
        assert!(fixture.ai.turns().is_empty());

        fixture.llm.replies.lock().unwrap().push_back(reply("", LlmStop::Refused));
        assert!(block(talk(&fixture.ai, &habitat, id, "안녕")).unwrap_err().contains("안전 장치"));
        assert_eq!(speech(&habitat, id).as_deref(), Some(NO_ANSWER_BUBBLE));
        assert!(fixture.ai.turns().is_empty());

        // 앞의 실패 뒤에도 다음 말을 받을 수 있다.
        fixture.llm.replies.lock().unwrap().push_back(reply(r#"{"say": "안녕!", "action": "startle"}"#, LlmStop::Done));
        assert_eq!(block(talk(&fixture.ai, &habitat, id, "안녕")).unwrap().text, "안녕!");
        assert_eq!(habitat.colony().pets()[0].behavior, Behavior::Poked);
        assert!(block(talk(&fixture.ai, &habitat, id + 100, "안녕")).unwrap_err().contains("돌아갔다"));
        assert!(block(talk(&fixture.ai, &habitat, id, "  ")).is_err());
    }

    #[test]
    fn the_key_is_read_from_the_keychain_once_and_a_missing_key_turns_the_chat_off() {
        let fixture = ready_fixture("keychain");
        let (habitat, id) = habitat();
        // 앱을 다시 켠 것처럼 이번 실행에서 읽은 키를 잊는다.
        fixture.ai.cache_key(None);
        for _ in 0..2
        {
            fixture.llm.replies.lock().unwrap().push_back(reply(r#"{"say": "안녕!", "action": "none"}"#, LlmStop::Done));
            block(talk(&fixture.ai, &habitat, id, "안녕")).unwrap();
        }
        assert_eq!(fixture.keys.loads.load(Ordering::Relaxed), 1);

        fixture.ai.cache_key(None);
        *fixture.keys.key.lock().unwrap() = None;
        assert!(block(talk(&fixture.ai, &habitat, id, "안녕")).unwrap_err().contains("키체인에 키가 없다"));
        assert!(!fixture.ai.ready());
    }
}
