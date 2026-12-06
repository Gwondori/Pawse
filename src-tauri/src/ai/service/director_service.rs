//! 행동 계획을 언제 새로 받을지 정한다. 시간은 밖에서 흘려 주고(advance), 요청을 보내는 일은 컨트롤러가 한다.
//!
//! 계획은 정해 둔 간격마다 받는다. 사용자가 펫을 만지거나 새 펫이 오면 그 일이 가라앉은 뒤 간격을 기다리지 않고 받는다.
//! 사용자가 자리에 없거나, 펫에게 말을 걸고 있거나, 하루 상한을 채웠으면 받지 않는다. 그동안 펫은 무작위로 움직인다.

use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::Direction;
use crate::ai::service::plan_service::{Reason, ReasonKind};
use crate::pet::model::event::PetEvent;

/// 계획을 받을지 정할 때 보는 지금 형편.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// 계획을 받을 펫의 수.
    pub pets: usize,
    /// 사용자가 자리에 있다(커서가 한동안 멈춰 있지 않았다).
    pub present: bool,
    /// 사용자가 펫에게 말을 걸고 있다(대화창을 열었거나 답을 기다리는 중).
    pub talking: bool,
    /// 오늘 받은 계획의 수.
    pub plans_today: u64,
}

/// 계획을 새로 받게 된 까닭.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// 지휘를 켠 뒤 처음 받는다.
    First,
    /// 정해 둔 간격이 지났다.
    Interval,
    /// 사용자가 펫을 만졌거나 새 펫이 왔다.
    Event,
}

#[derive(Debug, Clone, Default)]
pub struct Schedule {
    /// 지휘가 켜진 뒤 지난 시간(초).
    running: f64,
    /// 마지막으로 계획을 부탁한 뒤 지난 시간(초). 아직 부탁한 적이 없으면 None이다.
    since_request: Option<f64>,
    /// 다음 계획 요청에 적을, 그동안 있었던 일.
    pending: Vec<Reason>,
    /// 곧 새 계획을 받아야 하는 일이 마지막으로 있은 뒤 지난 시간(초). 그런 일이 없으면 None이다.
    since_urgent: Option<f64>,
    /// 펫이 먼저 말을 건넨 뒤 지난 시간(초). 건넨 적이 없으면 None이다.
    since_spoke: Option<f64>,
    /// 지난번에 보았을 때 사용자가 자리에 없었다.
    was_away: bool,
}

/// 일을 계획 요청에 적을 까닭으로 바꾼다. 곧 새 계획을 받아야 하는 일인지도 함께 준다.
/// 펫이 한 말은 까닭이 아니다(대화 기록에 남긴다).
fn reason_of(event: &PetEvent) -> Option<(Reason, bool)> {
    let (kind, pet, urgent) = match event
    {
        PetEvent::Petted(id) => (ReasonKind::Petted, *id, true),
        PetEvent::Poked(id) => (ReasonKind::Poked, *id, true),
        PetEvent::Dropped(id) => (ReasonKind::Dropped, *id, true),
        PetEvent::Arrived(id) => (ReasonKind::Arrived, *id, true),
        // 떠난 것과 스스로 깬 것은 다음 계획에 적기만 한다. 이 일들로 요청을 앞당기면 요청이 간격보다 훨씬 잦아진다.
        PetEvent::Departing(id) => (ReasonKind::Departing, *id, false),
        PetEvent::Woke(id) => (ReasonKind::Woke, *id, false),
        PetEvent::Spoke { .. } => return None,
    };
    Some((Reason { kind, pet }, urgent))
}

impl Schedule {
    /// 시간을 dt초만큼 흘린다.
    pub fn advance(&mut self, dt: f64) {
        self.running += dt;
        for timer in [&mut self.since_request, &mut self.since_urgent, &mut self.since_spoke].into_iter().flatten()
        {
            *timer += dt;
        }
    }

    /// 무리에서 있었던 일을 받아 둔다. 같은 일은 한 번만 적는다.
    pub fn observe(&mut self, events: &[PetEvent]) {
        for (reason, urgent) in events.iter().filter_map(reason_of)
        {
            if !self.pending.contains(&reason)
            {
                self.pending.push(reason);
            }
            if urgent
            {
                self.since_urgent = Some(0.0);
            }
        }
    }

    /// 지금 계획을 새로 받아야 하면 그 까닭을 반환한다.
    pub fn due(&mut self, facts: &Facts, direction: &Direction, config: &AiConfig) -> Option<Trigger> {
        if !facts.present
        {
            self.was_away = true;
            return None;
        }
        if std::mem::take(&mut self.was_away)
        {
            let returned = Reason { kind: ReasonKind::Returned, pet: 0 };
            if !self.pending.contains(&returned)
            {
                self.pending.push(returned);
            }
        }
        if facts.pets == 0 || facts.talking || facts.plans_today >= u64::from(direction.daily_limit) || self.running < config.plan_warmup_seconds
        {
            return None;
        }
        let Some(since_request) = self.since_request else {
            return Some(Trigger::First);
        };
        if since_request >= f64::from(direction.interval_seconds)
        {
            return Some(Trigger::Interval);
        }
        let settled = self.since_urgent.is_some_and(|since| since >= config.plan_settle_seconds);
        (settled && since_request >= config.plan_min_gap_seconds).then_some(Trigger::Event)
    }

    /// 계획을 부탁했음을 적고, 요청에 적을 그동안의 일을 가져간다.
    pub fn requested(&mut self) -> Vec<Reason> {
        self.since_request = Some(0.0);
        self.since_urgent = None;
        std::mem::take(&mut self.pending)
    }

    /// 이번 계획에서 펫이 먼저 말을 건네도 되는지. 먼저 말 걸기가 켜져 있고 지난번에 건넨 뒤 정해 둔 간격이 지났어야 한다.
    pub fn may_speak(&self, direction: &Direction) -> bool {
        direction.speak_first && self.since_spoke.is_none_or(|since| since >= f64::from(direction.speak_gap_minutes) * 60.0)
    }

    /// 말이 든 계획을 펫들에게 넘겼음을 적는다. 다음 말까지의 간격을 여기서부터 잰다.
    pub fn spoke(&mut self) {
        self.since_spoke = Some(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direction() -> Direction {
        Direction { enabled: true, interval_seconds: 120, daily_limit: 5, speak_first: true, speak_gap_minutes: 10 }
    }

    fn facts() -> Facts {
        Facts { pets: 2, present: true, talking: false, plans_today: 0 }
    }

    fn config() -> AiConfig {
        AiConfig { plan_warmup_seconds: 15.0, plan_settle_seconds: 6.0, plan_min_gap_seconds: 30.0, ..AiConfig::default() }
    }

    #[test]
    fn the_first_plan_waits_for_the_warm_up_and_later_ones_for_the_interval() {
        let (config, direction) = (config(), direction());
        let mut schedule = Schedule::default();
        schedule.advance(14.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        schedule.advance(1.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::First));
        assert!(schedule.requested().is_empty());
        schedule.advance(119.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        schedule.advance(1.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::Interval));
    }

    #[test]
    fn touching_a_pet_brings_the_next_plan_forward_once_things_settle() {
        let (config, direction) = (config(), direction());
        let mut schedule = Schedule::default();
        schedule.advance(20.0);
        schedule.requested();
        // 요청한 지 얼마 안 됐으면 가라앉았어도 최소 간격을 기다린다.
        schedule.advance(10.0);
        schedule.observe(&[PetEvent::Petted(3), PetEvent::Petted(3), PetEvent::Spoke { id: 3, text: "안녕".into() }]);
        schedule.advance(6.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        // 쓰다듬기가 이어지는 동안은 가라앉지 않은 것이다.
        schedule.advance(13.0);
        schedule.observe(&[PetEvent::Petted(3), PetEvent::Dropped(4)]);
        schedule.advance(5.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        schedule.advance(1.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::Event));
        assert_eq!(schedule.requested(), [Reason { kind: ReasonKind::Petted, pet: 3 }, Reason { kind: ReasonKind::Dropped, pet: 4 }]);
        // 가져간 일은 다시 주지 않고, 그 일로 또 앞당기지도 않는다.
        schedule.advance(40.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        assert!(schedule.requested().is_empty());
    }

    #[test]
    fn a_pet_that_left_or_woke_is_only_noted_for_the_next_plan() {
        let (config, direction) = (config(), direction());
        let mut schedule = Schedule::default();
        schedule.advance(20.0);
        schedule.requested();
        schedule.observe(&[PetEvent::Woke(1), PetEvent::Departing(2)]);
        schedule.advance(60.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), None);
        schedule.advance(60.0);
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::Interval));
        assert_eq!(schedule.requested(), [Reason { kind: ReasonKind::Woke, pet: 1 }, Reason { kind: ReasonKind::Departing, pet: 2 }]);
    }

    #[test]
    fn no_plan_is_asked_for_while_the_user_is_away_talking_or_over_the_daily_limit() {
        let (config, direction) = (config(), direction());
        let mut schedule = Schedule::default();
        schedule.advance(500.0);
        for blocked in [Facts { present: false, ..facts() }, Facts { talking: true, ..facts() }, Facts { pets: 0, ..facts() }, Facts { plans_today: 5, ..facts() }]
        {
            assert_eq!(schedule.due(&blocked, &direction, &config), None, "{:?}", blocked);
        }
        // 자리를 비웠다 돌아오면 그 일을 다음 계획에 적는다(한 번만).
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::First));
        assert_eq!(schedule.due(&facts(), &direction, &config), Some(Trigger::First));
        assert_eq!(schedule.requested(), [Reason { kind: ReasonKind::Returned, pet: 0 }]);
        // 하루 상한에 닿기 전까지는 간격마다 받는다.
        schedule.advance(120.0);
        assert_eq!(schedule.due(&Facts { plans_today: 5, ..facts() }, &direction, &config), None);
        assert_eq!(schedule.due(&Facts { plans_today: 4, ..facts() }, &direction, &config), Some(Trigger::Interval));
    }

    #[test]
    fn a_pet_speaks_first_only_when_allowed_and_not_too_soon_after_the_last_time() {
        let direction = direction();
        let mut schedule = Schedule::default();
        assert!(schedule.may_speak(&direction));
        assert!(!schedule.may_speak(&Direction { speak_first: false, ..direction.clone() }));
        schedule.spoke();
        schedule.advance(599.0);
        assert!(!schedule.may_speak(&direction));
        schedule.advance(1.0);
        assert!(schedule.may_speak(&direction));
    }
}
