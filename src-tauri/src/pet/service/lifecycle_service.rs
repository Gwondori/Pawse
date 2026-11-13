//! 개체 생성과 몸 크기에 따른 계산.

use rand::Rng;

use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Footing, Pet};
use crate::utils::geometry::{Rect, Span};
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

/// 화면에서 몸이 차지하는 영역(전역 point)을 반환한다. 발 위치가 아랫변 중앙이다.
pub fn body_rect(pet: &Pet, config: &SimConfig) -> Rect {
    let size = config.body_size;
    Rect::new(pet.x - size / 2.0, pet.y - size, size, size)
}

/// 발판 구간에서 몸 전체가 올라서는 발 위치(x) 범위. 양 끝에서 몸 절반씩 안쪽이다.
/// 구간이 몸보다 좁으면 구간 가운데 한 점이다.
pub fn standing_span(span: Span, config: &SimConfig) -> Span {
    let margin = (config.body_size / 2.0).min(span.width() / 2.0);
    Span::new(span.start + margin, span.end - margin)
}

/// 머리(귀 포함)가 차지하는 영역(전역 point). 바라보는 쪽이 앞이다.
pub fn head_rect(pet: &Pet, config: &SimConfig) -> Rect {
    let size = config.body_size;
    let head = &config.head_area;
    let front = pet.x + pet.facing.sign() * head.front * size;
    let back = pet.x - pet.facing.sign() * head.back * size;
    Rect::new(front.min(back), pet.y - head.top * size, (front - back).abs(), (head.top - head.bottom) * size)
}

/// 걷는 속도(point/s). 보폭이 몸 크기에 비례하므로 발이 바닥에서 미끄러지지 않는다.
pub fn walk_speed(config: &SimConfig) -> f64 {
    stride_speed(config, config.walk_stride_ratio, config.walk_cycle_seconds)
}

/// 달리는 속도(point/s).
pub fn run_speed(config: &SimConfig) -> f64 {
    stride_speed(config, config.run_stride_ratio, config.run_cycle_seconds)
}

/// 한 주기에 몸 가로폭의 stride_ratio배를 cycle_seconds 동안 나아가는 속도.
fn stride_speed(config: &SimConfig, stride_ratio: f64, cycle_seconds: f64) -> f64 {
    if cycle_seconds > 0.0
    {
        config.body_size * stride_ratio / cycle_seconds
    }
    else
    {
        0.0
    }
}

/// 임의 모니터의 화면 아래쪽에 나타나 떨어지는 펫을 만든다.
/// 나타나는 x 아래의 바닥이나 Dock 중 높은 쪽에서 spawn_drop_ratio만큼 위에 둔다. 창 윗변은 보지 않는다(떨어지다 걸리면 그 위에 선다).
/// 발판을 아직 모르면 작업 영역 아랫변을 기준으로 한다. 몸이 화면 밖으로 걸치지 않도록 양옆으로 몸 절반씩 비운다.
pub fn spawn_founder(id: u64, monitors: &[MonitorArea], surfaces: &[Surface], config: &SimConfig, rng: &mut impl Rng) -> Option<Pet> {
    if monitors.is_empty()
    {
        return None;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    let stand = standing_span(span, config);
    let x = if stand.width() > 0.0 { rng.gen_range(stand.start..stand.end) } else { stand.start };
    let base_y = surfaces
        .iter()
        .filter(|surface| matches!(surface.key, SurfaceKey::Ground(index) if index == monitor.index) || surface.key == SurfaceKey::Dock)
        .filter(|surface| surface.span_at(x).is_some())
        .map(|surface| surface.y)
        .reduce(f64::min)
        .unwrap_or_else(|| monitor.work.bottom());
    Some(Pet {
        id,
        coat: random_coat(rng),
        x,
        y: base_y - config.body_size * config.spawn_drop_ratio,
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
        curiosity_cooldown: 0.0,
        departing: false,
    })
}

/// 떠나는 펫이 달려갈 방향. 몸 중심 높이에서 이어 붙은 화면들의 가로 범위를 구해, 그 범위의 가까운 쪽 끝으로 간다.
/// 높이가 같은 모니터가 나란히 있으면 사이 경계를 넘어 바깥쪽 끝까지 간다.
pub fn exit_facing(pet: &Pet, monitors: &[MonitorArea], config: &SimConfig) -> Facing {
    let y = pet.y - config.body_size / 2.0;
    let mut spans: Vec<_> = monitors.iter().filter(|monitor| monitor.bounds.contains_y(y)).map(|monitor| monitor.bounds.horizontal_span()).collect();
    spans.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for span in spans
    {
        match merged.last_mut()
        {
            Some(last) if span.start <= last.1 => last.1 = last.1.max(span.end),
            _ => merged.push((span.start, span.end)),
        }
    }
    match merged.iter().find(|(start, end)| *start <= pet.x && pet.x <= *end)
    {
        Some((start, end)) if end - pet.x < pet.x - start => Facing::Right,
        Some(_) => Facing::Left,
        None => pet.facing,
    }
}

/// 떠나는 펫이 화면을 다 벗어났는지 확인한다. 몸이 어느 모니터에도 걸치지 않으면 무리에서 뺀다.
pub fn has_left(pet: &Pet, monitors: &[MonitorArea], config: &SimConfig) -> bool {
    let body = body_rect(pet, config);
    pet.departing && !monitors.iter().any(|monitor| body.intersects(&monitor.bounds))
}

fn random_coat(rng: &mut impl Rng) -> Coat {
    Coat { color: pick(&FurColor::ALL, rng), pattern: pick(&CoatPattern::ALL, rng) }
}

fn pick<T: Copy>(items: &[T], rng: &mut impl Rng) -> T {
    items[rng.gen_range(0..items.len())]
}

fn random_facing(rng: &mut impl Rng) -> Facing {
    if rng.gen_bool(0.5)
    {
        Facing::Left
    }
    else
    {
        Facing::Right
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::geometry::Span;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn monitor(index: usize, x: f64, height: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, 0.0, 1000.0, height), work: Rect::new(x, 25.0, 1000.0, height - 100.0), scale: 1.0 }
    }

    fn ground(index: usize, y: f64, span: Span) -> Surface {
        Surface { key: SurfaceKey::Ground(index), y, spans: vec![span] }
    }

    fn standing(x: f64, y: f64) -> Pet {
        Pet {
            id: 1,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x,
            y,
            facing: Facing::Left,
            behavior: Behavior::Idle,
            behavior_left: 0.0,
            footing: Footing::Grounded { surface: SurfaceKey::Ground(0) },
            curiosity_cooldown: 0.0,
            departing: false,
        }
    }

    #[test]
    fn new_pets_appear_a_body_above_the_ground() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let surfaces = [ground(0, 800.0, Span::new(0.0, 1000.0))];
        let mut rng = StdRng::seed_from_u64(3);
        for id in 0..20
        {
            let pet = spawn_founder(id, &monitors, &surfaces, &config, &mut rng).unwrap();
            assert_eq!(pet.y, 800.0 - config.body_size);
            assert!(pet.x >= config.body_size / 2.0 && pet.x <= 1000.0 - config.body_size / 2.0, "{}", pet.x);
            assert!(matches!(pet.footing, Footing::Airborne { .. }));
        }
    }

    #[test]
    fn new_pets_above_the_dock_drop_onto_it() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        // Dock이 모니터 전체 너비를 덮으면 어디에 나타나든 Dock 위다.
        let surfaces = [ground(0, 800.0, Span::new(0.0, 1000.0)), Surface { key: SurfaceKey::Dock, y: 730.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut rng = StdRng::seed_from_u64(3);
        let pet = spawn_founder(1, &monitors, &surfaces, &config, &mut rng).unwrap();
        assert_eq!(pet.y, 730.0 - config.body_size);
    }

    #[test]
    fn new_pets_ignore_windows_and_other_monitors_grounds() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let surfaces = [ground(0, 800.0, Span::new(0.0, 1000.0)), ground(1, 300.0, Span::new(0.0, 1000.0)), Surface { key: SurfaceKey::Window(5), y: 200.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut rng = StdRng::seed_from_u64(3);
        let pet = spawn_founder(1, &monitors, &surfaces, &config, &mut rng).unwrap();
        assert_eq!(pet.y, 800.0 - config.body_size);
    }

    #[test]
    fn without_surfaces_new_pets_use_the_work_area_bottom() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let mut rng = StdRng::seed_from_u64(3);
        let pet = spawn_founder(1, &monitors, &[], &config, &mut rng).unwrap();
        assert_eq!(pet.y, 725.0 - config.body_size);
        assert!(spawn_founder(1, &[], &[], &config, &mut rng).is_none());
    }

    #[test]
    fn leaving_pets_head_for_the_nearer_outer_edge() {
        let config = SimConfig::default();
        let single = [monitor(0, 0.0, 800.0)];
        assert_eq!(exit_facing(&standing(300.0, 800.0), &single, &config), Facing::Left);
        assert_eq!(exit_facing(&standing(700.0, 800.0), &single, &config), Facing::Right);
        // 높이가 같은 모니터 둘은 하나로 이어 본다. 1100은 안쪽 경계(1000) 가까이지만 바깥 끝은 오른쪽(2000)이 더 가깝다.
        let side_by_side = [monitor(0, 0.0, 800.0), monitor(1, 1000.0, 800.0)];
        assert_eq!(exit_facing(&standing(1100.0, 800.0), &side_by_side, &config), Facing::Right);
        assert_eq!(exit_facing(&standing(900.0, 800.0), &side_by_side, &config), Facing::Left);
        // 오른쪽 모니터가 더 길면(아래로 더 내려가면) 그 아래쪽에서는 왼쪽 모니터와 이어지지 않는다.
        let uneven = [monitor(0, 0.0, 800.0), monitor(1, 1000.0, 1200.0)];
        assert_eq!(exit_facing(&standing(1300.0, 1200.0), &uneven, &config), Facing::Left);
        assert_eq!(exit_facing(&standing(1300.0, 700.0), &uneven, &config), Facing::Right);
    }

    #[test]
    fn a_departing_pet_has_left_once_its_body_is_off_every_screen() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let mut pet = standing(1030.0, 800.0);
        pet.departing = true;
        assert!(!has_left(&pet, &monitors, &config), "몸 절반이 아직 화면에 걸쳐 있다");
        pet.x = 1041.0;
        assert!(has_left(&pet, &monitors, &config));
        pet.departing = false;
        assert!(!has_left(&pet, &monitors, &config), "떠나는 중이 아니면 빼지 않는다");
    }
}
