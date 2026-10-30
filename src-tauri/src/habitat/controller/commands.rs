//! 오버레이 프론트엔드가 호출하는 IPC 커맨드.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::{State, WebviewWindow};

use crate::habitat::adapter::channel_sink::ChannelSink;
use crate::habitat::model::dto::OverlaySnapshot;

/// 호출한 오버레이 창으로 스냅샷을 보내도록 Channel을 등록한다.
#[tauri::command]
pub fn subscribe_snapshot(window: WebviewWindow, sink: State<'_, Arc<ChannelSink>>, on_snapshot: Channel<OverlaySnapshot>) {
    sink.register(window.label(), on_snapshot);
}
