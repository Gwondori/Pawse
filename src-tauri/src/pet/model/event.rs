//! 무리에서 일어난 일 가운데 밖(행동 계획을 짜는 쪽)에 알릴 만한 것.

use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum PetEvent {
    /// 사용자가 쓰다듬었다.
    Petted(u64),
    /// 사용자가 눌렀다(놀라 뛰거나, 쉬고 있었으면 일어난다).
    Poked(u64),
    /// 사용자가 들어 올렸다가 내려놓았다.
    Dropped(u64),
    /// 새로 화면에 왔다.
    Arrived(u64),
    /// 집으로 돌아가기 시작했다.
    Departing(u64),
    /// 계획 없이 졸거나 자다가 스스로 깼다.
    Woke(u64),
    /// 계획에 있던 말을 했다.
    Spoke { id: u64, text: Arc<str> },
}
