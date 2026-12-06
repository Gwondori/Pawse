//! AI 설정 파일과 대화 기록 파일의 형식, 설정 창과 대화창에 보내는 값.

use serde::{Deserialize, Serialize};

use crate::habitat::model::dto::SpeciesView;

/// AI 설정 파일 형식의 버전.
pub const AI_FILE_VERSION: u32 = 1;
/// 대화 기록 파일 형식의 버전. 모르는 버전의 파일은 읽지 않고 덮어쓰지도 않는다.
pub const CONVERSATION_VERSION: u32 = 1;
/// 사용량 파일 형식의 버전.
pub const USAGE_VERSION: u32 = 1;

/// AI 업체. 키체인 항목과 요청 형식이 업체마다 다르다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
}

impl Provider {
    /// 설정 창에 보이는 이름.
    pub fn label(self) -> &'static str {
        match self
        {
            Provider::Claude => "Claude (Anthropic)",
        }
    }

    /// 키체인 항목의 계정 이름. 바꾸면 저장해 둔 키를 찾지 못한다.
    pub fn key_account(self) -> &'static str {
        match self
        {
            Provider::Claude => "ai-key-claude",
        }
    }

    /// 키를 만들고 사용 한도를 거는 업체 콘솔 주소. 설정 창의 안내에 쓴다.
    pub fn console_url(self) -> &'static str {
        match self
        {
            Provider::Claude => "https://platform.claude.com",
        }
    }
}

/// 고른 모델과 그 모델이 받는 요청 옵션. 업체의 모델 목록에서 읽어 설정 파일에 적어 둔다.
/// 앱을 켤 때 업체에 다시 묻지 않고도 맞는 요청을 만들 수 있다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelProfile {
    pub id: String,
    pub name: String,
    /// 답의 최대 토큰 한도. 업체가 알려 주지 않으면 None이다.
    #[serde(default)]
    pub max_tokens: Option<u32>,
    /// 생각의 깊이를 낮게(low) 정할 수 있다. 짧은 대화라 받을 수 있으면 낮게 보낸다.
    #[serde(default)]
    pub low_effort: bool,
    /// 답을 JSON 스키마에 맞춰 받을 수 있다. 받을 수 있으면 말과 몸짓을 함께 받는다.
    #[serde(default)]
    pub structured_outputs: bool,
    /// 안전 장치가 답을 거절하면 업체가 다른 모델로 다시 답하게 할 수 있다.
    #[serde(default)]
    pub refusal_fallback: bool,
}

/// 행동 지휘(AI가 펫들의 할 일을 짜 주는 것)와 먼저 말 걸기 설정.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Direction {
    /// AI가 펫들의 행동 계획을 짠다. 꺼져 있으면 펫은 다음 행동을 무작위로 고른다. 켜 두는 동안 계획을 받을 때마다 업체 요금이 든다.
    pub enabled: bool,
    /// 계획을 새로 받는 간격(초).
    pub interval_seconds: u32,
    /// 하루에 계획을 받는 횟수의 상한. 넘으면 그날은 무작위로 움직인다.
    pub daily_limit: u32,
    /// 계획에 든 말을 펫이 먼저 건넨다. 꺼져 있으면 계획에 말을 넣지 않는다.
    pub speak_first: bool,
    /// 먼저 말을 건넨 뒤 다시 건네기까지 두는 최소 간격(분).
    pub speak_gap_minutes: u32,
}

impl Default for Direction {
    fn default() -> Self {
        // 요금이 드는 기능이라 사용자가 켜기 전에는 꺼져 있다. 2분 간격이면 하루 8시간에 240번이다.
        Self { enabled: false, interval_seconds: 120, daily_limit: 300, speak_first: true, speak_gap_minutes: 10 }
    }
}

/// AI 설정 파일 내용. 키는 여기에 두지 않고 OS 키체인에 둔다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub provider: Provider,
    /// 키체인에 키를 넣어 두었다. 앱을 켤 때 키체인을 읽지 않고도 대화를 쓸 수 있는지 알기 위해 적어 둔다.
    #[serde(default)]
    pub has_key: bool,
    #[serde(default)]
    pub model: Option<ModelProfile>,
    /// 기본 말투 지시 뒤에 붙여 보내는 사용자의 추가 프롬프트.
    #[serde(default)]
    pub extra_prompt: String,
    #[serde(default)]
    pub direction: Direction,
}

/// 대화에서 말한 쪽.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    User,
    Pet,
}

/// 대화의 한 차례.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub speaker: Speaker,
    /// 사용자의 말이면 말을 건 펫, 펫의 말이면 말한 펫. "솜이(토끼)", "이름 없는 말티즈"처럼 적는다.
    pub pet: String,
    pub text: String,
    /// 펫이 말과 함께 고른 몸짓 이름.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// 말한 때(유닉스 시각, 초).
    pub at: i64,
    /// 사용자의 말에 대한 답이 아니라 펫이 먼저 건넨 말이다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unprompted: bool,
}

/// 업체가 알려 준 토큰 수. 캐시에서 읽은 입력과 캐시에 쓴 입력은 값이 달라 따로 센다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tokens {
    /// 캐시를 거치지 않은 입력.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

/// 요청 횟수와 토큰 수의 합계.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tally {
    /// 대화로 보낸 요청 수.
    pub chats: u64,
    /// 행동 계획으로 보낸 요청 수.
    pub plans: u64,
    pub tokens: Tokens,
}

/// 사용량 파일 내용. 오늘 치는 날짜가 바뀌면 비운다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageFile {
    pub version: u32,
    /// today가 가리키는 날(사용자의 시간대, 2026-12-05 형식).
    pub day: String,
    pub today: Tally,
    /// 처음 적기 시작한 날과 그날부터의 합계.
    pub since: String,
    pub total: Tally,
}

/// 대화 기록 파일 내용. 펫이 몇 마리든 하나의 대화로 이어 간다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationFile {
    pub version: u32,
    pub turns: Vec<Turn>,
}

/// 설정 창의 모델 목록 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    pub id: String,
    pub name: String,
}

/// 설정 창의 업체 목록 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    pub id: Provider,
    pub label: String,
    pub console_url: String,
}

/// 설정 창의 AI 탭 전체 내용. 키 자체는 보내지 않고 있는지만 알린다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiView {
    pub provider: Provider,
    pub providers: Vec<ProviderView>,
    pub has_key: bool,
    /// 고른 모델.
    pub model: Option<ModelView>,
    /// 이번 실행에서 업체에게 받은 모델 목록. 아직 받지 않았으면 비어 있다.
    pub models: Vec<ModelView>,
    /// 모델 목록을 받지 못했으면 그 이유.
    pub models_error: Option<String>,
    pub extra_prompt: String,
    pub max_prompt_chars: usize,
    /// 키와 모델이 다 있어 대화할 수 있다.
    pub ready: bool,
    /// 기억하고 있는 대화의 차례 수.
    pub turn_count: usize,
    /// 대화 기록을 읽지 못했으면 그 이유. 이때는 기존 파일을 덮어쓰지 않도록 대화를 저장하지 않는다.
    pub memory_error: Option<String>,
    pub file_path: String,
    pub memory_path: String,
    /// 마지막 저장이 실패했으면 그 이유.
    pub save_error: Option<String>,
    pub direction: DirectionView,
    pub usage: UsageFile,
}

/// 설정 창에 보이는 행동 지휘 설정과 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectionView {
    #[serde(flatten)]
    pub settings: Direction,
    /// 고칠 수 있는 범위(최소, 최대).
    pub interval_range: (u32, u32),
    pub daily_limit_range: (u32, u32),
    pub speak_gap_range: (u32, u32),
    /// 지금 고른 모델로는 행동 지휘를 쓸 수 없으면 그 이유.
    pub unavailable: Option<String>,
    /// 업체가 요청을 받지 않아(키, 결제, 모델 문제 등) 계획 받기를 멈췄으면 그 이유. 설정을 바꾸면 다시 해 본다.
    pub halted: Option<String>,
    /// 사용자가 한동안 자리를 비워도 계획을 받지 않게 되기까지의 시간(초).
    pub idle_seconds: u32,
}

/// 대화창에 보여 주는 대화의 한 차례.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnView {
    pub speaker: Speaker,
    pub pet: String,
    pub text: String,
}

/// 대화창을 열 때 보내는 값.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    /// 말을 건 펫. "솜이(토끼)"처럼 적는다.
    pub pet: String,
    pub species: SpeciesView,
    pub ready: bool,
    pub max_input_chars: usize,
    /// 최근 대화. 오래된 것부터다.
    pub turns: Vec<TurnView>,
}

/// 펫의 답.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatReplyView {
    pub pet: String,
    pub text: String,
}
