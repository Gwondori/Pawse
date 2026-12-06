//! 서식지 루프가 펫을 두 번 누른 것을 알아챘을 때 대화창을 여는 연결.

use std::sync::Arc;

use tauri::AppHandle;

use super::window;
use crate::ai::AiState;
use crate::habitat::adapter::TalkPort;

pub struct ChatTalk {
    app: AppHandle,
    ai: Arc<AiState>,
}

impl ChatTalk {
    pub fn new(app: &AppHandle, ai: Arc<AiState>) -> Self {
        Self { app: app.clone(), ai }
    }
}

impl TalkPort for ChatTalk {
    fn enabled(&self) -> bool {
        self.ai.ready()
    }

    fn open(&self, pet_id: u64) {
        window::request_chat(&self.app, pet_id);
    }
}
