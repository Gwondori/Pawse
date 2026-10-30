//! 펫 무리 전체의 상태와 진행을 관리한다.

use std::fmt;

use rand::rngs::StdRng;
use rand::seq::index::sample;
use rand::SeedableRng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Footing, LifeStage, Pet};
use crate::pet::service::{lifecycle_service, physics_service};
use crate::world::model::dto::{MonitorArea, Surface};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreedError {
    /// 번식에 필요한 어른 펫이 두 마리 미만이다.
    NotEnoughAdults,
}

impl fmt::Display for BreedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self
        {
            BreedError::NotEnoughAdults => write!(f, "어른이 두 마리 이상 있어야 번식할 수 있다"),
        }
    }
}

pub struct Colony {
    config: SimConfig,
    monitors: Vec<MonitorArea>,
    surfaces: Vec<Surface>,
    pets: Vec<Pet>,
    next_id: u64,
    rng: StdRng,
}

impl Colony {
    pub fn new(config: SimConfig, monitors: Vec<MonitorArea>, seed: u64) -> Self {
        Self { config, monitors, surfaces: Vec::new(), pets: Vec::new(), next_id: 1, rng: StdRng::seed_from_u64(seed) }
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

    /// 털옷이 무작위인 어른 펫을 새로 데려온다. 임의 모니터 위쪽에서 떨어진다. 데려온 펫의 ID를 반환한다.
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

    /// 모든 개체를 dt초만큼 진행한다.
    pub fn tick(&mut self, dt: f64) {
        let Colony { config, monitors, surfaces, pets, rng, .. } = self;
        for pet in pets.iter_mut()
        {
            lifecycle_service::age_up(pet, config, dt);
            physics_service::step(pet, surfaces, monitors, config, dt, rng);
        }
    }

    /// 임의의 어른 두 마리를 골라 새끼를 낳게 한다. 새끼의 ID를 반환한다.
    pub fn breed(&mut self) -> Result<u64, BreedError> {
        let adults: Vec<usize> = self.pets.iter().enumerate().filter(|(_, pet)| pet.stage == LifeStage::Adult).map(|(index, _)| index).collect();
        if adults.len() < 2
        {
            return Err(BreedError::NotEnoughAdults);
        }
        let picked = sample(&mut self.rng, adults.len(), 2);
        let first = self.pets[adults[picked.index(0)]].clone();
        let second = self.pets[adults[picked.index(1)]].clone();
        let id = self.take_id();
        let baby = lifecycle_service::breed(id, &first, &second, &self.config, &mut self.rng);
        self.pets.push(baby);
        Ok(id)
    }

    /// (x, y)를 덮고 있는 펫 중 맨 위에 그려지는 개체의 ID를 반환한다. 목록의 뒤쪽 개체가 위에 그려진다.
    pub fn pet_at(&self, x: f64, y: f64) -> Option<u64> {
        self.pets.iter().rev().find(|pet| lifecycle_service::body_rect(pet, &self.config).contains(x, y)).map(|pet| pet.id)
    }

    /// 잡혀 있는 펫이 있는지 확인한다.
    pub fn is_holding(&self) -> bool {
        self.pets.iter().any(Pet::is_held)
    }

    /// (x, y)에 있는 펫을 잡는다. 잡힌 펫은 맨 위에 그려지도록 목록 끝으로 옮긴다. 잡은 펫의 ID를 반환한다.
    pub fn grab_at(&mut self, x: f64, y: f64) -> Option<u64> {
        let id = self.pet_at(x, y)?;
        let index = self.pets.iter().position(|pet| pet.id == id)?;
        let mut pet = self.pets.remove(index);
        pet.footing = Footing::Held { dx: pet.x - x, dy: pet.y - y };
        pet.behavior = Behavior::Idle;
        self.pets.push(pet);
        Some(id)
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
    fn breeding_needs_two_adults() {
        let mut colony = colony(2);
        assert_eq!(colony.breed(), Err(BreedError::NotEnoughAdults));
        colony.populate_if_empty();
        let id = colony.breed().unwrap();
        let baby = colony.pets().iter().find(|pet| pet.id == id).unwrap();
        assert_eq!(baby.stage, LifeStage::Baby);
        assert_eq!(colony.pets().len(), 3);
    }

    #[test]
    fn adopting_a_second_pet_makes_breeding_possible() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        assert_eq!(colony.breed(), Err(BreedError::NotEnoughAdults));
        let id = colony.adopt().unwrap();
        let adopted = pet(&colony, id);
        assert_eq!(adopted.stage, LifeStage::Adult);
        assert!(adopted.is_airborne());
        assert!(colony.breed().is_ok());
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
        let id = colony.grab_at(grab_x, grab_y).unwrap();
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
        assert_eq!(colony.grab_at(-500.0, -500.0), None);
        assert!(!colony.is_holding());
        assert!(colony.release_held().is_empty());
    }
}
