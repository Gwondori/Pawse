//! 행동 지휘: 때가 되면 업체에게 펫들의 계획을 받아 무리에 넘긴다. 받지 못하면 펫은 전처럼 무작위로 움직인다.
//!
//! 계획 요청은 사용자의 말(대화)과 따로 간다. 계획을 받는 동안에도 펫에게 말을 걸 수 있다.
//! 로그에는 수(동물, 단계, 토큰)만 남기고 계획의 내용과 펫이 건넨 말은 남기지 않는다.

use std::sync::Arc;
use std::time::Instant;

use crate::ai::model::llm::{LlmError, LlmStop};
use crate::ai::service::director_service::{Facts, Schedule, Trigger};
use crate::ai::service::usage_service::Call;
use crate::ai::service::{plan_service, prompt_service, setup_service};
use crate::ai::{today, AiState};
use crate::habitat::HabitatState;
use crate::pet::model::event::PetEvent;

use super::commands::load_key;

/// 계획을 언제 받을지 기억하는 지휘자.
#[derive(Default)]
pub struct Director {
    schedule: Schedule,
    /// 지난번에 보았을 때 지휘가 켜져 있었다.
    was_on: bool,
}

/// 지휘 루프를 시작한다. 앱이 끝날 때까지 돈다. 지휘가 꺼져 있는 동안에는 무리에 쌓인 일만 비운다.
pub fn start(ai: Arc<AiState>, habitat: Arc<HabitatState>) {
    tauri::async_runtime::spawn(async move {
        let mut director = Director::default();
        let mut last = Instant::now();
        loop
        {
            tokio::time::sleep(ai.config.director_tick).await;
            let now = Instant::now();
            let dt = now.duration_since(last).as_secs_f64();
            last = now;
            director.step(&ai, &habitat, dt).await;
        }
    });
}

impl Director {
    /// dt초만큼 시간을 흘리고, 계획을 받을 때가 됐으면 받아서 무리에 넘긴다.
    pub async fn step(&mut self, ai: &Arc<AiState>, habitat: &HabitatState, dt: f64) {
        // 무리에 쌓인 일은 지휘가 꺼져 있어도 가져간다. 두었다가 켜면 묵은 일을 계획에 적게 된다.
        let events = habitat.colony().take_events();
        remember_lines(ai, habitat, &events);
        let settings = ai.settings();
        if !setup_service::can_direct(&settings) || ai.halted().is_some()
        {
            if std::mem::take(&mut self.was_on)
            {
                habitat.colony().clear_plans();
                log::info!("AI 행동 지휘를 멈춘다. 펫은 다시 무작위로 움직인다.");
            }
            return;
        }
        if !self.was_on
        {
            self.was_on = true;
            self.schedule = Schedule::default();
            log::info!("AI 행동 지휘를 시작한다: {}초마다, 하루 {}번까지", settings.direction.interval_seconds, settings.direction.daily_limit);
        }
        self.schedule.advance(dt);
        self.schedule.observe(&events);
        let facts = {
            let colony = habitat.colony();
            Facts {
                pets: colony.present_count(),
                present: colony.cursor_idle() < ai.config.idle_seconds,
                talking: ai.is_busy() || colony.pets().iter().any(|pet| pet.attention_left > 0.0),
                plans_today: ai.usage(&today()).today.plans,
            }
        };
        if let Some(trigger) = self.schedule.due(&facts, &settings.direction, &ai.config)
        {
            self.direct(ai, habitat, trigger).await;
        }
    }

    /// 계획 하나를 받아 무리에 넘긴다. 받지 못해도 펫은 하던 대로 움직이고, 다음 때에 다시 해 본다.
    /// 다시 보내도 소용없는 실패(키, 결제, 모델, 요청 모양)면 지휘를 멈추고 이유를 설정 창에 보인다.
    async fn direct(&mut self, ai: &Arc<AiState>, habitat: &HabitatState, trigger: Trigger) {
        let reasons = self.schedule.requested();
        let settings = ai.settings();
        let may_speak = self.schedule.may_speak(&settings.direction);
        let client = match ai.client()
        {
            Ok(client) => client,
            Err(reason) =>
            {
                ai.halt(reason);
                return;
            }
        };
        let stage = {
            let colony = habitat.colony();
            plan_service::stage(colony.pets(), |id| colony.pet_name(id).map(str::to_string), colony.surfaces(), prompt_service::now_text(&chrono::Local::now()))
        };
        let request = match plan_service::prepare(&ai.config, &settings, &stage, &reasons, &ai.turns(), may_speak)
        {
            Ok(request) => request,
            Err(reason) =>
            {
                log::warn!("AI 계획 요청을 만들지 못했다: {}", reason);
                return;
            }
        };
        // 키를 읽지 못하면(키체인에서 지워짐, 접근 거부) 멈춘다. 때마다 다시 읽으려 들면 키체인 확인 창이 거듭 뜬다.
        let key = match load_key(ai).await
        {
            Ok(key) => key,
            Err(reason) =>
            {
                log::warn!("AI 계획을 받지 못했다: {}", reason);
                ai.halt(reason);
                return;
            }
        };
        log::info!("AI 계획 요청({:?}): 모델 {}, 동물 {}마리, 있었던 일 {}개, 말 {}", trigger, request.model.id, stage.actors.len(), reasons.len(), if may_speak { "허락" } else { "없음" });
        let result = client.complete(&key, &request).await;
        ai.record_usage(&today(), Call::Plan, result.as_ref().ok());
        let reply = match result
        {
            Ok(reply) => reply,
            Err(error) =>
            {
                log::warn!("AI 계획을 받지 못했다: {}", error);
                if !error.retryable() && !matches!(error, LlmError::Timeout | LlmError::Malformed(_))
                {
                    ai.halt(error.to_string());
                }
                return;
            }
        };
        log::info!("AI 계획 답: 모델 {}, 입력 {}토큰(캐시에서 읽음 {}, 캐시에 씀 {}), 출력 {}토큰, 끝난 이유 {:?}", reply.model, reply.input_tokens, reply.cache_read_tokens, reply.cache_write_tokens, reply.output_tokens, reply.stop);
        if reply.stop == LlmStop::Refused
        {
            log::warn!("AI 계획을 쓰지 못했다: 업체의 안전 장치가 답하지 않았다.");
            return;
        }
        match plan_service::parse_plan(&reply.text, &stage, &ai.config, may_speak)
        {
            Ok(script) =>
            {
                let (steps, lines) = (script.steps(), script.lines);
                let accepted = habitat.colony().direct(script.plans.into_iter().map(|plan| (plan.id, plan.steps)).collect());
                if lines > 0
                {
                    self.schedule.spoke();
                }
                log::info!("AI 계획을 펫에게 넘겼다: 동물 {}마리, 단계 {}개, 말 {}마디", accepted, steps, lines);
            }
            // 최대 토큰에 걸려 끊긴 답도 여기로 온다(JSON이 끝나지 않는다).
            Err(reason) => log::warn!("AI 계획을 쓰지 못했다({:?}): {}", reply.stop, reason),
        }
    }
}

/// 펫이 계획대로 먼저 건넨 말을 대화 기록에 남긴다. 사용자가 이어서 말을 걸면 무엇에 대꾸하는지 알 수 있다.
fn remember_lines(ai: &AiState, habitat: &HabitatState, events: &[PetEvent]) {
    let at = chrono::Local::now().timestamp();
    let turns: Vec<_> = {
        let colony = habitat.colony();
        events
            .iter()
            .filter_map(|event| match event
            {
                PetEvent::Spoke { id, text } => colony.pets().iter().find(|pet| pet.id == *id).map(|pet| prompt_service::spoken_turn(&prompt_service::pet_label(colony.pet_name(*id), pet.species), text, at)),
                _ => None,
            })
            .collect()
    };
    if !turns.is_empty()
    {
        log::info!("펫이 먼저 말을 건넸다: {}마디", turns.len());
        ai.remember(turns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::controller::commands::tests::{block, habitat, ready_fixture, reply, Fixture};
    use crate::ai::model::dto::{Direction, Speaker};
    use crate::ai::service::setup_service;
    use crate::pet::model::pet::{Behavior, Fidget, Lounge};
    use serde_json::json;

    /// 지휘를 켜고, 먼저 말 걸기는 speak_first대로 둔 상태.
    fn directing(name: &str, speak_first: bool) -> Fixture {
        let fixture = ready_fixture(name);
        fixture.ai.update(|file| file.direction = Direction { enabled: true, interval_seconds: 120, daily_limit: 3, speak_first, speak_gap_minutes: 10 });
        fixture
    }

    /// 무리를 seconds초 진행한다.
    fn run(habitat: &HabitatState, seconds: f64) {
        for _ in 0..(seconds * 60.0).round() as usize
        {
            habitat.colony().tick(1.0 / 60.0);
        }
    }

    fn behavior(habitat: &HabitatState, id: u64) -> Behavior {
        habitat.colony().pets().iter().find(|pet| pet.id == id).unwrap().behavior
    }

    fn plan(steps: serde_json::Value) -> String {
        json!({ "plans": [{ "pet": 1, "steps": steps }] }).to_string()
    }

    /// 지휘자를 seconds초 흘린다. 요청을 보낼 때가 되면 보낸다.
    fn step(director: &mut Director, fixture: &Fixture, habitat: &HabitatState, seconds: f64) {
        block(director.step(&fixture.ai, habitat, seconds));
    }

    #[test]
    fn a_plan_is_asked_for_when_due_and_the_pet_carries_it_out_step_by_step() {
        let fixture = directing("direct", true);
        let (habitat, id) = habitat();
        // 커서가 움직인 지 얼마 안 됐다(사용자가 자리에 있다).
        habitat.colony().set_cursor(Some((10.0, 10.0)));
        let mut director = Director::default();
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "groom", "say": "털 좀 다듬어야지" }, { "do": "doze", "seconds": 30 }])), LlmStop::Done));

        // 켜진 뒤 처음 얼마 동안은 받지 않는다.
        step(&mut director, &fixture, &habitat, 1.0);
        assert!(fixture.llm.requests.lock().unwrap().is_empty());
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_warmup_seconds);
        let requests = fixture.llm.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].cache_system && requests[0].system == plan_service::system_prompt(""));
        assert!(requests[0].messages[0].text.contains("1번 이름 없는 토끼 — ") && requests[0].messages[0].text.contains("1번이 방금 화면에 놀러 왔다."), "{}", requests[0].messages[0].text);
        assert_eq!(fixture.ai.usage(&today()).today.plans, 1);

        // 서 있거나 걷던 펫은 계획을 바로 시작한다. 첫 단계의 말이 말풍선에 뜬다.
        run(&habitat, 0.1);
        assert_eq!(behavior(&habitat, id), Behavior::Fidget(Fidget::Groom));
        assert_eq!(habitat.colony().pets()[0].speech.as_ref().map(|speech| speech.text.to_string()).as_deref(), Some("털 좀 다듬어야지"));
        // 건넨 말은 대화 기록에 남는다.
        step(&mut director, &fixture, &habitat, 1.0);
        let turns = fixture.ai.turns();
        assert_eq!(turns.iter().map(|turn| (turn.speaker, turn.unprompted, turn.pet.as_str(), turn.text.as_str())).collect::<Vec<_>>(), [(Speaker::Pet, true, "이름 없는 토끼", "털 좀 다듬어야지")]);

        // 잔동작이 끝나면 다음 단계로 넘어가고, 단계가 떨어지면 계획이 비워진다.
        let fidget_seconds = habitat.colony().config().fidget_seconds;
        run(&habitat, fidget_seconds + 0.1);
        assert_eq!(behavior(&habitat, id), Behavior::Lounge(Lounge::Doze));
        assert!(habitat.colony().pets()[0].plan.is_none());

        // 간격이 지나기 전에는 다시 받지 않는다.
        step(&mut director, &fixture, &habitat, 60.0);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 1);
        // 간격이 지나면 다시 받는다. 방금 말을 건넸으므로 이번에는 말을 허락하지 않는다. 졸던 펫은 같은 몸짓이 첫 단계면 깨지 않고 이어 존다.
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "doze", "seconds": 40, "say": "쿨…" }, { "do": "look" }])), LlmStop::Done));
        step(&mut director, &fixture, &habitat, 60.0);
        let requests = fixture.llm.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].messages[0].text.contains("말: 이번에는 말을 하지 않는다") && requests[1].messages[0].text.contains("앉아서 졸고 있다"), "{}", requests[1].messages[0].text);
        assert!(requests[1].messages[0].text.contains("이름 없는 토끼(먼저 건넨 말): 털 좀 다듬어야지"), "{}", requests[1].messages[0].text);
        let pet = habitat.colony().pets()[0].clone();
        assert_eq!((pet.behavior, pet.behavior_left, pet.plan.as_ref().map(|plan| plan.remaining())), (Behavior::Lounge(Lounge::Doze), 40.0, Some(1)));
        // 허락하지 않은 말은 답에 있어도 하지 않는다.
        run(&habitat, 0.1);
        step(&mut director, &fixture, &habitat, 1.0);
        assert_eq!(fixture.ai.turns().len(), 1);
    }

    #[test]
    fn touching_a_pet_drops_its_plan_and_a_new_one_is_asked_for() {
        let fixture = directing("interrupt", false);
        let (habitat, id) = habitat();
        habitat.colony().set_cursor(Some((10.0, 10.0)));
        let mut director = Director::default();
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "wait", "seconds": 20 }, { "do": "sniff" }, { "do": "look" }])), LlmStop::Done));
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_warmup_seconds);
        run(&habitat, 0.1);
        assert_eq!(habitat.colony().pets()[0].plan.as_ref().map(|plan| plan.remaining()), Some(2));

        // 눌린 펫은 남은 계획을 버리고 놀라 뛴다.
        assert!(habitat.colony().poke(id));
        assert!(habitat.colony().pets()[0].plan.is_none());
        assert_eq!(behavior(&habitat, id), Behavior::Poked);
        // 요청한 지 얼마 안 됐으면 기다렸다가, 최소 간격이 지나면 정해 둔 간격 전이라도 새 계획을 받는다.
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "look" }])), LlmStop::Done));
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_settle_seconds);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 1);
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_min_gap_seconds);
        let requests = fixture.llm.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].messages[0].text.contains("사용자가 1번을 콕 눌렀다."), "{}", requests[1].messages[0].text);
    }

    #[test]
    fn nothing_is_asked_for_while_the_user_is_away_or_over_the_daily_limit() {
        let fixture = directing("limits", false);
        let (habitat, _) = habitat();
        let mut director = Director::default();
        // 커서가 오래 멈춰 있으면(자리에 없으면) 받지 않는다.
        habitat.colony().set_cursor(Some((10.0, 10.0)));
        run(&habitat, 1.0);
        let idle = fixture.ai.config.idle_seconds;
        {
            let mut colony = habitat.colony();
            let mut left = idle;
            while left > 0.0
            {
                colony.tick(0.5);
                left -= 0.5;
            }
        }
        step(&mut director, &fixture, &habitat, 200.0);
        assert!(fixture.llm.requests.lock().unwrap().is_empty());

        // 돌아오면 받고, 돌아왔다는 것을 적는다.
        habitat.colony().set_cursor(Some((50.0, 10.0)));
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "look" }])), LlmStop::Done));
        step(&mut director, &fixture, &habitat, 1.0);
        let requests = fixture.llm.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].messages[0].text.contains("한동안 자리를 비웠던 사용자가 돌아왔다."), "{}", requests[0].messages[0].text);

        // 하루 상한(3번)을 채우면 그날은 받지 않는다. 답을 쓰지 못한 요청도 센다.
        for _ in 0..2
        {
            fixture.llm.replies.lock().unwrap().push_back(reply("계획을 못 짜겠어", LlmStop::Done));
            step(&mut director, &fixture, &habitat, 120.0);
        }
        assert_eq!((fixture.llm.requests.lock().unwrap().len(), fixture.ai.usage(&today()).today.plans), (3, 3));
        step(&mut director, &fixture, &habitat, 120.0);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_refused_key_halts_directing_until_the_settings_change_and_turning_it_off_clears_the_plans() {
        let fixture = directing("halt", false);
        let (habitat, _) = habitat();
        habitat.colony().set_cursor(Some((10.0, 10.0)));
        let mut director = Director::default();
        // 잠깐의 실패(망, 한도)는 다음 때에 다시 해 본다.
        fixture.llm.replies.lock().unwrap().push_back(Err(LlmError::Network("proxy".to_string())));
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_warmup_seconds);
        assert_eq!(fixture.ai.halted(), None);
        // 키가 틀렸다는 답이면 멈추고 이유를 남긴다. 멈춘 동안에는 보내지 않는다.
        fixture.llm.replies.lock().unwrap().push_back(Err(LlmError::Auth));
        step(&mut director, &fixture, &habitat, 120.0);
        assert!(fixture.ai.view().direction.halted.unwrap().contains("키"));
        step(&mut director, &fixture, &habitat, 500.0);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 2);

        // 설정을 바꾸면 다시 해 본다.
        fixture.ai.update(|file| file.direction.interval_seconds = 90);
        assert_eq!(fixture.ai.halted(), None);
        fixture.llm.replies.lock().unwrap().push_back(reply(&plan(json!([{ "do": "wait", "seconds": 50 }, { "do": "look" }])), LlmStop::Done));
        step(&mut director, &fixture, &habitat, 1.0);
        step(&mut director, &fixture, &habitat, fixture.ai.config.plan_warmup_seconds);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 3);
        assert!(habitat.colony().pets()[0].plan.is_some());

        // 지휘를 끄면 남은 계획을 버린다.
        fixture.ai.update(|file| file.direction.enabled = false);
        assert!(!setup_service::can_direct(&fixture.ai.settings()));
        step(&mut director, &fixture, &habitat, 1.0);
        assert!(habitat.colony().pets()[0].plan.is_none());
        step(&mut director, &fixture, &habitat, 500.0);
        assert_eq!(fixture.llm.requests.lock().unwrap().len(), 3);
    }
}
