//! 같은 발판의 이어진 구간에 있는 펫들의 인사, 놀이, 낮잠과 뛰어넘기를 조율한다.

use std::collections::HashMap;

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Facing, Fidget, Footing, Launch, Lounge, Pet};
use crate::pet::service::{behavior_service, lifecycle_service, spacing_service};
use crate::pet::service::spacing_service::Reservation;
use crate::utils::geometry::Span;
use crate::world::model::dto::{Surface, SurfaceKey};

#[derive(Debug, Clone, Copy)]
enum InteractionKind {
    Greeting,
    Follow { walking_leader: bool },
    Chase { chaser: u64, tag_left: f64 },
    Nap { offset: f64, lounge: Lounge },
    Hop { target_x: f64, origin_x: f64, surface: SurfaceKey },
}

#[derive(Debug)]
struct Interaction {
    first: u64,
    second: u64,
    kind: InteractionKind,
    left: f64,
    expected: [Behavior; 2],
}

impl Interaction {
    fn contains(&self, id: u64) -> bool {
        self.first == id || self.second == id
    }
}

#[derive(Default)]
pub struct SocialState {
    interactions: Vec<Interaction>,
    cooldowns: HashMap<u64, f64>,
    attempt_left: f64,
}

impl SocialState {
    fn busy(&self, id: u64) -> bool {
        self.interactions.iter().any(|interaction| interaction.contains(id))
    }

    pub fn manages(&self, id: u64) -> bool {
        self.interactions.iter().any(|interaction| interaction.contains(id) && !(id == interaction.second && matches!(interaction.kind, InteractionKind::Nap { .. })))
    }

    fn ready(&self, id: u64) -> bool {
        !self.busy(id) && self.cooldowns.get(&id).copied().unwrap_or(0.0) <= 0.0
    }

    /// 입력받은 개체와 상대의 공동 행동을 해제한다. ID로 관리하므로 그리는 순서가 바뀌어도 유지된다.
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
                if spacing_service::shared_span(a, b, surfaces).is_some()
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
            let greeting = matches!(a.behavior, Behavior::Idle | Behavior::Walk) && matches!(b.behavior, Behavior::Idle | Behavior::Walk) && distance >= spacing_service::separation(a, b, config) && distance <= config.body_size * config.social.greeting_ratio;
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

    fn choose(a: &Pet, b: &Pet, pets: &[Pet], surfaces: &[Surface], config: &SimConfig, rng: &mut impl Rng) -> Option<Interaction> {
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
            if !rng.gen_bool(config.social.nap_chance)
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
        if !fits(span, target_x, config.body_size / 2.0) || obstructed || pets.iter().any(|other| other.id != first.id && other.id != second.id && !other.is_held() && (other.y - y).abs() < config.body_size * config.head_area.top && other.x >= corridor.start - config.body_size && other.x <= corridor.end + config.body_size) || !rng.gen_bool(config.social.hop_chance)
        {
            return None;
        }
        Some(InteractionKind::Hop { target_x, origin_x: first.x, surface: key })
    }

    fn drive(interaction: &mut Interaction, pets: &mut [Pet], surfaces: &[Surface], config: &SimConfig, dt: f64, rng: &mut impl Rng) -> bool {
        let Some(first_index) = pets.iter().position(|pet| pet.id == interaction.first) else { return false; };
        let Some(second_index) = pets.iter().position(|pet| pet.id == interaction.second) else { return false; };
        let first = &pets[first_index];
        let second = &pets[second_index];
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
                let gap = config.body_size * config.social.follow_gap_ratio;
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
                let (_, span) = shared.unwrap();
                let (chaser_pet, target) = if chaser == first.id { (first, second) } else { (second, first) };
                let facing = toward(chaser_pet.x, target.x);
                let margin = config.body_size / 2.0;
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

    pub fn target_x(&self, id: u64, pets: &[Pet], config: &SimConfig) -> Option<f64> {
        let interaction = self.interactions.iter().find(|interaction| interaction.first == id)?;
        let first = pets.iter().find(|pet| pet.id == id)?;
        let second = pets.iter().find(|pet| pet.id == interaction.second)?;
        match interaction.kind
        {
            InteractionKind::Follow { .. } => Some(second.x - toward(first.x, second.x).sign() * config.body_size * config.social.follow_gap_ratio),
            InteractionKind::Nap { offset, .. } => Some(second.x + offset),
            _ => None,
        }
    }

    pub fn reservations(&self, config: &SimConfig) -> Vec<Reservation> {
        self.interactions.iter().filter_map(|interaction| {
            if let InteractionKind::Hop { target_x, origin_x, surface } = interaction.kind
            {
                let margin = config.body_size / 2.0;
                Some(Reservation { participants: [interaction.first, interaction.second], surface, span: Span::new(origin_x.min(target_x) - margin, origin_x.max(target_x) + margin) })
            }
            else
            {
                None
            }
        }).collect()
    }
}

fn free(pet: &Pet) -> bool {
    pet.is_grounded() && matches!(pet.behavior, Behavior::Idle | Behavior::Walk | Behavior::Run)
}

fn approaching(pet: &Pet, other: &Pet) -> bool {
    matches!(pet.behavior, Behavior::Walk | Behavior::Run) && (other.x - pet.x) * pet.facing.sign() > 0.0
}

fn toward(from: f64, to: f64) -> Facing {
    if to < from { Facing::Left } else { Facing::Right }
}

fn fits(span: Span, x: f64, margin: f64) -> bool {
    span.start + margin <= x && x <= span.end - margin
}

fn set(pet: &mut Pet, behavior: Behavior, facing: Facing, left: f64) {
    pet.behavior = behavior;
    pet.behavior_left = left;
    pet.facing = facing;
}
