//! AI 도메인. 펫에게 말을 걸면 업체(LLM)에게 답을 받아 말풍선과 몸짓으로 보여 주고,
//! 행동 지휘를 켜 두면 펫들이 한동안 할 일(계획)을 업체에게 받아 무리에 넘긴다.
//!
//! 키는 OS 키체인에 두고 Rust만 읽는다. 요청도 Rust가 보낸다. 화면(WebView)에는 키가 있는지만 알린다.
//! 밖으로 나가는 것은 말투 지시, 화면에 있는 펫의 이름·종·하는 일과 누가 함께 있는지, 사용자의 지금 시각, 지난 대화,
//! 그리고 방금 있었던 일(펫을 쓰다듬었다, 새 펫이 왔다 등)뿐이다. 화면 내용이나 열린 앱은 보내지 않는다.

pub mod adapter;
pub mod controller;
pub mod model;
pub mod service;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Manager};

use crate::settings::adapter::settings_file::SettingsFileStore;
use adapter::claude::ClaudeClient;
use adapter::conversation_file::ConversationStore;
use adapter::keychain::KeychainStore;
use adapter::{KeyStore, LlmClient};
use model::config::AiConfig;
use model::dto::{AiFile, AiView, DirectionView, ModelProfile, ModelView, Provider, ProviderView, Turn, UsageFile};
use model::llm::LlmReply;
use service::usage_service::{self, Call};
use service::{conversation_service, setup_service};

/// 앱 설정 폴더 아래의 AI 설정 파일, 대화 기록 파일, 사용량 파일 이름.
const AI_FILE_NAME: &str = "ai.json";
const CONVERSATION_FILE_NAME: &str = "conversation.json";
const USAGE_FILE_NAME: &str = "ai-usage.json";

/// 사용자의 시간대로 오늘 날짜(2026-12-05 형식). 사용량의 오늘 치를 가르는 데 쓴다.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 이번 실행에서 업체에게 받은 모델 목록.
#[derive(Default)]
struct ModelList {
    items: Vec<ModelProfile>,
    /// 받지 못했으면 그 이유.
    error: Option<String>,
}

/// 설정 창, 대화창, 서식지 루프가 함께 쓰는 AI 상태.
pub struct AiState {
    pub config: AiConfig,
    settings: Mutex<AiFile>,
    settings_store: SettingsFileStore,
    /// 마지막 저장(설정 또는 대화 기록)이 실패했으면 그 이유.
    save_error: Mutex<Option<String>>,
    keys: Arc<dyn KeyStore>,
    /// 이번 실행에서 키체인에서 읽은 키. 처음 쓸 때 한 번만 읽어 키체인 접근 확인 창을 줄인다.
    key: Mutex<Option<String>>,
    /// 업체와 통신하는 클라이언트. 만들지 못했으면 그 이유.
    client: Result<Box<dyn LlmClient>, String>,
    models: Mutex<ModelList>,
    conversation: Mutex<Vec<Turn>>,
    conversation_store: ConversationStore,
    /// 사용자의 말에 답을 기다리는 중이다. 말은 한 번에 하나만 받는다.
    busy: AtomicBool,
    /// 보낸 요청 수와 토큰 수.
    usage: Mutex<UsageFile>,
    usage_store: SettingsFileStore,
    /// 업체가 계획 요청을 받지 않아(키, 결제, 모델 문제 등) 행동 지휘를 멈췄으면 그 이유. 설정을 바꾸면 지운다.
    halted: Mutex<Option<String>>,
    /// 키와 모델이 다 있어 대화할 수 있다. 서식지 루프가 매 틱 읽으므로 잠금 없이 둔다.
    ready: AtomicBool,
}

/// 답을 기다리는 동안 들고 있는 표시. 버리면 다음 요청을 받을 수 있다.
pub struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AiState {
    fn new(config: AiConfig, directory: &Path, keys: Arc<dyn KeyStore>, client: Result<Box<dyn LlmClient>, String>) -> Self {
        let settings_store = SettingsFileStore::new(directory.join(AI_FILE_NAME));
        let usage_store = SettingsFileStore::new(directory.join(USAGE_FILE_NAME));
        let mut settings = match settings_store.read()
        {
            Ok(Some(text)) => setup_service::parse(&text).unwrap_or_else(|error| {
                log::warn!("AI 설정 파일을 해석하지 못해 기본값을 쓴다({}): {}", settings_store.path().display(), error);
                AiFile::default()
            }),
            Ok(None) => AiFile::default(),
            Err(error) =>
            {
                log::warn!("AI 설정 파일을 읽지 못해 기본값을 쓴다({}): {}", settings_store.path().display(), error);
                AiFile::default()
            }
        };
        settings.direction = setup_service::fitted_direction(settings.direction, &config);
        // 사용량은 참고용 숫자라, 읽지 못하면 0부터 다시 센다.
        let usage = match usage_store.read()
        {
            Ok(Some(text)) => usage_service::parse(&text).unwrap_or_else(|error| {
                log::warn!("AI 사용량 파일을 해석하지 못해 0부터 센다({}): {}", usage_store.path().display(), error);
                UsageFile::default()
            }),
            Ok(None) => UsageFile::default(),
            Err(error) =>
            {
                log::warn!("AI 사용량 파일을 읽지 못해 0부터 센다({}): {}", usage_store.path().display(), error);
                UsageFile::default()
            }
        };
        let (conversation_store, turns) = ConversationStore::load(SettingsFileStore::new(directory.join(CONVERSATION_FILE_NAME)));
        let ready = AtomicBool::new(setup_service::ready(&settings));
        Self {
            config,
            settings: Mutex::new(settings),
            settings_store,
            save_error: Mutex::new(None),
            keys,
            key: Mutex::new(None),
            client,
            models: Mutex::new(ModelList::default()),
            conversation: Mutex::new(turns),
            conversation_store,
            busy: AtomicBool::new(false),
            usage: Mutex::new(usage),
            usage_store,
            halted: Mutex::new(None),
            ready,
        }
    }

    /// 키와 모델이 다 있어 대화할 수 있는지.
    pub fn ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    pub fn settings(&self) -> AiFile {
        lock(&self.settings).clone()
    }

    /// 설정을 바꾸고 파일에 쓴다. 저장에 실패해도 바꾼 값은 이번 실행 동안 유지하고, 이유를 남겨 설정 창에 보여 준다.
    /// 멈춰 있던 행동 지휘는 바뀐 설정으로 다시 해 본다.
    pub fn update(&self, change: impl FnOnce(&mut AiFile)) {
        let mut settings = lock(&self.settings);
        change(&mut settings);
        self.ready.store(setup_service::ready(&settings), Ordering::Relaxed);
        *lock(&self.halted) = None;
        let error = self.settings_store.write(&setup_service::to_text(&settings)).err().map(|error| error.to_string());
        if let Some(error) = &error
        {
            log::error!("AI 설정 파일을 저장하지 못했다({}): {}", self.settings_store.path().display(), error);
        }
        *lock(&self.save_error) = error;
    }

    pub fn client(&self) -> Result<&dyn LlmClient, String> {
        self.client.as_deref().map_err(Clone::clone)
    }

    pub fn keys(&self) -> Arc<dyn KeyStore> {
        self.keys.clone()
    }

    pub fn cached_key(&self) -> Option<String> {
        lock(&self.key).clone()
    }

    pub fn cache_key(&self, key: Option<String>) {
        *lock(&self.key) = key;
    }

    pub fn models(&self) -> Vec<ModelProfile> {
        lock(&self.models).items.clone()
    }

    /// 업체에게 받은 모델 목록(또는 받지 못한 이유)을 기억한다. 받지 못했으면 전에 받은 목록은 그대로 둔다.
    pub fn set_models(&self, result: Result<Vec<ModelProfile>, String>) {
        let mut models = lock(&self.models);
        match result
        {
            Ok(items) => *models = ModelList { items, error: None },
            Err(error) => models.error = Some(error),
        }
    }

    pub fn forget_models(&self) {
        *lock(&self.models) = ModelList::default();
    }

    pub fn turns(&self) -> Vec<Turn> {
        lock(&self.conversation).clone()
    }

    /// 새 차례들(주고받은 두 차례, 또는 펫이 먼저 건넨 말)을 대화에 더하고 파일에 쓴다. 저장에 실패해도 이번 실행 동안은 기억한다.
    pub fn remember(&self, turns: impl IntoIterator<Item = Turn>) {
        let mut conversation = lock(&self.conversation);
        conversation_service::append(&mut conversation, turns, self.config.stored_turns);
        let error = self.conversation_store.save(&conversation).err();
        if let Some(error) = &error
        {
            log::warn!("대화 기록을 저장하지 못했다({}): {}", self.conversation_store.path(), error);
        }
        *lock(&self.save_error) = error;
    }

    /// 지난 대화를 모두 지운다. 파일을 비우지 못하면 기억도 그대로 둔다.
    pub fn forget(&self) -> Result<(), String> {
        let mut conversation = lock(&self.conversation);
        self.conversation_store.clear()?;
        conversation.clear();
        *lock(&self.save_error) = None;
        Ok(())
    }

    /// 사용자의 말에 답하기를 시작한다. 이미 답을 기다리는 중이면 None이다.
    pub fn begin(&self) -> Option<BusyGuard<'_>> {
        self.busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| BusyGuard(&self.busy))
    }

    /// 사용자의 말에 답을 기다리는 중인지.
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// 업체에 보낸 요청 하나를 세고 파일에 쓴다. day는 오늘 날짜(today)다. 답을 받지 못했으면 횟수만 센다.
    pub fn record_usage(&self, day: &str, call: Call, reply: Option<&LlmReply>) {
        let mut usage = lock(&self.usage);
        usage_service::record(&mut usage, day, call, reply);
        if let Err(error) = self.usage_store.write(&usage_service::to_text(&usage))
        {
            log::warn!("AI 사용량 파일을 저장하지 못했다({}): {}", self.usage_store.path().display(), error);
        }
    }

    /// day 기준의 사용량. 날이 바뀌었으면 오늘 치는 0이다.
    pub fn usage(&self, day: &str) -> UsageFile {
        let mut usage = lock(&self.usage);
        usage_service::roll(&mut usage, day);
        usage.clone()
    }

    /// 업체가 계획 요청을 받지 않아 행동 지휘를 멈춘다. 설정을 바꾸면 다시 해 본다.
    pub fn halt(&self, reason: String) {
        *lock(&self.halted) = Some(reason);
    }

    pub fn halted(&self) -> Option<String> {
        lock(&self.halted).clone()
    }

    /// 설정 창의 AI 탭에 보낼 내용.
    pub fn view(&self) -> AiView {
        let settings = self.settings();
        let models = lock(&self.models);
        let model_view = |model: &ModelProfile| ModelView { id: model.id.clone(), name: model.name.clone() };
        AiView {
            provider: settings.provider,
            providers: [Provider::Claude].iter().map(|provider| ProviderView { id: *provider, label: provider.label().to_string(), console_url: provider.console_url().to_string() }).collect(),
            has_key: settings.has_key,
            model: settings.model.as_ref().map(model_view),
            models: models.items.iter().map(model_view).collect(),
            models_error: models.error.clone(),
            extra_prompt: settings.extra_prompt.clone(),
            max_prompt_chars: self.config.max_prompt_chars,
            ready: setup_service::ready(&settings),
            turn_count: lock(&self.conversation).len(),
            memory_error: self.conversation_store.load_error(),
            file_path: self.settings_store.path().display().to_string(),
            memory_path: self.conversation_store.path(),
            save_error: lock(&self.save_error).clone(),
            direction: DirectionView {
                interval_range: self.config.plan_interval_range,
                daily_limit_range: self.config.daily_limit_range,
                speak_gap_range: self.config.speak_gap_range,
                unavailable: setup_service::direction_unavailable(&settings).map(str::to_string),
                halted: self.halted(),
                idle_seconds: self.config.idle_seconds as u32,
                settings: settings.direction,
            },
            usage: self.usage(&today()),
        }
    }

    /// 시험용 상태. 파일은 directory 아래에 두고, 키 저장소와 업체 클라이언트는 받은 것을 쓴다.
    #[cfg(test)]
    pub fn for_test(directory: &Path, keys: Arc<dyn KeyStore>, client: Box<dyn LlmClient>) -> Self {
        Self::new(AiConfig::default(), directory, keys, Ok(client))
    }
}

/// AI 상태를 만들어 등록한다. 설정과 지난 대화를 파일에서 읽는다. 키체인은 여기서 읽지 않는다.
pub fn start(app: &AppHandle) -> tauri::Result<Arc<AiState>> {
    let config = AiConfig::default();
    let directory = app.path().app_config_dir()?;
    let keys: Arc<dyn KeyStore> = Arc::new(KeychainStore::new(&app.config().identifier));
    let client = ClaudeClient::new(&config).map(|client| Box::new(client) as Box<dyn LlmClient>);
    if let Err(error) = &client
    {
        log::error!("AI 요청을 보낼 수 없다: {}", error);
    }
    let state = Arc::new(AiState::new(config, &directory, keys, client));
    log::info!("AI 대화: {} (지난 대화 {}차례)", if state.ready() { "쓸 수 있다" } else { "키나 모델이 없어 꺼져 있다" }, state.turns().len());
    log::info!("AI 행동 지휘: {}", if setup_service::can_direct(&state.settings()) { "켜져 있다" } else { "꺼져 있다" });
    app.manage(state.clone());
    Ok(state)
}
