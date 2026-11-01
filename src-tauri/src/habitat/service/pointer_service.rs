//! 마우스로 펫을 잡아 옮기거나 찌르는(클릭) 입력 처리.
//!
//! 오버레이는 평소 마우스 입력을 아래 창으로 통과시키고, 커서가 펫 위에 있을 때만 입력을 받는다.
//! 그래서 오버레이가 입력을 받고 있던 동안(직전 틱에 펫 위에 있던 동안) 누른 클릭만 처리한다.
//! 누른 순간에는 끌기인지 클릭인지 모르므로, 커서가 움직이거나 오래 누르고 있으면 잡고 그 전에 떼면 찌른다.

use crate::habitat::model::config::HabitatConfig;
use crate::habitat::model::dto::OverlayBinding;
use crate::habitat::model::input::PointerState;
use crate::pet::service::colony_service::Colony;

/// 눌렀지만 아직 끌기인지 클릭인지 정해지지 않은 펫.
#[derive(Debug, Clone, Copy)]
struct Press {
    id: u64,
    /// 누른 위치(전역 point). 잡을 때 이 위치를 잡은 지점으로 삼는다.
    x: f64,
    y: f64,
    /// 누른 뒤 지난 시간(초).
    elapsed: f64,
}

/// 직전 틱의 입력 상태를 기억해 누름과 뗌, 끌기와 클릭을 판별한다.
#[derive(Debug)]
pub struct PointerTracker {
    was_pressed: bool,
    was_hovering: bool,
    press: Option<Press>,
    click_distance: f64,
    click_seconds: f64,
}

impl Default for PointerTracker {
    fn default() -> Self {
        Self::new(&HabitatConfig::default())
    }
}

impl PointerTracker {
    pub fn new(config: &HabitatConfig) -> Self {
        Self { was_pressed: false, was_hovering: false, press: None, click_distance: config.click_distance, click_seconds: config.click_time.as_secs_f64() }
    }

    /// 포인터 입력을 무리에 반영한다. dt는 직전 호출 뒤 지난 시간(초)이다.
    /// 커서가 펫 위에 있어 오버레이가 입력을 받아야 하면 true를 반환한다.
    pub fn update(&mut self, colony: &mut Colony, pointer: Option<PointerState>, dt: f64) -> bool {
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
                self.press = None;
                return false;
            }
        };

        // 버튼을 누르고 있는 동안(펫을 들었거나 다른 것을 끄는 중)에는 쓰다듬는 것으로 치지 않는다.
        colony.set_cursor(Some((pointer.x, pointer.y)).filter(|_| !pointer.pressed));
        if pointer.pressed
        {
            if !self.was_pressed && self.was_hovering
            {
                self.press = colony.pet_at(pointer.x, pointer.y).map(|id| Press { id, x: pointer.x, y: pointer.y, elapsed: 0.0 });
            }
            else if let Some(press) = self.press.as_mut()
            {
                press.elapsed += dt;
            }
            self.start_drag(colony, pointer);
            colony.move_held(pointer.x, pointer.y);
        }
        else
        {
            // 잡기 전에 뗐으면 클릭이다.
            if let Some(press) = self.press.take()
            {
                if colony.poke(press.id)
                {
                    log::debug!("개체 {} 를 찔렀다.", press.id);
                }
            }
            release(colony);
        }
        self.was_pressed = pointer.pressed;
        // 다른 곳을 누른 채 끌면서 펫 위를 지나갈 때는 입력을 가로채지 않는다.
        let own_press = colony.is_holding() || self.press.is_some();
        self.was_hovering = (!pointer.pressed || own_press) && colony.pet_at(pointer.x, pointer.y).is_some();
        self.was_hovering
    }

    /// 누른 채 커서가 click_distance보다 움직였거나 click_time보다 오래 눌렀으면 끌기로 보고 펫을 잡는다.
    fn start_drag(&mut self, colony: &mut Colony, pointer: PointerState) {
        let Some(press) = self.press else {
            return;
        };
        let moved = (pointer.x - press.x).hypot(pointer.y - press.y);
        if moved <= self.click_distance && press.elapsed < self.click_seconds
        {
            return;
        }
        self.press = None;
        if colony.grab(press.id, press.x, press.y)
        {
            log::debug!("개체 {} 를 잡았다.", press.id);
        }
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
        MonitorArea { index, bounds, work: Rect::new(x, 25.0, 1000.0, 700.0), scale: 1.0 }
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
    fn dragging_after_hover_grabs_and_release_drops() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        assert!(tracker.update(&mut colony, pointer(x, y, false), DT));
        // 누르기만 해서는 아직 끌기인지 클릭인지 모르므로 잡지 않는다.
        assert!(tracker.update(&mut colony, pointer(x, y, true), DT));
        assert!(!colony.is_holding());
        // 잡힌 펫이 커서를 따라오므로 끄는 동안에도 커서는 펫 위에 있다.
        assert!(tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, true), DT));
        assert!(colony.is_holding());
        let held = colony.pets()[0].clone();
        assert_eq!((held.x, held.y - 10.0), (x + 100.0, y - 100.0));
        tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, false), DT);
        assert!(!colony.is_holding());
        assert!(colony.pets()[0].is_airborne());
    }

    #[test]
    fn holding_the_button_still_also_grabs() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT);
        // 누른 첫 틱은 시간을 세지 않으므로, 경계에서 누적 오차가 생기지 않게 두 틱 더 누른다.
        let click = HabitatConfig::default().click_time.as_secs_f64();
        for _ in 0..(click / DT).round() as usize + 2
        {
            tracker.update(&mut colony, pointer(x, y, true), DT);
        }
        assert!(colony.is_holding());
    }

    #[test]
    fn a_quick_click_pokes_instead_of_grabbing() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT);
        tracker.update(&mut colony, pointer(x, y, true), DT);
        // 클릭하는 동안 손이 조금 떨려도 클릭이다.
        tracker.update(&mut colony, pointer(x + 2.0, y, true), DT);
        assert!(tracker.update(&mut colony, pointer(x + 2.0, y, false), DT));
        assert!(!colony.is_holding());
        assert_eq!(colony.pets()[0].behavior, Behavior::Poked);
    }

    #[test]
    fn press_before_overlay_takes_input_does_nothing() {
        // 직전 틱에 펫 위가 아니었으면 오버레이가 입력을 받지 않아 클릭이 아래 창으로 갔다.
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, true), DT);
        tracker.update(&mut colony, pointer(x + 50.0, y, true), DT);
        assert!(!colony.is_holding());
        tracker.update(&mut colony, pointer(x, y, false), DT);
        assert_ne!(colony.pets()[0].behavior, Behavior::Poked);
    }

    #[test]
    fn dragging_something_else_over_a_pet_is_not_intercepted() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y - 200.0, true), DT);
        assert!(!tracker.update(&mut colony, pointer(x, y, true), DT));
        assert!(!colony.is_holding());
    }

    #[test]
    fn lost_pointer_releases_the_pet() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT);
        tracker.update(&mut colony, pointer(x, y, true), DT);
        tracker.update(&mut colony, pointer(x + 50.0, y, true), DT);
        assert!(colony.is_holding());
        assert!(!tracker.update(&mut colony, None, DT));
        assert!(!colony.is_holding());
    }

    #[test]
    fn stroking_pets_but_not_with_a_button_pressed() {
        let (mut colony, x, _) = landed_colony();
        // 머리 높이(발에서 위로 70pt)에서 가로로 왔다 갔다 한다.
        let head_y = colony.pets()[0].y - 70.0;
        let strokes = [-10.0, 0.0, 10.0, 0.0, -10.0, 0.0, 10.0, 0.0];
        let mut tracker = PointerTracker::default();
        // 다른 곳을 누른 채 끌고 와서 머리 위를 왔다 갔다 해도 쓰다듬지 않는다.
        tracker.update(&mut colony, pointer(x, head_y - 200.0, true), DT);
        for offset in strokes
        {
            tracker.update(&mut colony, pointer(x + offset, head_y, true), DT);
            colony.tick(DT);
        }
        assert_ne!(colony.pets()[0].behavior, Behavior::Petted);
        for offset in strokes
        {
            tracker.update(&mut colony, pointer(x + offset, head_y, false), DT);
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
