//! 토끼 무리 전체의 상태와 진행을 관리한다.

use std::fmt;

use rand::rngs::StdRng;
use rand::seq::index::sample;
use rand::SeedableRng;

use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{Behavior, Footing, LifeStage, Rabbit};
use crate::rabbit::service::{lifecycle_service, physics_service};
use crate::world::model::dto::{MonitorArea, Surface};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreedError {
    /// 번식에 필요한 어른 토끼가 두 마리 미만이다.
    NotEnoughAdults,
}

impl fmt::Display for BreedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self
        {
            BreedError::NotEnoughAdults => write!(f, "어른 토끼가 두 마리 이상 있어야 번식할 수 있다"),
        }
    }
}

pub struct Colony {
    config: SimConfig,
    monitors: Vec<MonitorArea>,
    surfaces: Vec<Surface>,
    rabbits: Vec<Rabbit>,
    next_id: u64,
    rng: StdRng,
}

impl Colony {
    pub fn new(config: SimConfig, monitors: Vec<MonitorArea>, seed: u64) -> Self {
        Self { config, monitors, surfaces: Vec::new(), rabbits: Vec::new(), next_id: 1, rng: StdRng::seed_from_u64(seed) }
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

    pub fn rabbits(&self) -> &[Rabbit] {
        &self.rabbits
    }

    /// 무리가 비어 있으면 처음 개체들을 데려온다.
    pub fn populate_if_empty(&mut self) {
        if !self.rabbits.is_empty()
        {
            return;
        }
        for _ in 0..self.config.initial_population
        {
            self.adopt();
        }
    }

    /// 털옷이 무작위인 어른 토끼를 새로 데려온다. 임의 모니터 위쪽에서 떨어진다. 데려온 토끼의 ID를 반환한다.
    pub fn adopt(&mut self) -> Option<u64> {
        let id = self.take_id();
        let rabbit = lifecycle_service::spawn_founder(id, &self.monitors, &mut self.rng)?;
        self.rabbits.push(rabbit);
        Some(id)
    }

    /// 발판 목록을 교체한다.
    pub fn set_surfaces(&mut self, surfaces: Vec<Surface>) {
        self.surfaces = surfaces;
    }

    /// 모든 개체를 dt초만큼 진행한다.
    pub fn tick(&mut self, dt: f64) {
        let Colony { config, monitors, surfaces, rabbits, rng, .. } = self;
        for rabbit in rabbits.iter_mut()
        {
            lifecycle_service::age_up(rabbit, config, dt);
            physics_service::step(rabbit, surfaces, monitors, config, dt, rng);
        }
    }

    /// 임의의 어른 두 마리를 골라 새끼를 낳게 한다. 새끼의 ID를 반환한다.
    pub fn breed(&mut self) -> Result<u64, BreedError> {
        let adults: Vec<usize> = self.rabbits.iter().enumerate().filter(|(_, rabbit)| rabbit.stage == LifeStage::Adult).map(|(index, _)| index).collect();
        if adults.len() < 2
        {
            return Err(BreedError::NotEnoughAdults);
        }
        let picked = sample(&mut self.rng, adults.len(), 2);
        let first = self.rabbits[adults[picked.index(0)]].clone();
        let second = self.rabbits[adults[picked.index(1)]].clone();
        let id = self.take_id();
        let baby = lifecycle_service::breed(id, &first, &second, &self.config, &mut self.rng);
        self.rabbits.push(baby);
        Ok(id)
    }

    /// (x, y)를 덮고 있는 토끼 중 맨 위에 그려지는 개체의 ID를 반환한다. 목록의 뒤쪽 개체가 위에 그려진다.
    pub fn rabbit_at(&self, x: f64, y: f64) -> Option<u64> {
        self.rabbits.iter().rev().find(|rabbit| lifecycle_service::body_rect(rabbit, &self.config).contains(x, y)).map(|rabbit| rabbit.id)
    }

    /// 잡혀 있는 토끼가 있는지 확인한다.
    pub fn is_holding(&self) -> bool {
        self.rabbits.iter().any(Rabbit::is_held)
    }

    /// (x, y)에 있는 토끼를 잡는다. 잡힌 토끼는 맨 위에 그려지도록 목록 끝으로 옮긴다. 잡은 토끼의 ID를 반환한다.
    pub fn grab_at(&mut self, x: f64, y: f64) -> Option<u64> {
        let id = self.rabbit_at(x, y)?;
        let index = self.rabbits.iter().position(|rabbit| rabbit.id == id)?;
        let mut rabbit = self.rabbits.remove(index);
        rabbit.footing = Footing::Held { dx: rabbit.x - x, dy: rabbit.y - y };
        rabbit.behavior = Behavior::Idle;
        self.rabbits.push(rabbit);
        Some(id)
    }

    /// 잡혀 있는 토끼를 커서 위치 (x, y)로 옮긴다. 잡은 지점과 발 사이의 거리는 유지한다.
    pub fn move_held(&mut self, x: f64, y: f64) {
        for rabbit in self.rabbits.iter_mut()
        {
            if let Footing::Held { dx, dy } = rabbit.footing
            {
                rabbit.x = x + dx;
                rabbit.y = y + dy;
            }
        }
    }

    /// 잡혀 있는 토끼를 놓는다. 놓인 자리에서 수직으로 떨어진다. 놓은 토끼의 ID 목록을 반환한다.
    pub fn release_held(&mut self) -> Vec<u64> {
        let mut released = Vec::new();
        for rabbit in self.rabbits.iter_mut().filter(|rabbit| rabbit.is_held())
        {
            rabbit.footing = Footing::Airborne { vx: 0.0, vy: 0.0 };
            released.push(rabbit.id);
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
        assert_eq!(colony.rabbits().len(), 2);
        // 작업 영역 위에서 바닥까지 약 0.9초가 걸리고, 착지 후에는 최소 대기 시간 동안 멈춰 있다.
        for _ in 0..66
        {
            colony.tick(1.0 / 60.0);
        }
        assert!(colony.rabbits().iter().all(|rabbit| !rabbit.is_airborne() && rabbit.y == 725.0));
    }

    #[test]
    fn populate_does_nothing_when_rabbits_exist() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        colony.populate_if_empty();
        assert_eq!(colony.rabbits().len(), 1);
    }

    #[test]
    fn breeding_needs_two_adults() {
        let mut colony = colony(2);
        assert_eq!(colony.breed(), Err(BreedError::NotEnoughAdults));
        colony.populate_if_empty();
        let id = colony.breed().unwrap();
        let baby = colony.rabbits().iter().find(|rabbit| rabbit.id == id).unwrap();
        assert_eq!(baby.stage, LifeStage::Baby);
        assert_eq!(colony.rabbits().len(), 3);
    }

    #[test]
    fn adopting_a_second_rabbit_makes_breeding_possible() {
        let mut colony = colony(1);
        colony.populate_if_empty();
        assert_eq!(colony.breed(), Err(BreedError::NotEnoughAdults));
        let id = colony.adopt().unwrap();
        let adopted = rabbit(&colony, id);
        assert_eq!(adopted.stage, LifeStage::Adult);
        assert!(adopted.is_airborne());
        assert!(colony.breed().is_ok());
    }

    #[test]
    fn adopting_without_monitors_does_nothing() {
        let mut colony = Colony::new(SimConfig::default(), Vec::new(), 42);
        assert_eq!(colony.adopt(), None);
        assert!(colony.rabbits().is_empty());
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

    fn rabbit(colony: &Colony, id: u64) -> Rabbit {
        colony.rabbits().iter().find(|rabbit| rabbit.id == id).unwrap().clone()
    }

    #[test]
    fn grabbed_rabbit_follows_pointer_and_drops_straight_down() {
        let mut colony = landed_colony();
        let (grab_x, grab_y) = (colony.rabbits()[0].x, colony.rabbits()[0].y - 10.0);
        let id = colony.grab_at(grab_x, grab_y).unwrap();
        let before = rabbit(&colony, id);
        assert!(before.is_held());
        assert_eq!(colony.rabbits().last().unwrap().id, id);

        colony.move_held(grab_x + 200.0, grab_y - 300.0);
        colony.tick(1.0 / 60.0);
        let held = rabbit(&colony, id);
        assert_eq!((held.x, held.y), (before.x + 200.0, before.y - 300.0));

        assert_eq!(colony.release_held(), vec![id]);
        assert_eq!(rabbit(&colony, id).footing, Footing::Airborne { vx: 0.0, vy: 0.0 });
        for _ in 0..60
        {
            colony.tick(1.0 / 60.0);
        }
        let dropped = rabbit(&colony, id);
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
