//! 펫 무리 전체의 상태와 진행을 관리한다.

use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Footing, Pet};
use crate::pet::service::{behavior_service, lifecycle_service, physics_service};
use crate::world::model::dto::{MonitorArea, Surface};

/// 커서가 이보다 적게 움직이면 멈춰 있는 것으로 본다(point).
const CURSOR_STILL_DISTANCE: f64 = 0.5;

pub struct Colony {
    config: SimConfig,
    monitors: Vec<MonitorArea>,
    surfaces: Vec<Surface>,
    pets: Vec<Pet>,
    /// 버튼을 누르지 않은 커서의 전역 위치. 펫 위에 머물면 쓰다듬는 것으로 본다.
    cursor: Option<(f64, f64)>,
    /// 커서가 마지막으로 움직인 뒤 지난 시간(초).
    cursor_still: f64,
    /// 커서 아래에 있는 발판 위의 펫 ID와, 커서가 그 위에 머문 시간(초).
    hover: Option<(u64, f64)>,
    next_id: u64,
    rng: StdRng,
}

impl Colony {
    pub fn new(config: SimConfig, monitors: Vec<MonitorArea>, seed: u64) -> Self {
        Self { config, monitors, surfaces: Vec::new(), pets: Vec::new(), cursor: None, cursor_still: 0.0, hover: None, next_id: 1, rng: StdRng::seed_from_u64(seed) }
    }

    pub fn config(&self) -> &SimConfig {
        &self.config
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

    /// 무리가 비어 있으면 처음 개체들을 데려온다.
    pub fn populate_if_empty(&mut self) {
        if !self.pets.is_empty()
        {
            return;
        }
        for _ in 0..self.config.initial_population
        {
            self.adopt();
        }
    }

    /// 털옷이 무작위인 펫을 새로 데려온다. 임의 모니터 위쪽에서 떨어진다. 데려온 펫의 ID를 반환한다.
    pub fn adopt(&mut self) -> Option<u64> {
        let id = self.take_id();
        let pet = lifecycle_service::spawn_founder(id, &self.monitors, &mut self.rng)?;
        self.pets.push(pet);
        Some(id)
    }

    /// 발판 목록을 교체한다.
    pub fn set_surfaces(&mut self, surfaces: Vec<Surface>) {
        self.surfaces = surfaces;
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
        self.update_petting(dt);
        self.update_curiosity(dt);
        let Colony { config, monitors, surfaces, pets, rng, .. } = self;
        for pet in pets.iter_mut()
        {
            physics_service::step(pet, surfaces, monitors, config, dt, rng);
        }
    }

    /// 사람이 쓰고 있는 커서의 위치. petting_patience 동안 움직이지 않았으면(커서를 세워 두고 다른 일을 하는 중) None이다.
    fn attentive_cursor(&self) -> Option<(f64, f64)> {
        self.cursor.filter(|_| self.cursor_still < self.config.petting_patience)
    }

    /// 커서가 발판 위의 펫에 petting_delay 동안 머물면 그 펫을 쓰다듬는다.
    fn update_petting(&mut self, dt: f64) {
        self.cursor_still += dt;
        let target = self.attentive_cursor().and_then(|(x, y)| self.grounded_pet_at(x, y));
        self.hover = match (self.hover, target)
        {
            (Some((id, dwell)), Some(target)) if id == target => Some((id, dwell + dt)),
            (_, target) => target.map(|id| (id, 0.0)),
        };
        let Some((id, dwell)) = self.hover else {
            return;
        };
        if dwell < self.config.petting_delay
        {
            return;
        }
        if let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id)
        {
            behavior_service::stroke(pet, &self.config);
        }
    }

    /// 커서가 발판 위의 펫 가까이(sniff_distance) 오면 펫이 커서 쪽을 보고 킁킁거린다.
    /// 커서가 몸 위에 있으면 쓰다듬기라서 반응하지 않는다.
    fn update_curiosity(&mut self, dt: f64) {
        let cursor = self.attentive_cursor();
        let Colony { config, pets, .. } = self;
        for pet in pets.iter_mut()
        {
            pet.curiosity_cooldown = (pet.curiosity_cooldown - dt).max(0.0);
        }
        let Some((x, y)) = cursor else {
            return;
        };
        for pet in pets.iter_mut().filter(|pet| pet.is_grounded() && pet.curiosity_cooldown <= 0.0)
        {
            let body = lifecycle_service::body_rect(pet, config);
            let center_y = pet.y - body.height / 2.0;
            if !body.contains(x, y) && (x - pet.x).hypot(y - center_y) <= config.sniff_distance
            {
                behavior_service::sniff_at(pet, x, config);
            }
        }
    }

    /// (x, y)에서 맨 위에 그려지는 펫이 발판 위에 있으면 그 ID를 반환한다.
    fn grounded_pet_at(&self, x: f64, y: f64) -> Option<u64> {
        let id = self.pet_at(x, y)?;
        self.pets.iter().find(|pet| pet.id == id && pet.is_grounded()).map(|pet| pet.id)
    }

    /// (x, y)를 덮고 있는 펫 중 맨 위에 그려지는 개체의 ID를 반환한다. 목록의 뒤쪽 개체가 위에 그려진다.
    pub fn pet_at(&self, x: f64, y: f64) -> Option<u64> {
        self.pets.iter().rev().find(|pet| lifecycle_service::body_rect(pet, &self.config).contains(x, y)).map(|pet| pet.id)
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
        let mut pet = self.pets.remove(index);
        pet.footing = Footing::Held { dx: pet.x - x, dy: pet.y - y };
        pet.behavior = Behavior::Idle;
        self.pets.push(pet);
        true
    }

    /// 발판 위의 펫을 찌른다(클릭). 펫이 없거나 공중에 있으면 false를 반환한다.
    pub fn poke(&mut self, id: u64) -> bool {
        let Some(pet) = self.pets.iter_mut().find(|pet| pet.id == id && pet.is_grounded()) else {
            return false;
        };
        behavior_service::poke(pet, &self.config);
        true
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
        }
        released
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
    use crate::pet::model::pet::{Facing, Fidget, Lounge, Outro};
    use crate::utils::geometry::Rect;
    use crate::world::model::config::WorldConfig;
    use crate::world::service::surface_service;

    fn monitors() -> Vec<MonitorArea> {
        vec![MonitorArea { index: 0, bounds: Rect::new(0.0, 0.0, 1000.0, 800.0), work: Rect::new(0.0, 25.0, 1000.0, 700.0) }]
    }

    fn colony(population: usize) -> Colony {
        let mut colony = Colony::new(SimConfig { initial_population: population, ..SimConfig::default() }, monitors(), 42);
        let config = WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() };
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors(), None, &config));
        colony
    }

    #[test]
    fn founders_fall_to_the_ground() {
        let mut colony = colony(2);
        colony.populate_if_empty();
        assert_eq!(colony.pets().len(), 2);
        // 작업 영역 위에서 바닥까지 약 0.9초가 걸리고, 착지 후에는 최소 대기 시간 동안 멈춰 있다.
        for _ in 0..66
        {
            colony.tick(1.0 / 60.0);
        }
        assert!(colony.pets().iter().all(|pet| !pet.is_airborne() && pet.y == 725.0));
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
        let id = colony.adopt().unwrap();
        assert_eq!(colony.pets().len(), 2);
        assert!(pet(&colony, id).is_airborne());
    }

    #[test]
    fn adopting_without_monitors_does_nothing() {
        let mut colony = Colony::new(SimConfig::default(), Vec::new(), 42);
        assert_eq!(colony.adopt(), None);
        assert!(colony.pets().is_empty());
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

    #[test]
    fn resting_the_cursor_on_a_pet_pets_it() {
        let (mut colony, id, point) = landed_pet();
        hover(&mut colony, Some(point), 0.2);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);
        hover(&mut colony, Some(point), 0.2);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
    }

    #[test]
    fn petted_pet_stays_put_and_carries_on_after_the_cursor_leaves() {
        let (mut colony, id, point) = landed_pet();
        colony.pets[0].behavior = Behavior::Walk;
        colony.pets[0].behavior_left = 10.0;
        hover(&mut colony, Some(point), 0.4);
        let x = pet(&colony, id).x;
        hover(&mut colony, Some(point), 1.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
        assert_eq!(pet(&colony, id).x, x);
        let linger = colony.config().petting_linger;
        hover(&mut colony, None, linger / 2.0);
        assert_eq!(pet(&colony, id).behavior, Behavior::Petted);
        hover(&mut colony, None, linger);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);
    }

    #[test]
    fn a_cursor_left_still_does_not_hold_the_pet() {
        let (mut colony, id, point) = landed_pet();
        let (patience, linger) = (colony.config().petting_patience, colony.config().petting_linger);
        hover(&mut colony, Some(point), patience + linger + 0.1);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);

        // 세워 둔 커서 밑으로 펫이 걸어 들어와도 쓰다듬지 않는다.
        let (mut colony, id, point) = landed_pet();
        let parked = (if point.0 < 500.0 { point.0 + 300.0 } else { point.0 - 300.0 }, point.1);
        hover(&mut colony, Some(parked), patience + 0.1);
        colony.pets[0].x = parked.0;
        hover(&mut colony, Some(parked), 1.0);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);
    }

    #[test]
    fn resting_the_cursor_on_a_lounging_pet_wakes_it_and_then_pets_it() {
        let (mut colony, id, point) = landed_pet();
        colony.pets[0].behavior = Behavior::Lounge(Lounge::Doze);
        colony.pets[0].behavior_left = 30.0;
        hover(&mut colony, Some(point), 0.4);
        assert_eq!(pet(&colony, id).behavior, Behavior::Outro(Outro::Lounge(Lounge::Doze)));

        // 커서를 조금씩 움직여 쓰다듬는 중으로 두고, 다 일어나면 쓰다듬어진다.
        let outro = colony.config().doze_outro_seconds;
        let mut wiggled = point;
        for _ in 0..((outro + 0.2) / DT).round() as usize
        {
            wiggled.0 += if wiggled.0 > point.0 { -1.0 } else { 1.0 };
            colony.set_cursor(Some(wiggled));
            colony.tick(DT);
        }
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
        // 몸 옆 가까운 곳(몸 위는 아님)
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
        let patience = colony.config().petting_patience;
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
        let (mut colony, id, point) = landed_pet();
        colony.pets[0].footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
        colony.set_cursor(Some(point));
        colony.update_petting(1.0);
        colony.update_petting(1.0);
        assert_ne!(pet(&colony, id).behavior, Behavior::Petted);
    }
}
