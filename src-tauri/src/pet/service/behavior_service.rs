//! 발판 위 행동(대기/걷기/달리기/잔동작/앉거나 눕기/쓰다듬기/찔림/웅크리기/착지/떠나기/걸어 들어오기) 상태 머신.

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Fidget, Gesture, Heading, Launch, Outro, Pet, Plan, Speech};
use crate::pet::service::{lifecycle_service, social_service};

/// 현재 행동 시간이 끝났을 때 다음 행동을 고른다.
pub fn choose_next(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    if rng.gen_bool(config.walk_chance)
    {
        if rng.gen_bool(config.run_chance)
        {
            pet.behavior = Behavior::Run;
            pet.behavior_left = config.run_time.sample(rng);
        }
        else
        {
            pet.behavior = Behavior::Walk;
            pet.behavior_left = config.walk_time.sample(rng);
        }
        if rng.gen_bool(config.turn_chance)
        {
            pet.facing = pet.facing.reversed();
        }
    }
    else if rng.gen_bool(config.lounge_chance)
    {
        lounge(pet, config, rng);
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

/// 바라보는 쪽으로 걷기 시작한다. 걸어 들어온 펫이 화면 안에 다 들어섰을 때 쓴다.
pub fn walk(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    pet.behavior = Behavior::Walk;
    pet.behavior_left = config.walk_time.sample(rng);
}

/// 대기 상태로 전환한다. 착지 직후에도 사용한다.
pub fn rest(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    pet.behavior = Behavior::Idle;
    pet.behavior_left = config.idle_time.sample(rng);
}

/// 그 종의 그림이 있는 잔동작 하나를 고른다. 그림이 서 있는 자세로 돌아올 때까지(fidget_seconds) 이어간다.
/// 그림이 있는 잔동작이 없는 종은 그냥 서 있는다.
fn fidget(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    let kinds = pet.species.fidgets();
    if kinds.is_empty()
    {
        rest(pet, config, rng);
        return;
    }
    let kind = kinds[rng.gen_range(0..kinds.len())];
    pet.behavior = Behavior::Fidget(kind);
    pet.behavior_left = config.fidget_seconds;
}

/// 그 종의 그림이 있는 앉거나 눕는 방법 하나를 고른다. 시간이 다 되면 일어나는 동작을 거친다.
/// 앉거나 눕는 그림이 없는 종은 그냥 서 있는다.
fn lounge(pet: &mut Pet, config: &SimConfig, rng: &mut impl Rng) {
    let kinds = pet.species.lounges();
    if kinds.is_empty()
    {
        rest(pet, config, rng);
        return;
    }
    let kind = kinds[rng.gen_range(0..kinds.len())];
    pet.behavior = Behavior::Lounge(kind);
    pet.behavior_left = config.lounge_time.sample(rng);
}

/// 쓰다듬기를 받는다. 커서가 몸 위에 머무는 동안 매 틱 부르며, 커서가 떠나면 petting_linger 뒤에 눈을 뜨고 다음 행동을 고른다.
/// 앉거나 누워 있으면 먼저 일어나고, 일어나는 동안에는 기다린다. 다 일어난 뒤에도 커서가 있으면 그때 쓰다듬어진다.
pub fn stroke(pet: &mut Pet, config: &SimConfig) {
    match pet.behavior
    {
        Behavior::Lounge(kind) => start_outro(pet, Outro::Lounge(kind), config),
        Behavior::Outro(Outro::Lounge(_)) => {}
        _ =>
        {
            pet.behavior = Behavior::Petted;
            pet.behavior_left = config.petting_linger;
        }
    }
}

/// 클릭(찔림)에 반응한다. 놀라 제자리에서 뛰어오른다.
/// 앉거나 누워 있으면 놀라는 대신 일어나고, 일어나거나 이미 놀라 뛰는 중에는 무시한다.
pub fn poke(pet: &mut Pet, config: &SimConfig) {
    match pet.behavior
    {
        Behavior::Lounge(kind) => start_outro(pet, Outro::Lounge(kind), config),
        Behavior::Outro(Outro::Lounge(_)) | Behavior::Poked => {}
        _ =>
        {
            pet.behavior = Behavior::Poked;
            pet.behavior_left = config.poked_seconds;
        }
    }
}

/// 가까이 온 커서를 킁킁거린다. 그냥 서 있거나 걷는 중일 때만 반응하고, 커서가 있는 쪽(cursor_x)으로 돌아선다.
/// 반응했으면 sniff_cooldown 동안 다시 반응하지 않는다. 킁킁거리는 그림이 없는 종은 반응하지 않는다.
pub fn sniff_at(pet: &mut Pet, cursor_x: f64, config: &SimConfig) {
    if !matches!(pet.behavior, Behavior::Idle | Behavior::Walk) || !pet.species.can_fidget(Fidget::Sniff)
    {
        return;
    }
    pet.facing = if cursor_x < pet.x { Facing::Left } else { Facing::Right };
    pet.behavior = Behavior::Fidget(Fidget::Sniff);
    pet.behavior_left = config.fidget_seconds;
    pet.curiosity_cooldown = config.sniff_cooldown;
}

/// 말을 걸어온 사용자를 seconds 동안 기다린다. 걷거나 달리던 펫은 멈춰 서고, 앉거나 누워 있던 펫은 일어난다.
/// 잔동작, 쓰다듬기, 놀람처럼 끝까지 가야 하는 동작은 마저 하고, 그 뒤에도 기다리는 동안은 돌아다니지 않는다.
pub fn attend(pet: &mut Pet, seconds: f64, config: &SimConfig) {
    pet.attention_left = seconds;
    match pet.behavior
    {
        Behavior::Lounge(kind) => start_outro(pet, Outro::Lounge(kind), config),
        Behavior::Idle | Behavior::Walk | Behavior::Run =>
        {
            pet.behavior = Behavior::Idle;
            pet.behavior_left = seconds;
        }
        _ => {}
    }
}

/// 밖에서 시킨 몸짓을 시작한다. 서 있거나 걷거나 달리거나 잔동작 중일 때만 하고, 시작했으면 true를 반환한다.
/// 종에 그림이 없는 몸짓이거나, 쓰다듬기·놀람·일어나기처럼 끝까지 가야 하는 동작 중이면 하지 않는다.
/// 몸짓을 시작하면 사용자를 기다리던 것은 끝난다.
pub fn gesture(pet: &mut Pet, gesture: Gesture, config: &SimConfig, rng: &mut impl Rng) -> bool {
    if !matches!(pet.behavior, Behavior::Idle | Behavior::Walk | Behavior::Run | Behavior::Fidget(_))
    {
        return false;
    }
    match gesture
    {
        Gesture::Fidget(kind) if pet.species.can_fidget(kind) =>
        {
            pet.behavior = Behavior::Fidget(kind);
            pet.behavior_left = config.fidget_seconds;
        }
        Gesture::Lounge(kind) if pet.species.can_lounge(kind) =>
        {
            pet.behavior = Behavior::Lounge(kind);
            pet.behavior_left = config.lounge_time.sample(rng);
        }
        Gesture::Walk =>
        {
            pet.behavior = Behavior::Walk;
            pet.behavior_left = config.walk_time.sample(rng);
        }
        Gesture::Run =>
        {
            pet.behavior = Behavior::Run;
            pet.behavior_left = config.run_time.sample(rng);
        }
        Gesture::Startle =>
        {
            pet.behavior = Behavior::Poked;
            pet.behavior_left = config.poked_seconds;
        }
        Gesture::Fidget(_) | Gesture::Lounge(_) => return false,
    }
    pet.attention_left = 0.0;
    true
}

/// 계획의 단계에 든 말을 한다. 아직 떠 있는 말풍선이 있으면(사용자에게 한 대답을 읽는 중일 수 있다) 덮어쓰지 않고 이 말은 건너뛴다.
fn speak(pet: &mut Pet, line: Option<Speech>) {
    if pet.speech.is_none()
    {
        pet.speech = line;
    }
}

/// 계획의 다음 단계를 시작한다. 계획이 없으면 false를 반환한다. peers는 다른 펫에게 다가가는 단계에서 그 펫을 찾는 데 쓴다.
/// 그 종에 그림이 없는 몸짓은 서 있는 것으로 대신한다. 단계에 말이 있으면 몸짓과 함께 말한다.
fn start_planned(pet: &mut Pet, peers: &[Pet], config: &SimConfig, rng: &mut impl Rng) -> bool {
    let Some(step) = pet.take_step() else {
        return false;
    };
    speak(pet, step.line);
    // 0이나 숫자가 아닌 값은 평소에 고르던 범위에서 뽑는다.
    let seconds = Some(step.seconds).filter(|seconds| seconds.is_finite() && *seconds > 0.0);
    match step.gesture
    {
        Some(Gesture::Fidget(kind)) if pet.species.can_fidget(kind) =>
        {
            pet.behavior = Behavior::Fidget(kind);
            pet.behavior_left = config.fidget_seconds;
        }
        Some(Gesture::Lounge(kind)) if pet.species.can_lounge(kind) =>
        {
            pet.behavior = Behavior::Lounge(kind);
            // 앉거나 눕는 그림이 끝나기 전에 일어나지 않게 한다.
            pet.behavior_left = seconds.map_or_else(|| config.lounge_time.sample(rng), |seconds| seconds.max(config.lounge_time.min));
        }
        Some(Gesture::Walk) => stride(pet, Behavior::Walk, step.heading, seconds, peers, config, rng),
        Some(Gesture::Run) => stride(pet, Behavior::Run, step.heading, seconds, peers, config, rng),
        Some(Gesture::Startle) =>
        {
            pet.behavior = Behavior::Poked;
            pet.behavior_left = config.poked_seconds;
        }
        None | Some(Gesture::Fidget(_) | Gesture::Lounge(_)) =>
        {
            pet.behavior = Behavior::Idle;
            pet.behavior_left = seconds.unwrap_or_else(|| config.idle_time.sample(rng));
        }
    }
    true
}

/// 계획대로 걷거나(Behavior::Walk) 달리기(Behavior::Run) 시작한다.
/// 다른 펫에게 가는 길이면 그쪽을 보고 코 인사를 나눌 거리까지만 간다. 이미 그만큼 가까우면 그쪽을 보고 선다. 그 펫이 없으면 보던 쪽으로 간다.
fn stride(pet: &mut Pet, behavior: Behavior, heading: Heading, seconds: Option<f64>, peers: &[Pet], config: &SimConfig, rng: &mut impl Rng) {
    let (speed, time) = if behavior == Behavior::Run { (lifecycle_service::run_speed(config), config.run_time) } else { (lifecycle_service::walk_speed(config), config.walk_time) };
    let mut left = seconds.unwrap_or_else(|| time.sample(rng));
    match heading
    {
        Heading::Keep => {}
        Heading::Left => pet.facing = Facing::Left,
        Heading::Right => pet.facing = Facing::Right,
        Heading::Toward(id) =>
        {
            if let Some(peer) = peers.iter().find(|peer| peer.id == id && peer.id != pet.id)
            {
                pet.facing = if peer.x < pet.x { Facing::Left } else { Facing::Right };
                let gap = (peer.x - pet.x).abs() - social_service::greeting_reach(pet, peer, config);
                if gap <= 0.0 || speed <= 0.0
                {
                    rest(pet, config, rng);
                    return;
                }
                left = left.min(gap / speed);
            }
        }
    }
    pet.behavior = behavior;
    pet.behavior_left = left;
}

/// 새 계획을 받은 펫이 계획을 곧 시작하게 한다. 서 있거나 걷거나 달리던 펫은 하던 것을 바로 끝낸다.
/// 앉거나 누운 펫은 첫 단계가 같은 자세면 일어나지 않고 그 단계의 시간만큼 이어 가고, 아니면 일어난다.
/// 잔동작, 쓰다듬기, 놀람처럼 끝까지 가야 하는 동작은 마저 하고, 사용자를 기다리는 펫은 그대로 기다린다. 계획은 그 뒤에 시작한다.
pub fn take_up(pet: &mut Pet, config: &SimConfig) {
    if pet.attention_left > 0.0
    {
        return;
    }
    match pet.behavior
    {
        Behavior::Idle | Behavior::Walk | Behavior::Run => pet.behavior_left = 0.0,
        Behavior::Lounge(kind) =>
        {
            let same = pet.plan.as_ref().and_then(Plan::peek).is_some_and(|step| step.gesture == Some(Gesture::Lounge(kind)));
            // 같은 자세가 아니면 단계를 꺼내지 않는다. 일어난 뒤에 첫 단계부터 한다.
            match same.then(|| pet.take_step()).flatten()
            {
                Some(step) =>
                {
                    if step.seconds.is_finite() && step.seconds > 0.0
                    {
                        pet.behavior_left = step.seconds;
                    }
                    speak(pet, step.line);
                }
                None => start_outro(pet, Outro::Lounge(kind), config),
            }
        }
        _ => {}
    }
}

/// 앉거나 누운 펫을 일어나게 한다. 앉거나 누워 있지 않으면 아무것도 하지 않는다.
pub fn get_up(pet: &mut Pet, config: &SimConfig) {
    if let Behavior::Lounge(kind) = pet.behavior
    {
        start_outro(pet, Outro::Lounge(kind), config);
    }
}

/// 돌려보낸 펫이 facing 쪽 화면 끝으로 달려 나가기 시작한다. 시간으로 끝나지 않고 화면을 벗어날 때까지 이어간다.
pub fn leave(pet: &mut Pet, facing: Facing) {
    pet.facing = facing;
    pet.behavior = Behavior::Leave { off_edge: false };
    pet.behavior_left = 0.0;
}

/// 착지한다. 움츠렸다가 일어선 뒤 잠깐 서 있는다.
pub fn land(pet: &mut Pet, config: &SimConfig) {
    pet.behavior = Behavior::Land;
    pet.behavior_left = config.land_seconds;
}

/// (from_x, from_y)에서 apex_y까지 솟았다가 내려오며 (to_x, to_y)에 닿는 포물선의 처음 속도. apex_y는 두 높이보다 위(작은 값)여야 한다.
pub fn launch(from_x: f64, from_y: f64, to_x: f64, to_y: f64, apex_y: f64, gravity: f64) -> Launch {
    let rise_seconds = (2.0 * (from_y - apex_y) / gravity).sqrt();
    let fall_seconds = (2.0 * (to_y - apex_y) / gravity).sqrt();
    Launch { vx: (to_x - from_x) / (rise_seconds + fall_seconds), vy: -gravity * rise_seconds }
}

/// 발판 위 (target_x, target_y)로 뛰어오르려고 웅크린다. 그쪽을 바라보고, 웅크리기가 끝나면 쓸 속도를 미리 정한다.
/// 착지점보다 jump_clearance만큼 높이 솟았다가 내려오며 착지점에 닿는 포물선이다.
pub fn crouch(pet: &mut Pet, target_x: f64, target_y: f64, config: &SimConfig) {
    let launch = launch(pet.x, pet.y, target_x, target_y, target_y - config.jump_clearance, config.gravity);
    pet.facing = if target_x < pet.x { Facing::Left } else { Facing::Right };
    pet.behavior = Behavior::Crouch(launch);
    pet.behavior_left = config.crouch_seconds;
}

/// 무리 밖에서 펫 한 마리만 진행한다(시험용). 다른 펫에게 다가가는 계획 단계는 상대를 찾지 못한다.
#[cfg(test)]
pub fn advance(pet: &mut Pet, config: &SimConfig, dt: f64, rng: &mut impl Rng) -> bool {
    advance_among(pet, &[], config, dt, rng)
}

/// 행동 시간을 dt만큼 소모하고, 끝났으면 마무리 동작을 시작하거나 다음 행동을 고른다.
/// 받아 둔 계획이 있으면 그 다음 단계를 하고, 없으면 무작위로 고른다. 다음 행동을 새로 골랐으면 true를 반환한다.
pub fn advance_among(pet: &mut Pet, peers: &[Pet], config: &SimConfig, dt: f64, rng: &mut impl Rng) -> bool {
    pet.attention_left = (pet.attention_left - dt).max(0.0);
    pet.behavior_left -= dt;
    if pet.behavior_left > 0.0
    {
        return false;
    }
    // 일어나거나 눈을 뜨거나 착지한 뒤에는 잠깐 서 있다가 다음 행동을 고른다.
    // 커서가 그대로 있으면 서 있는 채로 쓰다듬어지고, 막 일어난 펫이 곧바로 다시 앉았다가 깨는 일이 없다.
    if let Behavior::Outro(_) | Behavior::Land = pet.behavior
    {
        rest(pet, config, rng);
        return false;
    }
    match outro_of(pet.behavior)
    {
        Some(outro) if config.outro_seconds(outro) > 0.0 =>
        {
            start_outro(pet, outro, config);
            false
        }
        // 사용자를 기다리는 동안에는 다음 행동을 고르지 않고 제자리에 서 있는다.
        _ if pet.attention_left > 0.0 =>
        {
            rest(pet, config, rng);
            false
        }
        _ =>
        {
            if !start_planned(pet, peers, config, rng)
            {
                choose_next(pet, config, rng);
            }
            true
        }
    }
}

/// 끝날 때 마무리 동작을 거치는 행동이면 그 동작을 반환한다.
fn outro_of(behavior: Behavior) -> Option<Outro> {
    match behavior
    {
        Behavior::Petted => Some(Outro::Petted),
        Behavior::Lounge(kind) => Some(Outro::Lounge(kind)),
        _ => None,
    }
}

fn start_outro(pet: &mut Pet, outro: Outro, config: &SimConfig) {
    pet.behavior = Behavior::Outro(outro);
    pet.behavior_left = config.outro_seconds(outro);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::species::Species;
    use crate::pet::model::pet::{Footing, Lounge, PlanStep};
    use crate::world::model::dto::SurfaceKey;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn resting_pet() -> Pet {
        Pet {
            id: 1,
            species: Species::Rabbit,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x: 100.0,
            y: 300.0,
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

    /// 걷지도 앉거나 눕지도 않는 설정. fidget_chance만큼 잔동작을 고른다.
    fn staying_config(fidget_chance: f64) -> SimConfig {
        SimConfig { walk_chance: 0.0, lounge_chance: 0.0, fidget_chance, ..SimConfig::default() }
    }

    /// 걷지 않고 늘 앉거나 눕는 설정.
    fn lounging_config() -> SimConfig {
        SimConfig { walk_chance: 0.0, lounge_chance: 1.0, ..SimConfig::default() }
    }

    /// 틱 간격. 이진수로 정확히 나누어떨어지는 값을 써서 남은 시간 계산에 누적 오차가 없게 한다.
    const STEP: f64 = 0.25;

    /// seconds 동안 STEP 간격으로 진행한다.
    fn run(pet: &mut Pet, config: &SimConfig, seconds: f64, rng: &mut StdRng) {
        for _ in 0..(seconds / STEP).round() as usize
        {
            advance(pet, config, STEP, rng);
        }
    }

    #[test]
    fn an_attending_pet_stops_gets_up_and_stays_put_until_the_wait_is_over() {
        // 걷기만 하는 설정이라, 기다리지 않는 펫은 서 있다가 곧 걷는다.
        let config = SimConfig { walk_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(3);
        let mut pet = resting_pet();
        pet.behavior = Behavior::Walk;
        pet.behavior_left = 4.0;
        attend(&mut pet, 20.0, &config);
        assert_eq!((pet.behavior, pet.behavior_left, pet.attention_left), (Behavior::Idle, 20.0, 20.0));

        // 자던 펫은 일어나고, 일어난 뒤 쉬는 시간이 끝나도 기다리는 동안은 걷지 않는다.
        let mut sleeper = resting_pet();
        sleeper.behavior = Behavior::Lounge(Lounge::Sleep);
        sleeper.behavior_left = 15.0;
        attend(&mut sleeper, 20.0, &config);
        assert_eq!(sleeper.behavior, Behavior::Outro(Outro::Lounge(Lounge::Sleep)));
        run(&mut sleeper, &config, 19.0, &mut rng);
        assert_eq!(sleeper.behavior, Behavior::Idle);
        run(&mut sleeper, &config, 1.0 + config.idle_time.max, &mut rng);
        assert_eq!(sleeper.behavior, Behavior::Walk);

        // 잔동작은 마저 한다.
        let mut groomer = resting_pet();
        groomer.behavior = Behavior::Fidget(Fidget::Groom);
        groomer.behavior_left = 3.0;
        attend(&mut groomer, 20.0, &config);
        assert_eq!((groomer.behavior, groomer.behavior_left), (Behavior::Fidget(Fidget::Groom), 3.0));
        run(&mut groomer, &config, 3.0, &mut rng);
        assert_eq!(groomer.behavior, Behavior::Idle);
    }

    #[test]
    fn a_gesture_starts_only_what_the_species_can_draw_and_ends_the_wait() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(4);
        let mut pet = resting_pet();
        attend(&mut pet, 20.0, &config);
        assert!(gesture(&mut pet, Gesture::Fidget(Fidget::Groom), &config, &mut rng));
        assert_eq!((pet.behavior, pet.behavior_left, pet.attention_left), (Behavior::Fidget(Fidget::Groom), config.fidget_seconds, 0.0));
        assert!(gesture(&mut pet, Gesture::Startle, &config, &mut rng));
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Poked, config.poked_seconds));
        // 놀라 뛰는 중에는 다른 몸짓을 시작하지 않는다.
        assert!(!gesture(&mut pet, Gesture::Walk, &config, &mut rng));
        assert_eq!(pet.behavior, Behavior::Poked);

        let mut maltese = Pet { species: Species::Maltese, ..resting_pet() };
        attend(&mut maltese, 20.0, &config);
        assert!(!gesture(&mut maltese, Gesture::Lounge(Lounge::Roll), &config, &mut rng));
        assert_eq!((maltese.behavior, maltese.attention_left), (Behavior::Idle, 20.0));
        assert!(gesture(&mut maltese, Gesture::Lounge(Lounge::Doze), &config, &mut rng));
        assert_eq!(maltese.behavior, Behavior::Lounge(Lounge::Doze));
        assert!(gesture(&mut resting_pet(), Gesture::Run, &config, &mut rng));
    }

    fn planned(gesture: Option<Gesture>, seconds: f64) -> PlanStep {
        PlanStep { gesture, seconds, heading: Heading::Keep, line: None }
    }

    #[test]
    fn a_planned_step_is_done_instead_of_a_random_choice() {
        // 걷기만 고르는 설정이라, 계획이 없으면 서 있다가 걷는다.
        let config = SimConfig { walk_chance: 1.0, run_chance: 0.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = resting_pet();
        pet.behavior_left = STEP;
        let line = Speech { text: "안녕".into(), left: 5.0 };
        pet.plan = Plan::new(vec![
            PlanStep { line: Some(line.clone()), ..planned(Some(Gesture::Fidget(Fidget::Groom)), 99.0) },
            planned(None, 5.0),
            PlanStep { heading: Heading::Right, ..planned(Some(Gesture::Walk), 3.0) },
            planned(Some(Gesture::Lounge(Lounge::Sleep)), 30.0),
        ]);
        // 잔동작은 적힌 시간과 상관없이 그림 길이만큼 한다. 단계에 든 말은 몸짓과 함께 한다.
        assert!(advance(&mut pet, &config, STEP, &mut rng));
        assert_eq!((pet.behavior, pet.behavior_left, pet.speech.clone()), (Behavior::Fidget(Fidget::Groom), config.fidget_seconds, Some(line)));
        run(&mut pet, &config, config.fidget_seconds, &mut rng);
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Idle, 5.0));
        run(&mut pet, &config, 5.0, &mut rng);
        assert_eq!((pet.behavior, pet.behavior_left, pet.facing), (Behavior::Walk, 3.0, Facing::Right));
        run(&mut pet, &config, 3.0, &mut rng);
        assert_eq!((pet.behavior, pet.behavior_left, pet.plan.clone()), (Behavior::Lounge(Lounge::Sleep), 30.0, None));
        // 단계가 떨어지면 일어난 뒤 다시 무작위로 고른다.
        run(&mut pet, &config, 30.0 + config.sleep_outro_seconds + config.idle_time.max, &mut rng);
        assert_eq!(pet.behavior, Behavior::Walk);
    }

    #[test]
    fn a_planned_line_does_not_replace_a_bubble_that_is_still_up() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let answer = Speech { text: "아까 물어본 건 말이야…".into(), left: 20.0 };
        let mut pet = resting_pet();
        pet.speech = Some(answer.clone());
        pet.behavior_left = STEP;
        pet.plan = Plan::new(vec![PlanStep { line: Some(Speech { text: "심심해".into(), left: 5.0 }), ..planned(Some(Gesture::Fidget(Fidget::Look)), 0.0) }]);
        // 몸짓은 하고, 말만 건너뛴다.
        assert!(advance(&mut pet, &config, STEP, &mut rng));
        assert_eq!((pet.behavior, pet.speech), (Behavior::Fidget(Fidget::Look), Some(answer)));
    }

    #[test]
    fn a_step_toward_another_pet_walks_only_far_enough_to_greet() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let approach = || PlanStep { heading: Heading::Toward(2), ..planned(Some(Gesture::Walk), 30.0) };
        let mut pet = resting_pet();
        let friend = Pet { id: 2, x: pet.x + 300.0, ..resting_pet() };
        let peers = [pet.clone(), friend.clone()];
        let reach = social_service::greeting_reach(&pet, &friend, &config);
        pet.plan = Plan::new(vec![approach(), approach()]);
        pet.behavior_left = STEP;
        assert!(advance_among(&mut pet, &peers, &config, STEP, &mut rng));
        let expected = (300.0 - reach) / lifecycle_service::walk_speed(&config);
        assert_eq!((pet.behavior, pet.facing), (Behavior::Walk, Facing::Right));
        assert!((pet.behavior_left - expected).abs() < 1e-9 && expected < 30.0, "{} {}", pet.behavior_left, expected);

        // 이미 인사할 만큼 가까우면 걷지 않고 그쪽을 보고 선다.
        pet.x = friend.x + reach - 1.0;
        pet.behavior_left = STEP;
        advance_among(&mut pet, &peers, &config, STEP, &mut rng);
        assert_eq!((pet.behavior, pet.facing), (Behavior::Idle, Facing::Left));

        // 그 펫이 없으면 보던 쪽으로 적힌 시간만큼 간다.
        pet.plan = Plan::new(vec![approach()]);
        pet.behavior_left = STEP;
        advance_among(&mut pet, &[], &config, STEP, &mut rng);
        assert_eq!((pet.behavior, pet.behavior_left, pet.facing), (Behavior::Walk, 30.0, Facing::Left));
    }

    #[test]
    fn a_step_the_species_cannot_draw_becomes_standing_and_a_missing_time_comes_from_the_usual_range() {
        let config = SimConfig::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut pet = Pet { species: Species::Maltese, ..resting_pet() };
        pet.plan = Plan::new(vec![planned(Some(Gesture::Lounge(Lounge::Roll)), 12.0), planned(None, 0.0), planned(Some(Gesture::Run), f64::NAN), planned(Some(Gesture::Lounge(Lounge::Doze)), 1.0), planned(Some(Gesture::Startle), 7.0)]);
        // 하던 행동이 막 끝난 것처럼 두고 다음 단계를 시작시킨다.
        let mut next = |pet: &mut Pet| {
            pet.behavior = Behavior::Idle;
            pet.behavior_left = STEP;
            assert!(advance(pet, &config, STEP, &mut rng));
            (pet.behavior, pet.behavior_left)
        };
        // 말티즈에게 없는 뒹굴기는 그 시간만큼 서 있는 것으로 대신한다.
        assert_eq!(next(&mut pet), (Behavior::Idle, 12.0));
        let (behavior, left) = next(&mut pet);
        assert!(behavior == Behavior::Idle && config.idle_time.min <= left && left < config.idle_time.max, "{:?} {}", behavior, left);
        let (behavior, left) = next(&mut pet);
        assert!(behavior == Behavior::Run && config.run_time.min <= left && left < config.run_time.max, "{:?} {}", behavior, left);
        // 앉는 그림이 끝나기 전에 일어나지 않게, 너무 짧은 시간은 늘린다.
        assert_eq!(next(&mut pet), (Behavior::Lounge(Lounge::Doze), config.lounge_time.min));
        assert_eq!(next(&mut pet), (Behavior::Poked, config.poked_seconds));
        assert_eq!(pet.plan, None);
    }

    #[test]
    fn a_new_plan_starts_at_once_unless_the_pet_must_finish_what_it_is_doing() {
        let config = SimConfig::default();
        let line = Speech { text: "쿨…".into(), left: 4.0 };
        let with_plan = |behavior: Behavior, left: f64| {
            let mut pet = resting_pet();
            pet.behavior = behavior;
            pet.behavior_left = left;
            pet.plan = Plan::new(vec![PlanStep { line: Some(line.clone()), ..planned(Some(Gesture::Lounge(Lounge::Doze)), 40.0) }, planned(None, 3.0)]);
            pet
        };
        let remaining = |pet: &Pet| pet.plan.as_ref().map(Plan::remaining);
        // 걷던 펫은 바로 멈춘다. 다음 틱에 계획의 첫 단계를 시작한다.
        let mut walker = with_plan(Behavior::Walk, 4.0);
        take_up(&mut walker, &config);
        assert_eq!((walker.behavior, walker.behavior_left, remaining(&walker)), (Behavior::Walk, 0.0, Some(2)));
        // 같은 자세로 쉬던 펫은 일어나지 않고 그 단계의 시간만큼 이어 쉰다.
        let mut dozer = with_plan(Behavior::Lounge(Lounge::Doze), 2.0);
        take_up(&mut dozer, &config);
        assert_eq!((dozer.behavior, dozer.behavior_left, remaining(&dozer), dozer.speech.clone()), (Behavior::Lounge(Lounge::Doze), 40.0, Some(1), Some(line.clone())));
        // 다른 자세로 쉬던 펫은 일어난다. 계획은 일어난 뒤에 시작한다.
        let mut sleeper = with_plan(Behavior::Lounge(Lounge::Sleep), 15.0);
        take_up(&mut sleeper, &config);
        assert_eq!((sleeper.behavior, remaining(&sleeper)), (Behavior::Outro(Outro::Lounge(Lounge::Sleep)), Some(2)));
        // 잔동작은 마저 하고, 사용자를 기다리는 펫은 그대로 기다린다.
        let mut groomer = with_plan(Behavior::Fidget(Fidget::Groom), 3.0);
        take_up(&mut groomer, &config);
        assert_eq!((groomer.behavior, groomer.behavior_left), (Behavior::Fidget(Fidget::Groom), 3.0));
        let mut listener = with_plan(Behavior::Idle, 20.0);
        listener.attention_left = 20.0;
        take_up(&mut listener, &config);
        assert_eq!((listener.behavior_left, remaining(&listener)), (20.0, Some(2)));
    }

    #[test]
    fn resting_pet_sometimes_lounges_and_gets_up_afterwards() {
        let config = lounging_config();
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        choose_next(&mut pet, &config, &mut rng);
        let Behavior::Lounge(kind) = pet.behavior else {
            panic!("앉거나 눕지 않았다: {:?}", pet.behavior);
        };
        assert!(config.lounge_time.min <= pet.behavior_left && pet.behavior_left <= config.lounge_time.max);

        // 쉬는 시간이 끝나면 일어나는 동작을 하고, 그 뒤에는 잠깐 서 있는다.
        pet.behavior_left = 1.0;
        run(&mut pet, &config, 1.0, &mut rng);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Lounge(kind)));
        assert_eq!(pet.behavior_left, config.outro_seconds(Outro::Lounge(kind)));
        run(&mut pet, &config, config.outro_seconds(Outro::Lounge(kind)) - STEP, &mut rng);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Lounge(kind)));
        run(&mut pet, &config, STEP, &mut rng);
        assert_eq!(pet.behavior, Behavior::Idle);
    }

    #[test]
    fn every_lounge_gets_picked() {
        let config = lounging_config();
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        let mut seen = Vec::new();
        for _ in 0..100
        {
            choose_next(&mut pet, &config, &mut rng);
            if let Behavior::Lounge(kind) = pet.behavior
            {
                if !seen.contains(&kind)
                {
                    seen.push(kind);
                }
            }
        }
        assert_eq!(seen.len(), Lounge::ALL.len());
    }

    #[test]
    fn a_species_only_picks_the_moves_it_has_drawings_for() {
        // 말티즈는 잔동작 셋과 졸기·자기 그림이 있고 뒹굴기 그림은 없다.
        let config = SimConfig { walk_chance: 0.0, lounge_chance: 0.5, fidget_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        pet.species = Species::Maltese;
        let mut fidgets = Vec::new();
        let mut lounges = Vec::new();
        for _ in 0..200
        {
            choose_next(&mut pet, &config, &mut rng);
            match pet.behavior
            {
                Behavior::Fidget(kind) if !fidgets.contains(&kind) => fidgets.push(kind),
                Behavior::Lounge(kind) if !lounges.contains(&kind) => lounges.push(kind),
                _ => {}
            }
        }
        assert_eq!(fidgets.len(), Fidget::ALL.len());
        assert_eq!(lounges.len(), Species::Maltese.lounges().len());
        assert!(!lounges.contains(&Lounge::Roll));
    }

    #[test]
    fn a_species_with_a_sniffing_drawing_sniffs_at_the_cursor() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        pet.species = Species::Maltese;
        let cursor_x = pet.x + 10.0;
        sniff_at(&mut pet, cursor_x, &config);
        assert_eq!((pet.behavior, pet.facing, pet.curiosity_cooldown), (Behavior::Fidget(Fidget::Sniff), Facing::Right, config.sniff_cooldown));
    }

    #[test]
    fn stroking_a_lounging_pet_wakes_it_before_it_is_petted() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        pet.behavior = Behavior::Lounge(Lounge::Sleep);
        pet.behavior_left = 10.0;
        stroke(&mut pet, &config);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Lounge(Lounge::Sleep)));
        assert_eq!(pet.behavior_left, config.sleep_outro_seconds);

        // 일어나는 동안 계속 쓰다듬어도 일어나는 동작을 끝까지 한다.
        pet.behavior_left = 0.5;
        stroke(&mut pet, &config);
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Outro(Outro::Lounge(Lounge::Sleep)), 0.5));

        // 다 일어난 뒤 쓰다듬으면 그때부터 쓰다듬어진다.
        pet.behavior = Behavior::Idle;
        stroke(&mut pet, &config);
        assert_eq!(pet.behavior, Behavior::Petted);
    }

    #[test]
    fn petted_pet_opens_its_eyes_before_moving_on() {
        let config = SimConfig { walk_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        stroke(&mut pet, &config);
        pet.behavior_left = 0.5;
        run(&mut pet, &config, 0.5, &mut rng);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Petted));

        // 눈을 뜨는 동안 커서가 돌아오면 다시 쓰다듬어진다.
        stroke(&mut pet, &config);
        assert_eq!(pet.behavior, Behavior::Petted);
        pet.behavior_left = 0.5;
        run(&mut pet, &config, 0.5, &mut rng);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Petted));
        run(&mut pet, &config, config.petted_outro_seconds, &mut rng);
        assert_eq!(pet.behavior, Behavior::Idle);
    }

    #[test]
    fn moving_pet_sometimes_runs_for_a_short_while() {
        let config = SimConfig { walk_chance: 1.0, run_chance: 0.5, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        let (mut walks, mut runs) = (0, 0);
        for _ in 0..100
        {
            choose_next(&mut pet, &config, &mut rng);
            match pet.behavior
            {
                Behavior::Walk => walks += 1,
                Behavior::Run =>
                {
                    runs += 1;
                    assert!(config.run_time.min <= pet.behavior_left && pet.behavior_left <= config.run_time.max);
                }
                other => panic!("걷거나 달리지 않았다: {:?}", other),
            }
        }
        assert!(walks > 0 && runs > 0);
    }

    #[test]
    fn poked_pet_jumps_in_place_once() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        pet.behavior = Behavior::Walk;
        poke(&mut pet, &config);
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Poked, config.poked_seconds));
        // 뛰는 중에 또 찔러도 처음부터 다시 뛰지 않는다.
        pet.behavior_left = 1.0;
        poke(&mut pet, &config);
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Poked, 1.0));
    }

    #[test]
    fn poking_a_lounging_pet_makes_it_get_up() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        pet.behavior = Behavior::Lounge(Lounge::Roll);
        poke(&mut pet, &config);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Lounge(Lounge::Roll)));
        poke(&mut pet, &config);
        assert_eq!(pet.behavior, Behavior::Outro(Outro::Lounge(Lounge::Roll)));
    }

    #[test]
    fn pet_turns_to_sniff_a_cursor_only_when_it_is_free() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        pet.facing = Facing::Left;
        let cursor_x = pet.x + 50.0;
        sniff_at(&mut pet, cursor_x, &config);
        assert_eq!((pet.behavior, pet.facing), (Behavior::Fidget(Fidget::Sniff), Facing::Right));
        assert_eq!((pet.behavior_left, pet.curiosity_cooldown), (config.fidget_seconds, config.sniff_cooldown));

        for busy in [Behavior::Petted, Behavior::Lounge(Lounge::Sleep), Behavior::Poked, Behavior::Fidget(Fidget::Groom)]
        {
            let mut pet = resting_pet();
            pet.behavior = busy;
            let cursor_x = pet.x + 50.0;
            sniff_at(&mut pet, cursor_x, &config);
            assert_eq!(pet.behavior, busy);
        }
    }

    #[test]
    fn crouching_pet_faces_the_target_and_aims_its_leap_at_it() {
        let config = SimConfig::default();
        let mut pet = resting_pet();
        let (target_x, target_y) = (pet.x - 120.0, pet.y - 150.0);
        crouch(&mut pet, target_x, target_y, &config);
        let Behavior::Crouch(launch) = pet.behavior else {
            panic!("웅크리지 않았다: {:?}", pet.behavior);
        };
        assert_eq!((pet.facing, pet.behavior_left), (Facing::Left, config.crouch_seconds));

        // 정해 둔 속도로 날아가면 착지점을 지날 때 내려오는 중이고, 그때 x가 착지점과 같다.
        let (mut x, mut y, mut vy) = (pet.x, pet.y, launch.vy);
        let dt = 1.0 / 1000.0;
        while !(vy > 0.0 && y >= target_y)
        {
            vy += config.gravity * dt;
            x += launch.vx * dt;
            y += vy * dt;
        }
        assert!((x - target_x).abs() < 1.0, "x={} target={}", x, target_x);
        let apex = pet.y - launch.vy * launch.vy / (2.0 * config.gravity);
        assert!((apex - (target_y - config.jump_clearance)).abs() < 1e-6);
    }

    #[test]
    fn landing_pet_crouches_then_stands_for_a_while() {
        let config = SimConfig { walk_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        land(&mut pet, &config);
        assert_eq!((pet.behavior, pet.behavior_left), (Behavior::Land, config.land_seconds));
        run(&mut pet, &config, config.land_seconds, &mut rng);
        assert_eq!(pet.behavior, Behavior::Idle);
    }

    #[test]
    fn advance_reports_only_fresh_choices() {
        let config = SimConfig { walk_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        let mut pet = resting_pet();
        pet.behavior_left = 1.0;
        assert!(!advance(&mut pet, &config, STEP, &mut rng));
        pet.behavior_left = STEP;
        assert!(advance(&mut pet, &config, STEP, &mut rng));
        pet.behavior = Behavior::Lounge(Lounge::Doze);
        pet.behavior_left = STEP;
        assert!(!advance(&mut pet, &config, STEP, &mut rng));
    }

    #[test]
    fn behaviors_without_an_outro_end_straight_away() {
        let config = SimConfig { walk_chance: 1.0, ..SimConfig::default() };
        let mut rng = StdRng::seed_from_u64(5);
        for behavior in [Behavior::Idle, Behavior::Fidget(Fidget::Look)]
        {
            let mut pet = resting_pet();
            pet.behavior = behavior;
            pet.behavior_left = STEP;
            run(&mut pet, &config, STEP, &mut rng);
            assert_eq!(pet.behavior, Behavior::Walk);
        }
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
