//! 발판 위 행동(대기/걷기/잔동작/쓰다듬기) 상태 머신.

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Fidget, Pet};

/// 현재 행동 시간이 끝났을 때 다음 행동을 고른다.
pub fn choose_next(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    if rng.gen_bool(config.walk_chance)
    {
        pet.behavior = Behavior::Walk;
        pet.behavior_left = config.walk_time.sample(rng);
        if rng.gen_bool(config.turn_chance)
        {
            pet.facing = pet.facing.reversed();
        }
    }
    else if rng.gen_bool(config.fidget_chance)
    {
        fidget(pet, config, rng);
    }
    else
    {
        rest(pet, config, rng);
    }
}

/// 대기 상태로 전환한다. 착지 직후에도 사용한다.
pub fn rest(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    pet.behavior = Behavior::Idle;
    pet.behavior_left = config.idle_time.sample(rng);
}

/// 잔동작 하나를 고른다. 그림이 서 있는 자세로 돌아올 때까지(fidget_seconds) 이어간다.
fn fidget(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    let kind = Fidget::ALL[rng.gen_range(0..Fidget::ALL.len())];
    pet.behavior = Behavior::Fidget(kind);
    pet.behavior_left = config.fidget_seconds;
}

/// 쓰다듬기를 받는다. 커서가 몸 위에 머무는 동안 매 틱 부르며, 커서가 떠나면 petting_linger 뒤에 다음 행동을 고른다.
pub fn stroke(pet: &mut Pet, config: &SimConfig) {
    pet.behavior = Behavior::Petted;
    pet.behavior_left = config.petting_linger;
}

/// 행동 시간을 dt만큼 소모하고, 끝났으면 다음 행동을 고른다.
pub fn advance(pet: &mut Pet, config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    pet.behavior_left -= dt;
    if pet.behavior_left <= 0.0
    {
        choose_next(pet, config, rng);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::pet::{Facing, Footing};
    use crate::world::model::dto::SurfaceKey;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn resting_pet() -> Pet {
        Pet {
            id: 1,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x: 100.0,
            y: 300.0,
            facing: Facing::Left,
            behavior: Behavior::Idle,
            behavior_left: 0.0,
            footing: Footing::Grounded { surface: SurfaceKey::Ground(0) },
        }
    }

    /// 걷지 않는 설정. fidget_chance만큼 잔동작을 고른다.
    fn staying_config(fidget_chance: f64) -> SimConfig {
        SimConfig { walk_chance: 0.0, fidget_chance, ..SimConfig::default() }
    }

    #[test]
    fn resting_pet_fidgets_for_the_length_of_the_art() {
        let config = staying_config(1.0);
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        choose_next(&mut pet, &config, &mut rng);
        assert!(matches!(pet.behavior, Behavior::Fidget(_)));
        assert_eq!(pet.behavior_left, config.fidget_seconds);
    }

    #[test]
    fn pet_just_stands_when_fidgets_are_turned_off() {
        let config = staying_config(0.0);
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        for _ in 0..100
        {
            choose_next(&mut pet, &config, &mut rng);
            assert_eq!(pet.behavior, Behavior::Idle);
        }
    }

    #[test]
    fn every_fidget_gets_picked() {
        let config = staying_config(1.0);
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        let mut seen = Vec::new();
        for _ in 0..100
        {
            choose_next(&mut pet, &config, &mut rng);
            if let Behavior::Fidget(kind) = pet.behavior
            {
                if !seen.contains(&kind)
                {
                    seen.push(kind);
                }
            }
        }
        assert_eq!(seen.len(), Fidget::ALL.len());
    }

    #[test]
    fn fidget_is_not_cut_short() {
        // 잔동작이 끝난 뒤에는 반드시 걷게 해서, 행동이 바뀌는 순간을 확인한다.
        // 틱 간격은 이진수로 정확히 나누어떨어지는 값을 써서 누적 오차가 없게 한다.
        const STEP: f64 = 0.25;
        let config = staying_config(1.0);
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        choose_next(&mut pet, &config, &mut rng);
        let started = pet.behavior;
        let walking = SimConfig { walk_chance: 1.0, ..config.clone() };
        let ticks = (config.fidget_seconds / STEP).round() as usize;
        for _ in 0..ticks - 1
        {
            advance(&mut pet, &walking, STEP, &mut rng);
            assert_eq!(pet.behavior, started);
        }
        advance(&mut pet, &walking, STEP, &mut rng);
        assert_eq!(pet.behavior, Behavior::Walk);
    }
}
