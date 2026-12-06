//! 업체 서버, OS 키체인, 파일 입출력. 서비스는 아래 인터페이스만 보고, 테스트에서는 가짜 구현으로 바꾼다.

pub mod claude;
pub mod conversation_file;
pub mod keychain;

use std::future::Future;
use std::pin::Pin;

use crate::ai::model::dto::{ModelProfile, Provider};
use crate::ai::model::llm::{LlmError, LlmReply, LlmRequest};

/// 트레이트 객체로 쓸 수 있는 비동기 반환값.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 업체(LLM) 하나와 통신하는 인터페이스. 업체를 늘릴 때 이것을 구현한다.
pub trait LlmClient: Send + Sync {
    /// 이 키로 쓸 수 있는 모델과 모델별 요청 옵션을 받는다. 키가 맞는지 확인하는 데도 쓴다.
    fn list_models<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Vec<ModelProfile>, LlmError>>;

    /// 답 하나를 받는다.
    fn complete<'a>(&'a self, key: &'a str, request: &'a LlmRequest) -> BoxFuture<'a, Result<LlmReply, LlmError>>;
}

/// 업체 키를 보관하는 인터페이스. 키는 파일에 쓰지 않는다.
pub trait KeyStore: Send + Sync {
    /// 저장해 둔 키. 없으면 None이다.
    fn load(&self, provider: Provider) -> Result<Option<String>, String>;
    fn save(&self, provider: Provider, key: &str) -> Result<(), String>;
    /// 키를 지운다. 이미 없어도 성공이다.
    fn delete(&self, provider: Provider) -> Result<(), String>;
}
