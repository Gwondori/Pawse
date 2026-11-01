//! Tauri 모니터 정보를 MonitorArea로 변환한다.
//!
//! Tauri는 physical pixel을 돌려주지만 macOS에서는 (CG point x 배율) 값이므로
//! 각 모니터의 배율로 나누면 CG 전역 point 좌표가 된다. 시뮬레이션은 이 point 좌표계를 사용한다.
//! Windows에서는 Win32 물리 px 그대로이므로, 창 목록과 커서도 점이 속한 모니터의 배율로 나눠 같은 좌표계로 맞춘다
//! (world::model::dto::physical_to_logical). 배율이 다른 모니터가 붙어 있으면 이 좌표계에서는 사이가 벌어지거나 겹친다.

use tauri::{AppHandle, Monitor};

use crate::utils::geometry::Rect;
use crate::world::model::dto::MonitorArea;

/// 연결된 모니터 목록을 읽는다.
pub fn read_monitors(app: &AppHandle) -> tauri::Result<Vec<MonitorArea>> {
    let monitors = app.available_monitors()?;
    Ok(monitors.iter().enumerate().map(|(index, monitor)| to_area(index, monitor)).collect())
}

fn to_area(index: usize, monitor: &Monitor) -> MonitorArea {
    let scale = monitor.scale_factor();
    let position = monitor.position();
    let size = monitor.size();
    let work = monitor.work_area();
    MonitorArea {
        index,
        bounds: Rect::new(f64::from(position.x) / scale, f64::from(position.y) / scale, f64::from(size.width) / scale, f64::from(size.height) / scale),
        work: Rect::new(f64::from(work.position.x) / scale, f64::from(work.position.y) / scale, f64::from(work.size.width) / scale, f64::from(work.size.height) / scale),
        scale,
    }
}
