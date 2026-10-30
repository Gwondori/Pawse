//! 발판 위 행동(대기/걷기) 상태 머신.

use rand::Rng;

use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{Behavior, Rabbit};

/// 현재 행동 시간이 끝났을 때 다음 행동을 고른다.
pub fn choose_next(rabbit: &mut Rabbit, config: &SimConfig, rng: &mut impl Rng) {
    if rng.gen_bool(config.walk_chance)
    {
        rabbit.behavior = Behavior::Walk;
        rabbit.behavior_left = config.walk_time.sample(rng);
        if rng.gen_bool(config.turn_chance)
        {
            rabbit.facing = rabbit.facing.reversed();
        }
    }
    else
    {
        rest(rabbit, config, rng);
    }
}

/// 대기 상태로 전환한다. 착지 직후에도 사용한다.
pub fn rest(rabbit: &mut Rabbit, config: &SimConfig, rng: &mut impl Rng) {
    rabbit.behavior = Behavior::Idle;
    rabbit.behavior_left = config.idle_time.sample(rng);
}

/// 행동 시간을 dt만큼 소모하고, 끝났으면 다음 행동을 고른다.
pub fn advance(rabbit: &mut Rabbit, config: &SimConfig, dt: f64, rng: &mut impl Rng) {
    rabbit.behavior_left -= dt;
    if rabbit.behavior_left <= 0.0
    {
        choose_next(rabbit, config, rng);
    }
}
