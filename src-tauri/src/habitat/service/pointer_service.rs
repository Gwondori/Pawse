//! 마우스로 펫을 잡아 옮기거나 찌르는(클릭) 입력 처리.
//!
//! 오버레이는 평소 마우스 입력을 아래 창으로 통과시키고, 커서가 펫 위에 있을 때만 입력을 받는다.
//! 그래서 오버레이가 입력을 받고 있던 동안(직전 틱에 펫 위에 있던 동안) 누른 클릭만 처리한다.
//! 누른 순간에는 끌기인지 클릭인지 모르므로, 커서가 움직이거나 오래 누르고 있으면 잡고 그 전에 떼면 찌른다.
//! 대화를 쓸 수 있을 때는 클릭 뒤 OS의 더블클릭 간격만큼 기다렸다가, 같은 펫을 한 번 더 누르면 말을 걸고 아니면 찌른다.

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

/// 한 번 클릭한 뒤, 두 번째 클릭이 올지 기다리는 펫.
#[derive(Debug, Clone, Copy)]
struct Click {
    id: u64,
    /// 첫 클릭을 뗀 뒤 지난 시간(초). 다시 누르고 있는 동안은 세지 않는다.
    elapsed: f64,
}

/// 직전 틱의 입력 상태를 기억해 누름과 뗌, 끌기와 클릭, 두 번 누르기를 판별한다.
#[derive(Debug)]
pub struct PointerTracker {
    was_pressed: bool,
    was_hovering: bool,
    press: Option<Press>,
    click: Option<Click>,
    /// 두 번 눌러 말을 걸려는 펫. 루프가 가져가 대화창을 연다.
    talk_request: Option<u64>,
    click_distance: f64,
    click_seconds: f64,
    double_click_seconds: f64,
}

impl Default for PointerTracker {
    fn default() -> Self {
        Self::new(&HabitatConfig::default())
    }
}

impl PointerTracker {
    pub fn new(config: &HabitatConfig) -> Self {
        Self {
            was_pressed: false,
            was_hovering: false,
            press: None,
            click: None,
            talk_request: None,
            click_distance: config.click_distance,
            click_seconds: config.click_time.as_secs_f64(),
            double_click_seconds: config.double_click_time.as_secs_f64(),
        }
    }

    /// 두 번 눌러 말을 걸려는 펫이 있으면 가져간다.
    pub fn take_talk_request(&mut self) -> Option<u64> {
        self.talk_request.take()
    }

    /// 포인터 입력을 무리에 반영한다. dt는 직전 호출 뒤 지난 시간(초)이다.
    /// talk_enabled는 대화를 쓸 수 있는지다. 쓸 수 없으면 두 번째 클릭을 기다리지 않고 클릭마다 바로 찌른다.
    /// 커서가 펫 위에 있어 오버레이가 입력을 받아야 하면 true를 반환한다.
    pub fn update(&mut self, colony: &mut Colony, pointer: Option<PointerState>, dt: f64, talk_enabled: bool) -> bool {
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
                self.click = None;
                return false;
            }
        };
        self.expire_click(colony, dt, talk_enabled);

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
                self.click_on(colony, press.id, talk_enabled);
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
        // 클릭한 펫을 곧바로 끌면 옮기려는 것이다. 기다리던 첫 클릭은 없던 일로 한다.
        if self.click.is_some_and(|click| click.id == press.id)
        {
            self.click = None;
        }
        if colony.grab(press.id, press.x, press.y)
        {
            log::debug!("개체 {} 를 잡았다.", press.id);
        }
    }

    /// 클릭 하나를 처리한다. 같은 펫의 두 번째 클릭이면 말을 걸고, 대화를 쓸 수 있으면 두 번째 클릭을 기다리고, 아니면 바로 찌른다.
    fn click_on(&mut self, colony: &mut Colony, id: u64, talk_enabled: bool) {
        match self.click.take()
        {
            Some(first) if first.id == id =>
            {
                log::debug!("개체 {} 를 두 번 눌렀다.", id);
                self.talk_request = Some(id);
            }
            waiting =>
            {
                // 다른 펫의 두 번째 클릭을 기다리던 중이었으면 그 클릭은 그냥 클릭이었다.
                if let Some(first) = waiting
                {
                    poke(colony, first.id);
                }
                if talk_enabled
                {
                    self.click = Some(Click { id, elapsed: 0.0 });
                }
                else
                {
                    poke(colony, id);
                }
            }
        }
    }

    /// 두 번째 클릭이 제때 오지 않았으면 첫 클릭을 그냥 클릭으로 보고 찌른다. 같은 펫을 다시 누르고 있는 동안은 기다린다.
    fn expire_click(&mut self, colony: &mut Colony, dt: f64, talk_enabled: bool) {
        let Some(click) = self.click.as_mut() else {
            return;
        };
        if self.press.is_some_and(|press| press.id == click.id)
        {
            return;
        }
        click.elapsed += dt;
        if click.elapsed > self.double_click_seconds || !talk_enabled
        {
            let id = click.id;
            self.click = None;
            poke(colony, id);
        }
    }
}

fn poke(colony: &mut Colony, id: u64) {
    if colony.poke(id)
    {
        log::debug!("개체 {} 를 찔렀다.", id);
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
        assert!(tracker.update(&mut colony, pointer(x, y, false), DT, false));
        // 누르기만 해서는 아직 끌기인지 클릭인지 모르므로 잡지 않는다.
        assert!(tracker.update(&mut colony, pointer(x, y, true), DT, false));
        assert!(!colony.is_holding());
        // 잡힌 펫이 커서를 따라오므로 끄는 동안에도 커서는 펫 위에 있다.
        assert!(tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, true), DT, false));
        assert!(colony.is_holding());
        let held = colony.pets()[0].clone();
        assert_eq!((held.x, held.y - 10.0), (x + 100.0, y - 100.0));
        tracker.update(&mut colony, pointer(x + 100.0, y - 100.0, false), DT, false);
        assert!(!colony.is_holding());
        assert!(colony.pets()[0].is_airborne());
    }

    #[test]
    fn holding_the_button_still_also_grabs() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, false);
        // 누른 첫 틱은 시간을 세지 않으므로, 경계에서 누적 오차가 생기지 않게 두 틱 더 누른다.
        let click = HabitatConfig::default().click_time.as_secs_f64();
        for _ in 0..(click / DT).round() as usize + 2
        {
            tracker.update(&mut colony, pointer(x, y, true), DT, false);
        }
        assert!(colony.is_holding());
    }

    #[test]
    fn a_quick_click_pokes_instead_of_grabbing() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, false);
        tracker.update(&mut colony, pointer(x, y, true), DT, false);
        // 클릭하는 동안 손이 조금 떨려도 클릭이다.
        tracker.update(&mut colony, pointer(x + 2.0, y, true), DT, false);
        assert!(tracker.update(&mut colony, pointer(x + 2.0, y, false), DT, false));
        assert!(!colony.is_holding());
        assert_eq!(colony.pets()[0].behavior, Behavior::Poked);
    }

    /// 펫 위에서 한 번 눌렀다 뗀다.
    fn click(tracker: &mut PointerTracker, colony: &mut Colony, x: f64, y: f64, talk_enabled: bool) {
        tracker.update(colony, pointer(x, y, true), DT, talk_enabled);
        tracker.update(colony, pointer(x, y, false), DT, talk_enabled);
    }

    #[test]
    fn a_second_click_in_time_asks_to_talk_instead_of_poking() {
        let (mut colony, x, y) = landed_colony();
        let id = colony.pets()[0].id;
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, true);
        click(&mut tracker, &mut colony, x, y, true);
        // 두 번째 클릭을 기다리는 동안에는 놀라지 않는다.
        assert_ne!(colony.pets()[0].behavior, Behavior::Poked);
        assert_eq!(tracker.take_talk_request(), None);
        click(&mut tracker, &mut colony, x, y, true);
        assert_eq!(tracker.take_talk_request(), Some(id));
        assert_eq!(tracker.take_talk_request(), None);
        // 말을 건 뒤에는 기다리던 클릭이 남지 않아, 시간이 지나도 놀라지 않는다.
        let wait = HabitatConfig::default().double_click_time.as_secs_f64();
        for _ in 0..(wait / DT).round() as usize + 2
        {
            tracker.update(&mut colony, pointer(x, y, false), DT, true);
        }
        assert_ne!(colony.pets()[0].behavior, Behavior::Poked);
    }

    #[test]
    fn a_single_click_pokes_once_the_wait_for_a_second_click_is_over() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, true);
        click(&mut tracker, &mut colony, x, y, true);
        let wait = HabitatConfig::default().double_click_time.as_secs_f64();
        for _ in 0..(wait / DT).round() as usize - 2
        {
            tracker.update(&mut colony, pointer(x, y, false), DT, true);
        }
        assert_ne!(colony.pets()[0].behavior, Behavior::Poked);
        for _ in 0..4
        {
            tracker.update(&mut colony, pointer(x, y, false), DT, true);
        }
        assert_eq!(colony.pets()[0].behavior, Behavior::Poked);
        assert_eq!(tracker.take_talk_request(), None);
    }

    #[test]
    fn dragging_right_after_a_click_moves_the_pet_without_poking_or_talking() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, true);
        click(&mut tracker, &mut colony, x, y, true);
        tracker.update(&mut colony, pointer(x, y, true), DT, true);
        tracker.update(&mut colony, pointer(x + 50.0, y, true), DT, true);
        assert!(colony.is_holding());
        tracker.update(&mut colony, pointer(x + 50.0, y, false), DT, true);
        assert_eq!(tracker.take_talk_request(), None);
        assert!(!colony.pets().iter().any(|pet| pet.behavior == Behavior::Poked));
    }

    #[test]
    fn a_waiting_click_becomes_a_poke_when_talking_is_turned_off() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, true);
        click(&mut tracker, &mut colony, x, y, true);
        tracker.update(&mut colony, pointer(x, y, false), DT, false);
        assert_eq!(colony.pets()[0].behavior, Behavior::Poked);
    }

    #[test]
    fn press_before_overlay_takes_input_does_nothing() {
        // 직전 틱에 펫 위가 아니었으면 오버레이가 입력을 받지 않아 클릭이 아래 창으로 갔다.
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, true), DT, false);
        tracker.update(&mut colony, pointer(x + 50.0, y, true), DT, false);
        assert!(!colony.is_holding());
        tracker.update(&mut colony, pointer(x, y, false), DT, false);
        assert_ne!(colony.pets()[0].behavior, Behavior::Poked);
    }

    #[test]
    fn dragging_something_else_over_a_pet_is_not_intercepted() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y - 200.0, true), DT, false);
        assert!(!tracker.update(&mut colony, pointer(x, y, true), DT, false));
        assert!(!colony.is_holding());
    }

    #[test]
    fn lost_pointer_releases_the_pet() {
        let (mut colony, x, y) = landed_colony();
        let mut tracker = PointerTracker::default();
        tracker.update(&mut colony, pointer(x, y, false), DT, false);
        tracker.update(&mut colony, pointer(x, y, true), DT, false);
        tracker.update(&mut colony, pointer(x + 50.0, y, true), DT, false);
        assert!(colony.is_holding());
        assert!(!tracker.update(&mut colony, None, DT, false));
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
        tracker.update(&mut colony, pointer(x, head_y - 200.0, true), DT, false);
        for offset in strokes
        {
            tracker.update(&mut colony, pointer(x + offset, head_y, true), DT, false);
            colony.tick(DT);
        }
        assert_ne!(colony.pets()[0].behavior, Behavior::Petted);
        for offset in strokes
        {
            tracker.update(&mut colony, pointer(x + offset, head_y, false), DT, false);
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
