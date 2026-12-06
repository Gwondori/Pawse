//! 대화 기록을 별도 파일(conversation.json)에 둔다. 읽지 못한 파일은 사용자가 기억을 지우기 전까지 덮어쓰지 않는다.

use std::sync::{Mutex, PoisonError};

use crate::ai::model::dto::Turn;
use crate::ai::service::conversation_service;
use crate::settings::adapter::settings_file::SettingsFileStore;

pub struct ConversationStore {
    file: SettingsFileStore,
    /// 파일을 읽지 못했으면 그 이유. 남아 있는 동안은 저장하지 않는다.
    load_error: Mutex<Option<String>>,
}

impl ConversationStore {
    /// 파일을 읽어 저장소와 지난 대화를 반환한다. 파일이 없으면 빈 대화다.
    pub fn load(file: SettingsFileStore) -> (Self, Vec<Turn>) {
        let (turns, load_error) = match file.read()
        {
            Ok(Some(text)) => match conversation_service::parse(&text)
            {
                Ok(turns) => (turns, None),
                Err(error) => (Vec::new(), Some(error)),
            },
            Ok(None) => (Vec::new(), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        if let Some(error) = &load_error
        {
            log::warn!("대화 기록을 읽지 못했다({}): {}", file.path().display(), error);
        }
        (Self { file, load_error: Mutex::new(load_error) }, turns)
    }

    pub fn path(&self) -> String {
        self.file.path().display().to_string()
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// 대화를 파일에 쓴다. 기존 파일을 읽지 못한 상태면 덮어쓰지 않고 실패한다.
    pub fn save(&self, turns: &[Turn]) -> Result<(), String> {
        if let Some(error) = self.load_error()
        {
            return Err(format!("대화 기록을 읽지 못해 저장하지 않는다: {}", error));
        }
        self.file.write(&conversation_service::to_text(turns)).map_err(|error| error.to_string())
    }

    /// 대화를 비운다. 사용자가 기억을 지우라고 한 것이므로 읽지 못했던 파일도 빈 대화로 덮어쓴다.
    pub fn clear(&self) -> Result<(), String> {
        self.file.write(&conversation_service::to_text(&[])).map_err(|error| error.to_string())?;
        *self.load_error.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::dto::Speaker;

    fn file(name: &str) -> SettingsFileStore {
        let directory = std::env::temp_dir().join(format!("pawse-conversation-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&directory);
        SettingsFileStore::new(directory.join("conversation.json"))
    }

    fn turn(text: &str) -> Turn {
        Turn { speaker: Speaker::User, pet: "솜이(토끼)".to_string(), text: text.to_string(), action: None, at: 1_700_000_000, unprompted: false }
    }

    #[test]
    fn a_saved_conversation_comes_back_after_a_restart() {
        let (store, turns) = ConversationStore::load(file("roundtrip"));
        assert!(turns.is_empty() && store.load_error().is_none());
        store.save(&[turn("안녕"), turn("뭐 해?")]).unwrap();
        let (reloaded, turns) = ConversationStore::load(SettingsFileStore::new(store.path().into()));
        assert_eq!(turns, [turn("안녕"), turn("뭐 해?")]);
        assert!(reloaded.load_error().is_none());
        let _ = std::fs::remove_dir_all(std::path::Path::new(&store.path()).parent().unwrap());
    }

    #[test]
    fn an_unreadable_file_is_kept_until_the_user_clears_the_memory() {
        let file = file("broken");
        file.write("{ 깨진 파일").unwrap();
        let (store, turns) = ConversationStore::load(file);
        assert!(turns.is_empty() && store.load_error().is_some());
        assert!(store.save(&[turn("안녕")]).is_err());
        assert_eq!(std::fs::read_to_string(store.path()).unwrap(), "{ 깨진 파일");
        store.clear().unwrap();
        assert!(store.load_error().is_none());
        store.save(&[turn("안녕")]).unwrap();
        let (_, turns) = ConversationStore::load(SettingsFileStore::new(store.path().into()));
        assert_eq!(turns, [turn("안녕")]);
        let _ = std::fs::remove_dir_all(std::path::Path::new(&store.path()).parent().unwrap());
    }
}
