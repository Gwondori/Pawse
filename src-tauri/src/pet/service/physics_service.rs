//! 이동과 낙하, 착지를 처리한다.

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Footing, Pet};
use crate::pet::service::{behavior_service, lifecycle_service};
use crate::pet::service::spacing_service::{self, Reservation};
use crate::utils::geometry::Span;
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

#[derive(Default)]
pub struct MovementContext<'a> {
    pub peers: &'a [Pet],
    pub reservations: &'a [Reservation],
    /// 공동 행동 중에는 무작위 다음 행동과 다른 발판으로의 점프를 고르지 않는다.
    pub managed: bool,
    /// 공동 행동이 정한 멈출 x(따라가기, 낮잠 자리). 걸어도 이 지점을 넘어가지 않는다.
    pub target_x: Option<f64>,
}

/// 단독 개체 물리 테스트도 실제 무리와 같은 경로를 사용한다.
#[cfg(test)]
pub fn step(pet: &mut Pet, surfaces: &[Surface], monitors: &[MonitorArea], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    step_in_colony(pet, surfaces, monitors, config, dt, rng, &MovementContext::default());
}

/// 펫 한 마리를 dt초만큼 진행한다. 앞서 움직인 이웃의 위치도 함께 반영한다.
pub fn step_in_colony(pet: &mut Pet, surfaces: &[Surface], monitors: &[MonitorArea], config: &SimConfig, dt: f64, rng: &mut impl Rng, context: &MovementContext<'_>) {
    match pet.footing
    {
        Footing::Grounded { surface } => step_grounded(pet, surface, surfaces, config, dt, rng, context),
        Footing::Airborne { vx, vy } => step_airborne(pet, vx, vy, surfaces, monitors, config, dt, rng, context),
        // 잡혀 있는 동안의 위치는 무리가 커서를 따라 정한다.
        Footing::Held { .. } => {}
    }
}

fn step_grounded(pet: &mut Pet, key: SurfaceKey, surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng, context: &MovementContext<'_>) {
    if let Behavior::Leave { off_edge } = pet.behavior
    {
        step_leaving(pet, off_edge, key, surfaces, config, dt);
        return;
    }
    if pet.behavior == Behavior::Enter
    {
        step_entering(pet, key, surfaces, config, dt, rng);
        return;
    }
    // 발판이 사라졌으면(창 닫힘, 다른 Space) 떨어진다.
    let surface = match surfaces.iter().find(|surface| surface.key == key)
    {
        Some(surface) => surface,
        None =>
        {
            start_fall(pet, 0.0, 0.0);
            return;
        }
    };
    // 창이 움직여도 x는 그대로 둔다. 서 있던 자리가 가려졌거나 창이 옆으로 밀려나 발밑이 비었으면 떨어진다.
    let span = match surface.span_at(pet.x)
    {
        Some(span) => span,
        None =>
        {
            start_fall(pet, 0.0, 0.0);
            return;
        }
    };
    pet.y = surface.y;

    // 웅크리기가 끝나면 정해 둔 속도로 뛰어오른다.
    if let Behavior::Crouch(launch) = pet.behavior
    {
        pet.behavior_left -= dt;
        if pet.behavior_left <= 0.0
        {
            pet.behavior = Behavior::Idle;
            start_fall(pet, launch.vx, launch.vy);
        }
        return;
    }

    // 다음 행동을 새로 고르는 순간, 옆에 더 높은 발판이 있으면 가끔 그리로 뛰어오른다.
    let previous_behavior = pet.behavior;
    if !context.managed && behavior_service::advance_among(pet, context.peers, config, dt, rng) && rng.gen_bool(config.jump_chance)
    {
        if let Some((target_x, target_y)) = find_jump_target(pet, surfaces, config)
        {
            behavior_service::crouch(pet, target_x, target_y, config);
            return;
        }
    }
    // 눕는 순간 몸이 넓어져 옆 개체를 덮게 된다면 이번에는 서서 쉰다.
    if previous_behavior != pet.behavior && matches!(pet.behavior, Behavior::Lounge(_)) && spacing_service::empty_x(pet, surface, pet.x, context.peers, context.reservations, config) != Some(pet.x)
    {
        behavior_service::rest(pet, config, rng);
    }
    // 몸이 발판 밖으로 걸친 채(가장자리에 착지, 창이 밀려남) 쉬려 하면 먼저 몸이 다 올라설 때까지 안쪽으로 걷는다.
    // 걷다가 막혀서 멈춘 경우는 제외한다. 다시 걸어도 같은 자리에서 막힌다.
    if previous_behavior != pet.behavior
        && !context.managed
        && !matches!(previous_behavior, Behavior::Walk | Behavior::Run)
        && matches!(pet.behavior, Behavior::Idle | Behavior::Fidget(_) | Behavior::Lounge(_))
    {
        step_back_on(pet, span, config);
    }
    let speed = match pet.behavior
    {
        Behavior::Walk => lifecycle_service::walk_speed(config),
        Behavior::Run => lifecycle_service::run_speed(config),
        _ => 0.0,
    };
    if speed > 0.0
    {
        let mut wanted_x = pet.x + pet.facing.sign() * speed * dt;
        if let Some(target) = context.target_x
        {
            wanted_x = if wanted_x > pet.x { wanted_x.min(target).max(pet.x) } else { wanted_x.max(target).min(pet.x) };
        }
        let next_x = spacing_service::limit_x(pet, wanted_x, pet.y, context.peers, surfaces, context.reservations, config);
        if next_x != wanted_x
        {
            pet.x = next_x;
            pet.facing = pet.facing.reversed();
            behavior_service::rest(pet, config, rng);
            return;
        }
        // 더 높은 발판 아래로 들어서려는 참이면 가끔 그 위로 뛰어오른다.
        if let Some((target_x, target_y)) = find_step_up(pet, next_x, surfaces, config)
        {
            if !context.managed && rng.gen_bool(config.jump_ahead_chance)
            {
                behavior_service::crouch(pet, target_x, target_y, config);
                return;
            }
        }
        // 몸 전체가 발판 위에 있는 범위 안에서 걷는다. 걸친 채 서 있었으면 안쪽으로 가는 것만 된다.
        // 몸 앞쪽이 발판 끝에 닿으면 아래에 받아 줄 발판이 있을 때 가끔 뛰어내리고, 아니면 돌아선다.
        let stand = lifecycle_service::standing_span(span, pet.species.body_size(config));
        if overhang(stand, next_x) <= overhang(stand, pet.x)
        {
            pet.x = next_x;
        }
        else if let Some(vx) = edge_hop_vx(pet, span, key, surfaces, speed, config).filter(|_| !context.managed && rng.gen_bool(config.edge_drop_chance))
        {
            start_fall(pet, vx, -config.hop_speed);
        }
        else
        {
            pet.facing = pet.facing.reversed();
            if stand.contains(pet.x)
            {
                pet.x = stand.clamp(next_x);
            }
        }
    }
}

/// x가 몸 전체가 올라서는 범위(stand)에서 벗어난 거리. 범위 안이면 0이다.
fn overhang(stand: Span, x: f64) -> f64 {
    (x - stand.clamp(x)).abs()
}

/// 발판 밖으로 걸친 만큼 안쪽으로 걷게 한다. 몸이 다 올라서 있으면 그대로 둔다.
fn step_back_on(pet: &mut Pet, span: Span, config: &SimConfig) {
    let inside_x = lifecycle_service::standing_span(span, pet.species.body_size(config)).clamp(pet.x);
    let distance = (pet.x - inside_x).abs();
    let speed = lifecycle_service::walk_speed(config);
    if distance > 0.0 && speed > 0.0
    {
        pet.facing = if inside_x < pet.x { Facing::Left } else { Facing::Right };
        pet.behavior = Behavior::Walk;
        pet.behavior_left = distance / speed;
    }
}

/// 바라보는 쪽 발판 끝에서 뛰어내릴 때의 가로 속도. 튀어 올랐다가 이 높이로 돌아올 때 몸 전체가 발판 끝을 지나 있도록 정한다.
/// 그보다 빨리 가고 있었으면 그 속도 그대로다. 끝 너머 아래에 받아 줄 발판이 없거나, 튀어 오르는 속도가 0이라 끝을 넘지 못하면 None이다.
fn edge_hop_vx(pet: &Pet, span: Span, key: SurfaceKey, surfaces: &[Surface], speed: f64, config: &SimConfig) -> Option<f64> {
    let sign = pet.facing.sign();
    let edge = if sign > 0.0 { span.end } else { span.start };
    let clear_x = edge + sign * pet.species.body_size(config) / 2.0;
    let airtime = 2.0 * config.hop_speed / config.gravity;
    if !(airtime > 0.0 && airtime.is_finite()) || !has_footing_below(surfaces, key, clear_x, pet.y)
    {
        return None;
    }
    Some(sign * speed.max((clear_x - pet.x).abs() / airtime))
}

/// 떠나는 펫이 바라보는 쪽으로 달린다. 다른 펫을 피하지 않고 지나친다.
/// 발판 끝에 닿으면 그 너머 아래에 다른 발판이 있을 때 뛰어내리고, 없으면(화면 끝) 그 높이 그대로 화면 밖까지 달린다.
fn step_leaving(pet: &mut Pet, off_edge: bool, key: SurfaceKey, surfaces: &[Surface], config: &SimConfig, dt: f64) {
    let speed = lifecycle_service::run_speed(config);
    let next_x = pet.x + pet.facing.sign() * speed * dt;
    if off_edge
    {
        pet.x = next_x;
        return;
    }
    let Some(surface) = surfaces.iter().find(|surface| surface.key == key) else {
        start_fall(pet, pet.facing.sign() * speed, 0.0);
        return;
    };
    let Some(span) = surface.span_at(pet.x) else {
        start_fall(pet, pet.facing.sign() * speed, 0.0);
        return;
    };
    pet.y = surface.y;
    pet.x = next_x;
    if span.contains(next_x)
    {
        return;
    }
    if has_footing_below(surfaces, key, next_x, surface.y)
    {
        start_fall(pet, pet.facing.sign() * speed, -config.hop_speed);
    }
    else
    {
        pet.behavior = Behavior::Leave { off_edge: true };
    }
}

/// 놀러 온 펫이 바라보는 쪽으로 걸어 들어온다. 화면 밖(발판 밖)에서도 발판 높이 그대로 걷고, 다른 펫을 피하지 않는다.
/// 몸 가운데가 든 구간에서 몸 전체가 올라서는 자리에 닿으면 보통 걷기로 바뀐다. 구간이 몸보다 좁아졌으면 그 가운데에 닿았을 때 바뀐다.
/// 그 사이 발판이 사라지거나(모니터 변경, 창 닫힘) 올라설 구간이 걷는 쪽 몸 절반 안에 없어지면(다른 창에 가려짐, 창이 밀려남) 떨어지고,
/// 화면 밖이면 길 잃은 펫으로 되돌린다. 그러지 않으면 올라설 곳 없이 그 높이로 화면을 가로질러 끝없이 걷는다.
fn step_entering(pet: &mut Pet, key: SurfaceKey, surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    let Some(surface) = surfaces.iter().find(|surface| surface.key == key) else {
        start_fall(pet, 0.0, 0.0);
        return;
    };
    let sign = pet.facing.sign();
    let size = pet.species.body_size(config);
    pet.y = surface.y;
    pet.x += sign * lifecycle_service::walk_speed(config) * dt;
    match surface.span_at(pet.x)
    {
        Some(span) =>
        {
            let stand = lifecycle_service::standing_span(span, size);
            let reached = if sign > 0.0 { pet.x >= stand.start } else { pet.x <= stand.end };
            if reached
            {
                behavior_service::walk(pet, config, rng);
            }
        }
        // 아직 구간에 닿지 않았다. 들어설 때는 구간 끝에서 몸 절반 밖에 서므로, 구간 끝이 그보다 멀면 올라설 곳이 없어진 것이다.
        None =>
        {
            let reachable = surface.spans.iter().any(|span| {
                let gap = if sign > 0.0 { span.start - pet.x } else { pet.x - span.end };
                (0.0..=size / 2.0).contains(&gap)
            });
            if !reachable
            {
                start_fall(pet, 0.0, 0.0);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_airborne(pet: &mut Pet, vx: f64, vy: f64, surfaces: &[Surface], monitors: &[MonitorArea], config: &SimConfig, dt: f64, rng: &mut impl Rng, context: &MovementContext<'_>) {
    let next_vy = (vy + config.gravity * dt).min(config.max_fall_speed);
    let next_y = pet.y + next_vy * dt;
    let wanted_x = pet.x + vx * dt;
    // 드나드는 펫(떠나는 중, 뛰어 들어오는 중)은 다른 펫을 피하지 않는다.
    let next_x = if pet.is_passing() { wanted_x } else { spacing_service::limit_x(pet, wanted_x, next_y, context.peers, surfaces, context.reservations, config) };
    let vx = if next_x == wanted_x { vx } else { 0.0 };

    if next_vy > 0.0
    {
        if let Some(surface) = find_landing(surfaces, next_x, pet.y, next_y)
        {
            let landing_x = if pet.is_passing() { Some(next_x) } else { spacing_service::empty_x(pet, surface, next_x, context.peers, context.reservations, config) };
            if let Some(x) = landing_x
            {
                pet.x = x;
                pet.y = surface.y;
                pet.footing = Footing::Grounded { surface: surface.key };
                // 달려 나가다 뛰어내린 펫은 착지 동작 없이 계속 달린다.
                if !matches!(pet.behavior, Behavior::Leave { .. })
                {
                    behavior_service::land(pet, config);
                }
                return;
            }
        }
    }
    pet.x = next_x;
    pet.y = next_y;
    pet.footing = Footing::Airborne { vx, vy: next_vy };

    // 떠나는 펫은 화면 밖으로 떨어져도 되돌리지 않는다. 무리가 화면을 벗어난 것으로 보고 뺀다.
    if !pet.departing && is_lost(pet, monitors, config)
    {
        rescue(pet, monitors, rng);
    }
}

/// from_y에서 to_y로 내려가는 동안 x 위치에서 처음 만나는 발판을 찾는다.
fn find_landing(surfaces: &[Surface], x: f64, from_y: f64, to_y: f64) -> Option<&Surface> {
    surfaces
        .iter()
        .filter(|surface| from_y <= surface.y && surface.y <= to_y && surface.span_at(x).is_some())
        .min_by(|a, b| a.y.total_cmp(&b.y))
}

/// 뛰어오를 만한 높이(jump_min_rise~jump_max_rise 위)에 있고 몸이 올라설 만큼 넓은 발판 구간.
fn reachable_spans<'a>(pet: &'a Pet, surfaces: &'a [Surface], config: &'a SimConfig) -> impl Iterator<Item = (&'a Surface, Span)> + 'a {
    surfaces
        .iter()
        .filter(move |surface| surface.y <= pet.y - config.jump_min_rise && surface.y >= pet.y - config.jump_max_rise)
        .flat_map(|surface| surface.spans.iter().map(move |span| (surface, *span)))
        .filter(move |(_, span)| span.width() >= pet.species.body_size(config))
}

/// 서 있는 자리에서 뛰어오를 만한 더 높은 발판 위의 착지점을 찾는다. 가장 가까운 곳을 고른다.
/// 창은 옆에 있어야 한다(지금 x가 그 구간 밖). 바로 위의 창으로 뛰면 창 앞면을 뚫고 오르는 것처럼 보인다.
/// Dock은 오버레이보다 앞에 그려져 펫이 그 뒤에 가려지므로, 바로 아래(Dock 뒤)에서 솟아올라도 된다.
/// 착지점은 몸 전체가 올라서는 범위(구간 끝에서 몸 절반만큼 안쪽) 안이다.
fn find_jump_target(pet: &Pet, surfaces: &[Surface], config: &SimConfig) -> Option<(f64, f64)> {
    reachable_spans(pet, surfaces, config)
        .filter_map(|(surface, span)| {
            let stand = lifecycle_service::standing_span(span, pet.species.body_size(config));
            if !span.contains(pet.x)
            {
                Some((if span.end <= pet.x { stand.end } else { stand.start }, surface.y))
            }
            else if surface.key == SurfaceKey::Dock
            {
                Some((stand.clamp(pet.x), surface.y))
            }
            else
            {
                None
            }
        })
        .filter(|(x, _)| (x - pet.x).abs() <= config.jump_reach)
        .min_by(|a, b| (a.0 - pet.x).abs().total_cmp(&(b.0 - pet.x).abs()))
}

/// 걷던 펫이 next_x로 가면 더 높은 발판 구간 아래로 들어서게 될 때, 그 구간에 들어서는 쪽 끝의 착지점을 반환한다.
fn find_step_up(pet: &Pet, next_x: f64, surfaces: &[Surface], config: &SimConfig) -> Option<(f64, f64)> {
    reachable_spans(pet, surfaces, config)
        .find(|(_, span)| !span.contains(pet.x) && span.contains(next_x))
        .map(|(surface, span)| {
            let stand = lifecycle_service::standing_span(span, pet.species.body_size(config));
            (if next_x > pet.x { stand.start } else { stand.end }, surface.y)
        })
}

/// 가장자리 너머 x 아래(같은 높이 포함)에 다른 발판이 있는지 확인한다. 없으면 뛰어내리지 않고 돌아선다.
fn has_footing_below(surfaces: &[Surface], current: SurfaceKey, x: f64, y: f64) -> bool {
    surfaces.iter().any(|surface| surface.key != current && surface.y >= y && surface.span_at(x).is_some())
}

fn start_fall(pet: &mut Pet, vx: f64, vy: f64) {
    pet.footing = Footing::Airborne { vx, vy };
}

/// 모든 화면보다 한참 아래로 떨어졌는지 확인한다. 모니터 사이 빈 공간으로 빠진 경우가 해당된다.
fn is_lost(pet: &Pet, monitors: &[MonitorArea], config: &SimConfig) -> bool {
    let lowest = monitors.iter().map(|monitor| monitor.bounds.bottom()).fold(f64::NEG_INFINITY, f64::max);
    lowest.is_finite() && pet.y > lowest + config.rescue_margin
}

/// 임의 모니터의 작업 영역 위쪽으로 옮겨 다시 떨어뜨린다. 화면 밖으로 떨어진 펫과, 서 있던 화면이 사라진 펫을 데려올 때 쓴다.
pub fn rescue(pet: &mut Pet, monitors: &[MonitorArea], rng: &mut impl Rng) {
    if monitors.is_empty()
    {
        return;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    pet.x = rng.gen_range(span.start..span.end);
    pet.y = monitor.work.top();
    pet.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
    log::debug!("개체 {}를 모니터 {} 위쪽으로 옮겨 다시 떨어뜨린다.", pet.id, monitor.index);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::species::Species;
    use crate::pet::model::pet::Facing;
    use crate::utils::geometry::{Rect, Span};
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    const DT: f64 = 1.0 / 60.0;

    fn monitor() -> MonitorArea {
        MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0), scale: 1.0 }
    }

    fn pet_at(x: f64, y: f64, footing: Footing) -> Pet {
        Pet {
            id: 1,
            species: Species::Rabbit,
            coat: Coat { color: FurColor::Chestnut, pattern: CoatPattern::Solid },
            x,
            y,
            facing: Facing::Right,
            behavior: Behavior::Idle,
            behavior_left: 100.0,
            footing,
            curiosity_cooldown: 0.0,
            departing: false,
            speech: None,
            attention_left: 0.0,
            plan: None,
            family_id: None,
        }
    }

    fn window_surface(id: u64, y: f64, span: Span) -> Surface {
        Surface { key: SurfaceKey::Window(id), y, spans: vec![span] }
    }

    fn ground_surface() -> Surface {
        Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] }
    }

    fn leaving(mut pet: Pet) -> Pet {
        pet.departing = true;
        pet.behavior = Behavior::Leave { off_edge: false };
        pet
    }

    #[test]
    fn leaving_pet_jumps_off_a_window_and_keeps_running() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0)), ground_surface()];
        let mut pet = leaving(pet_at(480.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) }));
        let mut flew = false;
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            flew |= pet.is_airborne();
            if pet.footing == (Footing::Grounded { surface: SurfaceKey::Ground(0) })
            {
                break;
            }
        }
        assert!(flew);
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        // 착지 동작 없이 계속 달린다.
        assert_eq!(pet.behavior, Behavior::Leave { off_edge: false });
        assert!(pet.x > 500.0);
    }

    #[test]
    fn leaving_pet_runs_past_the_screen_edge_at_the_same_height() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let surfaces = [ground_surface()];
        let mut pet = leaving(pet_at(990.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) }));
        for _ in 0..30
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
        }
        assert_eq!(pet.behavior, Behavior::Leave { off_edge: true });
        assert!(pet.is_grounded());
        assert_eq!(pet.y, 725.0);
        assert!(pet.x > 1000.0 + config.body_size / 2.0);
    }

    #[test]
    fn leaving_pet_is_not_rescued_when_it_falls_off_screen() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = leaving(pet_at(200.0, 1500.0, Footing::Airborne { vx: 0.0, vy: 0.0 }));
        step(&mut pet, &[], &[monitor()], &config, DT, &mut rng);
        assert!(pet.y > 1500.0);
    }

    #[test]
    fn falling_pet_lands_on_window_edge() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0))];
        let mut pet = pet_at(200.0, 100.0, Footing::Airborne { vx: 0.0, vy: 0.0 });
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
        }
        assert_eq!((pet.x, pet.y), (200.0, 300.0));
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(9) });
    }

    #[test]
    fn grounded_pet_keeps_x_when_window_moves() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = pet_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let moved = [window_surface(9, 350.0, Span::new(150.0, 550.0))];
        step(&mut pet, &moved, &[monitor()], &config, DT, &mut rng);
        assert_eq!((pet.x, pet.y), (200.0, 350.0));
        assert!(!pet.is_airborne());
    }

    #[test]
    fn pet_falls_when_window_slides_out_from_under() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = pet_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let moved = [window_surface(9, 350.0, Span::new(400.0, 800.0))];
        step(&mut pet, &moved, &[monitor()], &config, DT, &mut rng);
        assert!(pet.is_airborne());
        assert_eq!(pet.x, 200.0);
    }

    #[test]
    fn pet_falls_when_window_disappears() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = pet_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        step(&mut pet, &[], &[monitor()], &config, DT, &mut rng);
        assert!(pet.is_airborne());
    }

    #[test]
    fn pet_falls_when_spot_gets_covered() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = pet_at(200.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let covered = [Surface { key: SurfaceKey::Window(9), y: 300.0, spans: vec![Span::new(100.0, 150.0), Span::new(250.0, 500.0)] }];
        step(&mut pet, &covered, &[monitor()], &config, DT, &mut rng);
        assert!(pet.is_airborne());
    }

    #[test]
    fn walking_pet_never_leaves_span_without_falling() {
        let config = SimConfig { edge_drop_chance: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let span = Span::new(100.0, 160.0);
        let surfaces = [window_surface(9, 300.0, span)];
        let mut pet = pet_at(150.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.behavior = Behavior::Walk;
        for _ in 0..3600
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert!(!pet.is_airborne());
            assert!(span.contains(pet.x));
        }
    }

    #[test]
    fn running_pet_covers_ground_much_faster_than_walking() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut moved = Vec::new();
        for behavior in [Behavior::Walk, Behavior::Run]
        {
            let mut pet = pet_at(100.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
            pet.behavior = behavior;
            pet.facing = Facing::Right;
            for _ in 0..30
            {
                step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            }
            moved.push(pet.x - 100.0);
        }
        let expected = lifecycle_service::run_speed(&config) / lifecycle_service::walk_speed(&config);
        assert!((moved[1] / moved[0] - expected).abs() < 1e-9);
        assert!(expected > 5.0);
    }

    #[test]
    fn pet_turns_back_at_edge_of_the_world() {
        let config = SimConfig { edge_drop_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut pet = pet_at(990.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        pet.behavior = Behavior::Walk;
        for _ in 0..60
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert!(!pet.is_airborne());
        }
    }

    #[test]
    fn pet_jumps_down_when_something_is_below() {
        let config = SimConfig { edge_drop_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let ground = Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] };
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 200.0)), ground];
        let mut pet = pet_at(199.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.behavior = Behavior::Walk;
        let mut left_window = false;
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            left_window |= pet.is_airborne();
        }
        assert!(left_window);
        assert_eq!(pet.y, 725.0);
    }

    #[test]
    fn walking_pet_turns_back_before_its_body_hangs_over_the_edge() {
        let config = SimConfig { edge_drop_chance: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let span = Span::new(100.0, 500.0);
        let surfaces = [window_surface(9, 300.0, span), ground_surface()];
        let mut pet = pet_at(450.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.behavior = Behavior::Walk;
        let half = config.body_size / 2.0;
        let mut turned = 0;
        let mut facing = pet.facing;
        for _ in 0..1500
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(9) });
            assert!(pet.x - half >= span.start - 1e-9 && pet.x + half <= span.end + 1e-9, "몸이 발판 밖으로 걸쳤다: x={}", pet.x);
            if pet.facing != facing
            {
                turned += 1;
                facing = pet.facing;
            }
        }
        // 양쪽 끝에서 한 번씩 돌아섰다.
        assert!(turned >= 2, "{}", turned);
    }

    #[test]
    fn pet_hops_off_where_its_body_meets_the_edge_and_clears_the_platform() {
        let config = SimConfig { edge_drop_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0)), ground_surface()];
        let mut pet = pet_at(455.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.behavior = Behavior::Walk;
        let half = config.body_size / 2.0;
        let mut launch_x = None;
        for _ in 0..240
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            if launch_x.is_none() && pet.is_airborne()
            {
                launch_x = Some(pet.x);
            }
            if pet.footing == (Footing::Grounded { surface: SurfaceKey::Ground(0) })
            {
                break;
            }
        }
        let launch_x = launch_x.expect("뛰어내리지 않았다");
        assert!(launch_x <= 500.0 - half + 1e-9, "몸 앞쪽이 끝에 닿기 전에 뛰어야 한다: {}", launch_x);
        // 창 위로 다시 내려앉지 않고 몸이 창 끝을 다 지나 바닥에 닿는다.
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        assert!(pet.x - half >= 500.0, "{}", pet.x);
    }

    #[test]
    fn pet_does_not_hop_off_when_it_cannot_bounce() {
        let config = SimConfig { edge_drop_chance: 1.0, hop_speed: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0)), ground_surface()];
        let mut pet = pet_at(455.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.behavior = Behavior::Walk;
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(9) });
        }
        assert_eq!(pet.facing, Facing::Left);
    }

    #[test]
    fn pet_that_lands_hanging_over_an_edge_steps_back_on() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [window_surface(9, 300.0, Span::new(100.0, 500.0))];
        let mut pet = pet_at(490.0, 200.0, Footing::Airborne { vx: 0.0, vy: 0.0 });
        let mut landed_at = None;
        for _ in 0..300
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            if landed_at.is_none() && pet.is_grounded()
            {
                landed_at = Some(pet.x);
            }
        }
        // 착지할 때는 제자리에 내려앉고, 그 뒤에 걸어서 올라선다.
        assert_eq!(landed_at, Some(490.0));
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(9) });
        let limit = 500.0 - config.body_size / 2.0 + lifecycle_service::walk_speed(&config) * DT;
        assert!(pet.x <= limit + 1e-9, "x={}", pet.x);
    }

    #[test]
    fn an_entering_pet_walks_in_at_ground_height_and_then_walks_on() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let half = config.body_size / 2.0;
        let surfaces = [ground_surface()];
        let mut pet = pet_at(-half, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        pet.behavior = Behavior::Enter;
        let step_x = lifecycle_service::walk_speed(&config) * DT;
        let mut entered_at = None;
        for _ in 0..600
        {
            let before = pet.x;
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Ground(0) });
            assert_eq!(pet.y, 725.0);
            if pet.behavior != Behavior::Enter
            {
                entered_at = Some(pet.x);
                break;
            }
            assert!((pet.x - before - step_x).abs() < 1e-9, "걸어 들어오는 동안은 한 방향으로 걷는다");
        }
        // 몸 전체가 바닥에 올라선 순간 보통 걷기로 바뀐다.
        let x = entered_at.expect("걸어 들어오지 못했다");
        assert!(x >= half && x < half + step_x + 1e-9, "x={}", x);
        assert_eq!(pet.behavior, Behavior::Walk);
        assert_eq!(pet.facing, Facing::Right);
    }

    /// 오른쪽 화면 끝 밖에서 왼쪽을 보고 창 윗변(높이 300)으로 걸어 들어오는 펫. 구간 끝(1000)에서 몸 절반 밖에 선다.
    fn entering_from_the_right(species: Species, config: &SimConfig) -> Pet {
        let mut pet = pet_at(1000.0 + species.body_size(config) / 2.0, 300.0, Footing::Grounded { surface: SurfaceKey::Window(9) });
        pet.species = species;
        pet.facing = Facing::Left;
        pet.behavior = Behavior::Enter;
        pet
    }

    /// 들어오는 동안 구간이 몸보다 좁아져도(다른 창이 안쪽을 가림) 구간 가운데에서 들어오기를 끝낸다. 그 높이로 구간을 지나쳐 허공을 걷지 않는다.
    #[test]
    fn an_entering_pet_stops_entering_on_a_ledge_narrower_than_its_body() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let species = Species::Maltese;
        let ledge = Span::new(1000.0 - species.body_size(&config) + 2.0, 1000.0);
        let surfaces = [window_surface(9, 300.0, ledge), ground_surface()];
        let mut pet = entering_from_the_right(species, &config);
        let step_x = lifecycle_service::walk_speed(&config) * DT;
        let middle = (ledge.start + ledge.end) / 2.0;
        let mut entered_at = None;
        for _ in 0..600
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            if pet.behavior != Behavior::Enter
            {
                entered_at = Some(pet.x);
                break;
            }
            assert_eq!((pet.footing, pet.y), (Footing::Grounded { surface: SurfaceKey::Window(9) }, 300.0));
        }
        let x = entered_at.expect("들어오기를 끝내지 못하고 계속 걸었다");
        assert!(x <= middle && x > middle - step_x - 1e-9, "x={}", x);
        assert_eq!(pet.behavior, Behavior::Walk);
    }

    /// 들어오는 동안 올라설 구간이 멀어지면(화면 끝 쪽이 다른 창에 가려짐) 떨어진다. 화면 밖에서 떨어진 펫은 화면 안으로 되돌려져 바닥에 선다.
    #[test]
    fn an_entering_pet_falls_when_its_ledge_is_no_longer_within_reach() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let species = Species::Rabbit;
        let mut pet = entering_from_the_right(species, &config);
        let open = [window_surface(9, 300.0, Span::new(600.0, 1000.0)), ground_surface()];
        for _ in 0..5
        {
            step(&mut pet, &open, &[monitor()], &config, DT, &mut rng);
        }
        assert_eq!((pet.behavior, pet.footing), (Behavior::Enter, Footing::Grounded { surface: SurfaceKey::Window(9) }));

        let covered = [window_surface(9, 300.0, Span::new(600.0, 800.0)), ground_surface()];
        step(&mut pet, &covered, &[monitor()], &config, DT, &mut rng);
        assert!(pet.is_airborne(), "올라설 구간이 몸 절반보다 멀어졌는데 떨어지지 않았다");
        let mut landed = false;
        for _ in 0..2000
        {
            step(&mut pet, &covered, &[monitor()], &config, DT, &mut rng);
            if pet.is_grounded()
            {
                landed = true;
                break;
            }
        }
        assert!(landed, "떨어진 펫이 화면 안에 내려앉지 못했다");
        assert_ne!(pet.behavior, Behavior::Enter);
        assert!((0.0..=1000.0).contains(&pet.x), "x={}", pet.x);
    }

    fn ground() -> Surface {
        Surface { key: SurfaceKey::Ground(0), y: 725.0, spans: vec![Span::new(0.0, 1000.0)] }
    }

    #[test]
    fn jump_target_is_the_nearest_edge_of_a_higher_platform_beside_the_pet() {
        let config = SimConfig::default();
        let pet = pet_at(300.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        let surfaces = [
            ground(),
            // 오른쪽 옆, 닿는 높이
            window_surface(1, 600.0, Span::new(380.0, 700.0)),
            // 왼쪽 옆이지만 더 멀다
            window_surface(2, 620.0, Span::new(50.0, 160.0)),
        ];
        assert_eq!(find_jump_target(&pet, &surfaces, &config), Some((380.0 + config.body_size / 2.0, 600.0)));
    }

    #[test]
    fn platforms_out_of_reach_overhead_or_too_narrow_are_not_targets() {
        let config = SimConfig::default();
        let pet = pet_at(300.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        let rejected = [
            // 너무 높다
            window_surface(1, 725.0 - config.jump_max_rise - 10.0, Span::new(340.0, 600.0)),
            // 너무 낮다(거의 같은 높이)
            window_surface(2, 725.0 - config.jump_min_rise + 5.0, Span::new(340.0, 600.0)),
            // 바로 위에 있다
            window_surface(3, 650.0, Span::new(200.0, 600.0)),
            // 너무 멀다
            window_surface(4, 650.0, Span::new(300.0 + config.jump_reach + 10.0, 900.0)),
            // 몸이 올라설 만큼 넓지 않다
            window_surface(5, 650.0, Span::new(340.0, 340.0 + config.body_size - 1.0)),
        ];
        for surface in rejected
        {
            let surfaces = [ground(), surface.clone()];
            assert_eq!(find_jump_target(&pet, &surfaces, &config), None, "{:?}", surface);
        }
    }

    fn dock(span: Span) -> Surface {
        Surface { key: SurfaceKey::Dock, y: 660.0, spans: vec![span] }
    }

    #[test]
    fn a_pet_behind_the_dock_may_pop_up_onto_it_but_not_through_a_window() {
        let config = SimConfig::default();
        let pet = pet_at(300.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        let surfaces = [ground(), dock(Span::new(200.0, 600.0))];
        assert_eq!(find_jump_target(&pet, &surfaces, &config), Some((300.0, 660.0)));
        // Dock 끝 가까이에서는 몸이 Dock 위에 다 올라서도록 안쪽에 내려앉는다.
        let near_end = pet_at(205.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        assert_eq!(find_jump_target(&near_end, &surfaces, &config), Some((200.0 + config.body_size / 2.0, 660.0)));

        let window_overhead = [ground(), window_surface(1, 660.0, Span::new(200.0, 600.0))];
        assert_eq!(find_jump_target(&pet, &window_overhead, &config), None);
    }

    #[test]
    fn walking_up_to_the_dock_makes_the_pet_hop_onto_it_or_walk_behind_it() {
        let surfaces = [ground(), dock(Span::new(300.0, 600.0))];
        for (chance, hops) in [(1.0, true), (0.0, false)]
        {
            let config = SimConfig { jump_ahead_chance: chance, jump_chance: 0.0, ..SimConfig::default() };
            let mut rng = StdRng::seed_from_u64(3);
            let mut pet = pet_at(290.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
            pet.behavior = Behavior::Walk;
            for _ in 0..60
            {
                step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            }
            if hops
            {
                // Dock에 들어서기 직전에 멈춰 웅크린다.
                assert!(matches!(pet.behavior, Behavior::Crouch(_)), "웅크리지 않았다: {:?}", pet.behavior);
                assert!(pet.x < 300.0);
            }
            else
            {
                assert_eq!((pet.behavior, pet.footing), (Behavior::Walk, Footing::Grounded { surface: SurfaceKey::Ground(0) }));
                assert!(pet.x > 300.0);
            }
        }
    }

    #[test]
    fn crouching_pet_leaps_onto_the_higher_platform_and_lands() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [ground(), window_surface(1, 600.0, Span::new(380.0, 700.0))];
        let mut pet = pet_at(300.0, 725.0, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        let (target_x, target_y) = find_jump_target(&pet, &surfaces, &config).unwrap();
        behavior_service::crouch(&mut pet, target_x, target_y, &config);

        // 웅크리는 동안은 제자리에 있다.
        for _ in 0..((config.crouch_seconds / DT) as usize - 1)
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            assert_eq!((pet.x, pet.is_grounded()), (300.0, true));
        }
        let mut rose = false;
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            rose |= matches!(pet.footing, Footing::Airborne { vy, .. } if vy < 0.0);
            if pet.is_grounded()
            {
                break;
            }
        }
        assert!(rose);
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(1) });
        assert!((pet.x - target_x).abs() < 5.0, "x={} target={}", pet.x, target_x);
        assert_eq!(pet.behavior, Behavior::Land);
    }

    #[test]
    fn a_pet_leaping_in_from_beside_the_screen_lands_on_its_target() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [ground(), window_surface(1, 300.0, Span::new(850.0, 990.0))];
        let target_x = 990.0 - config.body_size / 2.0;
        let entrance = lifecycle_service::Entrance::Leap { x: 1000.0 + config.body_size / 2.0, target_x, target_y: 300.0 };
        let mut pet = lifecycle_service::spawn_entering(1, Species::Rabbit, entrance, &config, &mut rng);
        let mut rose = false;
        for _ in 0..120
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            rose |= matches!(pet.footing, Footing::Airborne { vy, .. } if vy < 0.0);
            if pet.is_grounded()
            {
                break;
            }
        }
        assert!(rose);
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Window(1) });
        assert!((pet.x - target_x).abs() < 5.0, "x={} target={}", pet.x, target_x);
        // 내려앉으면 보통 펫이 된다.
        assert_eq!(pet.behavior, Behavior::Land);
        assert!(!pet.is_passing());
    }

    #[test]
    fn a_pet_hiding_behind_the_dock_pops_up_onto_it() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let surfaces = [ground(), dock(Span::new(300.0, 700.0))];
        let entrance = lifecycle_service::Entrance::DockPop { surface: SurfaceKey::Ground(0), x: 500.0, y: 725.0, dock_y: 660.0 };
        let mut pet = lifecycle_service::spawn_entering(1, Species::Rabbit, entrance, &config, &mut rng);
        for _ in 0..240
        {
            step(&mut pet, &surfaces, &[monitor()], &config, DT, &mut rng);
            if pet.footing == (Footing::Grounded { surface: SurfaceKey::Dock })
            {
                break;
            }
        }
        assert_eq!(pet.footing, Footing::Grounded { surface: SurfaceKey::Dock });
        assert!((pet.x - 500.0).abs() < 1.0, "{}", pet.x);
        assert_eq!(pet.behavior, Behavior::Land);
    }

    #[test]
    fn lost_pet_is_rescued_onto_a_monitor() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = pet_at(5000.0, 2000.0, Footing::Airborne { vx: 0.0, vy: 0.0 });
        step(&mut pet, &[], &[monitor()], &config, DT, &mut rng);
        assert_eq!(pet.y, 25.0);
        assert!(monitor().work.horizontal_span().contains(pet.x));
    }
}
