//! 마우스로 펫을 잡아 옮기는 입력 처리.
//!
//! 오버레이는 평소 마우스 입력을 아래 창으로 통과시키고, 커서가 펫 위에 있을 때만 입력을 받는다.
//! 그래서 오버레이가 입력을 받고 있던 동안(직전 틱에 펫 위에 있던 동안) 누른 클릭만 잡기로 처리한다.

use crate::habitat::model::dto::OverlayBinding;
use crate::habitat::model::input::PointerState;
use crate::pet::service::colony_service::Colony;

/// 직전 틱의 입력 상태를 기억해 누름과 뗌을 판별한다.
#[derive(Debug, Default)]
pub struct PointerTracker {
    was_pressed: bool,
    was_hovering: bool,
}

impl PointerTracker {
    /// 포인터 입력을 무리에 반영한다. 커서가 펫 위에 있어 오버레이가 입력을 받아야 하면 true를 반환한다.
    pub fn update(&mut self, colony: &mut Colony, pointer: Option<PointerState>) -> bool {
        let pointer = match pointer
        {
            Some(pointer) => pointer,
            None =>
            {
                // 커서를 읽지 못하면 펫이 잡힌 채 남지 않도록 놓는다.
                release(colony);
                colony.set_cursor(None);
                self.was_pressed = false;
                self.was_hovering = false;
                return false;
            }
        };

        // 버튼을 누르고 있는 동안(펫을 들었거나 다른 것을 끄는 중)에는 쓰다듬는 것으로 치지 않는다.
        colony.set_cursor(Some((pointer.x, pointer.y)).filter(|_| !pointer.pressed));
        if pointer.pressed
        {
            if !self.was_pressed && self.was_hovering
            {
                if let Some(id) = colony.grab_at(pointer.x, pointer.y)
                {
                    log::debug!("개체 {} 를 잡았다.", id);
                }
            }
            colony.move_held(pointer.x, pointer.y);
        }
        else
        {
            release(colony);
        }
        self.was_pressed = pointer.pressed;
        // 다른 곳을 누른 채 끌면서 펫 위를 지나갈 때는 입력을 가로채지 않는다.
        self.was_hovering = (!pointer.pressed || colony.is_holding()) && colony.pet_at(pointer.x, pointer.y).is_some();
        self.was_hovering
    }
}

fn release(colony: &mut Colony) {
    for id in colony.release_held()
    {
        log::debug!("개체 {} 를 놓았다.", id);
    }
}

/// 전역 좌표 (x, y)가 속한 모니터의 오버레이를 찾는다.
pub fn overlay_at(overlays: &[OverlayBinding], x: f64, y: f64) -> Option<&OverlayBinding> {
    overlays.iter().find(|overlay| overlay.monitor.bounds.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::config::SimConfig;
    use crate::pet::model::pet::Behavior;
    use crate::utils::geometry::Rect;
    use crate::world::model::config::WorldConfig;
    use crate::world::model::dto::MonitorArea;
    use crate::world::service::surface_service;

    const DT: f64 = 1.0 / 60.0;

    fn monitor(index: usize, x: f64) -> MonitorArea {
        let bounds = Rect::new(x, 0.0, 1000.0, 800.0);
        MonitorArea { index, bounds, work: Rect::new(x, 25.0, 1000.0, 700.0) }
    }

    /// 펫 한 마리가 바닥에 내려앉은 무리와, 그 펫의 몸 위 한 점을 반환한다.
    fn landed_colony() -> (Colony, f64, f64) {
        let monitors = vec![monitor(0, 0.0)];
        let mut colony = Colony::new(SimConfig { initial_population: 1, ..SimConfig::default() }, monitors.clone(), 42);
        let world = WorldConfig { ground_at_screen_bottom: false, ..WorldConfig::default() };
        colony.set_surfaces(surface_service::build_surfaces(&[], &monitors, None, &world));
        colony.populate_if_empty();
        for _ in 0..66
        {
            colony.tick(DT);
        }
        let pet = &colony.pets()[0];
        let (x, y) = (pet.x, pet.y - 10.0);
        (colony, x, y)
    }

    fn pointer(x: f64, y: f64, pressed: bool) -> Option<PointerState> {
        Some(PointerState { x, y, pressed })
    }

    #[test]
    fn press_after_hover_grabs_and_release_drops() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        assert!(tracker.update(&mut colony, pointer(x, y, false)));
        tracker.update(&mut colony, pointer(x, y, true));
        assert!(colony.is_holding());
        // 잡힌 펫이 커서를 따라오므로 끄는 동안에도 커서는 펫 위에 있다.
        assert!(tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, true)));
        tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, false));
        assert!(!colony.is_holding());
        assert!(colony.pets()[0].is_airborne());
    }

    #[test]
    fn press_before_overlay_takes_input_does_not_grab() {
        // 직전 틱에 펫 위가 아니었으면 오버레이가 입력을 받지 않아 클릭이 아래 창으로 갔다.
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, true));
        assert!(!colony.is_holding());
    }

    #[test]
    fn dragging_something_else_over_a_pet_is_not_intercepted() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y - 200.0, true));
        assert!(!tracker.update(&mut colony, pointer(x, y, true)));
        assert!(!colony.is_holding());
    }

    #[test]
    fn lost_pointer_releases_the_pet() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false));
        tracker.update(&mut colony, pointer(x, y, true));
        assert!(!tracker.update(&mut colony, None));
        assert!(!colony.is_holding());
    }

    #[test]
    fn resting_cursor_pets_but_a_pressed_one_does_not() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        // 다른 곳을 누른 채 끌고 와서 펫 위에 머물러도 쓰다듬지 않는다.
        tracker.update(&mut colony, pointer(x, y - 200.0, true));
        for _ in 0..30
        {
            tracker.update(&mut colony, pointer(x, y, true));
            colony.tick(DT);
        }
        assert_ne!(colony.pets()[0].behavior, Behavior::Petted);
        for _ in 0..30
        {
            tracker.update(&mut colony, pointer(x, y, false));
            colony.tick(DT);
        }
        assert_eq!(colony.pets()[0].behavior, Behavior::Petted);
    }

    #[test]
    fn overlay_is_chosen_by_monitor_under_pointer() {
        let overlays = [OverlayBinding { label: "a".into(), monitor: monitor(0, 0.0) }, OverlayBinding { label: "b".into(), monitor: monitor(1, 1000.0) }];
        assert_eq!(overlay_at(&overlays, 1500.0, 300.0).map(|overlay| overlay.label.as_str()), Some("b"));
        assert!(overlay_at(&overlays, 2500.0, 300.0).is_none());
    }
}
