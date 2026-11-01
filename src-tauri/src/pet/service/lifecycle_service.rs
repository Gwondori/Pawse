//! 개체 생성과 몸 크기에 따른 계산.

use rand::Rng;

use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Footing, Pet};
use crate::utils::geometry::Rect;
use crate::world::model::dto::MonitorArea;

/// 화면에서 몸이 차지하는 영역(전역 point)을 반환한다. 발 위치가 아랫변 중앙이다.
pub fn body_rect(pet: &Pet, config: &SimConfig) -> Rect {
    let size = config.body_size;
    Rect::new(pet.x - size / 2.0, pet.y - size, size, size)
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

/// 임의의 모니터 작업 영역 위쪽에서 떨어지는 펫을 만든다.
pub fn spawn_founder(id: u64, monitors: &[MonitorArea], rng: &mut impl Rng) -> Option<Pet> {
    if monitors.is_empty()
    {
        return None;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    Some(Pet {
        id,
        coat: random_coat(rng),
        x: rng.gen_range(span.start..span.end),
        y: monitor.work.top(),
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
        curiosity_cooldown: 0.0,
    })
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
