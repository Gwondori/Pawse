//! 토끼 무리 전체의 상태와 진행을 관리한다.

use std::fmt;

use rand::rngs::StdRng;
use rand::seq::index::sample;
use rand::SeedableRng;

use crate::rabbit::model::config::SimConfig;
use crate::rabbit::model::rabbit::{LifeStage, Rabbit};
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
            let id = self.take_id();
            if let Some(rabbit) = lifecycle_service::spawn_founder(id, &self.monitors, &mut self.rng)
            {
                self.rabbits.push(rabbit);
            }
        }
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

    fn colony() -> Colony {
        let mut colony = Colony::new(SimConfig::default(), monitors(), 42);
        let config = WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() };
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors(), None, &config));
        colony
    }

    #[test]
    fn founders_fall_to_the_ground() {
        let mut colony = colony();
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
        let mut colony = colony();
        colony.populate_if_empty();
        colony.populate_if_empty();
        assert_eq!(colony.rabbits().len(), 2);
    }

    #[test]
    fn breeding_needs_two_adults() {
        let mut colony = colony();
        assert_eq!(colony.breed(), Err(BreedError::NotEnoughAdults));
        colony.populate_if_empty();
        let id = colony.breed().unwrap();
        let baby = colony.rabbits().iter().find(|rabbit| rabbit.id == id).unwrap();
        assert_eq!(baby.stage, LifeStage::Baby);
        assert_eq!(colony.rabbits().len(), 3);
    }
}
