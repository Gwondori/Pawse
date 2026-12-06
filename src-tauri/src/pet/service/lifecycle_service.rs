//! 개체 생성과 몸 크기에 따른 계산.

use rand::Rng;

use crate::pet::model::coat::Coat;
use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Footing, Pet};
use crate::pet::model::species::Species;
use crate::pet::service::behavior_service;
use crate::utils::geometry::{Rect, Span};
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

/// 화면에서 몸이 차지하는 영역(전역 point)을 반환한다. 발 위치가 아랫변 중앙이다. 크기와 높이는 종마다 다르다.
pub fn body_rect(pet: &Pet, config: &SimConfig) -> Rect {
    let size = pet.species.body_size(config);
    let height = pet.species.body_height(config);
    Rect::new(pet.x - size / 2.0, pet.y - height, size, height)
}

/// 발판 구간에서 몸 가로폭이 size인 몸 전체가 올라서는 발 위치(x) 범위. 양 끝에서 몸 절반씩 안쪽이다.
/// 구간이 몸보다 좁으면 구간 가운데 한 점이다.
pub fn standing_span(span: Span, size: f64) -> Span {
    let margin = (size / 2.0).min(span.width() / 2.0);
    Span::new(span.start + margin, span.end - margin)
}

/// 머리(귀 포함)가 차지하는 영역(전역 point). 바라보는 쪽이 앞이다. 머리 모양은 종마다 다르다.
pub fn head_rect(pet: &Pet, config: &SimConfig) -> Rect {
    let size = pet.species.body_size(config);
    let head = pet.species.head_area(config);
    let front = pet.x + pet.facing.sign() * head.front * size;
    let back = pet.x - pet.facing.sign() * head.back * size;
    Rect::new(front.min(back), pet.y - head.top * size, (front - back).abs(), (head.top - head.bottom) * size)
}

/// 걷는 속도(point/s). 모든 종이 같다. 보폭이 몸 크기 설정(body_size)에 비례하므로 크기를 바꿔도 발이 바닥에서 미끄러지지 않는다.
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

/// 임의 모니터의 화면 아래쪽에 나타나 떨어지는 펫을 만든다. 앱을 켤 때와 트레이로 데려올 때 쓴다.
/// 나타나는 x 아래의 바닥이나 Dock 중 높은 쪽에서 spawn_drop_ratio만큼 위에 둔다. 창 윗변은 보지 않는다(떨어지다 걸리면 그 위에 선다).
/// 발판을 아직 모르면 작업 영역 아랫변을 기준으로 한다. 몸이 화면 밖으로 걸치지 않도록 양옆으로 몸 절반씩 비운다.
pub fn spawn_founder(id: u64, species: Species, monitors: &[MonitorArea], surfaces: &[Surface], config: &SimConfig, rng: &mut impl Rng) -> Option<Pet> {
    if monitors.is_empty()
    {
        return None;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    let x = random_x(standing_span(span, species.body_size(config)), rng);
    let base_y = surfaces
        .iter()
        .filter(|surface| matches!(surface.key, SurfaceKey::Ground(index) if index == monitor.index) || surface.key == SurfaceKey::Dock)
        .filter(|surface| surface.span_at(x).is_some())
        .map(|surface| surface.y)
        .reduce(f64::min)
        .unwrap_or_else(|| monitor.work.bottom());
    Some(Pet {
        id,
        species,
        coat: random_coat(species, rng),
        x,
        y: base_y - config.body_size * config.spawn_drop_ratio,
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
        curiosity_cooldown: 0.0,
        departing: false,
        speech: None,
        attention_left: 0.0,
        plan: None,
        family_id: None,
    })
}

/// 펫이 화면에 들어오는 방법. 앱을 켤 때와 저절로 놀러 올 때 이 중 하나를 쓴다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entrance {
    /// 화면 바깥쪽 끝에서 발판(바닥이나 화면 끝에 닿은 창 윗변) 높이로 걸어 들어온다. x는 몸 전체가 화면 밖인 자리다.
    Walk { surface: SurfaceKey, x: f64, y: f64, facing: Facing },
    /// 화면 바깥쪽 끝 너머 x(착지점과 같은 높이)에서 뛰어올라 화면 끝 가까운 창이나 Dock 위 (target_x, target_y)에 내려앉는다.
    Leap { x: f64, target_x: f64, target_y: f64 },
    /// Dock 뒤 발판(surface, x, y)에 숨어 웅크렸다가 바로 위 Dock(dock_y)으로 뛰어오른다. Dock을 찾았을 때(macOS)만 있다.
    DockPop { surface: SurfaceKey, x: f64, y: f64, dock_y: f64 },
    /// 화면 위쪽 (x, y)에서 떨어져 아래 창 윗변이나 바닥에 내려앉는다.
    Drop { x: f64, y: f64 },
}

/// 등장 방법의 갈래. 갈래마다 같은 확률로 골라서, 후보 자리가 많은 갈래만 자주 나오지 않게 한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntranceKind {
    GroundWalk,
    PlatformWalk,
    Leap,
    DockPop,
    Drop,
}

impl EntranceKind {
    /// 로그에 남기는 이름.
    pub fn label(self) -> &'static str {
        match self
        {
            EntranceKind::GroundWalk => "바닥으로 걸어 들어오기",
            EntranceKind::PlatformWalk => "창 윗변으로 걸어 들어오기",
            EntranceKind::Leap => "옆에서 뛰어 들어오기",
            EntranceKind::DockPop => "Dock 뒤에서 솟아오르기",
            EntranceKind::Drop => "화면 위에서 떨어지기",
        }
    }
}

impl Entrance {
    pub fn kind(&self) -> EntranceKind {
        match self
        {
            Entrance::Walk { surface: SurfaceKey::Ground(_), .. } => EntranceKind::GroundWalk,
            Entrance::Walk { .. } => EntranceKind::PlatformWalk,
            Entrance::Leap { .. } => EntranceKind::Leap,
            Entrance::DockPop { .. } => EntranceKind::DockPop,
            Entrance::Drop { .. } => EntranceKind::Drop,
        }
    }
}

/// species가 지금 쓸 수 있는 등장 방법을 모두 모은다. 다른 펫과 겹치는지는 보지 않는다(is_clear로 거른다).
/// 바깥쪽 끝은 그 너머(몸 중심 높이)가 어느 모니터에도 들지 않는 곳이다. 같은 높이로 붙은 모니터 사이 경계나 옆 Dock 뒤에서는 나오지 않는다.
/// - 걸어 들어오기: 바깥쪽 끝에 닿은 발판 구간 끝마다 하나. 몸이 다 올라서지 못하는 좁은 구간은 뺀다. 걷는 속도가 0이면 없다.
/// - 뛰어 들어오기: 모니터 양 끝마다, 그 끝에서 jump_reach 안에 몸이 다 올라설 자리가 있는 창이나 Dock 구간마다 하나. 바닥은 걸어 들어오므로 뺀다.
/// - Dock 뒤에서 솟기: Dock 구간마다 하나. Dock 위 자리는 무작위이고, 그 아래(뒤)에 받쳐 줄 발판이 있어야 한다.
/// - 위에서 떨어지기: 임의 모니터 작업 영역 윗변의 무작위 자리 하나.
pub fn entrances(monitors: &[MonitorArea], surfaces: &[Surface], species: Species, config: &SimConfig, rng: &mut impl Rng) -> Vec<Entrance> {
    let size = species.body_size(config);
    let half = size / 2.0;
    let outside = |x: f64, y: f64| !monitors.iter().any(|monitor| monitor.bounds.contains(x, y - half));
    let mut found = Vec::new();
    if walk_speed(config) > 0.0
    {
        for surface in surfaces
        {
            for span in surface.spans.iter().filter(|span| span.width() >= size)
            {
                for (x, facing) in [(span.start - half, Facing::Right), (span.end + half, Facing::Left)]
                {
                    if outside(x, surface.y)
                    {
                        found.push(Entrance::Walk { surface: surface.key, x, y: surface.y, facing });
                    }
                }
            }
        }
    }
    if config.leap_in_rise_ratio > 0.0
    {
        for monitor in monitors
        {
            for (edge, inward) in [(monitor.bounds.left(), 1.0), (monitor.bounds.right(), -1.0)]
            {
                let x = edge - inward * half;
                for surface in surfaces.iter().filter(|surface| !matches!(surface.key, SurfaceKey::Ground(_)) && outside(x, surface.y))
                {
                    for span in &surface.spans
                    {
                        let target_x = standing_span(*span, size).clamp(edge + inward * half);
                        if (target_x - edge).abs() <= config.jump_reach && monitor.bounds.contains(target_x, surface.y - half)
                        {
                            found.push(Entrance::Leap { x, target_x, target_y: surface.y });
                        }
                    }
                }
            }
        }
    }
    for dock in surfaces.iter().filter(|surface| surface.key == SurfaceKey::Dock)
    {
        for span in &dock.spans
        {
            let x = random_x(standing_span(*span, size), rng);
            let behind = surfaces
                .iter()
                .filter(|surface| surface.key != SurfaceKey::Dock && surface.y > dock.y && surface.span_at(x).is_some())
                .min_by(|a, b| a.y.total_cmp(&b.y));
            if let Some(behind) = behind
            {
                found.push(Entrance::DockPop { surface: behind.key, x, y: behind.y, dock_y: dock.y });
            }
        }
    }
    if !monitors.is_empty()
    {
        let monitor = &monitors[rng.gen_range(0..monitors.len())];
        found.push(Entrance::Drop { x: random_x(standing_span(monitor.work.horizontal_span(), size), rng), y: monitor.work.top() });
    }
    found
}

/// species가 등장하는 자리가 다른 펫과 겹치지 않는지 확인한다(잡혀 있는 펫은 보지 않는다).
/// 걸어 들어오는 길(화면 밖 자리부터 몸이 다 들어설 때까지), 뛰어 내려앉을 자리, Dock 뒤와 위 자리에 다른 펫이 있으면 막힌 것이다.
/// 두 몸 가로폭의 평균보다 가까우면 겹친 것으로 본다. 위에서 떨어지는 펫은 착지할 때 비어 있는 자리로 비켜 앉으므로 늘 비어 있다.
pub fn is_clear(entrance: &Entrance, species: Species, pets: &[Pet], config: &SimConfig) -> bool {
    let size = species.body_size(config);
    // path는 몸 중심이 지나가는 길의 절반 길이다.
    let occupied = |x: f64, y: f64, path: f64| {
        pets.iter().any(|pet| {
            let reach = (size + pet.species.body_size(config)) / 2.0;
            !pet.is_held() && (pet.y - y).abs() < reach && (pet.x - x).abs() < reach + path
        })
    };
    match *entrance
    {
        Entrance::Walk { x, y, facing, .. } => !occupied(x + facing.sign() * size / 2.0, y, size / 2.0),
        Entrance::Leap { target_x, target_y, .. } => !occupied(target_x, target_y, 0.0),
        Entrance::DockPop { x, y, dock_y, .. } => !occupied(x, y, 0.0) && !occupied(x, dock_y, 0.0),
        Entrance::Drop { .. } => true,
    }
}

/// 등장 방법 하나를 고른다. 먼저 있는 갈래 중 하나를 같은 확률로 고르고, 그 갈래 안에서 자리 하나를 고른다.
pub fn pick_entrance(entrances: &[Entrance], rng: &mut impl Rng) -> Option<Entrance> {
    let mut kinds: Vec<EntranceKind> = Vec::new();
    for entrance in entrances
    {
        if !kinds.contains(&entrance.kind())
        {
            kinds.push(entrance.kind());
        }
    }
    if kinds.is_empty()
    {
        return None;
    }
    let kind = kinds[rng.gen_range(0..kinds.len())];
    let choices: Vec<&Entrance> = entrances.iter().filter(|entrance| entrance.kind() == kind).collect();
    Some(*choices[rng.gen_range(0..choices.len())])
}

/// 고른 방법으로 등장하는 펫을 만든다. 걸어 들어오거나 뛰어 들어오는 동안은 드나드는 펫(Behavior::Enter)이라 마우스와 다른 펫에 반응하지 않는다.
/// Dock 뒤에서 솟는 펫은 Dock 뒤에서 웅크린 채로 시작하고, 위에서 떨어지는 펫은 보통 펫처럼 떨어진다.
pub fn spawn_entering(id: u64, species: Species, entrance: Entrance, config: &SimConfig, rng: &mut impl Rng) -> Pet {
    let mut pet = Pet {
        id,
        species,
        coat: random_coat(species, rng),
        x: 0.0,
        y: 0.0,
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
        curiosity_cooldown: 0.0,
        departing: false,
        speech: None,
        attention_left: 0.0,
        plan: None,
        family_id: None,
    };
    match entrance
    {
        Entrance::Walk { surface, x, y, facing } =>
        {
            pet.x = x;
            pet.y = y;
            pet.facing = facing;
            pet.behavior = Behavior::Enter;
            pet.footing = Footing::Grounded { surface };
        }
        Entrance::Leap { x, target_x, target_y } =>
        {
            let apex_y = target_y - config.body_size * config.leap_in_rise_ratio;
            let launch = behavior_service::launch(x, target_y, target_x, target_y, apex_y, config.gravity);
            pet.x = x;
            pet.y = target_y;
            pet.facing = if target_x < x { Facing::Left } else { Facing::Right };
            pet.behavior = Behavior::Enter;
            pet.footing = Footing::Airborne { vx: launch.vx, vy: launch.vy };
        }
        Entrance::DockPop { surface, x, y, dock_y } =>
        {
            pet.x = x;
            pet.y = y;
            pet.footing = Footing::Grounded { surface };
            // 바로 위로 뛰므로 방향은 무작위로 둔다.
            let facing = pet.facing;
            behavior_service::crouch(&mut pet, x, dock_y, config);
            pet.facing = facing;
        }
        Entrance::Drop { x, y } =>
        {
            pet.x = x;
            pet.y = y;
        }
    }
    pet
}

/// 구간 안의 무작위 x. 폭이 없으면 그 한 점이다.
fn random_x(span: Span, rng: &mut impl Rng) -> f64 {
    if span.width() > 0.0 { rng.gen_range(span.start..span.end) } else { span.start }
}

/// 떠나는 펫이 달려갈 방향. 몸 중심 높이에서 이어 붙은 화면들의 가로 범위를 구해, 그 범위의 가까운 쪽 끝으로 간다.
/// 높이가 같은 모니터가 나란히 있으면 사이 경계를 넘어 바깥쪽 끝까지 간다.
pub fn exit_facing(pet: &Pet, monitors: &[MonitorArea], config: &SimConfig) -> Facing {
    let y = pet.y - pet.species.body_height(config) / 2.0;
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

fn random_coat(species: Species, rng: &mut impl Rng) -> Coat {
    let (colors, patterns) = species.coats();
    Coat { color: pick(colors, rng), pattern: pick(patterns, rng) }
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
    use crate::pet::model::coat::{CoatPattern, FurColor};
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
            species: Species::Rabbit,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x,
            y,
            facing: Facing::Left,
            behavior: Behavior::Idle,
            behavior_left: 0.0,
            footing: Footing::Grounded { surface: SurfaceKey::Ground(0) },
            curiosity_cooldown: 0.0,
            departing: false,
            speech: None,
            attention_left: 0.0,
            plan: None,
            family_id: None,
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
            let pet = spawn_founder(id, Species::Rabbit, &monitors, &surfaces, &config, &mut rng).unwrap();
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
        let pet = spawn_founder(1, Species::Rabbit, &monitors, &surfaces, &config, &mut rng).unwrap();
        assert_eq!(pet.y, 730.0 - config.body_size);
    }

    #[test]
    fn new_pets_ignore_windows_and_other_monitors_grounds() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let surfaces = [ground(0, 800.0, Span::new(0.0, 1000.0)), ground(1, 300.0, Span::new(0.0, 1000.0)), Surface { key: SurfaceKey::Window(5), y: 200.0, spans: vec![Span::new(0.0, 1000.0)] }];
        let mut rng = StdRng::seed_from_u64(3);
        let pet = spawn_founder(1, Species::Rabbit, &monitors, &surfaces, &config, &mut rng).unwrap();
        assert_eq!(pet.y, 800.0 - config.body_size);
    }

    #[test]
    fn without_surfaces_new_pets_use_the_work_area_bottom() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let mut rng = StdRng::seed_from_u64(3);
        let pet = spawn_founder(1, Species::Rabbit, &monitors, &[], &config, &mut rng).unwrap();
        assert_eq!(pet.y, 725.0 - config.body_size);
        assert!(spawn_founder(1, Species::Rabbit, &[], &[], &config, &mut rng).is_none());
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

    fn window(id: u64, y: f64, span: Span) -> Surface {
        Surface { key: SurfaceKey::Window(id), y, spans: vec![span] }
    }

    fn walks(entrances: &[Entrance]) -> Vec<(SurfaceKey, f64, Facing)> {
        entrances.iter().filter_map(|entrance| match *entrance
        {
            Entrance::Walk { surface, x, facing, .. } => Some((surface, x, facing)),
            _ => None,
        }).collect()
    }

    fn all_entrances(monitors: &[MonitorArea], surfaces: &[Surface]) -> Vec<Entrance> {
        entrances(monitors, surfaces, Species::Rabbit, &SimConfig::default(), &mut StdRng::seed_from_u64(3))
    }

    #[test]
    fn walk_ins_start_only_from_the_outer_edges_of_the_screens() {
        let half = SimConfig::default().body_size / 2.0;
        let monitors = [monitor(0, 0.0, 800.0), monitor(1, 1000.0, 800.0)];
        let surfaces = [ground(0, 725.0, Span::new(0.0, 1000.0)), ground(1, 725.0, Span::new(1000.0, 2000.0))];
        // 몸 전체가 화면 밖인 자리에서 안쪽을 본다. 두 모니터 사이 경계에서는 나오지 않는다.
        assert_eq!(walks(&all_entrances(&monitors, &surfaces)), vec![(SurfaceKey::Ground(0), -half, Facing::Right), (SurfaceKey::Ground(1), 2000.0 + half, Facing::Left)]);
    }

    #[test]
    fn a_shorter_neighbor_leaves_a_way_in_at_the_border_but_a_taller_one_does_not() {
        let half = SimConfig::default().body_size / 2.0;
        let monitors = [monitor(0, 0.0, 800.0), monitor(1, 1000.0, 600.0)];
        let surfaces = [ground(0, 725.0, Span::new(0.0, 1000.0)), ground(1, 525.0, Span::new(1000.0, 2000.0))];
        let found = walks(&all_entrances(&monitors, &surfaces));
        assert!(found.contains(&(SurfaceKey::Ground(0), 1000.0 + half, Facing::Left)), "{:?}", found);
        assert!(!found.contains(&(SurfaceKey::Ground(1), 1000.0 - half, Facing::Right)), "{:?}", found);
    }

    #[test]
    fn a_window_touching_the_screen_edge_is_a_way_in_but_one_in_the_middle_is_not() {
        let half = SimConfig::default().body_size / 2.0;
        let surfaces = [ground(0, 725.0, Span::new(0.0, 1000.0)), window(1, 300.0, Span::new(0.0, 600.0)), window(2, 400.0, Span::new(200.0, 700.0))];
        let found = all_entrances(&[monitor(0, 0.0, 800.0)], &surfaces);
        let window_walks: Vec<_> = found.iter().filter(|entrance| entrance.kind() == EntranceKind::PlatformWalk).collect();
        assert_eq!(window_walks, vec![&Entrance::Walk { surface: SurfaceKey::Window(1), x: -half, y: 300.0, facing: Facing::Right }]);
    }

    /// 화면 끝에 닿았어도 몸이 다 올라서지 못하는 좁은 구간으로는 걸어 들어오지 않는다. 몸이 큰 종은 더 넓은 구간이 필요하다.
    #[test]
    fn a_ledge_narrower_than_the_body_is_not_a_way_to_walk_in() {
        let config = SimConfig::default();
        let monitors = [monitor(0, 0.0, 800.0)];
        let window_walks = |species: Species, width: f64| {
            let surfaces = [ground(0, 725.0, Span::new(0.0, 1000.0)), window(1, 300.0, Span::new(1000.0 - width, 1000.0))];
            entrances(&monitors, &surfaces, species, &config, &mut StdRng::seed_from_u64(3)).iter().filter(|entrance| entrance.kind() == EntranceKind::PlatformWalk).count()
        };
        let rabbit = Species::Rabbit.body_size(&config);
        let maltese = Species::Maltese.body_size(&config);
        assert!(rabbit < maltese);
        assert_eq!(window_walks(Species::Rabbit, rabbit), 1);
        assert_eq!(window_walks(Species::Rabbit, rabbit - 2.0), 0);
        assert_eq!(window_walks(Species::Maltese, rabbit), 0, "토끼가 설 수 있는 구간도 말티즈에게는 좁다");
        assert_eq!(window_walks(Species::Maltese, maltese), 1);
    }

    #[test]
    fn leaps_land_on_a_window_or_dock_within_reach_of_the_edge() {
        let config = SimConfig::default();
        let half = config.body_size / 2.0;
        let surfaces = [ground(0, 725.0, Span::new(0.0, 1000.0)), window(1, 300.0, Span::new(850.0, 990.0)), window(2, 400.0, Span::new(300.0, 600.0))];
        let leaps: Vec<_> = all_entrances(&[monitor(0, 0.0, 800.0)], &surfaces).into_iter().filter(|entrance| entrance.kind() == EntranceKind::Leap).collect();
        // 오른쪽 끝 너머에서 가까운 창의 몸이 다 올라서는 자리 중 끝에 가장 가까운 곳으로 뛴다. 먼 창과 바닥은 대상이 아니다.
        assert_eq!(leaps, vec![Entrance::Leap { x: 1000.0 + half, target_x: 990.0 - half, target_y: 300.0 }]);
        let no_leap = SimConfig { leap_in_rise_ratio: 0.0, ..SimConfig::default() };
        assert!(entrances(&[monitor(0, 0.0, 800.0)], &surfaces, Species::Rabbit, &no_leap, &mut StdRng::seed_from_u64(3)).iter().all(|entrance| entrance.kind() != EntranceKind::Leap));
    }

    #[test]
    fn a_dock_pop_hides_on_the_ground_behind_the_dock() {
        let half = SimConfig::default().body_size / 2.0;
        let dock = Surface { key: SurfaceKey::Dock, y: 740.0, spans: vec![Span::new(300.0, 700.0)] };
        let surfaces = [ground(0, 800.0, Span::new(0.0, 1000.0)), dock];
        let pops: Vec<_> = all_entrances(&[monitor(0, 0.0, 800.0)], &surfaces).into_iter().filter(|entrance| entrance.kind() == EntranceKind::DockPop).collect();
        assert_eq!(pops.len(), 1);
        let Entrance::DockPop { surface, x, y, dock_y } = pops[0] else {
            unreachable!();
        };
        assert_eq!((surface, y, dock_y), (SurfaceKey::Ground(0), 800.0, 740.0));
        assert!((300.0 + half..=700.0 - half).contains(&x), "{}", x);
    }

    #[test]
    fn without_known_platforms_a_pet_can_only_drop_from_the_top() {
        let half = SimConfig::default().body_size / 2.0;
        let found = all_entrances(&[monitor(0, 0.0, 800.0)], &[]);
        assert_eq!(found.len(), 1);
        let Entrance::Drop { x, y } = found[0] else {
            panic!("{:?}", found);
        };
        assert_eq!(y, 25.0);
        assert!((half..=1000.0 - half).contains(&x), "{}", x);
        assert!(all_entrances(&[], &[]).is_empty());
    }

    #[test]
    fn a_way_in_next_to_another_pet_is_blocked() {
        let config = SimConfig::default();
        let walk_in = Entrance::Walk { surface: SurfaceKey::Ground(0), x: -40.0, y: 725.0, facing: Facing::Right };
        assert!(!is_clear(&walk_in, Species::Rabbit, &[standing(60.0, 725.0)], &config));
        assert!(is_clear(&walk_in, Species::Rabbit, &[standing(200.0, 725.0)], &config));
        // 다른 높이(창 위)의 펫은 걸어 들어오는 길을 막지 않는다.
        assert!(is_clear(&walk_in, Species::Rabbit, &[standing(60.0, 300.0)], &config));
        let leap = Entrance::Leap { x: 1040.0, target_x: 950.0, target_y: 300.0 };
        assert!(!is_clear(&leap, Species::Rabbit, &[standing(960.0, 300.0)], &config));
        let mut held = standing(960.0, 300.0);
        held.footing = Footing::Held { dx: 0.0, dy: 0.0 };
        assert!(is_clear(&leap, Species::Rabbit, &[held], &config));
        assert!(is_clear(&Entrance::Drop { x: 500.0, y: 25.0 }, Species::Rabbit, &[standing(500.0, 25.0)], &config));
    }

    #[test]
    fn a_larger_species_takes_more_room() {
        let config = SimConfig::default();
        let mut maltese = standing(500.0, 725.0);
        maltese.species = Species::Maltese;
        let body = body_rect(&maltese, &config);
        assert_eq!(body.width, Species::Maltese.body_size(&config));
        assert!(body.width > config.body_size);
        // 양 끝에서 몸 절반씩 안쪽에 서므로 몸이 클수록 설 수 있는 범위가 좁다.
        let span = Span::new(0.0, 1000.0);
        assert!(standing_span(span, body.width).width() < standing_span(span, config.body_size).width());
        // 토끼는 내려앉을 수 있지만 말티즈에게는 좁은 자리.
        let rabbit_reach = config.body_size;
        let mixed_reach = (config.body_size + body.width) / 2.0;
        let leap = Entrance::Leap { x: 1040.0, target_x: 950.0, target_y: 300.0 };
        let neighbor = [standing(950.0 - (rabbit_reach + mixed_reach) / 2.0, 300.0)];
        assert!(is_clear(&leap, Species::Rabbit, &neighbor, &config));
        assert!(!is_clear(&leap, Species::Maltese, &neighbor, &config));
    }

    #[test]
    fn each_kind_of_entrance_is_picked_about_as_often() {
        let mut found: Vec<Entrance> = (0..10).map(|index| Entrance::Walk { surface: SurfaceKey::Ground(index), x: -40.0, y: 725.0, facing: Facing::Right }).collect();
        found.push(Entrance::Drop { x: 500.0, y: 25.0 });
        let mut rng = StdRng::seed_from_u64(3);
        let drops = (0..2000).filter(|_| pick_entrance(&found, &mut rng).unwrap().kind() == EntranceKind::Drop).count();
        assert!((800..1200).contains(&drops), "{}", drops);
        assert_eq!(pick_entrance(&[], &mut rng), None);
    }

    #[test]
    fn spawned_pets_start_the_way_their_entrance_says() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(3);
        let walker = spawn_entering(1, Species::Rabbit, Entrance::Walk { surface: SurfaceKey::Ground(0), x: -40.0, y: 725.0, facing: Facing::Right }, &config, &mut rng);
        assert_eq!((walker.behavior, walker.footing, walker.x, walker.y, walker.facing), (Behavior::Enter, Footing::Grounded { surface: SurfaceKey::Ground(0) }, -40.0, 725.0, Facing::Right));
        assert!(walker.is_passing());

        let leaper = spawn_entering(2, Species::Rabbit, Entrance::Leap { x: 1040.0, target_x: 950.0, target_y: 300.0 }, &config, &mut rng);
        assert_eq!((leaper.behavior, leaper.facing, leaper.x, leaper.y), (Behavior::Enter, Facing::Left, 1040.0, 300.0));
        assert!(matches!(leaper.footing, Footing::Airborne { vx, vy } if vx < 0.0 && vy < 0.0), "{:?}", leaper.footing);

        let popper = spawn_entering(3, Species::Rabbit, Entrance::DockPop { surface: SurfaceKey::Ground(0), x: 500.0, y: 800.0, dock_y: 740.0 }, &config, &mut rng);
        assert_eq!(popper.footing, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        assert!(matches!(popper.behavior, Behavior::Crouch(launch) if launch.vx == 0.0 && launch.vy < 0.0), "{:?}", popper.behavior);

        let dropper = spawn_entering(4, Species::Rabbit, Entrance::Drop { x: 500.0, y: 25.0 }, &config, &mut rng);
        assert_eq!((dropper.behavior, dropper.footing, dropper.x, dropper.y), (Behavior::Idle, Footing::Airborne { vx: 0.0, vy: 0.0 }, 500.0, 25.0));
        assert!(!dropper.is_passing());
    }
}
