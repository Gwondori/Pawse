//! 펫 사이의 간격과 이동·착지 공간을 계산한다.

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Footing, Outro, Pet};
use crate::utils::geometry::Span;
use crate::world::model::dto::{Surface, SurfaceKey};

/// 뛰어넘기의 출발점부터 착지점까지. 참여하지 않는 개체는 들어오지 못한다.
#[derive(Debug, Clone, Copy)]
pub struct Reservation {
    /// 뛰는 개체와 넘겨지는 개체.
    pub participants: [u64; 2],
    pub surface: SurfaceKey,
    /// 출발점부터 착지점까지에 양쪽으로 몸 절반 여유를 더한 구간.
    pub span: Span,
}

/// 간격 계산에 쓰는 몸 가로폭. 종마다 다르고, 앉거나 누운 몸(일어나는 중 포함)은 lounge_width_ratio만큼 넓다.
pub fn body_width(pet: &Pet, config: &SimConfig) -> f64 {
    let size = pet.species.body_size(config);
    if matches!(pet.behavior, Behavior::Lounge(_) | Behavior::Outro(Outro::Lounge(_)))
    {
        size * config.social.lounge_width_ratio
    }
    else
    {
        size
    }
}

/// 두 개체 중심 사이의 최소 거리. 두 몸폭의 절반을 더하고 gap_ratio만큼 여유를 둔다.
pub fn separation(a: &Pet, b: &Pet, config: &SimConfig) -> f64 {
    (body_width(a, config) + body_width(b, config)) / 2.0 + config.body_size * config.social.gap_ratio
}

/// 두 개체가 같은 발판의 같은 구간에 서 있으면 그 발판과 구간을 반환한다.
/// 같은 발판이어도 창에 가려진 틈을 사이에 두고 있으면 이웃이 아니다.
pub fn shared_span(a: &Pet, b: &Pet, surfaces: &[Surface]) -> Option<(SurfaceKey, Span)> {
    let (Footing::Grounded { surface: first }, Footing::Grounded { surface: second }) = (a.footing, b.footing) else {
        return None;
    };
    if first != second
    {
        return None;
    }
    let span = surfaces.iter().find(|surface| surface.key == first)?.span_at(a.x)?;
    span.contains(b.x).then_some((first, span))
}

/// 발 높이. 발판 위에 있으면 이번 틱에 창이 움직였을 수 있으므로 발판의 현재 높이를 쓴다.
fn foot_y(pet: &Pet, surfaces: &[Surface]) -> f64 {
    if let Footing::Grounded { surface: key } = pet.footing
    {
        if let Some(surface) = surfaces.iter().find(|surface| surface.key == key)
        {
            return surface.y;
        }
    }
    pet.y
}

/// pet이 next_y까지 움직이는 동안 other와 세로로 겹치는지 반환한다.
fn overlaps_height(pet: &Pet, other: &Pet, next_y: f64, surfaces: &[Surface], config: &SimConfig) -> bool {
    let y = foot_y(pet, surfaces);
    let other_y = foot_y(other, surfaces);
    // 귀까지 포함해 보수적으로 막는다. 공중에서는 이번 틱 전체의 세로 범위를 본다.
    y.min(next_y) - pet.species.top_height(config) < other_y && other_y - other.species.top_height(config) < y.max(next_y)
}

/// 가로로 몸에 닿아 있는 시간 구간에서만 높이를 비교한다. 위로 넘는 경로까지 옆 충돌로 막지 않는다.
fn crosses_body(pet: &Pet, other: &Pet, next_x: f64, next_y: f64, surfaces: &[Surface], config: &SimConfig) -> bool {
    let dx = next_x - pet.x;
    if dx == 0.0
    {
        return overlaps_height(pet, other, next_y, surfaces, config);
    }
    let gap = separation(pet, other, config);
    let first = (other.x - gap - pet.x) / dx;
    let last = (other.x + gap - pet.x) / dx;
    let enter = first.min(last).max(0.0);
    let exit = first.max(last).min(1.0);
    if enter > exit
    {
        return false;
    }
    let y = foot_y(pet, surfaces);
    let from = y + (next_y - y) * enter;
    let to = y + (next_y - y) * exit;
    let other_y = foot_y(other, surfaces);
    from.min(to) - pet.species.top_height(config) < other_y && other_y - other.species.top_height(config) < from.max(to)
}

/// 이동 방향에 있는 몸 앞까지만 나아간다. 이미 겹쳐 있다면 바깥으로 빠져나가는 이동은 허용한다.
pub fn limit_x(pet: &Pet, next_x: f64, next_y: f64, peers: &[Pet], surfaces: &[Surface], reservations: &[Reservation], config: &SimConfig) -> f64 {
    let mut limited = next_x;
    let right = next_x > pet.x;
    for other in peers.iter().filter(|other| other.id != pet.id && !other.is_held() && !other.departing)
    {
        if !crosses_body(pet, other, next_x, next_y, surfaces, config)
        {
            continue;
        }
        let gap = separation(pet, other, config);
        if right && (other.x > pet.x || (other.x == pet.x && other.id > pet.id))
        {
            limited = limited.min((other.x - gap).max(pet.x));
        }
        else if !right && (other.x < pet.x || (other.x == pet.x && other.id < pet.id))
        {
            limited = limited.max((other.x + gap).min(pet.x));
        }
    }
    if let Footing::Grounded { surface } = pet.footing
    {
        let half = body_width(pet, config) / 2.0 + config.body_size * config.social.gap_ratio;
        for reservation in reservations.iter().filter(|reservation| reservation.surface == surface && !reservation.participants.contains(&pet.id))
        {
            if right && pet.x <= reservation.span.start
            {
                limited = limited.min((reservation.span.start - half).max(pet.x));
            }
            else if !right && pet.x >= reservation.span.end
            {
                limited = limited.max((reservation.span.end + half).min(pet.x));
            }
        }
    }
    limited
}

/// 같은 구간 안에서 겹치지 않는 자리를 찾는다. 다른 구간으로 순간 이동하지 않는다.
pub fn empty_x(pet: &Pet, surface: &Surface, preferred: f64, peers: &[Pet], reservations: &[Reservation], config: &SimConfig) -> Option<f64> {
    let span = surface.span_at(preferred)?;
    let mut placed = pet.clone();
    placed.y = surface.y;
    placed.footing = Footing::Grounded { surface: surface.key };
    let neighbors: Vec<_> = peers.iter().filter(|other| other.id != pet.id && !other.is_held() && !other.departing && overlaps_height(&placed, other, surface.y, std::slice::from_ref(surface), config)).collect();
    let mut candidates = vec![preferred];
    for other in &neighbors
    {
        let gap = separation(pet, other, config);
        candidates.extend([other.x - gap, other.x + gap]);
    }
    let margin = body_width(pet, config) / 2.0 + config.body_size * config.social.gap_ratio;
    let reserved: Vec<_> = reservations.iter().filter(|reservation| reservation.surface == surface.key && !reservation.participants.contains(&pet.id)).collect();
    for reservation in &reserved
    {
        candidates.extend([reservation.span.start - margin, reservation.span.end + margin]);
    }
    candidates.into_iter().filter(|x| {
        span.contains(*x)
            && neighbors.iter().all(|other| (*x - other.x).abs() + f64::EPSILON * (x.abs() + other.x.abs() + config.body_size) >= separation(pet, other, config))
            && reserved.iter().all(|reservation| *x <= reservation.span.start - margin || *x >= reservation.span.end + margin)
    }).min_by(|a, b| (a - preferred).abs().total_cmp(&(b - preferred).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::pet::Facing;
    use crate::pet::model::species::Species;

    fn pet(id: u64, species: Species, x: f64) -> Pet {
        Pet {
            id,
            species,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x,
            y: 700.0,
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
    fn bodies_of_different_sizes_keep_their_own_half_apart() {
        let config = SimConfig::default();
        let rabbit = pet(1, Species::Rabbit, 0.0);
        let maltese = pet(2, Species::Maltese, 0.0);
        let gap = config.body_size * config.social.gap_ratio;
        assert_eq!(separation(&rabbit, &pet(3, Species::Rabbit, 0.0), &config), config.body_size + gap);
        assert_eq!(separation(&rabbit, &maltese, &config), (config.body_size + Species::Maltese.body_size(&config)) / 2.0 + gap);
    }

    #[test]
    fn a_short_pet_only_blocks_up_to_its_own_head() {
        let config = SimConfig::default();
        let rabbit = pet(1, Species::Rabbit, 0.0);
        let maltese = pet(2, Species::Maltese, 0.0);
        let surface = [Surface { key: SurfaceKey::Ground(0), y: 700.0, spans: vec![Span::new(0.0, 1000.0)] }];
        // 말티즈 머리 꼭대기보다 조금 높은 곳에서 떨어지는 토끼는 말티즈와 겹치지 않는다.
        let mut falling = rabbit.clone();
        falling.y = 700.0 - Species::Maltese.top_height(&config) - 1.0;
        falling.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
        assert!(!overlaps_height(&falling, &maltese, falling.y, &surface, &config));
        assert!(overlaps_height(&rabbit, &maltese, rabbit.y, &surface, &config));
    }
}
