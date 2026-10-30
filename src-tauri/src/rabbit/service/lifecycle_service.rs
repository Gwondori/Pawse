//! 생애 관련 로직: 첫 개체 생성, 성장, 번식(털옷 유전).

use rand::Rng;

use crate::rabbit::model::coat::{Coat, CoatPattern, FurColor};
use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{Behavior, Facing, Footing, LifeStage, Rabbit};
use crate::utils::geometry::Rect;
use crate::world::model::dto::MonitorArea;

/// 몸 가로폭(point)을 반환한다.
pub fn body_size(stage: LifeStage, config: &SimConfig) -> f64 {
    match stage
    {
        LifeStage::Baby => config.baby_size,
        LifeStage::Adult => config.adult_size,
    }
}

/// 화면에서 몸이 차지하는 영역(전역 point)을 반환한다. 발 위치가 아랫변 중앙이다.
pub fn body_rect(rabbit: &Rabbit, config: &SimConfig) -> Rect {
    let size = body_size(rabbit.stage, config);
    Rect::new(rabbit.x - size / 2.0, rabbit.y - size, size, size)
}

/// 걷는 속도(point/s). 보폭이 몸 크기에 비례하므로 새끼는 더 느리게 걷고, 발이 바닥에서 미끄러지지 않는다.
pub fn walk_speed(stage: LifeStage, config: &SimConfig) -> f64 {
    if config.walk_cycle_seconds > 0.0
    {
        body_size(stage, config) * config.walk_stride_ratio / config.walk_cycle_seconds
    }
    else
    {
        0.0
    }
}

/// 나이를 dt만큼 늘리고, 충분히 자란 새끼는 어른으로 바꾼다.
pub fn age_up(rabbit: &mut Rabbit, config: &SimConfig, dt: f64) {
    rabbit.age += dt;
    if rabbit.stage == LifeStage::Baby && rabbit.age >= config.grow_seconds
    {
        rabbit.stage = LifeStage::Adult;
    }
}

/// 임의의 모니터 작업 영역 위쪽에서 떨어지는 어른 토끼를 만든다.
pub fn spawn_founder(id: u64, monitors: &[MonitorArea], rng: &mut impl Rng) -> Option<Rabbit> {
    if monitors.is_empty()
    {
        return None;
    }
    let monitor = &monitors[rng.gen_range(0..monitors.len())];
    let span = monitor.work.horizontal_span();
    Some(Rabbit {
        id,
        coat: random_coat(rng),
        stage: LifeStage::Adult,
        age: 0.0,
        x: rng.gen_range(span.start..span.end),
        y: monitor.work.top(),
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
    })
}

/// 두 부모에게서 새끼를 만든다. 새끼는 첫째 부모 위치에서 위로 튀어 오르며 태어난다.
pub fn breed(id: u64, first: &Rabbit, second: &Rabbit, config: &SimConfig, rng: &mut impl Rng) -> Rabbit {
    Rabbit {
        id,
        coat: inherit_coat(&first.coat, &second.coat, config.coat_mutation_chance, rng),
        stage: LifeStage::Baby,
        age: 0.0,
        x: first.x,
        y: first.y,
        facing: random_facing(rng),
        behavior: Behavior::Idle,
        behavior_left: 0.0,
        footing: Footing::Airborne { vx: 0.0, vy: -config.hop_speed },
    }
}

/// 털색과 무늬를 각각 두 부모 중 하나에게서 물려받는다. 유전자마다 일정 확률로 돌연변이가 생긴다.
fn inherit_coat(first: &Coat, second: &Coat, mutation_chance: f64, rng: &mut impl Rng) -> Coat {
    let color = if rng.gen_bool(mutation_chance)
    {
        pick(&FurColor::ALL, rng)
    }
    else
    {
        pick(&[first.color, second.color], rng)
    };
    let pattern = if rng.gen_bool(mutation_chance)
    {
        pick(&CoatPattern::ALL, rng)
    }
    else
    {
        pick(&[first.pattern, second.pattern], rng)
    };
    Coat { color, pattern }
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
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn parent(coat: Coat) -> Rabbit {
        Rabbit {
            id: 1,
            coat,
            stage: LifeStage::Adult,
            age: 0.0,
            x: 0.0,
            y: 0.0,
            facing: Facing::Left,
            behavior: Behavior::Idle,
            behavior_left: 0.0,
            footing: Footing::Airborne { vx: 0.0, vy: 0.0 },
        }
    }

    #[test]
    fn without_mutation_coat_comes_from_parents() {
        let config = SimConfig { coat_mutation_chance: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mother = parent(Coat { color: FurColor::Black, pattern: CoatPattern::Dutch });
        let father = parent(Coat { color: FurColor::White, pattern: CoatPattern::Solid });
        for id in 0..200
        {
            let baby = breed(id, &mother, &father, &config, &mut rng);
            assert!(matches!(baby.coat.color, FurColor::Black | FurColor::White));
            assert!(matches!(baby.coat.pattern, CoatPattern::Dutch | CoatPattern::Solid));
        }
    }

    #[test]
    fn baby_grows_into_adult() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(1);
        let adult = parent(Coat { color: FurColor::Fawn, pattern: CoatPattern::Solid });
        let mut baby = breed(2, &adult, &adult, &config, &mut rng);
        assert_eq!(baby.stage, LifeStage::Baby);
        age_up(&mut baby, &config, config.grow_seconds);
        assert_eq!(baby.stage, LifeStage::Adult);
    }

    #[test]
    fn baby_walks_slower_than_adult() {
        let config = SimConfig::default();
        assert!(walk_speed(LifeStage::Baby, &config) < walk_speed(LifeStage::Adult, &config));
    }
}
