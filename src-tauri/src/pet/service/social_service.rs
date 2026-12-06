//! 같은 발판의 이어진 구간에 있는 펫들의 인사, 놀이, 낮잠과 뛰어넘기를 조율한다.

use std::collections::HashMap;

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Fidget, Footing, Launch, Lounge, Pet};
use crate::pet::service::{behavior_service, lifecycle_service, spacing_service};
use crate::pet::service::spacing_service::Reservation;
use crate::utils::geometry::Span;
use crate::world::model::dto::{Surface, SurfaceKey};

/// 공동 행동의 종류. first는 다가가거나 따라가거나 뛰어넘는 쪽, second는 상대이다. 코 인사와 술래잡기에서는 둘의 역할이 같다.
#[derive(Debug, Clone, Copy)]
enum InteractionKind {
    /// 코 인사: 둘이 서로 마주 보고 킁킁거린다.
    Greeting,
    /// first가 second 뒤를 따라 걷는다. 시작할 때 second가 걷고 있었으면(walking_leader) 계속 걷고, 아니면 서서 기다린다.
    Follow { walking_leader: bool },
    /// 술래잡기: 술래(chaser)가 상대를 쫓고 둘 다 같은 방향으로 달린다. tag_left는 술래를 바꾸기까지 남은 시간(초)이다.
    Chase { chaser: u64, tag_left: f64 },
    /// 같이 낮잠: first가 쉬고 있는 second 옆(second.x + offset)으로 걸어가 같은 자세(lounge)로 쉰다.
    Nap { offset: f64, lounge: Lounge },
    /// first가 second를 뛰어넘어 target_x에 착지한다. 출발점(origin_x)부터 착지점까지는 다른 개체가 들어오지 못한다.
    Hop { target_x: f64, origin_x: f64, surface: SurfaceKey },
}

#[derive(Debug)]
struct Interaction {
    first: u64,
    second: u64,
    kind: InteractionKind,
    /// 남은 시간(초). 다 되면 끝난다.
    left: f64,
    /// 지난 틱에 정해 둔 두 개체의 행동. 다른 곳(마우스 입력, 부딪쳐 멈춤, 상대의 쉬는 시간 만료 등)에서 행동이 바뀌면 끝낸다.
    expected: [Behavior; 2],
}

impl Interaction {
    fn contains(&self, id: u64) -> bool {
        self.first == id || self.second == id
    }
}

/// 진행 중인 공동 행동과 개체별 재참여 대기 시간. 개체는 ID로 가리키므로 목록 순서가 바뀌어도 유지된다.
#[derive(Default)]
pub struct SocialState {
    /// 한 개체는 한 번에 하나의 공동 행동에만 참여한다.
    interactions: Vec<Interaction>,
    /// 개체별로 다시 참여하기까지 남은 시간(초).
    cooldowns: HashMap<u64, f64>,
    /// 다음 놀이·낮잠 합류·뛰어넘기 시도까지 남은 시간(초).
    attempt_left: f64,
}

impl SocialState {
    /// 공동 행동에 참여 중인지 반환한다.
    fn busy(&self, id: u64) -> bool {
        self.interactions.iter().any(|interaction| interaction.contains(id))
    }

    /// 공동 행동이 행동을 정해 주는 개체인지 반환한다. 이 개체는 무작위 다음 행동과 다른 발판으로의 점프를 고르지 않는다.
    /// 낮잠의 상대(이미 쉬고 있던 쪽)는 제 쉬는 시간대로 지내므로 제외한다.
    pub fn manages(&self, id: u64) -> bool {
        self.interactions.iter().any(|interaction| interaction.contains(id) && !(id == interaction.second && matches!(interaction.kind, InteractionKind::Nap { .. })))
    }

    /// 새 공동 행동을 시작할 수 있는지(참여 중이 아니고 대기 시간이 끝났는지) 반환한다.
    fn ready(&self, id: u64) -> bool {
        !self.busy(id) && self.cooldowns.get(&id).copied().unwrap_or(0.0) <= 0.0
    }

    /// 마우스 입력을 받은 개체와 그 상대의 공동 행동을 끝내고, 둘 다 cooldown 동안 새로 참여하지 않게 한다.
    pub fn interrupt(&mut self, id: u64, pets: &mut [Pet], config: &SimConfig, rng: &mut impl Rng) {
        let mut index = 0;
        while index < self.interactions.len()
        {
            if self.interactions[index].contains(id)
            {
                let interaction = self.interactions.remove(index);
                self.finish(interaction, pets, config, rng);
            }
            else
            {
                index += 1;
            }
        }
        self.cooldowns.insert(id, config.social.cooldown);
    }

    /// 매 틱 물리 진행 전에 부른다. 진행 중인 공동 행동의 두 개체에 이번 틱의 행동을 정해 주고, 조건이 깨지거나 시간이 다 된 것은 끝낸다.
    /// 그다음 새 공동 행동을 시작한다. 코 인사는 매 틱, 나머지는 attempt_interval마다 시도한다.
    pub fn prepare(&mut self, pets: &mut [Pet], surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng) {
        self.cooldowns.retain(|id, left| {
            *left -= dt;
            *left > 0.0 && pets.iter().any(|pet| pet.id == *id)
        });
        let mut index = 0;
        while index < self.interactions.len()
        {
            let mut interaction = self.interactions.remove(index);
            interaction.left -= dt;
            if interaction.left > 0.0 && Self::drive(&mut interaction, pets, surfaces, config, dt, rng)
            {
                self.interactions.insert(index, interaction);
                index += 1;
            }
            else
            {
                self.finish(interaction, pets, config, rng);
            }
        }

        self.attempt_left -= dt;
        let attempt = self.attempt_left <= 0.0;
        if attempt
        {
            self.attempt_left = config.social.attempt_interval;
        }
        // 가까운 상대부터 고른다. 잡을 때 그리는 순서가 바뀌므로 거리가 같으면 ID 순서를 쓴다.
        let mut pairs = Vec::new();
        for (i, a) in pets.iter().enumerate()
        {
            for b in &pets[i + 1..]
            {
                // 떠나는 펫은 어울리지 않는다.
                if !a.is_passing() && !b.is_passing() && spacing_service::shared_span(a, b, surfaces).is_some()
                {
                    pairs.push(((a.x - b.x).abs(), a.id.min(b.id), a.id.max(b.id)));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
        for (distance, first, second) in pairs
        {
            if !self.ready(first) || !self.ready(second) || distance > config.body_size * config.social.notice_ratio
            {
                continue;
            }
            let a = pets.iter().find(|pet| pet.id == first).unwrap();
            let b = pets.iter().find(|pet| pet.id == second).unwrap();
            // 코 인사는 킁킁거리는 그림이 있는 종끼리만 한다.
            let can_sniff = a.species.can_fidget(Fidget::Sniff) && b.species.can_fidget(Fidget::Sniff);
            let greeting = can_sniff && matches!(a.behavior, Behavior::Idle | Behavior::Walk) && matches!(b.behavior, Behavior::Idle | Behavior::Walk) && distance >= spacing_service::separation(a, b, config) && distance <= greeting_reach(a, b, config);
            let new = if greeting
            {
                Some(Interaction { first, second, kind: InteractionKind::Greeting, left: config.fidget_seconds, expected: [a.behavior, b.behavior] })
            }
            else if attempt
            {
                Self::choose(a, b, pets, surfaces, config, rng)
            }
            else
            {
                None
            };
            if let Some(mut interaction) = new
            {
                if Self::drive(&mut interaction, pets, surfaces, config, 0.0, rng)
                {
                    log::debug!("펫 {}와 {} 상호작용 시작: {:?}", interaction.first, interaction.second, interaction.kind);
                    self.interactions.push(interaction);
                }
            }
        }
    }

    /// 두 개체가 할 공동 행동을 고른다. 상대가 졸거나 자고 있으면 낮잠 합류, 둘 다 서 있거나 움직이는 중이면 뛰어넘기나 놀이이다.
    /// 확률에서 떨어졌거나, 자리가 없거나, 이미 몸이 겹쳐 있으면 None을 반환한다.
    fn choose(a: &Pet, b: &Pet, pets: &[Pet], surfaces: &[Surface], config: &SimConfig, rng: &mut impl Rng) -> Option<Interaction> {
        // 움직일 수 있는 쪽을 first로 둔다. 둘 다 움직일 수 있으면 상대 쪽으로 가고 있는 개체를 first로 둔다.
        let (mut first, mut second) = if free(a) { (a, b) } else { (b, a) };
        if !free(first)
        {
            return None;
        }
        if free(second) && !approaching(first, second) && approaching(second, first)
        {
            std::mem::swap(&mut first, &mut second);
        }
        let (key, span) = spacing_service::shared_span(first, second, surfaces)?;
        let distance = (first.x - second.x).abs();
        let kind = if let Behavior::Lounge(lounge @ (Lounge::Doze | Lounge::Sleep)) = second.behavior
        {
            // 같은 자세로 쉬는 그림이 없는 종은 낮잠에 끼지 않는다.
            if !first.species.can_lounge(lounge) || !rng.gen_bool(config.social.nap_chance)
            {
                return None;
            }
            let mut resting = first.clone();
            resting.behavior = Behavior::Lounge(lounge);
            let gap = (config.body_size * config.social.nap_gap_ratio).max(spacing_service::separation(&resting, second, config));
            let offset = if first.x < second.x { -gap } else { gap };
            let target = second.x + offset;
            let surface = surfaces.iter().find(|surface| surface.key == key)?;
            let travel = (target - first.x).abs() / lifecycle_service::walk_speed(config);
            if !fits(span, target, spacing_service::body_width(&resting, config) / 2.0) || second.behavior_left <= travel || spacing_service::empty_x(&resting, surface, target, pets, &[], config) != Some(target)
            {
                return None;
            }
            InteractionKind::Nap { offset, lounge }
        }
        else if free(second)
        {
            if let Some(kind) = Self::hop_kind(first, second, pets, surfaces, config, rng)
            {
                kind
            }
            else if rng.gen_bool(config.social.play_chance)
            {
                if rng.gen_bool(config.social.chase_chance)
                {
                    InteractionKind::Chase { chaser: first.id, tag_left: config.social.tag_seconds }
                }
                else
                {
                    InteractionKind::Follow { walking_leader: second.behavior == Behavior::Walk }
                }
            }
            else
            {
                return None;
            }
        }
        else
        {
            return None;
        };
        // 낮잠 합류는 release_ratio 거리를 걷는 시간, 뛰어넘기는 웅크리기부터 착지까지의 시간이 제한이다.
        let left = match kind
        {
            InteractionKind::Nap { .. } => config.social.release_ratio * config.body_size / lifecycle_service::walk_speed(config),
            InteractionKind::Hop { .. } => config.crouch_seconds + 2.0 * (2.0 * config.body_size * config.social.hop_height_ratio / config.gravity).sqrt() + config.land_seconds,
            _ => config.social.play_time.sample(rng),
        };
        // 이미 겹친 상대를 향해 공동 이동을 시작하지 않는다.
        if distance < spacing_service::separation(first, second, config)
        {
            return None;
        }
        Some(Interaction { first: first.id, second: second.id, kind, left, expected: [first.behavior, second.behavior] })
    }

    /// first가 second 쪽으로 걷거나 달리고 있고 거리가 hop_min_ratio~hop_trigger_ratio이면 뛰어넘기를 고려한다.
    /// 착지점이 같은 구간 안에 있고, 위쪽 발판이 뛰는 높이를 가로막지 않고, 경로 근처에 세 번째 개체가 없을 때만 hop_chance로 뛴다.
    fn hop_kind(first: &Pet, second: &Pet, pets: &[Pet], surfaces: &[Surface], config: &SimConfig, rng: &mut impl Rng) -> Option<InteractionKind> {
        let distance = (first.x - second.x).abs();
        let sign = first.facing.sign();
        if !matches!(first.behavior, Behavior::Walk | Behavior::Run) || (second.x - first.x) * sign <= 0.0 || distance < config.body_size * config.social.hop_min_ratio || distance > config.body_size * config.social.hop_trigger_ratio
        {
            return None;
        }
        let (key, span) = spacing_service::shared_span(first, second, surfaces)?;
        let target_x = second.x + sign * config.body_size * config.social.hop_trigger_ratio;
        let corridor = Span::new(first.x.min(target_x), first.x.max(target_x));
        let y = surfaces.iter().find(|surface| surface.key == key)?.y;
        let top = y - config.body_size * (config.social.hop_height_ratio + config.head_area.top);
        let obstructed = surfaces.iter().any(|surface| surface.key != key && top < surface.y && surface.y < y && surface.spans.iter().any(|span| span.intersect(&corridor).is_some()));
        if !fits(span, target_x, first.species.body_size(config) / 2.0) || obstructed || pets.iter().any(|other| other.id != first.id && other.id != second.id && !other.is_held() && (other.y - y).abs() < config.body_size * config.head_area.top && other.x >= corridor.start - config.body_size && other.x <= corridor.end + config.body_size) || !rng.gen_bool(config.social.hop_chance)
        {
            return None;
        }
        Some(InteractionKind::Hop { target_x, origin_x: first.x, surface: key })
    }

    /// 두 개체에 이번 틱의 행동과 방향을 정해 준다. 이어갈 수 없으면(행동이 다른 곳에서 바뀜, 구간이 갈라지거나 멀어짐, 목표 도착) false를 반환한다.
    /// dt가 0이면 막 시작한 것이다. 뛰어넘기는 이때 웅크리기를 시작한다.
    fn drive(interaction: &mut Interaction, pets: &mut [Pet], surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng) -> bool {
        let Some(first_index) = pets.iter().position(|pet| pet.id == interaction.first) else { return false; };
        let Some(second_index) = pets.iter().position(|pet| pet.id == interaction.second) else { return false; };
        let first = &pets[first_index];
        let second = &pets[second_index];
        // 뛰는 개체는 웅크리기 → 공중 → 착지로 행동이 스스로 바뀌므로 비교하지 않는다.
        let hop = matches!(interaction.kind, InteractionKind::Hop { .. });
        if (!hop && first.behavior != interaction.expected[0]) || second.behavior != interaction.expected[1]
        {
            return false;
        }
        let shared = spacing_service::shared_span(first, second, surfaces);
        if !hop && (shared.is_none() || (first.x - second.x).abs() > config.body_size * config.social.release_ratio)
        {
            return false;
        }
        match interaction.kind
        {
            InteractionKind::Greeting =>
            {
                let sign = if first.x < second.x { Facing::Right } else { Facing::Left };
                set(&mut pets[first_index], Behavior::Fidget(Fidget::Sniff), sign, interaction.left);
                set(&mut pets[second_index], Behavior::Fidget(Fidget::Sniff), sign.reversed(), interaction.left);
            }
            InteractionKind::Follow { walking_leader } =>
            {
                let gap = follow_gap(first, second, config);
                let facing = toward(first.x, second.x);
                if (first.x - second.x).abs() <= gap || first.x == second.x - facing.sign() * gap
                {
                    return false;
                }
                let leader_facing = second.facing;
                set(&mut pets[first_index], Behavior::Walk, facing, interaction.left);
                let behavior = if walking_leader { Behavior::Walk } else { Behavior::Idle };
                set(&mut pets[second_index], behavior, leader_facing, interaction.left);
            }
            InteractionKind::Chase { mut chaser, mut tag_left } =>
            {
                // 쫓기는 쪽이 구간 끝에 닿을 참이거나 tag_seconds가 지나면 술래를 바꾼다. 바꾼 뒤에도 둘 중 하나가 구간을 벗어날 참이면 끝낸다.
                let (_, span) = shared.unwrap();
                let (chaser_pet, target) = if chaser == first.id { (first, second) } else { (second, first) };
                let facing = toward(chaser_pet.x, target.x);
                // 둘 다 같은 구간 안에 있어야 하므로 큰 몸 기준으로 본다.
                let margin = first.species.body_size(config).max(second.species.body_size(config)) / 2.0;
                let next = target.x + facing.sign() * lifecycle_service::run_speed(config) * dt;
                tag_left -= dt;
                if !fits(span, next, margin) || tag_left <= 0.0
                {
                    chaser = if chaser == first.id { second.id } else { first.id };
                    tag_left = config.social.tag_seconds;
                }
                let facing = if chaser == first.id { toward(first.x, second.x) } else { toward(second.x, first.x) };
                if !fits(span, first.x + facing.sign() * lifecycle_service::run_speed(config) * dt, margin) || !fits(span, second.x + facing.sign() * lifecycle_service::run_speed(config) * dt, margin)
                {
                    return false;
                }
                set(&mut pets[first_index], Behavior::Run, facing, interaction.left);
                set(&mut pets[second_index], Behavior::Run, facing, interaction.left);
                interaction.kind = InteractionKind::Chase { chaser, tag_left };
            }
            InteractionKind::Nap { offset, lounge } =>
            {
                if second.behavior != Behavior::Lounge(lounge)
                {
                    return false;
                }
                let target = second.x + offset;
                let (_, span) = shared.unwrap();
                let mut resting = first.clone();
                resting.behavior = Behavior::Lounge(lounge);
                let surface = surfaces.iter().find(|surface| matches!(first.footing, Footing::Grounded { surface: key } if key == surface.key)).unwrap();
                if !fits(span, target, spacing_service::body_width(&resting, config) / 2.0) || spacing_service::empty_x(&resting, surface, target, pets, &[], config) != Some(target)
                {
                    return false;
                }
                // 옆자리에 도착하면 같은 자세로 눕고 공동 행동을 끝낸다. 그 뒤로는 제 쉬는 시간대로 지낸다.
                if first.x == target
                {
                    pets[first_index].behavior = Behavior::Lounge(lounge);
                    pets[first_index].behavior_left = config.lounge_time.sample(rng);
                    return false;
                }
                let facing = toward(first.x, target);
                set(&mut pets[first_index], Behavior::Walk, facing, interaction.left);
            }
            InteractionKind::Hop { target_x, surface: key, .. } =>
            {
                let Some(surface) = surfaces.iter().find(|surface| surface.key == key) else { return false; };
                if !matches!(second.footing, Footing::Grounded { surface } if surface == key) || surface.span_at(second.x).is_none() || surface.span_at(target_x) != surface.span_at(second.x) || first.is_held()
                {
                    return false;
                }
                if first.is_grounded() && first.behavior == Behavior::Land
                {
                    return false;
                }
                // 꼭대기가 발에서 hop_height_ratio 위인 포물선으로, 올라가는 시간과 내려오는 시간이 같다. 상대는 서서 기다린다.
                if dt == 0.0
                {
                    let rise = (2.0 * config.body_size * config.social.hop_height_ratio / config.gravity).sqrt();
                    let launch = Launch { vx: (target_x - first.x) / (2.0 * rise), vy: -config.gravity * rise };
                    let facing = toward(first.x, target_x);
                    let second_facing = second.facing;
                    set(&mut pets[first_index], Behavior::Crouch(launch), facing, config.crouch_seconds);
                    set(&mut pets[second_index], Behavior::Idle, second_facing, interaction.left);
                }
                else if !matches!(first.footing, Footing::Airborne { .. }) && !matches!(first.behavior, Behavior::Crouch(_))
                {
                    return false;
                }
            }
        }
        interaction.expected = [pets[first_index].behavior, pets[second_index].behavior];
        true
    }

    /// 끝난 공동 행동의 두 개체에 cooldown을 건다. 아직 공동 행동이 정해 준 행동을 하던 개체는 서서 쉬게 한다.
    /// 앉거나 누운 개체, 착지 중인 개체, 낮잠의 상대는 하던 행동을 이어간다.
    fn finish(&mut self, interaction: Interaction, pets: &mut [Pet], config: &SimConfig, rng: &mut impl Rng) {
        for (index, id) in [interaction.first, interaction.second].iter().enumerate()
        {
            self.cooldowns.insert(*id, config.social.cooldown);
            if index == 1 && matches!(interaction.kind, InteractionKind::Nap { .. })
            {
                continue;
            }
            if let Some(pet) = pets.iter_mut().find(|pet| pet.id == *id)
            {
                if pet.is_grounded() && pet.behavior == interaction.expected[index] && !matches!(pet.behavior, Behavior::Lounge(_) | Behavior::Land)
                {
                    behavior_service::rest(pet, config, rng);
                }
            }
        }
    }

    /// 따라가거나 낮잠 자리로 가는 개체가 멈출 x. 물리 진행은 이 지점을 넘어가지 않는다.
    pub fn target_x(&self, id: u64, pets: &[Pet], config: &SimConfig) -> Option<f64> {
        let interaction = self.interactions.iter().find(|interaction| interaction.first == id)?;
        let first = pets.iter().find(|pet| pet.id == id)?;
        let second = pets.iter().find(|pet| pet.id == interaction.second)?;
        match interaction.kind
        {
            InteractionKind::Follow { .. } => Some(second.x - toward(first.x, second.x).sign() * follow_gap(first, second, config)),
            InteractionKind::Nap { offset, .. } => Some(second.x + offset),
            _ => None,
        }
    }

    /// 뛰어넘기마다 출발점부터 착지점까지(양쪽에 뛰는 개체의 몸 절반 여유)를 예약한다. 참여하지 않는 개체는 이 구간에 들어오거나 착지하지 못한다.
    pub fn reservations(&self, pets: &[Pet], config: &SimConfig) -> Vec<Reservation> {
        self.interactions.iter().filter_map(|interaction| {
            if let InteractionKind::Hop { target_x, origin_x, surface } = interaction.kind
            {
                let hopper = pets.iter().find(|pet| pet.id == interaction.first)?;
                let margin = hopper.species.body_size(config) / 2.0;
                Some(Reservation { participants: [interaction.first, interaction.second], surface, span: Span::new(origin_x.min(target_x) - margin, origin_x.max(target_x) + margin) })
            }
            else
            {
                None
            }
        }).collect()
    }
}

/// 발판 위에서 서 있거나 걷거나 달리는 중이라 공동 행동에 끌어들여도 되는지 반환한다.
fn free(pet: &Pet) -> bool {
    pet.is_grounded() && matches!(pet.behavior, Behavior::Idle | Behavior::Walk | Behavior::Run)
}

/// pet이 other 쪽으로 걷거나 달리고 있는지 반환한다.
fn approaching(pet: &Pet, other: &Pet) -> bool {
    matches!(pet.behavior, Behavior::Walk | Behavior::Run) && (other.x - pet.x) * pet.facing.sign() > 0.0
}

/// from에서 to를 바라보는 방향.
fn toward(from: f64, to: f64) -> Facing {
    if to < from { Facing::Left } else { Facing::Right }
}

/// x에서 양옆으로 margin만큼이 모두 구간 안에 들어가는지 반환한다.
/// 따라가는 개체가 앞 개체 뒤에 멈추는 거리. 몸이 큰 종끼리는 follow_gap_ratio보다 몸 간격이 넓을 수 있으므로 그보다 가까이 가지 않는다.
fn follow_gap(first: &Pet, second: &Pet, config: &SimConfig) -> f64 {
    (config.body_size * config.social.follow_gap_ratio).max(spacing_service::separation(first, second, config))
}

/// 코 인사를 시작하는 두 개체 중심 사이의 가장 먼 거리. 토끼 둘이면 body_size * greeting_ratio 그대로다.
/// 몸이 넓은 종은 그 거리 안으로 들어올 수 없으므로, 몸과 몸 사이의 틈이 토끼 둘일 때와 같도록 넓어진 몸폭의 절반씩을 더한다.
pub fn greeting_reach(first: &Pet, second: &Pet, config: &SimConfig) -> f64 {
    config.body_size * config.social.greeting_ratio + ((first.species.body_size(config) + second.species.body_size(config)) / 2.0 - config.body_size)
}

fn fits(span: Span, x: f64, margin: f64) -> bool {
    span.start + margin <= x && x <= span.end - margin
}

/// 행동, 남은 시간, 방향을 한 번에 정한다.
fn set(pet: &mut Pet, behavior: Behavior, facing: Facing, left: f64) {
    pet.behavior = behavior;
    pet.behavior_left = left;
    pet.facing = facing;
}
