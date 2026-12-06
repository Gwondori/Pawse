//! 업체(LLM)와 주고받는 값. 업체마다 다른 요청 형식은 어댑터가 이 값에서 만든다.

use std::fmt;

use crate::ai::model::dto::ModelProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LlmMessage {
    pub role: LlmRole,
    pub text: String,
}

/// 답 하나를 받기 위한 요청.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmRequest {
    pub model: ModelProfile,
    pub system: String,
    /// 지난 대화와 이번 말. 사용자의 말로 시작하고 사용자의 말로 끝난다.
    pub messages: Vec<LlmMessage>,
    /// 답이 따라야 할 JSON 스키마. 모델이 구조화 출력을 받을 때만 넣는다.
    pub schema: Option<serde_json::Value>,
    pub max_tokens: u32,
    /// system이 요청마다 같아서, 업체가 그 부분을 캐시에 두고 다음 요청에서 싸게 다시 읽게 한다.
    pub cache_system: bool,
}

/// 답이 끝난 이유.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmStop {
    Done,
    /// 최대 토큰에 걸려 답이 중간에 끊겼다.
    Truncated,
    /// 업체의 안전 장치가 답하기를 거절했다.
    Refused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LlmReply {
    pub text: String,
    pub stop: LlmStop,
    /// 실제로 답한 모델. 거절 대체가 일어나면 요청한 모델과 다르다.
    pub model: String,
    /// 캐시를 거치지 않은 입력 토큰 수.
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// 캐시에서 읽은 입력 토큰 수와 캐시에 새로 쓴 입력 토큰 수.
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

/// 답을 받지 못한 이유.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmError {
    /// 키가 틀렸거나 지워졌다.
    Auth,
    /// 결제나 잔액 문제.
    Billing,
    /// 이 키로는 할 수 없는 요청이다.
    Permission(String),
    /// 고른 모델이 없거나 이 키로는 쓸 수 없다.
    ModelNotFound,
    /// 사용 한도에 걸렸다.
    RateLimited,
    /// 업체 서버가 붐빈다.
    Overloaded,
    /// 요청이 잘못됐다. 업체가 알려 준 이유를 담는다.
    BadRequest(String),
    /// 업체 서버 오류. 상태 코드와 이유를 담는다.
    Server(u16, String),
    /// 연결하지 못했다(망 차단, 프록시, 인증서 등).
    Network(String),
    /// 시간 안에 답이 오지 않았다.
    Timeout,
    /// 답을 해석하지 못했다.
    Malformed(String),
}

impl LlmError {
    /// 잠시 뒤 같은 요청을 다시 보내 볼 만한 실패인지.
    pub fn retryable(&self) -> bool {
        matches!(self, LlmError::RateLimited | LlmError::Overloaded | LlmError::Server(..) | LlmError::Network(_))
    }

    /// 말풍선에 띄울 짧은 말. 자세한 이유는 Display(대화창, 설정 창, 로그)로 본다.
    pub fn bubble_text(&self) -> &'static str {
        match self
        {
            LlmError::Auth => "키가 맞지 않대…",
            LlmError::Billing => "결제 문제가 있대…",
            LlmError::Permission(_) => "이 키로는 안 된대…",
            LlmError::ModelNotFound => "고른 모델을 못 찾겠어…",
            LlmError::RateLimited => "지금은 한도가 찼대…",
            LlmError::Overloaded | LlmError::Server(..) => "저쪽이 너무 바쁜가 봐…",
            LlmError::BadRequest(_) | LlmError::Malformed(_) => "말이 잘 안 통했어…",
            LlmError::Network(_) => "밖이랑 연결이 안 돼…",
            LlmError::Timeout => "대답이 너무 늦어…",
        }
    }
}

impl fmt::Display for LlmError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self
        {
            LlmError::Auth => write!(formatter, "API 키가 올바르지 않거나 지워진 키다. 설정의 AI 탭에서 키를 다시 넣는다."),
            LlmError::Billing => write!(formatter, "업체 계정의 결제나 잔액에 문제가 있다. 업체 콘솔에서 확인한다."),
            LlmError::Permission(reason) => write!(formatter, "이 키로는 할 수 없는 요청이다: {}", reason),
            LlmError::ModelNotFound => write!(formatter, "고른 모델이 없거나 이 키로는 쓸 수 없다. 설정의 AI 탭에서 모델 목록을 새로 받아 다시 고른다."),
            LlmError::RateLimited => write!(formatter, "사용 한도에 걸렸다. 잠시 뒤 다시 해 보거나 업체 콘솔에서 한도를 확인한다."),
            LlmError::Overloaded => write!(formatter, "업체 서버가 붐빈다. 잠시 뒤 다시 해 본다."),
            LlmError::BadRequest(reason) => write!(formatter, "업체가 요청을 받지 않았다: {}", reason),
            LlmError::Server(status, reason) => write!(formatter, "업체 서버 오류({}): {}", status, reason),
            LlmError::Network(reason) => write!(formatter, "업체 서버에 연결하지 못했다. 인터넷 연결과 회사망의 프록시·차단을 확인한다: {}", reason),
            LlmError::Timeout => write!(formatter, "시간 안에 답이 오지 않았다."),
            LlmError::Malformed(reason) => write!(formatter, "업체의 답을 해석하지 못했다: {}", reason),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_passing_failures_are_worth_another_try() {
        for error in [LlmError::RateLimited, LlmError::Overloaded, LlmError::Server(500, String::new()), LlmError::Network(String::new())]
        {
            assert!(error.retryable(), "{:?}", error);
        }
        for error in [LlmError::Auth, LlmError::Billing, LlmError::Permission(String::new()), LlmError::ModelNotFound, LlmError::BadRequest(String::new()), LlmError::Timeout, LlmError::Malformed(String::new())]
        {
            assert!(!error.retryable(), "{:?}", error);
        }
    }
}
