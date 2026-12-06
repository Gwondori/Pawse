//! 펫 무리 전체의 상태와 진행을 관리한다.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::pet::model::config::SimConfig;
use crate::pet::model::event::PetEvent;
use crate::pet::model::family::{checked_name, FamilyMember, FAMILY_ID_LIMIT};
use crate::pet::model::pet::{Behavior, Footing, Gesture, Lounge, Outro, Pet, Plan, PlanStep, Speech};
use crate::pet::model::species::Species;
use crate::pet::service::stroke_service::StrokeTracker;
use crate::pet::service::social_service::SocialState;
use crate::pet::service::physics_service::MovementContext;
use crate::pet::service::{behavior_service, lifecycle_service, physics_service, relocation_service};
use crate::world::model::dto::{MonitorArea, Surface};

/// 커서가 이보다 적게 움직이면 멈춰 있는 것으로 본다(point).
const CURSOR_STILL_DISTANCE: f64 = 0.5;
/// 밖에서 가져가지 않은 채 쌓아 둘 수 있는 일의 수. 넘으면 오래된 것부터 버린다(행동 계획을 쓰지 않으면 아무도 가져가지 않는다).
const EVENT_LIMIT: usize = 32;

/// 밖에 알릴 일을 적어 둔다. 같은 일이 이미 적혀 있으면 다시 적지 않는다.
fn note(events: &mut Vec<PetEvent>, event: PetEvent) {
    if events.contains(&event)
    {
        return;
    }
    if events.len() >= EVENT_LIMIT
    {
        events.remove(0);
    }
    events.push(event);
}

pub struct Colony {
    config: SimConfig,
    monitors: Vec<MonitorArea>,
    surfaces: Vec<Surface>,
    pets: Vec<Pet>,
    family: Vec<FamilyMember>,
    /// 버튼을 누르지 않은 커서의 전역 위치. 펫 머리 위를 왔다 갔다 하면 쓰다듬는 것으로 본다.
    cursor: Option<(f64, f64)>,
    /// 커서가 마지막으로 움직인 뒤 지난 시간(초).
    cursor_still: f64,
    strokes: StrokeTracker,
    social: SocialState,
    /// 다음에 한 마리가 놀러 오거나 돌아가기까지 남은 시간(초).
    visit_left: f64,
    /// 앱을 켤 때 데려올 펫 중 아직 나타나지 않은 수와, 다음 펫이 나타나기까지 남은 시간(초).
    founders_waiting: usize,
    founder_left: f64,
    /// 밖(행동 계획을 짜는 쪽)에 알릴 일들. take_events로 가져간다.
    events: Vec<PetEvent>,
    next_id: u64,
    rng: StdRng,
}

impl Colony {
    pub fn new(config: SimConfig, monitors: Vec<MonitorArea>, seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let visit_left = config.visits.interval.sample(&mut rng);
        Self { config, monitors, surfaces: Vec::new(), pets: Vec::new(), family: Vec::new(), cursor: None, cursor_still: 0.0, strokes: StrokeTracker::default(), social: SocialState::default(), visit_left, founders_waiting: 0, founder_left: 0.0, events: Vec::new(), next_id: 1, rng }
    }

    pub fn config(&self) -> &SimConfig {
        &self.config
    }

    /// 설정 창에서 바꾼 수치로 교체한다. 진행 중인 행동은 남은 시간만큼 이어가고, 다음 행동부터 새 수치를 쓴다.
    /// 오가는 간격을 줄였으면 기다리던 시간도 새 최대 간격을 넘지 않게 줄인다.
    pub fn set_config(&mut self, config: SimConfig) {
        self.visit_left = self.visit_left.min(config.visits.interval.max);
        self.config = config;
    }

    pub fn monitors(&self) -> &[MonitorArea] {
        &self.monitors
    }

    pub fn surfaces(&self) -> &[Surface] {
        &self.surfaces
    }

    pub fn pets(&self) -> &[Pet] {
        &self.pets
    }

    pub fn family(&self) -> &[FamilyMember] {
        &self.family
    }

    /// 파일 저장이 끝난 목록으로 교체한다. 기억에서 지운 식구는 화면에 남되 이름 없는 손님으로 바뀐다.
    pub fn set_family(&mut self, family: Vec<FamilyMember>) {
        for pet in &mut self.pets
        {
            if pet.family_id.is_some_and(|id| !family.iter().any(|member| member.id == id))
            {
                pet.family_id = None;
            }
        }
        self.family = family;
    }

    pub fn pet_name(&self, id: u64) -> Option<&str> {
        let family_id = self.pets.iter().find(|pet| pet.id == id)?.family_id?;
        self.family.iter().find(|member| member.id == family_id).map(|member| member.name.as_str())
    }

    /// 화면의 펫에 이름을 붙일 때 쓸 목록을 만든다. 호출자는 저장 성공 뒤 bind_family로 반영한다.
    pub fn named_family(&self, id: u64, name: &str) -> Result<(Vec<FamilyMember>, u64), String> {
        let name = checked_name(name)?;
        let pet = self.pets.iter().find(|pet| pet.id == id).ok_or("펫이 이미 돌아갔다.")?;
        let mut family = self.family.clone();
        if let Some(family_id) = pet.family_id
        {
            let member = family.iter_mut().find(|member| member.id == family_id).ok_or("식구를 찾지 못했다.")?;
            member.name = name;
            return Ok((family, family_id));
        }
        // JS의 정수 정밀도 안에서 무작위 ID를 쓴다. 지운 식구의 오래 열린 입력창이 새 식구를 바꾸지 않게 한다.
        let mut family_id = rand::thread_rng().gen_range(1..FAMILY_ID_LIMIT);
        while family.iter().any(|member| member.id == family_id)
        {
            family_id = rand::thread_rng().gen_range(1..FAMILY_ID_LIMIT);
        }
        family.push(FamilyMember { id: family_id, name, species: pet.species, coat: pet.coat });
        Ok((family, family_id))
    }

    pub fn bind_family(&mut self, id: u64, family_id: u64, family: Vec<FamilyMember>) {
        self.set_family(family);
        if let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id)
        {
            pet.family_id = Some(family_id);
        }
    }

    /// 식구가 화면에 없는지 본다. 떠나는 중이어도 화면 밖으로 빠지기 전에는 있는 것으로 보아 같은 식구를 둘 데려오지 않는다.
    fn is_away(&self, member: &FamilyMember) -> bool {
        !self.pets.iter().any(|pet| pet.family_id == Some(member.id))
    }

    /// 앱을 켤 때와 저절로 놀러 올 때 올 펫을 고른다. 화면에 없는 식구 중 visiting_species에 드는 식구가 있으면
    /// family_chance 확률로 그중 하나가 오고, 나머지는 visiting_species에서 고른 새 손님이다.
    /// 식구가 늘어도 새 손님이 끊기지 않도록 항상 확률로 섞는다. 화면에 없는 식구가 없으면 난수를 쓰지 않는다.
    fn visitor(&mut self) -> (Species, Option<FamilyMember>) {
        let candidates: Vec<FamilyMember> = self.family.iter().filter(|member| self.visits_species(member.species) && self.is_away(member)).cloned().collect();
        if !candidates.is_empty() && self.rng.gen_bool(self.config.visits.family_chance.clamp(0.0, 1.0))
        {
            let member = candidates[self.rng.gen_range(0..candidates.len())].clone();
            return (member.species, Some(member));
        }
        (self.visiting_species(), None)
    }

    fn restore_member(pet: &mut Pet, member: Option<FamilyMember>) {
        if let Some(member) = member
        {
            pet.family_id = Some(member.id);
            pet.coat = member.coat;
        }
    }

    /// 무리가 비어 있으면 처음 개체들을 데려온다. 첫 펫은 바로, 나머지는 founder_interval 간격으로 한 마리씩 화면 옆이나 위에서 들어온다.
    /// 간격이 0이면 한꺼번에 나타나야 하므로 들어오지 않고 화면 아래쪽 발판 위에서 떨어진다(같은 끝에서 겹쳐 들어오지 않게).
    pub fn populate_if_empty(&mut self) {
        if !self.pets.is_empty() || self.founders_waiting > 0
        {
            return;
        }
        if self.config.founder_interval.max <= 0.0
        {
            for _ in 0..self.config.initial_population
            {
                let (species, member) = self.visitor();
                self.spawn_adopted(species, member);
            }
            return;
        }
        self.founders_waiting = self.config.initial_population;
        self.founder_left = 0.0;
        self.update_founders(0.0);
    }

    /// 처음 데려올 펫 중 남은 펫을 간격마다 한 마리씩 데려온다.
    /// 들어올 자리가 없으면(모니터를 모름, 자리가 다 막힘) 다음 틱에 다시 해 본다.
    fn update_founders(&mut self, dt: f64) {
        self.founder_left -= dt;
        while self.founders_waiting > 0 && self.founder_left <= 0.0
        {
            let Some(id) = self.arrive() else {
                break;
            };
            log::info!("처음 펫 {}가 들어온다.", id);
            self.founders_waiting -= 1;
            self.founder_left = self.config.founder_interval.sample(&mut self.rng);
        }
    }

    /// species 새 손님을 데려온다(털옷은 그 종의 후보 중 무작위). 식구는 call_member로 이름을 골라 부른다.
    /// 임의 모니터의 화면 아래쪽에 나타나 떨어진다. 데려온 펫의 실행 중 ID를 반환한다.
    pub fn adopt(&mut self, species: Species) -> Option<u64> {
        self.spawn_adopted(species, None)
    }

    /// 화면에 없는 식구를 불러온다. 데려오기와 같이 화면 아래쪽에 나타나 떨어진다.
    /// 없는 식구이거나 이미 화면에 있으면(떠나는 중 포함) None이다.
    pub fn call_member(&mut self, family_id: u64) -> Option<u64> {
        let member = self.family.iter().find(|member| member.id == family_id).filter(|member| self.is_away(member))?.clone();
        self.spawn_adopted(member.species, Some(member))
    }

    fn spawn_adopted(&mut self, species: Species, member: Option<FamilyMember>) -> Option<u64> {
        let id = self.take_id();
        let mut pet = lifecycle_service::spawn_founder(id, species, &self.monitors, &self.surfaces, &self.config, &mut self.rng)?;
        Self::restore_member(&mut pet, member);
        self.pets.push(pet);
        note(&mut self.events, PetEvent::Arrived(id));
        Some(id)
    }

    /// 펫이 화면 옆이나 위에서 들어오게 한다(앱을 켤 때, 저절로 놀러 올 때). 데려온 펫의 ID를 반환한다.
    /// 등장 방법은 갈래(바닥으로 걷기, 창 윗변으로 걷기, 뛰어 들어오기, Dock 뒤에서 솟기, 위에서 떨어지기)마다 같은 확률로 고르고,
    /// 다른 펫과 겹치는 자리는 뺀다. 들어올 자리가 없으면 None이다.
    fn arrive(&mut self) -> Option<u64> {
        // 종마다 몸 크기가 달라 들어올 자리도 다르므로 올 펫(식구나 새 손님)을 먼저 고른다.
        let (species, member) = self.visitor();
        let entrances: Vec<_> = lifecycle_service::entrances(&self.monitors, &self.surfaces, species, &self.config, &mut self.rng)
            .into_iter()
            .filter(|entrance| lifecycle_service::is_clear(entrance, species, &self.pets, &self.config))
            .collect();
        let entrance = lifecycle_service::pick_entrance(&entrances, &mut self.rng)?;
        let id = self.take_id();
        let mut pet = lifecycle_service::spawn_entering(id, species, entrance, &self.config, &mut self.rng);
        Self::restore_member(&mut pet, member);
        log::info!("{} {}의 등장: {}", species.name(), id, entrance.kind().label());
        self.pets.push(pet);
        note(&mut self.events, PetEvent::Arrived(id));
        Some(id)
    }

    /// 앱을 켤 때와 저절로 놀러 올 때 올 수 있는 종. visiting_species가 비어 있으면 모든 종이다.
    fn visiting_pool(&self) -> &[Species] {
        if self.config.visiting_species.is_empty()
        {
            &Species::ALL
        }
        else
        {
            &self.config.visiting_species
        }
    }

    fn visits_species(&self, species: Species) -> bool {
        self.visiting_pool().contains(&species)
    }

    /// 새 손님의 종을 visiting_pool에서 같은 확률로 고른다. 후보가 하나면 난수를 쓰지 않는다.
    fn visiting_species(&mut self) -> Species {
        let count = self.visiting_pool().len();
        if count == 1
        {
            return self.visiting_pool()[0];
        }
        let index = self.rng.gen_range(0..count);
        self.visiting_pool()[index]
    }

    /// 떠나는 중인 펫을 뺀 수. 걸어 들어오는 중인 펫은 센다.
    pub fn present_count(&self) -> usize {
        self.pets.iter().filter(|pet| !pet.departing).count()
    }

    /// 트레이가 고를 수 있는 펫 목록. 이름이 같거나 이름이 없으면 실행 중 번호로 구분한다.
    pub fn menu_pets(&self) -> Vec<(u64, String)> {
        self.pets.iter().filter(|pet| !pet.departing).map(|pet| {
            let label = match self.pet_name(pet.id)
            {
                Some(name) =>
                {
                    let duplicate = self.pets.iter().filter(|other| !other.departing && self.pet_name(other.id) == Some(name)).count() > 1;
                    if duplicate
                    {
                        format!("{} · {} #{}", name, pet.species.name(), pet.id)
                    }
                    else
                    {
                        format!("{} · {}", name, pet.species.name())
                    }
                }
                None => format!("이름 없는 {} #{}", pet.species.name(), pet.id),
            };
            (pet.id, label)
        }).collect()
    }

    /// 트레이 데려오기에 보일 식구 목록. 식구 ID, 문구, 지금 부를 수 있는지(화면에 없는지)를 이름 지은 순서대로 준다.
    pub fn menu_family(&self) -> Vec<(u64, String, bool)> {
        self.family.iter().map(|member| (member.id, format!("{} · {}", member.name, member.species.name()), self.is_away(member))).collect()
    }

    /// 펫을 돌려보낸다. 하던 동작을 마치고 가까운 화면 끝으로 달려 나간다.
    /// 마지막 한 마리이거나, 없거나, 이미 떠나는 중이면 false를 반환한다.
    pub fn send_away(&mut self, id: u64) -> bool {
        if self.present_count() <= 1 || !self.pets.iter().any(|pet| pet.id == id && !pet.departing)
        {
            return false;
        }
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        if let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id)
        {
            pet.departing = true;
            pet.plan = None;
            note(&mut self.events, PetEvent::Departing(id));
            // 잡혀 있었으면 놓는다. 떨어져 착지한 뒤 달려 나간다.
            if pet.is_held()
            {
                pet.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
            }
        }
        true
    }

    /// 커서 아래에 있는 펫. 오른쪽 클릭한 펫을 찾을 때 쓴다.
    pub fn pet_under_cursor(&self) -> Option<u64> {
        self.cursor.and_then(|(x, y)| self.pet_at(x, y))
    }

    /// 발판 목록을 교체한다.
    pub fn set_surfaces(&mut self, surfaces: Vec<Surface>) {
        self.surfaces = surfaces;
    }

    /// 모니터 구성을 교체한다. matches는 지금 구성의 화면마다 짝이 된 새 화면의 자리(monitors 안의 순서)다(world의 layout_service).
    /// 펫은 있던 화면과 함께 옮기고, 화면이 사라진 펫은 남은 화면 위쪽에서 다시 떨어뜨린다. 자리가 바뀐 펫의 공동 행동은 끝낸다.
    /// 발판은 아직 옛 구성의 것이다. 호출자가 새 구성으로 만든 발판을 이어서 넣어야 한다.
    pub fn set_monitors(&mut self, monitors: Vec<MonitorArea>, matches: &[Option<usize>]) {
        let Colony { config, monitors: current, pets, rng, social, .. } = self;
        let moved: Vec<u64> = pets.iter_mut().filter_map(|pet| relocation_service::relocate(pet, current, &monitors, matches, config, rng).then_some(pet.id)).collect();
        for id in moved
        {
            social.interrupt(id, pets, config, rng);
        }
        *current = monitors;
    }

    /// 커서 위치를 알린다. 커서를 모르거나 버튼을 누르고 있으면(펫을 들었거나 다른 것을 끄는 중) None이다.
    pub fn set_cursor(&mut self, cursor: Option<(f64, f64)>) {
        let moved = match (self.cursor, cursor)
        {
            (Some((x0, y0)), Some((x1, y1))) => (x1 - x0).hypot(y1 - y0) > CURSOR_STILL_DISTANCE,
            (None, None) => false,
            _ => true,
        };
        if moved
        {
            self.cursor_still = 0.0;
        }
        self.cursor = cursor;
    }

    /// 모든 개체를 dt초만큼 진행한다.
    pub fn tick(&mut self, dt: f64) {
        self.update_founders(dt);
        self.update_visits(dt);
        self.update_departures();
        self.update_petting(dt);
        self.update_curiosity(dt);
        self.update_speech(dt);
        let Colony { config, monitors, surfaces, pets, rng, social, events, .. } = self;
        social.prepare(pets, surfaces, config, dt, rng);
        let reservations = social.reservations(pets, config);
        let mut peers = pets.clone();
        for (index, pet) in pets.iter_mut().enumerate()
        {
            let context = MovementContext { peers: &peers, reservations: &reservations, managed: social.manages(pet.id), target_x: social.target_x(pet.id, &peers, config) };
            let line = pet.speech.as_ref().map(|speech| speech.text.clone());
            let napping = pet.plan.is_none() && matches!(pet.behavior, Behavior::Lounge(Lounge::Doze | Lounge::Sleep));
            physics_service::step_in_colony(pet, surfaces, monitors, config, dt, rng, &context);
            // 이번 틱에 계획의 단계를 시작하며 새로 한 말과, 계획 없이 쉬다가 스스로 깬 것을 밖에 알린다.
            if let Some(speech) = pet.speech.as_ref().filter(|speech| !line.as_ref().is_some_and(|line| Arc::ptr_eq(line, &speech.text)))
            {
                note(events, PetEvent::Spoke { id: pet.id, text: speech.text.clone() });
            }
            if napping && matches!(pet.behavior, Behavior::Outro(Outro::Lounge(_)))
            {
                note(events, PetEvent::Woke(pet.id));
            }
            peers[index] = pet.clone();
        }
        pets.retain(|pet| {
            let gone = lifecycle_service::has_left(pet, monitors, config);
            if gone
            {
                log::info!("펫 {}가 화면 밖으로 나가 무리에서 빠졌다.", pet.id);
            }
            !gone
        });
    }

    /// 간격마다 한 마리가 놀러 오거나 돌아간다. 최대보다 적으면 올 수 있고, 최소보다 많으면 갈 수 있다. 둘 다 되면 반반이다.
    /// 돌아갈 만한 펫(발판 위에서 서 있거나 걷거나 잔동작 중)이 없으면 이번에는 오지도 가지도 않는다.
    fn update_visits(&mut self, dt: f64) {
        self.visit_left -= dt;
        if self.visit_left > 0.0
        {
            return;
        }
        self.visit_left = self.config.visits.interval.sample(&mut self.rng);
        let present = self.present_count();
        let candidate = self.leave_candidate();
        let can_arrive = present < self.config.visits.max_population;
        let can_leave = present > self.config.visits.min_population.max(1) && candidate.is_some();
        let arrive = match (can_arrive, can_leave)
        {
            (true, true) => self.rng.gen_bool(0.5),
            (true, false) => true,
            (false, true) => false,
            (false, false) => return,
        };
        if arrive
        {
            if let Some(id) = self.arrive()
            {
                log::info!("펫 {}가 놀러 왔다. 지금 {}마리", id, present + 1);
            }
        }
        else if let Some(id) = candidate.filter(|id| self.send_away(*id))
        {
            log::info!("펫 {}가 돌아간다. 남는 펫 {}마리", id, present - 1);
        }
    }

    /// 저절로 돌아갈 펫을 무작위로 고른다. 사람이 만지고 있거나 쉬는 중인 펫은 고르지 않는다.
    fn leave_candidate(&mut self) -> Option<u64> {
        let candidates: Vec<u64> = self.pets.iter().filter(|pet| !pet.departing && pet.is_grounded() && matches!(pet.behavior, Behavior::Idle | Behavior::Walk | Behavior::Run | Behavior::Fidget(_))).map(|pet| pet.id).collect();
        if candidates.is_empty()
        {
            return None;
        }
        Some(candidates[self.rng.gen_range(0..candidates.len())])
    }

    /// 돌려보내기로 한 펫이 하던 동작을 마치면 가까운 화면 끝으로 달려 나가게 한다.
    /// 앉거나 누워 있으면 먼저 일어나고, 일어나기·착지·웅크리기 중이거나 공중에 있거나 잡혀 있으면 끝나기를 기다린다.
    fn update_departures(&mut self) {
        let Colony { config, monitors, pets, .. } = self;
        for pet in pets.iter_mut().filter(|pet| pet.departing && pet.is_grounded())
        {
            match pet.behavior
            {
                Behavior::Leave { .. } | Behavior::Outro(_) | Behavior::Land | Behavior::Crouch(_) => {}
                Behavior::Lounge(_) => behavior_service::get_up(pet, config),
                _ =>
                {
                    let facing = lifecycle_service::exit_facing(pet, monitors, config);
                    behavior_service::leave(pet, facing);
                }
            }
        }
    }

    /// 사람이 쓰고 있는 커서의 위치. cursor_patience 동안 움직이지 않았으면(커서를 세워 두고 다른 일을 하는 중) None이다.
    fn attentive_cursor(&self) -> Option<(f64, f64)> {
        self.cursor.filter(|_| self.cursor_still < self.config.cursor_patience)
    }

    /// 커서가 발판 위 펫의 머리 위를 왔다 갔다 하면 그 펫을 쓰다듬는다. 판정은 StrokeTracker가 한다.
    fn update_petting(&mut self, dt: f64) {
        self.cursor_still += dt;
        let target = self.cursor.and_then(|(x, y)| self.grounded_head_at(x, y).map(|id| (id, x, y)));
        let Some(id) = self.strokes.update(target, dt, &self.config) else {
            return;
        };
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        if let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id)
        {
            pet.plan = None;
            behavior_service::stroke(pet, &self.config);
            note(&mut self.events, PetEvent::Petted(id));
        }
    }

    /// 커서가 발판 위의 펫 가까이(sniff_distance, 몸 위 포함) 오면 펫이 커서 쪽을 보고 킁킁거린다.
    fn update_curiosity(&mut self, dt: f64) {
        let cursor = self.attentive_cursor();
        let Colony { config, pets, social, rng, .. } = self;
        for pet in pets.iter_mut()
        {
            pet.curiosity_cooldown = (pet.curiosity_cooldown - dt).max(0.0);
        }
        let Some((x, y)) = cursor else {
            return;
        };
        let targets: Vec<_> = pets.iter().filter(|pet| !pet.departing && pet.is_grounded() && pet.curiosity_cooldown <= 0.0 && matches!(pet.behavior, Behavior::Idle | Behavior::Walk)).filter_map(|pet| {
            let center_y = pet.y - pet.species.body_height(config) / 2.0;
            ((x - pet.x).hypot(y - center_y) <= config.sniff_distance).then_some(pet.id)
        }).collect();
        for id in targets
        {
            social.interrupt(id, pets, config, rng);
            if let Some(pet) = pets.iter_mut().find(|pet| pet.id == id)
            {
                behavior_service::sniff_at(pet, x, config);
            }
        }
    }

    /// (x, y)에 머리(귀 포함)가 있는 발판 위의 펫 중 맨 위에 그려지는 개체의 ID를 반환한다. 드나드는 펫은 빼고 찾는다.
    fn grounded_head_at(&self, x: f64, y: f64) -> Option<u64> {
        self.pets.iter().rev().find(|pet| !pet.is_passing() && pet.is_grounded() && lifecycle_service::head_rect(pet, &self.config).contains(x, y)).map(|pet| pet.id)
    }

    /// (x, y)를 덮고 있는 펫 중 맨 위에 그려지는 개체의 ID를 반환한다. 목록의 뒤쪽 개체가 위에 그려진다.
    /// 드나드는 펫(떠나는 중, 걸어 들어오는 중)은 잡거나 누를 수 없어 빼고 찾는다. 그 위의 클릭은 아래 창으로 간다.
    pub fn pet_at(&self, x: f64, y: f64) -> Option<u64> {
        self.pets.iter().rev().find(|pet| !pet.is_passing() && lifecycle_service::body_rect(pet, &self.config).contains(x, y)).map(|pet| pet.id)
    }

    /// 잡혀 있는 펫이 있는지 확인한다.
    pub fn is_holding(&self) -> bool {
        self.pets.iter().any(Pet::is_held)
    }

    /// 펫을 커서 위치 (x, y)에서 잡는다. 잡힌 펫은 맨 위에 그려지도록 목록 끝으로 옮긴다. 펫이 없으면 false를 반환한다.
    pub fn grab(&mut self, id: u64, x: f64, y: f64) -> bool {
        let Some(index) = self.pets.iter().position(|pet| pet.id == id) else {
            return false;
        };
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        let mut pet = self.pets.remove(index);
        pet.footing = Footing::Held { dx: pet.x - x, dy: pet.y - y };
        pet.behavior = Behavior::Idle;
        pet.plan = None;
        self.pets.push(pet);
        true
    }

    /// 발판 위의 펫을 찌른다(클릭). 펫이 없거나 공중에 있으면 false를 반환한다.
    pub fn poke(&mut self, id: u64) -> bool {
        if !self.pets.iter().any(|pet| pet.id == id && pet.is_grounded())
        {
            return false;
        }
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id && pet.is_grounded()) else {
            return false;
        };
        pet.plan = None;
        behavior_service::poke(pet, &self.config);
        note(&mut self.events, PetEvent::Poked(id));
        true
    }

    /// 펫이 말을 한다. seconds 동안 머리 위 말풍선으로 보이고, 하던 말이 있으면 바꾼다.
    /// 펫이 없거나 떠나는 중이면 false를 반환한다.
    pub fn say(&mut self, id: u64, text: &str, seconds: f64) -> bool {
        let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id && !pet.departing) else {
            return false;
        };
        pet.speech = Some(Speech { text: Arc::from(text), left: seconds });
        true
    }

    /// 말을 걸어온 사용자를 seconds 동안 기다리게 한다. 다른 펫과 하던 공동 행동은 끝내고, 받아 둔 계획은 버린다.
    /// 펫이 없거나 화면을 드나드는 중이면 false를 반환한다. 들려 있거나 공중에 있으면 내려선 뒤부터 기다린다.
    pub fn attend(&mut self, id: u64, seconds: f64) -> bool {
        if !self.pets.iter().any(|pet| pet.id == id && !pet.is_passing())
        {
            return false;
        }
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id) else {
            return false;
        };
        pet.plan = None;
        if pet.is_grounded()
        {
            behavior_service::attend(pet, seconds, &self.config);
        }
        else
        {
            pet.attention_left = seconds;
        }
        true
    }

    /// 발판 위의 펫에게 몸짓을 시킨다. 시작했으면 true를 반환한다.
    /// 펫이 없거나, 공중에 있거나, 화면을 드나드는 중이거나, 그 종에 그림이 없거나, 끝까지 가야 하는 동작 중이면 false다.
    pub fn gesture(&mut self, id: u64, gesture: Gesture) -> bool {
        if !self.pets.iter().any(|pet| pet.id == id && pet.is_grounded() && !pet.is_passing())
        {
            return false;
        }
        self.social.interrupt(id, &mut self.pets, &self.config, &mut self.rng);
        let Colony { config, pets, rng, .. } = self;
        let Some(pet) = pets.iter_mut().find(|pet| pet.id == id && pet.is_grounded()) else {
            return false;
        };
        behavior_service::gesture(pet, gesture, config, rng)
    }

    /// 말풍선이 남아 있을 시간을 줄이고, 다 된 말은 지운다.
    fn update_speech(&mut self, dt: f64) {
        for pet in self.pets.iter_mut()
        {
            if let Some(speech) = pet.speech.as_mut()
            {
                speech.left -= dt;
                if speech.left <= 0.0
                {
                    pet.speech = None;
                }
            }
        }
    }

    /// 잡혀 있는 펫을 커서 위치 (x, y)로 옮긴다. 잡은 지점과 발 사이의 거리는 유지한다.
    pub fn move_held(&mut self, x: f64, y: f64) {
        for pet in self.pets.iter_mut()
        {
            if let Footing::Held { dx, dy } = pet.footing
            {
                pet.x = x + dx;
                pet.y = y + dy;
            }
        }
    }

    /// 잡혀 있는 펫을 놓는다. 놓인 자리에서 수직으로 떨어진다. 놓은 펫의 ID 목록을 반환한다.
    pub fn release_held(&mut self) -> Vec<u64> {
        let mut released = Vec::new();
        for pet in self.pets.iter_mut().filter(|pet| pet.is_held())
        {
            pet.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
            released.push(pet.id);
            note(&mut self.events, PetEvent::Dropped(pet.id));
        }
        released
    }

    /// 밖에 알릴 일들을 가져간다. 가져간 일은 다시 주지 않는다.
    pub fn take_events(&mut self) -> Vec<PetEvent> {
        std::mem::take(&mut self.events)
    }

    /// 커서가 마지막으로 움직인 뒤 지난 시간(초). 사용자가 자리에 있는지 가늠하는 데 쓴다.
    pub fn cursor_idle(&self) -> f64 {
        self.cursor_still
    }

    /// 펫마다 짜 준 행동 계획을 받는다. 전에 받은 계획은 모두 버린다. 계획을 받은 펫의 수를 반환한다.
    /// 펫은 하던 행동이 끝날 때마다 계획의 다음 단계를 하고, 단계가 떨어지면 다시 무작위로 고른다.
    /// 서 있거나 걷던 펫은 계획을 바로 시작한다. 없는 펫과 떠나는 펫의 계획은 버린다.
    /// 사용자가 쓰다듬거나, 누르거나, 들어 올리거나, 말을 걸면 그 펫의 남은 계획은 버려진다.
    pub fn direct(&mut self, plans: Vec<(u64, Vec<PlanStep>)>) -> usize {
        self.clear_plans();
        let mut accepted = 0;
        for (id, steps) in plans
        {
            // 공동 행동 중인 펫은 건드리지 않는다. 공동 행동이 끝나면 계획을 시작한다.
            let managed = self.social.manages(id);
            let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id && !pet.departing) else {
                continue;
            };
            let Some(plan) = Plan::new(steps) else {
                continue;
            };
            pet.plan = Some(plan);
            accepted += 1;
            if !managed && pet.is_grounded()
            {
                let line = pet.speech.as_ref().map(|speech| speech.text.clone());
                behavior_service::take_up(pet, &self.config);
                // 쉬던 자세를 이어 가는 첫 단계에 말이 있으면 여기서 바로 한다. 틱 안에서 시작한 말과 똑같이 밖에 알린다.
                if let Some(speech) = pet.speech.as_ref().filter(|speech| !line.as_ref().is_some_and(|line| Arc::ptr_eq(line, &speech.text)))
                {
                    note(&mut self.events, PetEvent::Spoke { id, text: speech.text.clone() });
                }
            }
        }
        accepted
    }

    /// 모든 펫의 남은 계획을 버린다. 펫은 하던 행동을 마친 뒤 다시 무작위로 고른다.
    pub fn clear_plans(&mut self) {
        for pet in self.pets.iter_mut()
        {
            pet.plan = None;
        }
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::config::{SecondsRange, VisitConfig};
    use crate::pet::model::pet::{Facing, Fidget, Heading};
    use crate::utils::geometry::Rect;
    use crate::world::model::config::WorldConfig;
    use crate::world::model::dto::SurfaceKey;
    use crate::world::service::{layout_service, surface_service};

    fn monitors() -> Vec<MonitorArea> {
        vec![MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0), scale: 1.0 }]
    }

    fn colony(population: usize) -> Colony {
        let config = SimConfig { initial_population: population, founder_interval: SecondsRange { min: 0.0, max: 0.0 }, visiting_species: vec![Species::Rabbit], ..SimConfig::default() };
        let mut colony = Colony::new(config, monitors(), 42);
        let config = WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() };
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors(), None, &config));
        colony
    }

    fn name(colony: &mut Colony, id: u64, name: &str) -> u64 {
        let (family, family_id) = colony.named_family(id, name).unwrap();
        colony.bind_family(id, family_id, family);
        family_id
    }

    /// 펫 한 마리가 바닥에 내려선 무리와 그 펫의 ID.
    fn landed(population: usize) -> (Colony, u64) {
        let mut colony = colony(population);
        colony.populate_if_empty();
        for _ in 0..600
        {
            colony.tick(1.0 / 60.0);
        }
        let id = colony.pets.iter().find(|pet| pet.is_grounded()).map(|pet| pet.id).unwrap();
        (colony, id)
    }

    #[test]
    fn a_spoken_line_stays_for_its_time_and_a_new_line_replaces_it() {
        let (mut colony, id) = landed(1);
        assert!(colony.say(id, "안녕", 1.0));
        colony.tick(0.5);
        assert_eq!(pet(&colony, id).speech.as_ref().map(|speech| &*speech.text), Some("안녕"));
        assert!(colony.say(id, "배고파", 0.75));
        colony.tick(0.5);
        assert_eq!(pet(&colony, id).speech.as_ref().map(|speech| &*speech.text), Some("배고파"));
        colony.tick(0.5);
        assert_eq!(pet(&colony, id).speech, None);
        assert!(!colony.say(id + 100, "없는 펫", 1.0));
    }

    #[test]
    fn a_pet_waits_for_the_user_and_then_does_the_gesture_it_was_asked_for() {
        let (mut colony, id) = landed(1);
        assert!(colony.attend(id, 30.0));
        for _ in 0..(20 * 60)
        {
            colony.tick(1.0 / 60.0);
        }
        // 기다리는 동안에는 돌아다니지 않는다(커서가 없어 킁킁거리지도 않는다).
        assert!(matches!(pet(&colony, id).behavior, Behavior::Idle | Behavior::Fidget(_) | Behavior::Land), "{:?}", pet(&colony, id).behavior);
        while pet(&colony, id).behavior != Behavior::Idle
        {
            colony.tick(1.0 / 60.0);
        }
        assert!(colony.gesture(id, Gesture::Lounge(Lounge::Doze)));
        assert_eq!(pet(&colony, id).behavior, Behavior::Lounge(Lounge::Doze));
        assert_eq!(pet(&colony, id).attention_left, 0.0);
        // 앉아 조는 중에는 다른 몸짓을 시작하지 않는다.
        assert!(!colony.gesture(id, Gesture::Walk));
        assert!(!colony.gesture(id + 100, Gesture::Walk));
        assert!(!colony.attend(id + 100, 1.0));
    }

    fn planned(gesture: Option<Gesture>, seconds: f64) -> PlanStep {
        PlanStep { gesture, seconds, heading: Heading::Keep, line: None }
    }

    #[test]
    fn a_plan_is_carried_out_step_by_step_and_its_line_is_reported() {
        let (mut colony, id) = standing_pet();
        colony.take_events();
        let line = Speech { text: "킁킁".into(), left: 5.0 };
        let steps = vec![PlanStep { line: Some(line.clone()), ..planned(Some(Gesture::Fidget(Fidget::Sniff)), 0.0) }, planned(None, 2.0)];
        // 없는 펫의 계획과 단계가 없는 계획은 버린다.
        assert_eq!(colony.direct(vec![(id, steps), (id + 100, vec![planned(None, 1.0)]), (id, Vec::new())]), 1);
        // 서 있던 펫은 다음 틱에 첫 단계를 시작하면서 단계에 든 말을 한다.
        colony.tick(DT);
        assert_eq!(pet(&colony, id).behavior, Behavior::Fidget(Fidget::Sniff));
        assert_eq!(pet(&colony, id).speech.map(|speech| speech.text), Some(line.text.clone()));
        assert_eq!(colony.take_events(), [PetEvent::Spoke { id, text: line.text }]);
        for _ in 0..(colony.config.fidget_seconds / DT).round() as usize + 1
        {
            colony.tick(DT);
        }
        assert_eq!((pet(&colony, id).behavior, pet(&colony, id).plan), (Behavior::Idle, None));
        // 말풍선이 떠 있는 동안 같은 말을 다시 알리지 않는다.
        assert!(colony.take_events().is_empty());
    }

    #[test]
    fn touching_a_pet_drops_the_rest_of_its_plan_and_is_reported() {
        let steps = || vec![planned(None, 20.0), planned(Some(Gesture::Fidget(Fidget::Look)), 0.0)];
        let (mut colony, id) = standing_pet();
        colony.take_events();
        colony.direct(vec![(id, steps())]);
        assert!(colony.poke(id));
        assert_eq!((pet(&colony, id).plan, colony.take_events()), (None, vec![PetEvent::Poked(id)]));

        // 들어 올리면 계획을 버리고, 내려놓았을 때 알린다.
        colony.direct(vec![(id, steps())]);
        let held = pet(&colony, id);
        assert!(colony.grab(id, held.x, held.y - 10.0));
        assert_eq!(pet(&colony, id).plan, None);
        assert!(colony.take_events().is_empty());
        colony.release_held();
        assert_eq!(colony.take_events(), [PetEvent::Dropped(id)]);

        // 말을 걸어도 계획을 버린다. 대화는 따로 기억되므로 알리지 않는다.
        colony.direct(vec![(id, steps())]);
        assert!(colony.attend(id, 10.0));
        assert_eq!(pet(&colony, id).plan, None);
        assert!(colony.take_events().is_empty());
    }

    #[test]
    fn stroking_a_pet_drops_its_plan_and_is_reported_once() {
        let (mut colony, id) = standing_pet();
        colony.take_events();
        colony.direct(vec![(id, vec![planned(None, 20.0), planned(None, 20.0)])]);
        colony.tick(DT);
        let head = head_center(&colony, id);
        stroke_at(&mut colony, head, 2.0);
        assert_eq!((pet(&colony, id).behavior, pet(&colony, id).plan), (Behavior::Petted, None));
        assert_eq!(colony.take_events(), [PetEvent::Petted(id)]);
    }

    #[test]
    fn arrivals_and_departures_are_reported_and_a_leaving_pet_takes_no_plan() {
        let mut colony = colony(2);
        colony.populate_if_empty();
        let ids: Vec<u64> = colony.pets().iter().map(|pet| pet.id).collect();
        assert_eq!(colony.take_events(), [PetEvent::Arrived(ids[0]), PetEvent::Arrived(ids[1])]);
        assert_eq!(colony.direct(vec![(ids[0], vec![planned(None, 5.0)])]), 1);
        assert!(colony.send_away(ids[0]));
        assert_eq!((pet(&colony, ids[0]).plan, colony.take_events()), (None, vec![PetEvent::Departing(ids[0])]));
        assert_eq!(colony.direct(vec![(ids[0], vec![planned(None, 5.0)])]), 0);
    }

    #[test]
    fn a_new_plan_replaces_every_old_one() {
        let mut colony = landed_colony();
        let ids: Vec<u64> = colony.pets().iter().map(|pet| pet.id).collect();
        assert_eq!(colony.direct(vec![(ids[0], vec![planned(None, 5.0)]), (ids[1], vec![planned(None, 5.0)])]), 2);
        assert_eq!(colony.direct(vec![(ids[1], vec![planned(None, 9.0), planned(None, 9.0)])]), 1);
        assert_eq!(pet(&colony, ids[0]).plan, None);
        assert_eq!(pet(&colony, ids[1]).plan.map(|plan| plan.remaining()), Some(2));
        colony.clear_plans();
        assert!(colony.pets().iter().all(|pet| pet.plan.is_none()));
    }

    #[test]
    fn a_resting_pet_keeps_resting_when_the_plan_starts_with_the_same_rest_and_its_line_is_reported() {
        let (mut colony, id) = standing_pet();
        colony.take_events();
        colony.pets[0].behavior = Behavior::Lounge(Lounge::Sleep);
        colony.pets[0].behavior_left = 1.0;
        let line = Speech { text: "쿨…".into(), left: 4.0 };
        colony.direct(vec![(id, vec![PlanStep { line: Some(line.clone()), ..planned(Some(Gesture::Lounge(Lounge::Sleep)), 60.0) }, planned(None, 3.0)])]);
        assert_eq!((pet(&colony, id).behavior, pet(&colony, id).behavior_left), (Behavior::Lounge(Lounge::Sleep), 60.0));
        assert_eq!(colony.take_events(), [PetEvent::Spoke { id, text: line.text }]);
        // 계획을 이어 가는 중이라, 다음 틱에 같은 말을 또 알리지 않는다.
        colony.tick(DT);
        assert!(colony.take_events().is_empty());
    }

    #[test]
    fn a_pet_that_wakes_on_its_own_is_reported_only_when_it_had_no_plan() {
        let (mut colony, id) = standing_pet();
        colony.take_events();
        let nap = |colony: &mut Colony| {
            colony.pets[0].behavior = Behavior::Lounge(Lounge::Doze);
            colony.pets[0].behavior_left = 2.0 * DT;
            for _ in 0..3
            {
                colony.tick(DT);
            }
            assert_eq!(pet(colony, id).behavior, Behavior::Outro(Outro::Lounge(Lounge::Doze)));
        };
        nap(&mut colony);
        assert_eq!(colony.take_events(), [PetEvent::Woke(id)]);
        // 계획대로 쉬다가 일어난 것은 알리지 않는다. 계획의 다음 단계가 이어진다.
        colony.pets[0].plan = Plan::new(vec![planned(None, 5.0)]);
        nap(&mut colony);
        assert!(colony.take_events().is_empty());
    }

    #[test]
    fn events_nobody_takes_do_not_pile_up() {
        let mut events = Vec::new();
        for id in 0..(EVENT_LIMIT as u64 + 5)
        {
            note(&mut events, PetEvent::Poked(id));
            note(&mut events, PetEvent::Poked(id));
        }
        assert_eq!(events.len(), EVENT_LIMIT);
        assert_eq!((events.first(), events.last()), (Some(&PetEvent::Poked(5)), Some(&PetEvent::Poked(EVENT_LIMIT as u64 + 4))));
    }

    #[test]
    fn only_named_pets_are_remembered_and_renaming_keeps_their_identity() {
        let mut colony = colony(2);
        colony.populate_if_empty();
        let id = colony.pets[0].id;
        assert!(colony.family().is_empty());
        let family_id = name(&mut colony, id, "  솜이 🐇  ");
        assert_eq!(colony.family().len(), 1);
        assert_eq!(colony.pet_name(id), Some("솜이 🐇"));
        assert_eq!(name(&mut colony, id, "모찌"), family_id);
        assert_eq!(colony.family().len(), 1);
        assert_eq!(colony.family()[0].coat, colony.pets[0].coat);
        assert_eq!(colony.pet_name(colony.pets[1].id), None);
        let before = colony.family().to_vec();
        assert!(colony.named_family(id, " ").is_err());
        assert!(colony.named_family(u64::MAX, "누구").is_err());
        assert_eq!(colony.family(), before);
    }

    /// 화면에 없는 식구 count마리를 만든다. 털옷은 첫 펫 것을 쓴다.
    fn away_family(colony: &mut Colony, species: Species, count: u64) {
        let coat = colony.pets[0].coat;
        colony.set_family((1..=count).map(|id| FamilyMember { id, name: format!("식구{}", id), species, coat }).collect());
    }

    #[test]
    fn a_restart_can_bring_family_back_without_increasing_the_population() {
        let mut old = colony(2);
        old.populate_if_empty();
        let id = old.adopt(Species::Maltese).unwrap();
        let family_id = name(&mut old, id, "구름");
        let member = old.family()[0].clone();
        let mut restarted = colony(2);
        restarted.config.visiting_species = Species::ALL.to_vec();
        restarted.config.visits.family_chance = 1.0;
        restarted.set_family(old.family().to_vec());
        restarted.populate_if_empty();
        assert_eq!(restarted.pets.len(), 2);
        assert_eq!(restarted.pets[0].family_id, Some(family_id));
        assert_eq!(restarted.pets[0].species, Species::Maltese);
        assert_eq!(restarted.pets[0].coat, member.coat);
        assert_eq!(restarted.pets[1].family_id, None, "식구는 한 마리라 나머지는 새 손님이다");
    }

    #[test]
    fn automatic_arrivals_restore_family_and_never_duplicate_a_leaving_member() {
        let mut colony = social_colony(&[200.0, 700.0]);
        colony.config.visits.family_chance = 1.0;
        let id = colony.pets[0].id;
        let family_id = name(&mut colony, id, "솜이");
        let member = colony.family()[0].clone();
        assert!(colony.send_away(id));
        assert!(!colony.is_away(&member), "아직 화면에 있어 중복해서 오면 안 된다");
        assert_eq!(colony.call_member(family_id), None);
        colony.pets.retain(|pet| pet.id != id);
        colony.config.visits.max_population = 2;
        colony.config.visits.min_population = 1;
        colony.visit_left = 0.0;
        colony.update_visits(DT);
        let returned = colony.pets.iter().find(|pet| pet.family_id == Some(family_id)).unwrap();
        assert_ne!(returned.id, id);
        assert_eq!(returned.species, member.species);
        assert_eq!(returned.coat, member.coat);
        assert_eq!(colony.pet_name(returned.id), Some("솜이"));
        assert!(!colony.is_away(&member));
    }

    #[test]
    fn staggered_startup_can_bring_family_too() {
        let mut old = colony(1);
        let id = old.adopt(Species::Maltese).unwrap();
        let family_id = name(&mut old, id, "구름");
        let config = SimConfig { initial_population: 1, visits: VisitConfig { family_chance: 1.0, ..VisitConfig::default() }, ..SimConfig::default() };
        let mut restarted = Colony::new(config, monitors(), 42);
        restarted.set_surfaces(old.surfaces.clone());
        restarted.set_family(old.family().to_vec());
        restarted.populate_if_empty();
        assert_eq!(restarted.pets.len(), 1);
        assert_eq!(restarted.pets[0].family_id, Some(family_id));
    }

    /// 식구가 최대 펫 수보다 많아도 화면에 없는 식구만 계속 오지 않고 새 손님이 섞여 온다.
    #[test]
    fn new_guests_keep_coming_when_the_family_outnumbers_the_population() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        away_family(&mut colony, Species::Rabbit, 4);
        let tries = 200;
        let family = (0..tries).filter(|_| colony.visitor().1.is_some()).count();
        assert!(family > tries / 4 && family < tries * 3 / 4, "반반에 가까워야 한다: {}", family);
        colony.config.visits.family_chance = 0.0;
        assert!((0..tries).all(|_| colony.visitor().1.is_none()));
        colony.config.visits.family_chance = 1.0;
        assert!((0..tries).all(|_| colony.visitor().1.is_some()));
    }

    #[test]
    fn family_that_does_not_visit_on_its_own_stays_home_until_called() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        colony.config.visits.family_chance = 1.0;
        away_family(&mut colony, Species::Maltese, 1);
        // colony()는 토끼만 저절로 오게 한다.
        assert_eq!(colony.visitor(), (Species::Rabbit, None));
        let id = colony.call_member(1).unwrap();
        assert_eq!(colony.pet_name(id), Some("식구1"));
    }

    #[test]
    fn the_tray_adopts_a_new_guest_even_when_family_is_away() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        away_family(&mut colony, Species::Rabbit, 2);
        let id = colony.adopt(Species::Rabbit).unwrap();
        assert_eq!(colony.pet_name(id), None);
        assert!(colony.menu_family().iter().all(|(_, _, away)| *away), "새 손님을 데려와도 식구는 그대로 외출 중이다");
    }

    #[test]
    fn calling_a_member_brings_that_member_once() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        away_family(&mut colony, Species::Rabbit, 2);
        assert_eq!(colony.menu_family(), vec![(1, "식구1 · 토끼".to_string(), true), (2, "식구2 · 토끼".to_string(), true)]);
        let id = colony.call_member(2).unwrap();
        let pet = colony.pets.iter().find(|pet| pet.id == id).unwrap();
        assert_eq!((pet.family_id, pet.coat), (Some(2), colony.family()[1].coat));
        assert_eq!(colony.call_member(2), None, "이미 화면에 있으면 또 부르지 않는다");
        assert_eq!(colony.call_member(99), None);
        assert_eq!(colony.menu_family()[1].2, false);
        assert_eq!(colony.menu_family()[0].2, true);
    }

    #[test]
    fn forgetting_a_family_member_leaves_it_on_screen_without_a_name() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        let before = colony.pets[0].clone();
        name(&mut colony, before.id, "솜이");
        colony.set_family(Vec::new());
        assert_eq!(colony.pets[0], before);
        assert_eq!(colony.pet_name(before.id), None);
        assert!(colony.menu_family().is_empty());
    }

    #[test]
    fn tray_labels_update_on_rename_and_departure_even_if_the_count_does_not_change() {
        let mut colony = colony(2);
        colony.populate_if_empty();
        let (first, second) = (colony.pets[0].id, colony.pets[1].id);
        let original = colony.menu_pets();
        name(&mut colony, first, "솜이");
        assert_ne!(original, colony.menu_pets());
        name(&mut colony, second, "솜이");
        let labels = colony.menu_pets();
        assert_ne!(labels[0].1, labels[1].1, "같은 이름도 고를 수 있어야 한다");
        assert!(colony.send_away(first));
        assert_eq!(colony.menu_pets().len(), 1);
        assert_eq!(colony.menu_pets()[0].0, second);
    }

    #[test]
    fn founders_fall_to_the_ground() {
        let mut colony = colony(2);
        colony.populate_if_empty();
        assert_eq!(colony.pets().len(), 2);
        // 바닥 위 몸 높이에서 나타나 0.3초쯤 떨어지고, 착지 후에는 최소 대기 시간 동안 멈춰 있다.
        for _ in 0..66
        {
            colony.tick(1.0 / 60.0);
        }
        assert!(colony.pets().iter().all(|pet| !pet.is_airborne() && pet.y == 725.0));
    }

    #[test]
    fn founders_appear_one_at_a_time() {
        let config = SimConfig { initial_population: 3, ..SimConfig::default() };
        let interval = config.founder_interval;
        let mut colony = Colony::new(config, monitors(), 42);
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors(), None, &WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() }));
        colony.populate_if_empty();
        assert_eq!(colony.pets().len(), 1, "첫 펫만 바로 나타난다");
        let mut count = 1;
        let mut since = 0.0;
        for _ in 0..((2.0 * interval.max + 1.0) / DT) as usize
        {
            colony.tick(DT);
            since += DT;
            let now = colony.pets().len();
            if now != count
            {
                assert_eq!(now, count + 1, "한 마리씩 나타난다");
                assert!(since >= interval.min - DT && since <= interval.max + DT, "간격 {}초", since);
                count = now;
                since = 0.0;
            }
        }
        assert_eq!(count, 3);
        // 이미 펫이 있으면 다시 데려오지 않는다.
        colony.populate_if_empty();
        assert_eq!(colony.pets().len(), 3);
    }

    #[test]
    fn populate_does_nothing_when_pets_exist() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        colony.populate_if_empty();
        assert_eq!(colony.pets().len(), 1);
    }

    #[test]
    fn adopted_pet_joins_and_drops_in() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        let id = colony.adopt(Species::Rabbit).unwrap();
        assert_eq!(colony.pets().len(), 2);
        assert!(pet(&colony, id).is_airborne());
    }

    #[test]
    fn adopting_without_monitors_does_nothing() {
        let mut colony = Colony::new(SimConfig::default(), Vec::new(), 42);
        assert_eq!(colony.adopt(Species::Rabbit), None);
        assert!(colony.pets().is_empty());
    }

    fn screen(index: usize, x: f64, width: f64, height: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, 0.0, width, height), work: Rect::new(x, 25.0, width, height - 100.0), scale: 1.0 }
    }

    fn grounds(monitors: &[MonitorArea]) -> Vec<Surface> {
        surface_service::build_surfaces(&[], monitors, None, &WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() })
    }

    /// 왼쪽 화면(0)과 더 큰 오른쪽 화면(1)의 바닥에 펫이 한 마리씩 서 있는 무리. 펫 ID는 왼쪽, 오른쪽 순서다.
    fn two_screens() -> (Colony, [u64; 2]) {
        let monitors = vec![screen(0, 0.0, 1000.0, 800.0), screen(1, 1000.0, 1600.0, 900.0)];
        let config = SimConfig { initial_population: 2, founder_interval: SecondsRange { min: 0.0, max: 0.0 }, visiting_species: vec![Species::Rabbit], ..SimConfig::default() };
        let mut colony = Colony::new(config, monitors.clone(), 42);
        colony.set_surfaces(grounds(&monitors));
        colony.populate_if_empty();
        colony.tick(1.0 / 60.0);
        for (pet, (x, monitor)) in colony.pets.iter_mut().zip([(400.0, &monitors[0]), (1800.0, &monitors[1])])
        {
            pet.x = x;
            pet.y = monitor.work.bottom();
            pet.footing = Footing::Grounded { surface: SurfaceKey::Ground(monitor.index) };
            pet.behavior = Behavior::Idle;
            pet.behavior_left = 100.0;
        }
        let ids = [colony.pets[0].id, colony.pets[1].id];
        (colony, ids)
    }

    fn change_monitors(colony: &mut Colony, monitors: Vec<MonitorArea>) {
        let matches = layout_service::match_monitors(colony.monitors(), &monitors);
        colony.set_monitors(monitors.clone(), &matches);
        colony.set_surfaces(grounds(&monitors));
    }

    #[test]
    fn unplugging_a_monitor_brings_its_pets_to_the_one_that_remains() {
        let (mut colony, [left, right]) = two_screens();
        let remaining = vec![screen(0, 0.0, 1000.0, 800.0)];
        change_monitors(&mut colony, remaining.clone());
        assert_eq!(colony.monitors(), &remaining[..]);
        // 남은 화면의 펫은 그대로 서 있고, 사라진 화면의 펫은 남은 화면 위쪽에서 떨어진다.
        assert_eq!((pet(&colony, left).x, pet(&colony, left).y), (400.0, 725.0));
        assert!(pet(&colony, left).is_grounded());
        assert!(pet(&colony, right).is_airborne());
        assert_eq!(pet(&colony, right).y, remaining[0].work.top());
        for _ in 0..600
        {
            colony.tick(1.0 / 60.0);
        }
        for pet in colony.pets()
        {
            assert!(pet.is_grounded(), "펫 {} 가 내려서지 못했다", pet.id);
            assert!(remaining[0].bounds.contains(pet.x, pet.y - 1.0), "펫 {} 가 남은 화면 밖에 있다: ({}, {})", pet.id, pet.x, pet.y);
        }
    }

    /// 주 모니터(왼쪽)를 뽑으면 오른쪽 화면이 주 모니터가 되어 좌표 원점이 그 화면으로 옮겨진다.
    #[test]
    fn a_pet_keeps_its_place_on_a_screen_whose_coordinates_shifted() {
        let (mut colony, [_, right]) = two_screens();
        change_monitors(&mut colony, vec![screen(0, 0.0, 1600.0, 900.0)]);
        assert_eq!((pet(&colony, right).x, pet(&colony, right).y), (800.0, 825.0));
        colony.tick(1.0 / 60.0);
        // 떨어지지 않고 새 순서의 바닥에 그대로 서 있다.
        assert_eq!(pet(&colony, right).footing, Footing::Grounded { surface: SurfaceKey::Ground(0) });
        assert_eq!(pet(&colony, right).y, 825.0);
    }

    #[test]
    fn plugging_a_monitor_in_leaves_the_pets_alone() {
        let (mut colony, [left, right]) = two_screens();
        let before = (pet(&colony, left), pet(&colony, right));
        change_monitors(&mut colony, vec![screen(0, 0.0, 1000.0, 800.0), screen(1, 1000.0, 1600.0, 900.0), screen(2, 2600.0, 1000.0, 800.0)]);
        assert_eq!((pet(&colony, left), pet(&colony, right)), before);
        assert_eq!(colony.monitors().len(), 3);
    }

    fn landed_colony() -> Colony {
        let mut colony = colony(2);
        colony.populate_if_empty();
        for _ in 0..66
        {
            colony.tick(1.0 / 60.0);
        }
        colony
    }

    fn pet(colony: &Colony, id: u64) -> Pet {
        colony.pets().iter().find(|pet| pet.id == id).unwrap().clone()
    }

    #[test]
    fn grabbed_pet_follows_pointer_and_drops_straight_down() {
        let mut colony = landed_colony();
        let (grab_x, grab_y) = (colony.pets()[0].x, colony.pets()[0].y - 10.0);
        let id = colony.pet_at(grab_x, grab_y).unwrap();
        assert!(colony.grab(id, grab_x, grab_y));
        let before = pet(&colony, id);
        assert!(before.is_held());
        assert_eq!(colony.pets().last().unwrap().id, id);

        colony.move_held(grab_x + 200.0, grab_y - 300.0);
        colony.tick(1.0 / 60.0);
        let held = pet(&colony, id);
        assert_eq!((held.x, held.y), (before.x + 200.0, before.y - 300.0));

        assert_eq!(colony.release_held(), vec![id]);
        assert_eq!(pet(&colony, id).footing, Footing::Airborne { vx: 0.0, vy: 0.0 });
        for _ in 0..60
        {
            colony.tick(1.0 / 60.0);
        }
        let dropped = pet(&colony, id);
        assert_eq!((dropped.x, dropped.y), (held.x, 725.0));
        assert!(!dropped.is_airborne());
    }

    #[test]
    fn grabbing_empty_space_does_nothing() {
        let mut colony = landed_colony();
        assert_eq!(colony.pet_at(-500.0, -500.0), None);
        assert!(!colony.grab(999, -500.0, -500.0));
        assert!(!colony.is_holding());
        assert!(colony.release_held().is_empty());
    }

    const DT: f64 = 1.0 / 60.0;

    /// 바닥에 내려앉은 펫 한 마리와, 그 펫의 몸 위 한 점.
    fn landed_pet() -> (Colony, u64, (f64, f64)) {
        let mut colony = colony(1);
        colony.populate_if_empty();
        for _ in 0..66
        {
            colony.tick(DT);
        }
        let pet = &colony.pets()[0];
        let (id, point) = (pet.id, (pet.x, pet.y - 10.0));
        (colony, id, point)
    }

    /// 커서를 point에 둔 채 seconds 동안 진행한다.
    fn hover(colony: &mut Colony, point: Option<(f64, f64)>, seconds: f64) {
        for _ in 0..(seconds / DT).round() as usize
        {
            colony.set_cursor(point);
            colony.tick(DT);
        }
    }

    /// 그냥 서 있는(오래 서 있도록 둔) 펫 한 마리.
    fn standing_pet() -> (Colony, u64) {
        let (mut colony, id, _) = landed_pet();
        colony.pets[0].x = 300.0;
        colony.pets[0].behavior = Behavior::Idle;
        colony.pets[0].behavior_left = 30.0;
        (colony, id)
    }

    /// 펫 머리(귀 포함) 영역의 가운데.
    fn head_center(colony: &Colony, id: u64) -> (f64, f64) {
        let head = lifecycle_service::head_rect(&pet(colony, id), colony.config());
        (head.x + head.width / 2.0, head.y + head.height / 2.0)
    }

    /// 커서로 point를 가운데 두고 가로 ±10pt를 한 틱에 2pt씩 왔다 갔다 하며 seconds 동안 진행한다.
    fn stroke_at(colony: &mut Colony, point: (f64, f64), seconds: f64) {
        for tick in 0..(seconds / DT).round() as usize
        {
            let phase = (tick % 20) as f64;
            let offset = if phase < 10.0 { phase * 2.0 - 10.0 } else { 30.0 - phase * 2.0 };
            colony.set_cursor(Some((point.0 + offset, point.1)));
            colony.tick(DT);
        }
    }

    #[test]
    fn stroking_the_head_back_and_forth_pets_it() {
        let (mut colony, id) = standing_pet();
        let head = head_center(&colony, id);
        stroke_at(&mut colony, head, 0.5);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
    }

    #[test]
    fn resting_the_cursor_on_a_pet_only_makes_it_sniff() {
        let (mut colony, id) = standing_pet();
        let head = head_center(&colony, id);
        hover(&mut colony, Some(head), 2.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Fidget(Fidget::Sniff));
    }

    #[test]
    fn stroking_the_back_is_not_petting() {
        let (mut colony, id) = standing_pet();
        let standing = pet(&colony, id);
        // 엉덩이 쪽(바라보는 반대쪽 아래)
        let back = (standing.x - standing.facing.sign() * 30.0, standing.y - 15.0);
        stroke_at(&mut colony, back, 1.0);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);
    }

    #[test]
    fn petted_pet_stays_put_and_carries_on_after_the_strokes_stop() {
        let (mut colony, id) = standing_pet();
        colony.pets[0].behavior = Behavior::Walk;
        let head = head_center(&colony, id);
        stroke_at(&mut colony, head, 0.5);
        let x = pet(&colony, id).x;
        stroke_at(&mut colony, head, 1.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
        assert_eq!(pet(&colony, id).x, x);
        let linger = colony.config().petting_linger;
        hover(&mut colony, None, linger / 2.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
        hover(&mut colony, None, linger);
        assert_eq!(pet(&colony, id).behavior, Behavior::Outro(Outro::Petted));
    }

    #[test]
    fn stroking_a_lounging_pet_wakes_it_and_then_pets_it() {
        let (mut colony, id) = standing_pet();
        colony.pets[0].behavior = Behavior::Lounge(Lounge::Doze);
        let head = head_center(&colony, id);
        // 올려 두기만 해서는 깨지 않는다.
        hover(&mut colony, Some(head), 1.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Lounge(Lounge::Doze));
        stroke_at(&mut colony, head, 0.5);
        assert_eq!(pet(&colony, id).behavior, Behavior::Outro(Outro::Lounge(Lounge::Doze)));

        // 일어나는 동안에도 계속 쓰다듬고 있으면, 다 일어난 뒤 쓰다듬어진다.
        let outro = colony.config().doze_outro_seconds;
        stroke_at(&mut colony, head, outro + 0.2);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
    }

    /// 커서를 point 근처에서 1pt씩 흔들며 seconds 동안 진행한다. 움직이는 커서라서 사람이 쓰는 중으로 본다.
    fn wiggle(colony: &mut Colony, point: (f64, f64), seconds: f64) {
        for tick in 0..(seconds / DT).round() as usize
        {
            colony.set_cursor(Some((point.0 + (tick % 2) as f64, point.1)));
            colony.tick(DT);
        }
    }

    #[test]
    fn a_moving_cursor_nearby_makes_the_pet_turn_and_sniff_once_in_a_while() {
        let (mut colony, id, _) = landed_pet();
        colony.pets[0].x = 300.0;
        colony.pets[0].behavior = Behavior::Idle;
        colony.pets[0].behavior_left = 30.0;
        let pet_now = pet(&colony, id);
        // 몸 옆 가까운 곳
        let near = (pet_now.x + 70.0, pet_now.y - 40.0);
        wiggle(&mut colony, near, 0.1);
        let sniffing = pet(&colony, id);
        assert_eq!((sniffing.behavior, sniffing.facing), (Behavior::Fidget(Fidget::Sniff), Facing::Right));

        // 다 킁킁거린 뒤에도 커서가 그대로 있으면 sniff_cooldown이 지나기 전에는 다시 반응하지 않는다.
        colony.pets[0].behavior = Behavior::Idle;
        colony.pets[0].behavior_left = 30.0;
        wiggle(&mut colony, near, 1.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Idle);
        colony.pets[0].curiosity_cooldown = 0.0;
        wiggle(&mut colony, near, 0.1);
        assert_eq!(pet(&colony, id).behavior, Behavior::Fidget(Fidget::Sniff));
    }

    #[test]
    fn a_far_or_parked_cursor_is_not_sniffed() {
        let (mut colony, id, _) = landed_pet();
        colony.pets[0].x = 300.0;
        colony.pets[0].behavior = Behavior::Idle;
        colony.pets[0].behavior_left = 30.0;
        let pet_now = pet(&colony, id);
        let far = (pet_now.x + colony.config().sniff_distance + 50.0, pet_now.y - 40.0);
        wiggle(&mut colony, far, 0.5);
        assert_eq!(pet(&colony, id).behavior, Behavior::Idle);

        // 세워 둔 커서 옆으로 펫이 와도 반응하지 않는다.
        let patience = colony.config().cursor_patience;
        hover(&mut colony, Some(far), patience + 0.1);
        colony.pets[0].x = far.0 - 70.0;
        hover(&mut colony, Some(far), 0.5);
        assert_eq!(pet(&colony, id).behavior, Behavior::Idle);
    }

    #[test]
    fn clicking_a_grounded_pet_startles_it() {
        let (mut colony, id, _) = landed_pet();
        assert!(colony.poke(id));
        assert_eq!(pet(&colony, id).behavior, Behavior::Poked);
        colony.pets[0].footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
        assert!(!colony.poke(id));
    }

    #[test]
    fn falling_pets_are_not_petted() {
        // 발판 위에 있었다면 쓰다듬기가 되는 커서 경로다.
        let strokes = [-10.0, 0.0, 10.0, 0.0, -10.0, 0.0, 10.0];
        for grounded in [true, false]
        {
            let (mut colony, id) = standing_pet();
            let head = head_center(&colony, id);
            if !grounded
            {
                colony.pets[0].footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
            }
            for offset in strokes
            {
                colony.set_cursor(Some((head.0 + offset, head.1)));
                colony.update_petting(DT);
            }
            assert_eq!(pet(&colony, id).behavior == Behavior::Petted, grounded);
        }
    }

    /// 무작위 단독 행동을 끄고 이웃 반응만 검증하는 무리다.
    fn social_colony(positions: &[f64]) -> Colony {
        let mut colony = colony(positions.len());
        colony.config.walk_chance = 0.0;
        colony.config.lounge_chance = 0.0;
        colony.config.fidget_chance = 0.0;
        colony.config.jump_chance = 0.0;
        colony.config.jump_ahead_chance = 0.0;
        colony.config.social.play_chance = 0.0;
        colony.config.social.nap_chance = 0.0;
        colony.config.social.hop_chance = 0.0;
        colony.populate_if_empty();
        for (pet, x) in colony.pets.iter_mut().zip(positions)
        {
            pet.x = *x;
            pet.y = 725.0;
            pet.footing = Footing::Grounded { surface: crate::world::model::dto::SurfaceKey::Ground(0) };
            pet.behavior = Behavior::Idle;
            pet.behavior_left = 60.0;
            pet.facing = Facing::Right;
        }
        colony
    }

    fn assert_separated(colony: &Colony) {
        for (index, a) in colony.pets.iter().enumerate()
        {
            for b in &colony.pets[index + 1..]
            {
                if a.is_grounded() && b.is_grounded() && a.y == b.y
                {
                    let gap = crate::pet::service::spacing_service::separation(a, b, &colony.config);
                    assert!((a.x - b.x).abs() >= gap - 1e-7, "몸이 겹쳤다: {:?}, {:?}, 간격 {}", a, b, gap);
                }
            }
        }
    }

    #[test]
    fn neighbors_greet_face_to_face_once_for_the_whole_sniff_animation() {
        let mut colony = social_colony(&[300.0, 400.0]);
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Fidget(Fidget::Sniff));
        assert_eq!(colony.pets[1].behavior, Behavior::Fidget(Fidget::Sniff));
        assert_eq!((colony.pets[0].facing, colony.pets[1].facing), (Facing::Right, Facing::Left));
        for _ in 0..230
        {
            colony.tick(DT);
            assert_eq!(colony.pets[0].behavior, Behavior::Fidget(Fidget::Sniff));
        }
        for _ in 0..120
        {
            colony.tick(DT);
        }
        assert_eq!((colony.pets[0].x, colony.pets[1].x), (300.0, 400.0));
        assert!(colony.pets.iter().all(|pet| pet.behavior == Behavior::Idle));
    }

    #[test]
    fn wider_neighbors_greet_across_the_same_gap_between_bodies() {
        // 말티즈는 몸이 넓어 토끼 둘의 인사 거리(body_size * greeting_ratio = 104) 안으로 들어올 수 없다. 몸 사이 틈이 같으면 인사한다.
        let mut mixed = social_colony(&[300.0, 415.0]);
        mixed.pets[1].species = Species::Maltese;
        mixed.tick(DT);
        assert!(mixed.pets.iter().all(|pet| pet.behavior == Behavior::Fidget(Fidget::Sniff)));
        assert_eq!((mixed.pets[0].facing, mixed.pets[1].facing), (Facing::Right, Facing::Left));

        let mut pair = social_colony(&[300.0, 435.0]);
        pair.pets[0].species = Species::Maltese;
        pair.pets[1].species = Species::Maltese;
        pair.tick(DT);
        assert!(pair.pets.iter().all(|pet| pet.behavior == Behavior::Fidget(Fidget::Sniff)));

        // 틈이 그보다 벌어져 있으면 인사하지 않는다.
        let mut apart = social_colony(&[300.0, 430.0]);
        apart.pets[1].species = Species::Maltese;
        for _ in 0..60
        {
            apart.tick(DT);
            assert!(apart.pets.iter().all(|pet| pet.behavior == Behavior::Idle));
        }
    }

    #[test]
    fn the_tray_brings_the_chosen_species_and_visitors_come_from_the_listed_ones() {
        let mut colony = colony(0);
        let id = colony.adopt(Species::Maltese).unwrap();
        assert_eq!(pet(&colony, id).species, Species::Maltese);
        assert_eq!(pet(&colony, id).coat, crate::pet::model::coat::Coat { color: crate::pet::model::coat::FurColor::White, pattern: crate::pet::model::coat::CoatPattern::Solid });

        colony.config.visiting_species = vec![Species::Maltese];
        assert_eq!(colony.visiting_species(), Species::Maltese);
        colony.config.visiting_species = Vec::new();
        let seen: Vec<Species> = (0..50).map(|_| colony.visiting_species()).collect();
        assert!(Species::ALL.iter().all(|species| seen.contains(species)), "비어 있으면 모든 종에서 고른다");
    }

    #[test]
    fn neighbors_on_separate_platforms_or_visible_spans_do_not_interact() {
        use crate::utils::geometry::Span;
        use crate::world::model::dto::SurfaceKey;

        for same_surface in [true, false]
        {
            let mut colony = social_colony(&[300.0, 400.0]);
            let first = SurfaceKey::Window(1);
            let second = if same_surface { first } else { SurfaceKey::Window(2) };
            colony.pets[0].footing = Footing::Grounded { surface: first };
            colony.pets[1].footing = Footing::Grounded { surface: second };
            colony.surfaces = if same_surface
            {
                vec![Surface { key: first, y: 725.0, spans: vec![Span::new(0.0, 340.0), Span::new(360.0, 1000.0)] }]
            }
            else
            {
                vec![Surface { key: first, y: 725.0, spans: vec![Span::new(0.0, 340.0)] }, Surface { key: second, y: 725.0, spans: vec![Span::new(360.0, 1000.0)] }]
            };
            colony.config.social.play_chance = 1.0;
            colony.tick(DT);
            assert!(colony.pets.iter().all(|pet| pet.behavior == Behavior::Idle));
        }
    }

    #[test]
    fn following_walks_up_to_the_partner_without_overshooting_the_gap() {
        let mut colony = social_colony(&[300.0, 600.0]);
        colony.config.social.play_chance = 1.0;
        colony.config.social.chase_chance = 0.0;
        colony.config.social.play_time = crate::pet::model::config::SecondsRange { min: 12.0, max: 12.0 };
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Walk);
        for _ in 0..600
        {
            colony.tick(DT);
            assert_separated(&colony);
        }
        let gap = colony.config.body_size * colony.config.social.follow_gap_ratio;
        assert!((colony.pets[0].x - (600.0 - gap)).abs() < 1e-7);
        assert_eq!(colony.pets[1].x, 600.0);
        assert!(colony.pets.iter().all(|pet| pet.behavior == Behavior::Idle));
    }

    #[test]
    fn chase_swaps_roles_and_turns_back_before_the_platform_edge() {
        let mut colony = social_colony(&[700.0, 900.0]);
        colony.config.social.play_chance = 1.0;
        colony.config.social.chase_chance = 1.0;
        colony.config.social.play_time = crate::pet::model::config::SecondsRange { min: 8.0, max: 8.0 };
        let mut directions = Vec::new();
        for _ in 0..450
        {
            colony.tick(DT);
            assert_separated(&colony);
            assert!(colony.pets.iter().all(|pet| pet.is_grounded() && (40.0..=960.0).contains(&pet.x)));
            if colony.pets[0].behavior == Behavior::Run
            {
                assert_eq!(colony.pets[1].behavior, Behavior::Run);
                assert_eq!(colony.pets[0].facing, colony.pets[1].facing);
                directions.push(colony.pets[0].facing);
            }
        }
        assert!(directions.contains(&Facing::Right));
        assert!(directions.contains(&Facing::Left));
    }

    #[test]
    fn neighbor_approaches_and_joins_both_sleep_and_doze_without_restarting_the_partner() {
        for lounge in [Lounge::Sleep, Lounge::Doze]
        {
            let mut colony = social_colony(&[300.0, 600.0]);
            colony.config.social.nap_chance = 1.0;
            colony.pets[1].behavior = Behavior::Lounge(lounge);
            colony.pets[1].behavior_left = 30.0;
            colony.tick(DT);
            assert_eq!(colony.pets[0].behavior, Behavior::Walk);
            for _ in 0..480
            {
                colony.tick(DT);
                assert_separated(&colony);
            }
            assert_eq!(colony.pets[0].behavior, Behavior::Lounge(lounge));
            assert_eq!(colony.pets[1].behavior, Behavior::Lounge(lounge));
            assert!(colony.pets[1].behavior_left < 23.0);
            assert!((colony.pets[0].x - 468.0).abs() < 1e-7);
        }
    }

    #[test]
    fn waking_the_nap_partner_cancels_the_approach() {
        let mut colony = social_colony(&[300.0, 600.0]);
        colony.config.social.nap_chance = 1.0;
        colony.pets[1].behavior = Behavior::Lounge(Lounge::Sleep);
        colony.pets[1].behavior_left = 30.0;
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Walk);
        assert!(colony.poke(2));
        assert_eq!(colony.pets[0].behavior, Behavior::Idle);
        assert_eq!(colony.pets[1].behavior, Behavior::Outro(Outro::Lounge(Lounge::Sleep)));
        let x = colony.pets[0].x;
        colony.tick(DT);
        assert_eq!(colony.pets[0].x, x);
    }

    #[test]
    fn sprinting_pets_stop_and_turn_without_crossing_even_at_the_maximum_step() {
        for both_running in [false, true]
        {
            let mut colony = social_colony(&[300.0, 500.0]);
            colony.pets[0].behavior = Behavior::Run;
            if both_running
            {
                colony.pets[1].behavior = Behavior::Run;
                colony.pets[1].facing = Facing::Left;
            }
            for _ in 0..20
            {
                colony.tick(0.1);
                assert_separated(&colony);
                assert!(colony.pets[0].x < colony.pets[1].x);
            }
        }
    }

    #[test]
    fn lying_down_is_deferred_when_the_wider_body_would_overlap_a_neighbor() {
        let mut colony = social_colony(&[300.0, 405.0]);
        colony.config.lounge_chance = 1.0;
        colony.pets[0].behavior_left = 0.0;
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Idle);
        assert_separated(&colony);
    }

    #[test]
    fn hop_clears_the_other_rabbit_and_reserves_the_landing_for_an_approaching_third() {
        let mut colony = social_colony(&[300.0, 490.0, 900.0]);
        colony.config.social.hop_chance = 1.0;
        colony.pets[0].behavior = Behavior::Walk;
        colony.pets[2].behavior = Behavior::Run;
        colony.pets[2].facing = Facing::Left;
        colony.tick(0.01);
        assert!(matches!(colony.pets[0].behavior, Behavior::Crouch(_)));
        let mut airborne = false;
        let mut landed = false;
        for _ in 0..300
        {
            colony.tick(0.01);
            let a = &colony.pets[0];
            let b = &colony.pets[1];
            airborne |= a.is_airborne();
            landed |= airborne && a.behavior == Behavior::Land;
            if (a.x - b.x).abs() < crate::pet::service::spacing_service::separation(a, b, &colony.config)
            {
                assert!(a.y <= b.y - colony.config.body_size * colony.config.head_area.top, "뛰어넘는 높이가 부족하다: {:?}", a);
            }
            assert_separated(&colony);
        }
        assert!(airborne && landed);
        assert!(colony.pets[0].x > colony.pets[1].x);
        assert!(colony.pets[2].x >= 770.0 - 1e-7);
    }

    #[test]
    fn hop_is_rejected_when_the_landing_corridor_is_occupied_or_too_short() {
        for positions in [&[300.0, 490.0, 650.0][..], &[750.0, 940.0][..]]
        {
            let mut colony = social_colony(positions);
            colony.config.social.hop_chance = 1.0;
            colony.pets[0].behavior = Behavior::Walk;
            colony.tick(DT);
            assert!(!matches!(colony.pets[0].behavior, Behavior::Crouch(_)));
        }
    }

    #[test]
    fn hop_also_completes_at_the_maximum_tick_and_from_either_side() {
        for dt in [DT, 0.1]
        {
            for from_left in [true, false]
            {
                let positions = if from_left { [300.0, 476.0] } else { [700.0, 524.0] };
                let mut colony = social_colony(&positions);
                colony.config.social.hop_chance = 1.0;
                colony.pets[0].behavior = Behavior::Walk;
                colony.pets[0].facing = if from_left { Facing::Right } else { Facing::Left };
                colony.tick(dt);
                assert!(matches!(colony.pets[0].behavior, Behavior::Crouch(_)));
                for _ in 0..(3.0 / dt).ceil() as usize
                {
                    colony.tick(dt);
                    assert_separated(&colony);
                }
                assert!(colony.pets[0].is_grounded());
                assert_eq!(colony.pets[0].x > colony.pets[1].x, from_left, "뛰어넘지 못했다: {:?}", colony.pets[0]);
            }
        }
    }

    #[test]
    fn nap_approach_is_not_started_when_the_resting_body_has_no_room() {
        let mut colony = social_colony(&[300.0, 600.0, 450.0]);
        colony.config.social.nap_chance = 1.0;
        colony.pets[1].behavior = Behavior::Lounge(Lounge::Sleep);
        colony.pets[1].behavior_left = 30.0;
        // 세 번째 개체도 쉬는 중이라 두 번째 낮잠 동행자가 되지 않는다.
        colony.pets[2].behavior = Behavior::Fidget(Fidget::Groom);
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Idle);
    }

    #[test]
    fn splitting_or_removing_the_platform_releases_both_greeting_participants() {
        use crate::utils::geometry::Span;
        for removed in [false, true]
        {
            let mut colony = social_colony(&[300.0, 400.0]);
            colony.tick(DT);
            assert!(colony.social.manages(1));
            if removed
            {
                colony.surfaces.clear();
            }
            else
            {
                colony.surfaces[0].spans = vec![Span::new(0.0, 340.0), Span::new(360.0, 1000.0)];
            }
            colony.tick(DT);
            assert!(!colony.social.manages(1));
            assert!(!colony.social.manages(2));
            assert!(colony.pets.iter().all(|pet| pet.behavior == Behavior::Idle));
            assert_eq!(colony.pets[0].is_airborne(), removed);
        }
    }

    #[test]
    fn approaching_the_cursor_interrupts_following() {
        let mut colony = social_colony(&[300.0, 600.0]);
        colony.config.social.play_chance = 1.0;
        colony.config.social.chase_chance = 0.0;
        colony.tick(DT);
        assert!(colony.social.manages(1));
        colony.set_cursor(Some((colony.pets[0].x, 685.0)));
        colony.tick(DT);
        assert_eq!(colony.pets[0].behavior, Behavior::Fidget(Fidget::Sniff));
        assert!(!colony.social.manages(1));
        assert!(!colony.social.manages(2));
    }

    #[test]
    fn dropped_rabbit_keeps_its_whole_body_out_of_a_reserved_hop_landing() {
        let mut colony = social_colony(&[300.0, 490.0, 900.0]);
        colony.config.social.hop_chance = 1.0;
        colony.pets[0].behavior = Behavior::Walk;
        colony.tick(DT);
        assert!(matches!(colony.pets[0].behavior, Behavior::Crouch(_)));
        colony.pets[2].x = 740.0;
        colony.pets[2].y = 650.0;
        colony.pets[2].footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
        let mut reserved_landing_seen = false;
        for _ in 0..150
        {
            colony.tick(DT);
            assert_separated(&colony);
            if colony.social.manages(1) && colony.pets[2].is_grounded()
            {
                reserved_landing_seen = true;
                assert!(colony.pets[2].x >= 778.0 - 1e-7);
            }
        }
        assert!(reserved_landing_seen);
        assert!(colony.pets[0].x > colony.pets[1].x);
    }

    #[test]
    fn grabbing_one_of_three_neighbors_releases_the_partner_even_when_draw_order_changes() {
        let mut colony = social_colony(&[300.0, 400.0, 500.0]);
        colony.tick(DT);
        assert!(colony.social.manages(1));
        assert!(colony.social.manages(2));
        assert!(!colony.social.manages(3));
        assert!(colony.grab(1, 300.0, 700.0));
        assert_eq!(colony.pets.last().unwrap().id, 1);
        assert_eq!(pet(&colony, 2).behavior, Behavior::Idle);
        assert!(!colony.social.manages(2));
        colony.tick(DT);
        assert!(pet(&colony, 1).is_held());
        assert!(!colony.social.manages(3));
    }

    #[test]
    fn stroking_during_play_takes_priority_and_releases_the_other_rabbit() {
        let mut colony = social_colony(&[300.0, 500.0]);
        colony.config.social.play_chance = 1.0;
        colony.config.social.chase_chance = 1.0;
        colony.tick(DT);
        let head = head_center(&colony, 1);
        for offset in [-10.0, 0.0, 10.0, 0.0, -10.0, 0.0, 10.0]
        {
            colony.set_cursor(Some((head.0 + offset, head.1)));
            colony.update_petting(DT);
        }
        assert_eq!(pet(&colony, 1).behavior, Behavior::Petted);
        assert_eq!(pet(&colony, 2).behavior, Behavior::Idle);
        assert!(!colony.social.manages(1));
        assert!(!colony.social.manages(2));
    }

    #[test]
    fn dropping_onto_a_neighbor_lands_in_free_space_on_the_same_span() {
        let mut colony = social_colony(&[400.0, 400.0]);
        colony.pets[0].y = 500.0;
        colony.pets[0].footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
        for _ in 0..60
        {
            colony.tick(DT);
            assert_separated(&colony);
        }
        assert!(colony.pets.iter().all(Pet::is_grounded));
        assert_ne!(colony.pets[0].x, colony.pets[1].x);
    }

    #[test]
    fn a_group_keeps_its_spacing_through_repeated_social_actions() {
        let mut colony = social_colony(&[100.0, 250.0, 400.0, 550.0, 700.0, 850.0]);
        colony.config.social.play_chance = 1.0;
        colony.config.social.nap_chance = 1.0;
        colony.config.social.hop_chance = 1.0;
        colony.config.walk_chance = 0.5;
        colony.config.lounge_chance = 0.5;
        for _ in 0..7200
        {
            colony.tick(DT);
            assert_separated(&colony);
        }
    }

    #[test]
    fn founders_appear_just_above_the_ground() {
        let mut colony = colony(3);
        colony.populate_if_empty();
        let drop = colony.config.body_size * colony.config.spawn_drop_ratio;
        for pet in colony.pets()
        {
            assert_eq!(pet.y, 725.0 - drop);
        }
    }

    #[test]
    fn the_last_pet_is_not_sent_away() {
        let mut colony = social_colony(&[500.0]);
        let id = colony.pets[0].id;
        assert!(!colony.send_away(id));
        assert!(!colony.pets[0].departing);
    }

    #[test]
    fn a_pet_sent_away_runs_off_the_nearest_edge_and_leaves() {
        let mut colony = social_colony(&[200.0, 600.0]);
        let (near_left, other) = (colony.pets[0].id, colony.pets[1].id);
        assert!(colony.send_away(near_left));
        assert!(!colony.send_away(near_left), "이미 떠나는 중이다");
        assert!(!colony.send_away(other), "마지막 한 마리는 남긴다");
        colony.tick(DT);
        let leaving = pet(&colony, near_left);
        assert_eq!(leaving.behavior, Behavior::Leave { off_edge: false });
        assert_eq!(leaving.facing, Facing::Left);
        assert_eq!(colony.present_count(), 1);
        assert_eq!(colony.pet_at(leaving.x, leaving.y - 10.0), None, "떠나는 펫은 잡거나 누를 수 없다");
        // 288pt/s로 200pt를 달려 화면 끝을 넘고, 몸이 다 나가면 빠진다.
        for _ in 0..120
        {
            colony.tick(DT);
        }
        assert_eq!(colony.pets().len(), 1);
        assert_eq!(colony.pets()[0].id, other);
    }

    #[test]
    fn a_lounging_pet_gets_up_before_it_leaves() {
        let mut colony = social_colony(&[300.0, 700.0]);
        let id = colony.pets[0].id;
        colony.pets[0].behavior = Behavior::Lounge(Lounge::Sleep);
        assert!(colony.send_away(id));
        colony.tick(DT);
        assert_eq!(pet(&colony, id).behavior, Behavior::Outro(Outro::Lounge(Lounge::Sleep)));
        let outro_ticks = (colony.config.sleep_outro_seconds / DT).ceil() as usize + 1;
        for _ in 0..outro_ticks
        {
            colony.tick(DT);
        }
        assert!(matches!(pet(&colony, id).behavior, Behavior::Leave { .. }));
    }

    #[test]
    fn a_held_pet_sent_away_is_dropped_and_leaves_after_landing() {
        let mut colony = social_colony(&[300.0, 700.0]);
        let id = colony.pets[0].id;
        assert!(colony.grab(id, 300.0, 700.0));
        assert!(colony.send_away(id));
        assert!(!pet(&colony, id).is_held());
        let mut ran = false;
        for _ in 0..240
        {
            colony.tick(DT);
            ran |= colony.pets().iter().any(|pet| pet.id == id && matches!(pet.behavior, Behavior::Leave { .. }));
        }
        assert!(ran);
    }

    fn visiting(colony: &mut Colony, min_population: usize, max_population: usize) {
        colony.config.visits = VisitConfig { min_population, max_population, interval: SecondsRange { min: 1.0, max: 1.0 }, ..VisitConfig::default() };
        colony.visit_left = 0.0;
    }

    #[test]
    fn visitors_come_and_go_within_the_range() {
        let mut colony = social_colony(&[200.0]);
        visiting(&mut colony, 1, 3);
        let (mut grew, mut shrank) = (false, false);
        let mut last = colony.present_count();
        for _ in 0..(60 * 120)
        {
            colony.tick(DT);
            let present = colony.present_count();
            assert!((1..=3).contains(&present), "{}마리", present);
            grew |= present > last;
            shrank |= present < last;
            last = present;
        }
        assert!(grew && shrank);
    }

    #[test]
    fn visitors_fill_up_to_a_fixed_count_and_stop() {
        let mut colony = social_colony(&[200.0]);
        visiting(&mut colony, 3, 3);
        for _ in 0..(60 * 10)
        {
            colony.tick(DT);
        }
        assert_eq!(colony.present_count(), 3);
        assert_eq!(colony.pets().len(), 3);
    }

    #[test]
    fn a_crowd_above_the_maximum_thins_out() {
        let mut colony = social_colony(&[100.0, 350.0, 600.0, 850.0]);
        visiting(&mut colony, 2, 2);
        for _ in 0..(60 * 10)
        {
            colony.tick(DT);
        }
        assert_eq!(colony.present_count(), 2);
        assert_eq!(colony.pets().len(), 2, "떠난 펫은 화면 밖으로 나가 빠진다");
    }

    #[test]
    fn a_visitor_comes_in_cannot_be_grabbed_on_the_way_and_settles_on_screen() {
        // 바닥과 화면 위 두 갈래가 있는 무리에서 여러 번 놀러 오게 해 본다.
        for seed in 0..12
        {
            let mut colony = social_colony(&[500.0]);
            colony.rng = StdRng::seed_from_u64(seed);
            visiting(&mut colony, 1, 2);
            colony.tick(DT);
            assert_eq!(colony.present_count(), 2);
            let id = colony.pets().iter().map(|pet| pet.id).max().unwrap();
            let half = colony.config.body_size / 2.0;
            let mut settled = false;
            for _ in 0..(60 * 8)
            {
                colony.tick(DT);
                let pet = pet(&colony, id);
                if pet.is_passing()
                {
                    // 드나드는 동안은 잡거나 누를 수 없다.
                    assert_eq!(colony.pet_at(pet.x, pet.y - half), None);
                }
                else if pet.is_grounded() && pet.x >= half - 1e-9 && pet.x <= 1000.0 - half + 1e-9
                {
                    settled = true;
                    break;
                }
            }
            assert!(settled, "씨앗 {}: 화면 안 발판에 자리 잡지 못했다", seed);
        }
    }

    #[test]
    fn shortening_the_interval_shortens_the_wait() {
        let mut colony = colony(1);
        colony.visit_left = 500.0;
        let mut config = colony.config.clone();
        config.visits.interval = SecondsRange { min: 10.0, max: 20.0 };
        colony.set_config(config);
        assert_eq!(colony.visit_left, 20.0);
    }
}
