//! 업체 키를 OS 키체인에 둔다(macOS 키체인, Windows 자격 증명 관리자).
//!
//! macOS 키체인은 항목을 만든 앱을 서명으로 기억한다. 서명이 바뀐 실행 파일(개발 실행을 다시 빌드한 경우 등)이 읽으면 접근 확인 창이 뜬다.
//! Windows 자격 증명 관리자는 로그인 계정으로 암호화하며, 같은 계정의 프로그램이면 읽을 수 있다.

use keyring::Entry;

use super::KeyStore;
use crate::ai::model::dto::Provider;

pub struct KeychainStore {
    /// 키체인 항목의 서비스 이름. 앱 식별자를 쓴다.
    service: String,
}

impl KeychainStore {
    pub fn new(service: &str) -> Self {
        Self { service: service.to_string() }
    }

    fn entry(&self, provider: Provider) -> Result<Entry, String> {
        Entry::new(&self.service, provider.key_account()).map_err(|error| format!("키체인을 쓸 수 없다: {}", error))
    }
}

impl KeyStore for KeychainStore {
    fn load(&self, provider: Provider) -> Result<Option<String>, String> {
        match self.entry(provider)?.get_password()
        {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(format!("키체인에서 키를 읽지 못했다: {}", error)),
        }
    }

    fn save(&self, provider: Provider, key: &str) -> Result<(), String> {
        self.entry(provider)?.set_password(key).map_err(|error| format!("키체인에 키를 넣지 못했다: {}", error))
    }

    fn delete(&self, provider: Provider) -> Result<(), String> {
        match self.entry(provider)?.delete_credential()
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("키체인에서 키를 지우지 못했다: {}", error)),
        }
    }
}
