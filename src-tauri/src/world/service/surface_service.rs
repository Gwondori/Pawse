//! 창/모니터 정보로부터 발판 목록을 계산한다.

use crate::utils::geometry::{intersect_spans, subtract_span, Rect, Span};
use crate::world::model::config::WorldConfig;
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey, WindowInfo};

/// 발판 목록을 만든다.
///
/// 각 모니터의 아랫변(설정에 따라 작업 영역 또는 화면)은 바닥 발판이 되고, Dock 윗변은 Dock 발판이 되며,
/// 각 창의 윗변 중 앞쪽 창에 가려지지 않은 구간은 창 발판이 된다. windows는 앞에서 뒤 순서로 정렬되어 있어야 한다.
pub fn build_surfaces(windows: &[WindowInfo], monitors: &[MonitorArea], dock: Option<&Rect>, config: &WorldConfig) -> Vec<Surface> {
    let mut surfaces: Vec<Surface> = monitors.iter().map(|monitor| ground_surface(monitor, config)).collect();
    if let Some(surface) = dock.and_then(|dock| dock_surface(dock, monitors))
    {
        surfaces.push(surface);
    }

    for (order, window) in windows.iter().enumerate()
    {
        if window.frame.width < config.min_window_width || window.frame.height < config.min_window_height
        {
            continue;
        }
        let y = window.frame.top();
        let visible = visible_spans(&windows[..order], window, y);
        let on_screen = intersect_spans(&visible, &work_spans_at(monitors, y));
        let spans: Vec<Span> = on_screen.into_iter().filter(|span| span.width() >= config.min_span_width).collect();
        if !spans.is_empty()
        {
            surfaces.push(Surface { key: SurfaceKey::Window(window.id), y, spans });
        }
    }
    surfaces
}

/// 모니터 아랫변을 바닥 발판으로 만든다. 바닥은 창에 가려지지 않는다.
fn ground_surface(monitor: &MonitorArea, config: &WorldConfig) -> Surface {
    let area = if config.ground_at_screen_bottom
    {
        &monitor.bounds
    }
    else
    {
        &monitor.work
    };
    Surface { key: SurfaceKey::Ground(monitor.index), y: area.bottom(), spans: vec![area.horizontal_span()] }
}

/// Dock 윗변을 발판으로 만든다. Dock은 모든 창보다 앞에 있으므로 가려지지 않는다.
/// 자동 숨김 등으로 윗변이 화면 밖에 있으면 만들지 않는다.
fn dock_surface(dock: &Rect, monitors: &[MonitorArea]) -> Option<Surface> {
    let y = dock.top();
    let screens: Vec<Span> = monitors.iter().filter(|monitor| monitor.bounds.contains_y(y)).map(|monitor| monitor.bounds.horizontal_span()).collect();
    let spans = intersect_spans(&[dock.horizontal_span()], &screens);
    if spans.is_empty()
    {
        None
    }
    else
    {
        Some(Surface { key: SurfaceKey::Dock, y, spans })
    }
}

/// 앞쪽 창들에 가려진 부분을 제외한 윗변 구간을 반환한다.
fn visible_spans(front: &[WindowInfo], window: &WindowInfo, y: f64) -> Vec<Span> {
    let mut spans = vec![window.frame.horizontal_span()];
    for other in front
    {
        if other.frame.contains_y(y)
        {
            spans = subtract_span(&spans, &other.frame.horizontal_span());
        }
    }
    spans
}

/// 높이 y에서 화면에 보이는 가로 구간(모니터 작업 영역 기준)을 반환한다.
fn work_spans_at(monitors: &[MonitorArea], y: f64) -> Vec<Span> {
    monitors.iter().filter(|monitor| monitor.work.contains_y(y)).map(|monitor| monitor.work.horizontal_span()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::geometry::Rect;

    fn monitor() -> MonitorArea {
        MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0), scale: 1.0 }
    }

    fn window(id: u64, x: f64, y: f64, width: f64, height: f64) -> WindowInfo {
        WindowInfo { id, frame: Rect::new(x, y, width, height) }
    }

    fn find(surfaces: &[Surface], key: SurfaceKey) -> Option<&Surface> {
        surfaces.iter().find(|surface| surface.key == key)
    }

    fn ground_config(at_screen_bottom: bool) -> WorldConfig {
        WorldConfig { ground_at_screen_bottom: at_screen_bottom, ..WorldConfig::default() }
    }

    #[test]
    fn ground_is_bottom_of_work_area() {
        let surfaces = build_surfaces(&[], &[monitor()], None, &ground_config(false));
        let ground = find(&surfaces, SurfaceKey::Ground(0)).unwrap();
        assert_eq!(ground.y, 725.0);
        assert_eq!(ground.spans, vec![Span::new(0.0, 1000.0)]);
    }

    #[test]
    fn ground_can_be_bottom_of_screen() {
        let surfaces = build_surfaces(&[], &[monitor()], None, &ground_config(true));
        let ground = find(&surfaces, SurfaceKey::Ground(0)).unwrap();
        assert_eq!(ground.y, 800.0);
        assert_eq!(ground.spans, vec![Span::new(0.0, 1000.0)]);
    }

    #[test]
    fn dock_top_edge_becomes_a_surface() {
        let dock = Rect::new(300.0, 740.0, 400.0, 50.0);
        let surfaces = build_surfaces(&[], &[monitor()], Some(&dock), &WorldConfig::default());
        let surface = find(&surfaces, SurfaceKey::Dock).unwrap();
        assert_eq!(surface.y, 740.0);
        assert_eq!(surface.spans, vec![Span::new(300.0, 700.0)]);
    }

    #[test]
    fn dock_hidden_below_screen_is_ignored() {
        let dock = Rect::new(300.0, 820.0, 400.0, 50.0);
        let surfaces = build_surfaces(&[], &[monitor()], Some(&dock), &WorldConfig::default());
        assert!(find(&surfaces, SurfaceKey::Dock).is_none());
    }

    #[test]
    fn front_window_hides_part_of_back_window_top_edge() {
        let windows = [window(1, 300.0, 100.0, 200.0, 300.0), window(2, 100.0, 200.0, 600.0, 300.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        let back = find(&surfaces, SurfaceKey::Window(2)).unwrap();
        assert_eq!(back.spans, vec![Span::new(100.0, 300.0), Span::new(500.0, 700.0)]);
    }

    #[test]
    fn window_above_edge_does_not_hide_it() {
        let windows = [window(1, 100.0, 50.0, 600.0, 100.0), window(2, 100.0, 200.0, 600.0, 300.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        let back = find(&surfaces, SurfaceKey::Window(2)).unwrap();
        assert_eq!(back.spans, vec![Span::new(100.0, 700.0)]);
    }

    #[test]
    fn edge_outside_monitor_is_clipped() {
        let windows = [window(1, 900.0, 300.0, 400.0, 200.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        let surface = find(&surfaces, SurfaceKey::Window(1)).unwrap();
        assert_eq!(surface.spans, vec![Span::new(900.0, 1000.0)]);
    }

    #[test]
    fn edge_in_menu_bar_area_is_dropped() {
        let windows = [window(1, 100.0, 10.0, 400.0, 200.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        assert!(find(&surfaces, SurfaceKey::Window(1)).is_none());
    }

    #[test]
    fn narrow_leftover_is_dropped() {
        let windows = [window(1, 110.0, 100.0, 600.0, 300.0), window(2, 100.0, 200.0, 600.0, 300.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        assert!(find(&surfaces, SurfaceKey::Window(2)).is_none());
    }

    #[test]
    fn small_window_is_ignored() {
        let windows = [window(1, 100.0, 100.0, 50.0, 20.0)];
        let surfaces = build_surfaces(&windows, &[monitor()], None, &WorldConfig::default());
        assert!(find(&surfaces, SurfaceKey::Window(1)).is_none());
    }
}
