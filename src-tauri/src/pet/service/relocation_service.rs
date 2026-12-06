//! 모니터 구성이 바뀌었을 때 펫을 새 구성으로 옮긴다.

use rand::Rng;

use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Footing, Pet};
use crate::pet::service::{lifecycle_service, physics_service};
use crate::world::model::dto::{MonitorArea, SurfaceKey};

/// 펫을 옛 구성(old)에서 새 구성(new)으로 옮긴다. matches는 옛 화면마다 짝이 된 새 화면의 자리(new 안의 순서)다.
/// - 있던 화면이 남아 있으면 그 화면이 옮겨진 만큼 함께 옮긴다. 화면 위에서의 자리는 그대로다. 그 화면의 바닥에 서 있었으면 새 바닥으로 잇는다.
/// - 있던 화면이 사라졌으면 남은 화면 위쪽에서 다시 떨어뜨린다.
/// - 마우스에 잡힌 펫은 커서를 따라가므로 그대로 둔다. 떠나는 펫은 데려오지 않는다(화면 밖에 있으면 무리가 뺀다).
///
/// 자리가 바뀌었으면 true를 반환한다.
pub fn relocate(pet: &mut Pet, old: &[MonitorArea], new: &[MonitorArea], matches: &[Option<usize>], config: &SimConfig, rng: &mut impl Rng) -> bool {
    if pet.is_held()
    {
        return false;
    }
    let kept = home(pet, old, config).and_then(|from| {
        let to = matches.get(from).copied().flatten()?;
        Some((&old[from], new.get(to)?))
    });
    let Some((before, after)) = kept else {
        if pet.departing || new.is_empty()
        {
            return false;
        }
        physics_service::rescue(pet, new, rng);
        return true;
    };
    let (dx, dy) = (after.bounds.x - before.bounds.x, after.bounds.y - before.bounds.y);
    pet.x += dx;
    pet.y += dy;
    // 바닥 발판은 모니터 순서로 구분한다. 순서가 바뀌었으면 같은 화면의 새 바닥을 가리키게 한다.
    if pet.footing == (Footing::Grounded { surface: SurfaceKey::Ground(before.index) })
    {
        pet.footing = Footing::Grounded { surface: SurfaceKey::Ground(after.index) };
    }
    dx != 0.0 || dy != 0.0
}

/// 펫이 있는 화면의 자리(monitors 안의 순서). 몸 가운데가 든 화면이고, 어느 화면에도 없으면(걸어 들어오는 중 등) 가장 가까운 화면이다.
fn home(pet: &Pet, monitors: &[MonitorArea], config: &SimConfig) -> Option<usize> {
    let body = lifecycle_service::body_rect(pet, config);
    let (x, y) = (pet.x, body.y + body.height / 2.0);
    let distance = |index: &usize| monitors[*index].bounds.distance_to(x, y);
    (0..monitors.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::pet::{Behavior, Facing};
    use crate::pet::model::species::Species;
    use crate::utils::geometry::Rect;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn monitor(index: usize, x: f64, y: f64, width: f64, height: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, y, width, height), work: Rect::new(x, y + 25.0, width, height - 65.0), scale: 1.0 }
    }

    fn pet_at(x: f64, y: f64, footing: Footing) -> Pet {
        Pet {
            id: 1,
            family_id: None,
            species: Species::Rabbit,
            coat: Coat { color: FurColor::Chestnut, pattern: CoatPattern::Solid },
            x,
            y,
            facing: Facing::Right,
            behavior: Behavior::Idle,
            behavior_left: 100.0,
            footing,
            curiosity_cooldown: 0.0,
            departing: false,
            speech: None,
            attention_left: 0.0,
            plan: None,
        }
    }

    fn on_ground(index: usize) -> Footing {
        Footing::Grounded { surface: SurfaceKey::Ground(index) }
    }

    /// 노트북(0) 오른쪽 위에 외부 모니터(1)가 붙어 있다.
    fn docked() -> Vec<MonitorArea> {
        vec![monitor(0, 0.0, 0.0, 1500.0, 1000.0), monitor(1, 1500.0, -400.0, 2500.0, 1400.0)]
    }

    fn relocated(pet: &mut Pet, old: &[MonitorArea], new: &[MonitorArea], matches: &[Option<usize>]) -> bool {
        relocate(pet, old, new, matches, &SimConfig::default(), &mut StdRng::seed_from_u64(7))
    }

    #[test]
    fn a_pet_stays_where_it_is_when_its_screen_did_not_move() {
        let old = docked();
        let new = vec![old[0].clone()];
        let mut pet = pet_at(700.0, 960.0, on_ground(0));
        assert!(!relocated(&mut pet, &old, &new, &[Some(0), None]));
        assert_eq!((pet.x, pet.y, pet.footing), (700.0, 960.0, on_ground(0)));
    }

    /// 덮개를 닫아 외부 모니터가 주 모니터가 되면 좌표 원점이 그 모니터로 옮겨진다.
    #[test]
    fn a_pet_moves_with_its_screen_and_keeps_standing_on_that_screens_ground() {
        let old = docked();
        let new = vec![monitor(0, 0.0, 0.0, 2500.0, 1400.0)];
        let mut pet = pet_at(2000.0, 960.0, on_ground(1));
        assert!(relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert_eq!((pet.x, pet.y, pet.footing), (500.0, 1360.0, on_ground(0)));

        // 창 위에 서 있던 펫은 자리만 옮긴다. 창의 새 위치는 이어서 읽는 창 목록이 알려 준다.
        let on_window = Footing::Grounded { surface: SurfaceKey::Window(9) };
        let mut pet = pet_at(2000.0, 300.0, on_window);
        assert!(relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert_eq!((pet.x, pet.y, pet.footing), (500.0, 700.0, on_window));
    }

    #[test]
    fn a_pet_on_a_screen_that_is_gone_drops_in_from_the_top_of_a_remaining_one() {
        let old = docked();
        let new = vec![monitor(0, 0.0, 0.0, 2500.0, 1400.0)];
        let mut pet = pet_at(700.0, 960.0, on_ground(0));
        assert!(relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert!(new[0].work.horizontal_span().contains(pet.x));
        assert_eq!(pet.y, new[0].work.top());
        assert_eq!(pet.footing, Footing::Airborne { vx: 0.0, vy: 0.0 });
    }

    /// 걸어 들어오는 펫은 화면 밖에 있다. 가장 가까운 화면을 따라간다.
    #[test]
    fn a_pet_outside_every_screen_follows_the_nearest_one() {
        let old = docked();
        let new = vec![monitor(0, 0.0, 0.0, 2500.0, 1400.0)];
        let mut pet = pet_at(4030.0, 960.0, on_ground(1));
        pet.behavior = Behavior::Enter;
        assert!(relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert_eq!((pet.x, pet.y, pet.footing), (2530.0, 1360.0, on_ground(0)));
    }

    #[test]
    fn held_and_departing_pets_are_not_brought_back() {
        let old = docked();
        let new = vec![monitor(0, 0.0, 0.0, 2500.0, 1400.0)];
        let held = Footing::Held { dx: 0.0, dy: 10.0 };
        let mut pet = pet_at(700.0, 500.0, held);
        assert!(!relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert_eq!((pet.x, pet.y, pet.footing), (700.0, 500.0, held));

        let mut pet = pet_at(700.0, 960.0, on_ground(0));
        pet.departing = true;
        assert!(!relocated(&mut pet, &old, &new, &[None, Some(0)]));
        assert_eq!((pet.x, pet.y), (700.0, 960.0));
    }
}
