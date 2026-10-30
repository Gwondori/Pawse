//! 이동과 낙하, 착지를 처리한다.

use rand::Rng;

use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{Behavior, Footing, Rabbit};
use crate::rabbit::service::{behavior_service, lifecycle_service};
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

/// 토끼 한 마리를 dt초만큼 진행한다.
pub fn step(rabbit: &mut Rabbit, surfaces: &[Surface], monitors: &[MonitorArea], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    match rabbit.footing
    {
        Footing::Grounded { surface } => step_grounded(rabbit, surface, surfaces, config, dt, rng),
        Footing::Airborne { vx, vy } => step_airborne(rabbit, vx, vy, surfaces, monitors, config, dt, rng),
        // 잡혀 있는 동안의 위치는 무리가 커서를 따라 정한다.
        Footing::Held { .. } => {}
    }
}

fn step_grounded(rabbit: &mut Rabbit, key: SurfaceKey, surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    // 발판이 사라졌으면(창 닫힘, 다른 Space) 떨어진다.
    let surface = match surfaces.iter().find(|surface| surface.key == key)
    {
        Some(surface) => surface,
        None =>
        {
            start_fall(rabbit, 0.0, 0.0);
            return;
        }
    };
    // 창이 움직여도 x는 그대로 둔다. 서 있던 자리가 가려졌거나 창이 옆으로 밀려나 발밑이 비었으면 떨어진다.
    let span = match surface.span_at(rabbit.x)
    {
        Some(span) => span,
        None =>
        {
            start_fall(rabbit, 0.0, 0.0);
            return;
        }
    };
    rabbit.y = surface.y;

    behavior_service::advance(rabbit, config, dt, rng);
    if rabbit.behavior == Behavior::Walk
    {
        let speed = lifecycle_service::walk_speed(rabbit.stage, config);
        let next_x = rabbit.x + rabbit.facing.sign() * speed * dt;
        if span.contains(next_x)
        {
            rabbit.x = next_x;
        }
        else if has_footing_below(surfaces, key, next_x, surface.y) && rng.gen_bool(config.edge_drop_chance)
        {
            rabbit.x = next_x;
            start_fall(rabbit, rabbit.facing.sign() * speed, -config.hop_speed);
        }
        else
        {
            rabbit.facing = rabbit.facing.reversed();
            rabbit.x = span.clamp(next_x);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_airborne(rabbit: &mut Rabbit, vx: f64, vy: f64, surfaces: &[Surface], monitors: &[MonitorArea], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    let next_vy = (vy + config.gravity * dt).min(config.max_fall_speed);
    let next_x = rabbit.x + vx * dt;
    let next_y = rabbit.y + next_vy * dt;

    if next_vy > 0.0
    {
        if let Some(surface) = find_landing(surfaces, next_x, rabbit.y, next_y)
        {
            rabbit.x = next_x;
            rabbit.y = surface.y;
            rabbit.footing = Footing::Grounded { surface: surface.key };
            behavior_service::rest(rabbit, config, rng);
            return;
        }
    }
    rabbit.x = next_x;
    rabbit.y = next_y;
    rabbit.footing = Footing::Airborne { vx, vy: next_vy };

    if is_lost(rabbit, monitors, config)
    {
        rescue(rabbit, monitors, rng);
    }
}

/// from_y에서 to_y로 내려가는 동안 x 위치에서 처음 만나는 발판을 찾는다.
fn find_landing(surfaces: &[Surface], x: f64, from_y: f64, to_y: f64) -> Option<&Surface> {
    surfaces
        .iter()
        .filter(|surface| from_y <= surface.y && surface.y <= to_y && surface.span_at(x).is_some())
        .min_by(|a, b| a.y.total_cmp(&b.y))
}

/// 가장자리 너머 x 아래(같은 높이 포함)에 다른 발판이 있는지 확인한다. 없으면 뛰어내리지 않고 돌아선다.
fn has_footing_below(surfaces: &[Surface], current: SurfaceKey, x: f64, y: f64) -> bool {
    surfaces.iter().any(|surface| surface.key != current && surface.y >= y && surface.span_at(x).is_some())
}

fn start_fall(rabbit: &mut Rabbit, vx: f64, vy: f64) {
    rabbit.footing = Footing::Airborne { vx, vy };
}

/// 모든 화면보다 한참 아래로 떨어졌는지 확인한다. 모니터 사이 빈 공간으로 빠진 경우가 해당된다.
fn is_lost(rabbit: &Rabbit, monitors: &[MonitorArea], config: &SimConfig) -> bool {
    let lowest = monitors.iter().map(|monitor| monitor.bounds.bottom()).fold(f64::NEG_INFINITY, f64::max);
    lowest.is_finite() && rabbit.y > lowest + config.rescue_margin
}

/// 임의 모니터의 작업 영역 위쪽으로 옮겨 다시 떨어뜨린다.
fn rescue(rabbit: &mut Rabbit, monitors: &[MonitorArea], rng: &mut impl Rng) {
    if monitors.is_empty()
    {
        return;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    rabbit.x = rng.gen_range(span.start..span.end);
    rabbit.y = monitor.work.top();
    rabbit.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
    log::debug!("개체 {}가 화면 밖으로 떨어져 모니터 {}로 옮겼다.", rabbit.id, monitor.index);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::model::coat::{Coat, CoatPattern, FurColor};
    use crate::rabbit::model::rabbit::{Facing, LifeStage};
    use crate::utils::geometry::{Rect, Span};
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    const DT: f64 = 1.0 / 60.0;

    fn monitor() -> MonitorArea {
        MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0) }
    }

    fn rabbit_at(x: f64, y: f64, footing: Footing) -> Rabbit {
        Rabbit {
            id: 1,
            coat: Coat { color: FurColor::Chestnut, pattern: CoatPattern::Solid },
            stage: LifeStage::Adult,
            age: 0.0,
            x,
            y,
            facing: Facing::Right,
            behavior: Behavior::Idle,
            behavior_left: 100.0,
            footing,
        }
    }

    fn window_surface(id: u64, y: f64, span: Span) -> Surface {
        Surface { key: SurfaceKey::Window(id), y, spans: vec![span] }
    }

    #[test]
    fn falling_rabbit_lands_on_window_edge() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0))];
        let mut rabbit = rabbit_at(200.0, 100.0, Footing::Airborne { vx: 0.0, vy: 0.0 });
        for _ in 0..120
        {
            step(&mut rabbit, &surfaces, &[monitor()], &config, DT, &mut rng);
        }
        assert_eq!((rabbit.x, rabbit.y), (200.0, 300.0));
        assert_eq!(rabbit.footing, Footing::Grounded { surface: SurfaceKey::Window(9) });
    }

    #[test]
    fn grounded_rabbit_keeps_x_when_window_moves() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut rabbit = rabbit_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let moved = [window_surface(9, 350.0, Span::new(150.0, 550.0))];
        step(&mut rabbit, &moved, &[monitor()], &config, DT, &mut rng);
        assert_eq!((rabbit.x, rabbit.y), (200.0, 350.0));
        assert!(!rabbit.is_airborne());
    }

    #[test]
    fn rabbit_falls_when_window_slides_out_from_under() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut rabbit = rabbit_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let moved = [window_surface(9, 350.0, Span::new(400.0, 800.0))];
        step(&mut rabbit, &moved, &[monitor()], &config, DT, &mut rng);
        assert!(rabbit.is_airborne());
        assert_eq!(rabbit.x, 200.0);
    }

    #[test]
    fn rabbit_falls_when_window_disappears() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut rabbit = rabbit_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        step(&mut rabbit, &[], &[monitor()], &config, DT, &mut rng);
        assert!(rabbit.is_airborne());
    }

    #[test]
    fn rabbit_falls_when_spot_gets_covered() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut rabbit = rabbit_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let covered = [Surface { key: SurfaceKey::Window(9), y: 300.0, spans: vec![Span::new(100.0, 150.0), Span::new(250.0, 500.0)] }];
        step(&mut rabbit, &covered, &[monitor()], &config, DT, &mut rng);
        assert!(rabbit.is_airborne());
    }

    #[test]
    fn walking_rabbit_never_leaves_span_without_falling() {
        let config = SimConfig { edge_drop_chance: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let span = Span::new(100.0, 160.0);
        let surfaces = [window_surface(9, 300.0, span)];
        let mut rabbit = rabbit_at(150.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        rabbit.behavior = Behavior::Walk;
        for _ in 0..3600
        {
            step(&mut rabbit, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert!(!rabbit.is_airborne());
            assert!(span.contains(rabbit.x));
        }
    }

    #[test]
    fn rabbit_turns_back_at_edge_of_the_world() {
        let config = SimConfig { edge_drop_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut rabbit = rabbit_at(990.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        rabbit.behavior = Behavior::Walk;
        for _ in 0..60
        {
            step(&mut rabbit, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert!(!rabbit.is_airborne());
        }
    }

    #[test]
    fn rabbit_jumps_down_when_something_is_below() {
        let config = SimConfig { edge_drop_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let ground = Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] };
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 200.0)), ground];
        let mut rabbit = rabbit_at(199.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        rabbit.behavior = Behavior::Walk;
        let mut left_window = false;
        for _ in 0..120
        {
            step(&mut rabbit, &surfaces, &[monitor()], &config, DT, &mut rng);
            left_window |= rabbit.is_airborne();
        }
        assert!(left_window);
        assert_eq!(rabbit.y, 725.0);
    }

    #[test]
    fn lost_rabbit_is_rescued_onto_a_monitor() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut rabbit = rabbit_at(5000.0, 2000.0, Footing::Airborne { vx: 0.0, vy: 0.0 });
        step(&mut rabbit, &[], &[monitor()], &config, DT, &mut rng);
        assert_eq!(rabbit.y, 25.0);
        assert!(monitor().work.horizontal_span().contains(rabbit.x));
    }
}
