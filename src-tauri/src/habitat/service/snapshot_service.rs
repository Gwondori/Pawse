//! 모니터 하나에 해당하는 스냅샷을 만든다.

use crate::habitat::model::dto::{OverlaySnapshot, PatternView, Pose, RabbitView, SurfaceKind, SurfaceView};
use crate::rabbit::model::coat::CoatPattern;
use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{Behavior, LifeStage, Rabbit};
use crate::rabbit::service::lifecycle_service;
use crate::utils::geometry::{Rect, Span};
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

/// monitor 영역에 보이는 토끼(와 선택적으로 발판)를 모니터 기준 좌표로 변환한다.
pub fn build(rabbits: &[Rabbit], surfaces: &[Surface], monitor: &MonitorArea, config: &SimConfig, show_surfaces: bool) -> OverlaySnapshot {
    let origin = &monitor.bounds;
    let views = rabbits.iter().filter_map(|rabbit| rabbit_view(rabbit, origin, config)).collect();
    let lines = if show_surfaces
    {
        surfaces.iter().flat_map(|surface| surface_views(surface, origin)).collect()
    }
    else
    {
        Vec::new()
    };
    OverlaySnapshot { rabbits: views, surfaces: lines }
}

fn rabbit_view(rabbit: &Rabbit, origin: &Rect, config: &SimConfig) -> Option<RabbitView> {
    let size = lifecycle_service::body_size(rabbit.stage, config);
    let body = Rect::new(rabbit.x - size / 2.0, rabbit.y - size, size, size);
    if !body.intersects(origin)
    {
        return None;
    }
    let pose = if rabbit.is_airborne()
    {
        Pose::Fall
    }
    else if rabbit.behavior == Behavior::Walk
    {
        Pose::Walk
    }
    else
    {
        Pose::Idle
    };
    Some(RabbitView {
        id: rabbit.id,
        x: rabbit.x - origin.x,
        y: rabbit.y - origin.y,
        size,
        fur_color: rabbit.coat.color.rgb(),
        pattern: pattern_view(rabbit.coat.pattern),
        facing: rabbit.facing.sign(),
        pose,
        baby: rabbit.stage == LifeStage::Baby,
    })
}

fn pattern_view(pattern: CoatPattern) -> PatternView {
    match pattern
    {
        CoatPattern::Solid => PatternView::Solid,
        CoatPattern::Dutch => PatternView::Dutch,
        CoatPattern::Broken => PatternView::Broken,
    }
}

fn surface_views(surface: &Surface, origin: &Rect) -> Vec<SurfaceView> {
    if !origin.contains_y(surface.y)
    {
        return Vec::new();
    }
    let kind = match surface.key
    {
        SurfaceKey::Window(_) => SurfaceKind::Window,
        SurfaceKey::Ground(_) => SurfaceKind::Ground,
        SurfaceKey::Dock => SurfaceKind::Dock,
    };
    let screen = origin.horizontal_span();
    surface
        .spans
        .iter()
        .filter_map(|span| span.intersect(&screen))
        .map(|span: Span| SurfaceView { kind, x1: span.start - origin.x, x2: span.end - origin.x, y: surface.y - origin.y })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::model::coat::{Coat, CoatPattern, FurColor};
    use crate::rabbit::model::rabbit::{Facing, Footing};

    fn second_monitor() -> MonitorArea {
        MonitorArea { index: 1, bounds: Rect::new(1000.0, 0.0, 800.0, 600.0), work: Rect::new(1000.0, 0.0, 800.0, 600.0) }
    }

    fn rabbit_at(x: f64, y: f64) -> Rabbit {
        Rabbit {
            id: 1,
            coat: Coat { color: FurColor::Blue, pattern: CoatPattern::Dutch },
            stage: LifeStage::Adult,
            age: 0.0,
            x,
            y,
            facing: Facing::Right,
            behavior: Behavior::Idle,
            behavior_left: 1.0,
            footing: Footing::Grounded { surface: SurfaceKey::Ground(1) },
        }
    }

    #[test]
    fn rabbit_is_converted_to_monitor_local_coordinates() {
        let snapshot = build(&[rabbit_at(1100.0, 500.0)], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.rabbits.len(), 1);
        assert_eq!((snapshot.rabbits[0].x, snapshot.rabbits[0].y), (100.0, 500.0));
        assert_eq!(snapshot.rabbits[0].fur_color, FurColor::Blue.rgb());
        assert_eq!(snapshot.rabbits[0].pattern, PatternView::Dutch);
    }

    #[test]
    fn rabbit_on_other_monitor_is_skipped() {
        let snapshot = build(&[rabbit_at(300.0, 500.0)], &[], &second_monitor(), &SimConfig::default(), false);
        assert!(snapshot.rabbits.is_empty());
    }

    #[test]
    fn rabbit_crossing_monitor_border_is_drawn_on_both_sides() {
        let rabbit = rabbit_at(1005.0, 500.0);
        let snapshot = build(&[rabbit], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.rabbits.len(), 1);
    }

    #[test]
    fn surfaces_are_hidden_unless_requested() {
        let surface = Surface { key: SurfaceKey::Window(3), y: 300.0, spans: vec![Span::new(1200.0, 1500.0)] };
        let hidden = build(&[], std::slice::from_ref(&surface), &second_monitor(), &SimConfig::default(), false);
        assert!(hidden.surfaces.is_empty());
        let shown = build(&[], &[surface], &second_monitor(), &SimConfig::default(), true);
        assert_eq!(shown.surfaces, vec![SurfaceView { kind: SurfaceKind::Window, x1: 200.0, x2: 500.0, y: 300.0 }]);
    }
}
