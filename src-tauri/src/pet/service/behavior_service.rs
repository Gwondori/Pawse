//! 발판 위 행동(대기/걷기/쓰다듬기) 상태 머신.

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Pet};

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
