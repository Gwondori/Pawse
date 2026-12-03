//! Tauri Channel로 스냅샷을 보내는 SnapshotSink 구현.

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::ipc::Channel;

use super::SnapshotSink;
use crate::habitat::model::dto::OverlaySnapshot;

struct Subscriber {
    channel: Channel<OverlaySnapshot>,
    /// 마지막으로 보낸 스냅샷. 펫이 모두 가만히 있을 때 같은 내용을 반복해서 보내지 않기 위해 둔다.
    last_sent: Option<OverlaySnapshot>,
}

/// 오버레이 창 label별 Channel 등록부.
#[derive(Default)]
pub struct ChannelSink {
    subscribers: Mutex<HashMap<String, Subscriber>>,
}

impl ChannelSink {
    /// 오버레이의 Channel을 등록한다. 같은 창이 다시 등록하면(새로고침 등) 교체하고 다음 스냅샷을 반드시 보낸다.
    pub fn register(&self, overlay: &str, channel: Channel<OverlaySnapshot>) {
        if let Ok(mut subscribers) = self.subscribers.lock()
        {
            subscribers.insert(overlay.to_string(), Subscriber { channel, last_sent: None });
        }
        log::debug!("오버레이 {} 의 스냅샷 채널을 등록했다.", overlay);
    }

    /// 닫은 오버레이의 Channel을 지운다. 같은 label의 창을 다시 열면 그 창이 새로 등록한다.
    pub fn forget(&self, overlay: &str) {
        if let Ok(mut subscribers) = self.subscribers.lock()
        {
            subscribers.remove(overlay);
        }
    }
}

impl SnapshotSink for ChannelSink {
    fn publish(&self, overlay: &str, snapshot: OverlaySnapshot) {
        let mut subscribers = match self.subscribers.lock()
        {
            Ok(subscribers) => subscribers,
            Err(poisoned) => poisoned.into_inner(),
        };
        let subscriber = match subscribers.get_mut(overlay)
        {
            Some(subscriber) => subscriber,
            None => return,
        };
        if subscriber.last_sent.as_ref() == Some(&snapshot)
        {
            return;
        }
        match subscriber.channel.send(snapshot.clone())
        {
            Ok(()) => subscriber.last_sent = Some(snapshot),
            Err(error) => log::warn!("오버레이 {} 로 스냅샷을 보내지 못했다: {}", overlay, error),
        }
    }
}
