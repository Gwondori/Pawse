//! 행동 계획: 화면의 동물들과 방금 있었던 일을 요청으로 적고, 받은 답에서 동물마다 할 일을 읽는다.
//!
//! system에는 요청마다 같은 것(계획 짜는 방법, 사용자의 추가 프롬프트)만 두어 업체의 캐시에 들어가게 하고,
//! 요청마다 달라지는 것(시각, 동물들이 하는 일, 방금 있었던 일, 최근 대화)은 사용자 메시지에 적는다.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::{AiFile, Speaker, Turn};
use crate::ai::model::llm::{LlmMessage, LlmRequest, LlmRole};
use crate::ai::service::prompt_service::{self, PetBrief};
use crate::pet::model::pet::{Gesture, Heading, Pet, PlanStep, Speech};
use crate::pet::model::species::Species;
use crate::pet::service::spacing_service;
use crate::world::model::dto::Surface;

/// 제자리에 서 있는 단계의 이름.
const WAIT: &str = "wait";
const LEFT: &str = "left";
const RIGHT: &str = "right";

/// 계획을 받을 동물 한 마리.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    /// 요청에서 이 동물을 가리키는 번호. 1부터 센다.
    pub number: u32,
    pub id: u64,
    pub species: Species,
    pub brief: PetBrief,
}

/// 계획 요청에 적는 지금 화면.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub actors: Vec<Actor>,
    /// 같은 발판의 이어진 구간에 함께 있는 동물들의 번호. 왼쪽부터 적는다. 혼자 있는 동물은 넣지 않는다.
    pub groups: Vec<Vec<u32>>,
    /// 집으로 돌아가는 중이라 계획을 받지 않는 동물의 ID와 이름.
    pub leaving: Vec<(u64, String)>,
    /// 사용자의 지금 시각. prompt_service::now_text로 만든다.
    pub now: String,
}

/// 새 계획을 받는 까닭이 된 일의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonKind {
    Petted,
    Poked,
    Dropped,
    Arrived,
    Departing,
    Woke,
    /// 한동안 자리를 비웠던 사용자가 돌아왔다. 어느 펫의 일도 아니다.
    Returned,
}

/// 새 계획을 받는 까닭이 된 일. pet은 그 일을 겪은 펫의 ID다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reason {
    pub kind: ReasonKind,
    pub pet: u64,
}

/// 펫 한 마리의 계획.
#[derive(Debug, Clone, PartialEq)]
pub struct PetPlan {
    pub id: u64,
    pub steps: Vec<PlanStep>,
}

/// 답에서 읽은 계획 전체.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub plans: Vec<PetPlan>,
    /// 계획에 든 먼저 건넬 말의 수.
    pub lines: usize,
}

impl Script {
    pub fn steps(&self) -> usize {
        self.plans.iter().map(|plan| plan.steps.len()).sum()
    }
}

/// 지금 화면을 계획 요청에 적을 모양으로 만든다. name_of는 펫의 이름을 준다(이름이 없으면 None).
/// 떠나는 펫은 계획을 받지 않는다. 번호는 ID가 작은 펫부터 1번이다.
pub fn stage(pets: &[Pet], name_of: impl Fn(u64) -> Option<String>, surfaces: &[Surface], now: String) -> Stage {
    let mut present: Vec<&Pet> = pets.iter().filter(|pet| !pet.departing).collect();
    present.sort_by_key(|pet| pet.id);
    let actors: Vec<Actor> = present.iter().zip(1..).map(|(pet, number)| Actor { number, id: pet.id, species: pet.species, brief: prompt_service::brief(pet, name_of(pet.id).as_deref()) }).collect();
    // 같은 구간에 있는 펫끼리 묶는다. 같은 구간에 있다는 것은 서로 통하는 관계라 먼저 만난 무리에 넣으면 된다.
    let mut groups: Vec<Vec<&Pet>> = Vec::new();
    for pet in &present
    {
        match groups.iter_mut().find(|group| spacing_service::shared_span(group[0], pet, surfaces).is_some())
        {
            Some(group) => group.push(pet),
            None => groups.push(vec![pet]),
        }
    }
    let number_of = |pet: &Pet| actors.iter().find(|actor| actor.id == pet.id).map_or(0, |actor| actor.number);
    let groups = groups
        .into_iter()
        .filter(|group| group.len() > 1)
        .map(|mut group| {
            group.sort_by(|a, b| a.x.total_cmp(&b.x));
            group.into_iter().map(number_of).collect()
        })
        .collect();
    let leaving = pets.iter().filter(|pet| pet.departing).map(|pet| (pet.id, prompt_service::pet_label(name_of(pet.id).as_deref(), pet.species))).collect();
    Stage { actors, groups, leaving, now }
}

/// 계획을 짜는 방법을 적은 시스템 프롬프트. 요청마다 같아야 업체의 캐시에서 다시 읽힌다.
/// 그래서 시각이나 동물 이름처럼 달라지는 것은 넣지 않는다. 사용자의 추가 프롬프트는 고치기 전까지 같으므로 끝에 붙인다.
pub fn system_prompt(extra: &str) -> String {
    let mut text = format!(
        "너는 데스크톱 펫 앱의 화면 위에 사는 작은 동물들의 하루를 짜 주는 연출가다. 이 동물들은 사용자의 화면 아래쪽과 창 위에서 지낸다. \
사용자는 제 할 일을 하면서 곁눈으로 이 동물들을 본다.\n\n\
네가 할 일은 동물마다 앞으로 잠깐 동안 할 일을 순서대로 적은 계획을 짜는 것이다. 앱은 계획의 단계를 하나씩 차례로 실행한다. \
떨어지기와 착지, 사용자가 쓰다듬거나 들어 올릴 때의 반응, 가까이 온 두 동물의 코 인사 같은 몸의 반사는 앱이 알아서 하므로 계획에 넣지 않는다. \
사용자가 어느 동물을 만지면 그 동물의 남은 계획은 버려지고, 곧 새 계획을 부탁받는다.\n\n\
계획은 JSON으로 답한다. \"plans\"에 동물마다 하나씩 넣는다. \"pet\"에는 사용자 메시지에 적힌 그 동물의 번호를, \"steps\"에는 할 일을 순서대로 적는다. 단계 하나에 적는 것:\n\
- \"do\": 할 몸짓. {wait} 제자리에 서 있기, {glossary}.\n\
- \"seconds\": 그 몸짓을 이어 갈 시간(초). {wait}, walk, run, doze, sleep, roll에만 적는다. \
look, sniff, groom은 한 번에 4초쯤, startle은 3초쯤으로 정해져 있어 적지 않는다. 걷기는 몇 초, 달리기는 한두 초면 충분하고, 발판 끝에 닿으면 앱이 멈춰 세운다.\n\
- \"direction\": walk와 run의 방향. {left}나 {right}. 적지 않으면 지금 보는 쪽으로 간다.\n\
- \"toward\": walk와 run에서 다가갈 동물의 번호. 적으면 그 동물 쪽으로 가서 가까이에서 멈춘다. \
같은 자리에 함께 있는 동물에게만 갈 수 있다. 서 있거나 걷던 둘이 가까워지면 앱이 코 인사를 시킨다.\n\
- \"say\": 그 단계를 시작하면서 머리 위 말풍선에 띄울 말. 아래 \"말에 대하여\"를 따른다.\n\n\
계획을 짤 때:\n\
- 동물마다 \"이번 계획의 길이\"만큼의 시간을 채운다. 단계는 동물마다 서너 개에서 여덟 개쯤이면 된다. 오래 쉬는 단계 하나가 긴 시간을 채워도 된다.\n\
- 그 동물이 할 수 있는 몸짓만 쓴다. 동물마다 적혀 있다.\n\
- 지금 하는 일에서 자연스럽게 이어지게 한다. 졸거나 자는 동물을 일부러 깨울 필요는 없다. 계속 쉬게 하려면 같은 몸짓을 첫 단계로 적는다.\n\
- 진짜 동물처럼 느긋하게 짠다. 걷다가 멈춰 둘러보고, 킁킁거리고, 한참 쉬는 식으로 섞는다. 달리기와 놀라 뛰기는 눈에 띄므로 가끔만 쓴다. 동물마다 다르게, 지난번과도 다르게 짠다.\n\
- 시각과 요일, 방금 있었던 일, 최근 대화를 살린다. 밤늦게는 더 자주 졸고 잔다. 쓰다듬어 준 뒤에는 기분이 좋다.\n\
- 동물끼리 어울리게 해도 좋다. 한 마리가 다른 마리에게 다가가거나, 가까이에서 나란히 쉬거나.\n\n\
말에 대하여:\n\
- 말풍선은 사용자의 눈길을 끈다. 사용자는 대개 일하는 중이므로, 사용자 메시지의 \"말\" 줄이 허락할 때만, 꼭 하고 싶은 한마디만 건넨다. 허락하지 않으면 어느 단계에도 \"say\"를 적지 않는다.\n\
- 한두 문장으로 짧게, 그 동물답게 작고 다정하게 한다. 최근 대화에서 사용자가 쓴 언어로 하고, 최근 대화가 없으면 한국어로 한다. 마크다운이나 목록 기호는 그대로 보이므로 쓰지 않는다.\n\
- 사용자에게 건네는 말이어도 좋고, 혼잣말이나 다른 동물에게 하는 말이어도 좋다. 사실을 지어내지 않는다. 사용자의 화면에 무엇이 떠 있는지는 알지 못하므로 아는 척하지 않는다.",
        wait = WAIT,
        glossary = prompt_service::action_glossary(),
        left = LEFT,
        right = RIGHT,
    );
    let extra = extra.trim();
    if !extra.is_empty()
    {
        text.push_str(&format!("\n\n사용자가 덧붙인 부탁:\n{}", extra));
    }
    text
}

/// 계획의 답이 따라야 할 JSON 스키마. 화면의 동물과 상관없이 같아야 업체가 한 번 만든 문법을 다시 쓴다.
/// 업체의 구조화 출력은 숫자 범위나 배열 길이 제한을 받지 않으므로, 그런 것은 parse_plan이 맞춘다.
pub fn plan_schema() -> Value {
    let names: Vec<&str> = std::iter::once(WAIT).chain(prompt_service::action_names()).collect();
    json!({
        "type": "object",
        "properties": {
            "plans": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "pet": { "type": "integer", "description": "동물의 번호" },
                        "steps": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "do": { "type": "string", "enum": names, "description": "할 몸짓" },
                                    "seconds": { "type": "number", "description": "이어 갈 시간(초)" },
                                    "direction": { "type": "string", "enum": [LEFT, RIGHT], "description": "walk, run의 방향" },
                                    "toward": { "type": "integer", "description": "walk, run에서 다가갈 동물의 번호" },
                                    "say": { "type": "string", "description": "말풍선에 띄울 말" },
                                },
                                "required": ["do"],
                                "additionalProperties": false,
                            },
                        },
                    },
                    "required": ["pet", "steps"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["plans"],
        "additionalProperties": false,
    })
}

/// 일 하나를 요청에 적을 글로 만든다. 지금 화면에 없는 펫의 일이면 None이다.
fn reason_text(reason: &Reason, stage: &Stage) -> Option<String> {
    let number = stage.actors.iter().find(|actor| actor.id == reason.pet).map(|actor| actor.number);
    match reason.kind
    {
        ReasonKind::Returned => Some("한동안 자리를 비웠던 사용자가 돌아왔다.".to_string()),
        ReasonKind::Departing => stage.leaving.iter().find(|(id, _)| *id == reason.pet).map(|(_, label)| format!("집으로 돌아간 동물: {}.", label)),
        ReasonKind::Petted => number.map(|number| format!("사용자가 {}번을 쓰다듬어 주었다.", number)),
        ReasonKind::Poked => number.map(|number| format!("사용자가 {}번을 콕 눌렀다.", number)),
        ReasonKind::Dropped => number.map(|number| format!("사용자가 {}번을 들어 올렸다가 내려놓았다.", number)),
        ReasonKind::Arrived => number.map(|number| format!("{}번이 방금 화면에 놀러 왔다.", number)),
        ReasonKind::Woke => number.map(|number| format!("{}번이 쉬다가 스스로 깼다.", number)),
    }
}

/// 요청마다 달라지는 것을 적은 사용자 메시지. seconds는 동물마다 채울 시간이다.
pub fn brief(stage: &Stage, reasons: &[Reason], turns: &[Turn], seconds: u32, may_speak: bool, config: &AiConfig) -> String {
    let speech = if may_speak
    {
        format!("이번에는 꼭 하고 싶은 말이 있으면 계획 전체에서 {}마디까지 건네도 된다. 없으면 하지 않는다.", config.plan_max_lines)
    }
    else
    {
        "이번에는 말을 하지 않는다(\"say\"를 적지 않는다).".to_string()
    };
    let mut text = format!("지금: {}\n이번 계획의 길이: 동물마다 약 {}초\n말: {}\n\n동물:", stage.now, seconds, speech);
    for actor in &stage.actors
    {
        text.push_str(&format!("\n{}번 {} — {}. 할 수 있는 몸짓: {}, {}", actor.number, actor.brief.label, actor.brief.doing, WAIT, actor.brief.actions.join(", ")));
    }
    let groups: Vec<String> = stage.groups.iter().map(|group| group.iter().map(|number| format!("{}번", number)).collect::<Vec<_>>().join("·")).collect();
    text.push_str(&format!("\n같은 자리에 함께 있는 동물(왼쪽부터): {}", if groups.is_empty() { "없음".to_string() } else { groups.join(" / ") }));
    let happened: Vec<String> = reasons.iter().filter_map(|reason| reason_text(reason, stage)).collect();
    if !happened.is_empty()
    {
        text.push_str("\n\n방금 있었던 일:");
        for line in happened
        {
            text.push_str(&format!("\n- {}", line));
        }
    }
    let recent = &turns[turns.len().saturating_sub(config.plan_history_turns)..];
    if !recent.is_empty()
    {
        text.push_str("\n\n최근 대화:");
        for turn in recent
        {
            let said: String = turn.text.chars().take(config.plan_line_chars).collect();
            let line = match turn.speaker
            {
                Speaker::User => format!("사용자 → {}: {}", turn.pet, said),
                Speaker::Pet if turn.unprompted => format!("{}(먼저 건넨 말): {}", turn.pet, said),
                Speaker::Pet => format!("{}: {}", turn.pet, said),
            };
            text.push_str(&format!("\n{}", line));
        }
    }
    text
}

/// 계획 요청을 만든다. interval_seconds는 계획을 받는 간격이다.
/// 구조화 출력을 받지 않는 모델로는 계획을 받지 않는다(답의 모양을 믿을 수 없다).
pub fn prepare(config: &AiConfig, settings: &AiFile, stage: &Stage, reasons: &[Reason], turns: &[Turn], may_speak: bool) -> Result<LlmRequest, String> {
    let model = settings.model.clone().ok_or("모델을 고르지 않았다.")?;
    if !model.structured_outputs
    {
        return Err(unavailable_reason().to_string());
    }
    if stage.actors.is_empty()
    {
        return Err("화면에 계획을 받을 동물이 없다.".to_string());
    }
    let interval = settings.direction.interval_seconds;
    let seconds = (f64::from(interval) * config.plan_cover_ratio).round() as u32;
    Ok(LlmRequest {
        model,
        system: system_prompt(&settings.extra_prompt),
        messages: vec![LlmMessage { role: LlmRole::User, text: brief(stage, reasons, turns, seconds, may_speak, config) }],
        schema: Some(plan_schema()),
        max_tokens: config.plan_max_tokens,
        // 캐시가 유지되는 시간 안에 다음 요청이 가야 다시 읽힌다. 간격이 더 길면 쓰는 값만 더 든다.
        cache_system: u64::from(interval) < config.cache_ttl.as_secs(),
    })
}

/// 고른 모델이 구조화 출력을 받지 않을 때 설정 창에 보이는 이유.
pub fn unavailable_reason() -> &'static str {
    "고른 모델이 답을 정해진 모양(구조화 출력)으로 주지 않아 행동 지휘를 쓸 수 없다. 다른 모델을 고른다."
}

/// 답에서 계획의 한 단계를 읽는다. 몸짓 이름이 없으면 None이다. 그 종에 그림이 없는 몸짓은 서 있는 것으로 바꾼다.
/// lines_left는 아직 건넬 수 있는 말의 수다. 0이면 단계에 적힌 말은 버린다.
fn read_step(step: &Value, actor: &Actor, stage: &Stage, config: &AiConfig, lines_left: &mut usize) -> Option<PlanStep> {
    let name = step.get("do").and_then(Value::as_str)?;
    let gesture = prompt_service::gesture_of(name, actor.species);
    let asked = step.get("seconds").and_then(Value::as_f64).filter(|seconds| seconds.is_finite() && *seconds > 0.0);
    let moving = matches!(gesture, Some(Gesture::Walk | Gesture::Run));
    let toward = step.get("toward").and_then(Value::as_u64).filter(|_| moving).and_then(|number| stage.actors.iter().find(|other| u64::from(other.number) == number && other.id != actor.id));
    let heading = match (toward, step.get("direction").and_then(Value::as_str))
    {
        (Some(other), _) => Heading::Toward(other.id),
        (None, Some(LEFT)) if moving => Heading::Left,
        (None, Some(RIGHT)) if moving => Heading::Right,
        _ => Heading::Keep,
    };
    let fit = |max: f64| asked.map_or(0.0, |seconds| seconds.clamp(config.plan_step_min_seconds, max));
    let seconds = match gesture
    {
        // 그림 길이만큼만 하는 몸짓이다.
        Some(Gesture::Fidget(_) | Gesture::Startle) => 0.0,
        // 다가가는 걸음은 가까워지면 멈추므로, 시간을 적지 않았으면 닿을 때까지 걷게 넉넉히 준다.
        Some(Gesture::Walk) if toward.is_some() => asked.unwrap_or(config.plan_approach_max_seconds).clamp(config.plan_step_min_seconds, config.plan_approach_max_seconds),
        Some(Gesture::Walk) => fit(config.plan_walk_max_seconds),
        Some(Gesture::Run) => fit(config.plan_run_max_seconds),
        Some(Gesture::Lounge(_)) => fit(config.plan_lounge_max_seconds),
        None => fit(config.plan_wait_max_seconds),
    };
    let said = step.get("say").and_then(Value::as_str).map(str::trim).filter(|said| !said.is_empty() && *lines_left > 0);
    let line = said.map(|said| {
        *lines_left -= 1;
        let text: String = said.chars().take(config.plan_line_chars).collect();
        Speech { left: prompt_service::bubble_seconds(&text, config), text: Arc::from(text) }
    });
    Some(PlanStep { gesture, seconds, heading, line })
}

/// 답에서 동물마다의 계획을 읽는다. 화면에 없는 번호의 계획, 같은 동물의 두 번째 계획, 읽을 수 없는 단계는 버린다.
/// may_speak가 false면 답에 말이 있어도 모두 버린다. 쓸 수 있는 계획이 하나도 없으면 이유를 반환한다.
pub fn parse_plan(text: &str, stage: &Stage, config: &AiConfig, may_speak: bool) -> Result<Script, String> {
    let value: Value = serde_json::from_str(text.trim()).map_err(|error| format!("계획이 JSON이 아니다: {}", error))?;
    let entries = value.get("plans").and_then(Value::as_array).ok_or("계획에 plans가 없다.")?;
    let budget = if may_speak { config.plan_max_lines } else { 0 };
    let mut lines_left = budget;
    let mut plans: Vec<PetPlan> = Vec::new();
    for entry in entries
    {
        let Some(actor) = entry.get("pet").and_then(Value::as_u64).and_then(|number| stage.actors.iter().find(|actor| u64::from(actor.number) == number)) else {
            continue;
        };
        if plans.iter().any(|plan| plan.id == actor.id)
        {
            continue;
        }
        let Some(listed) = entry.get("steps").and_then(Value::as_array) else {
            continue;
        };
        let steps: Vec<PlanStep> = listed.iter().filter_map(|step| read_step(step, actor, stage, config, &mut lines_left)).take(config.plan_max_steps).collect();
        if !steps.is_empty()
        {
            plans.push(PetPlan { id: actor.id, steps });
        }
    }
    if plans.is_empty()
    {
        return Err("답에 쓸 수 있는 계획이 하나도 없다.".to_string());
    }
    Ok(Script { plans, lines: budget - lines_left })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::dto::{Direction, ModelProfile};
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::pet::{Behavior, Facing, Fidget, Footing, Lounge};
    use crate::utils::geometry::Span;
    use crate::world::model::dto::SurfaceKey;

    fn pet(id: u64, species: Species, x: f64, surface: SurfaceKey) -> Pet {
        Pet {
            id,
            family_id: None,
            species,
            coat: Coat { color: FurColor::White, pattern: CoatPattern::Solid },
            x,
            y: 700.0,
            facing: Facing::Left,
            behavior: Behavior::Idle,
            behavior_left: 1.0,
            footing: Footing::Grounded { surface },
            curiosity_cooldown: 0.0,
            departing: false,
            speech: None,
            attention_left: 0.0,
            plan: None,
        }
    }

    fn surfaces() -> Vec<Surface> {
        vec![
            Surface { key: SurfaceKey::Ground(0), y: 700.0, spans: vec![Span::new(0.0, 1000.0)] },
            Surface { key: SurfaceKey::Window(7), y: 300.0, spans: vec![Span::new(100.0, 500.0)] },
        ]
    }

    /// 바닥에 토끼 솜이(ID 5)와 말티즈(ID 9)가 있고, 창 위에 토끼(ID 2)가 혼자 있다. 토끼(ID 6)는 돌아가는 중이다.
    fn pets() -> Vec<Pet> {
        let mut sleeper = pet(9, Species::Maltese, 200.0, SurfaceKey::Ground(0));
        sleeper.behavior = Behavior::Lounge(Lounge::Sleep);
        let mut leaving = pet(6, Species::Rabbit, 900.0, SurfaceKey::Ground(0));
        leaving.departing = true;
        vec![pet(5, Species::Rabbit, 600.0, SurfaceKey::Ground(0)), sleeper, pet(2, Species::Rabbit, 300.0, SurfaceKey::Window(7)), leaving]
    }

    fn name_of(id: u64) -> Option<String> {
        (id == 5).then(|| "솜이".to_string())
    }

    fn the_stage() -> Stage {
        stage(&pets(), name_of, &surfaces(), "2026-12-05 14:05, 토요일".to_string())
    }

    fn settings(structured: bool, interval_seconds: u32) -> AiFile {
        let model = ModelProfile { id: "model-a".to_string(), name: "Model A".to_string(), max_tokens: None, low_effort: true, structured_outputs: structured, refusal_fallback: false };
        AiFile { has_key: true, model: Some(model), extra_prompt: "반말로".to_string(), direction: Direction { enabled: true, interval_seconds, ..Direction::default() }, ..AiFile::default() }
    }

    #[test]
    fn the_stage_numbers_the_pets_and_groups_the_ones_that_stand_together() {
        let stage = the_stage();
        assert_eq!(stage.actors.iter().map(|actor| (actor.number, actor.id, actor.brief.label.as_str())).collect::<Vec<_>>(), [(1, 2, "이름 없는 토끼"), (2, 5, "솜이(토끼)"), (3, 9, "이름 없는 말티즈")]);
        assert_eq!(stage.actors[2].brief.doing, "엎드려 자고 있다");
        // 바닥의 둘은 왼쪽부터(말티즈 200, 솜이 600) 적고, 창 위에 혼자 있는 토끼와 떠나는 토끼는 무리에 넣지 않는다.
        assert_eq!(stage.groups, [vec![3, 2]]);
        assert_eq!(stage.leaving, [(6, "이름 없는 토끼".to_string())]);
    }

    #[test]
    fn the_request_keeps_what_changes_out_of_the_system_prompt() {
        let config = AiConfig::default();
        let stage = the_stage();
        let reasons = [Reason { kind: ReasonKind::Petted, pet: 5 }, Reason { kind: ReasonKind::Departing, pet: 6 }, Reason { kind: ReasonKind::Poked, pet: 77 }, Reason { kind: ReasonKind::Returned, pet: 0 }];
        let turns = [prompt_service::user_turn("솜이(토끼)", "졸려?", 1), prompt_service::spoken_turn("이름 없는 말티즈", "하암", 2)];
        let request = prepare(&config, &settings(true, 120), &stage, &reasons, &turns, true).unwrap();
        // system은 화면이나 시각과 상관없이 같다. 그래야 캐시에서 다시 읽힌다.
        assert_eq!(request.system, system_prompt("반말로"));
        assert!(request.system.ends_with("\n\n사용자가 덧붙인 부탁:\n반말로") && request.system.contains("wait 제자리에 서 있기, look 주위를 둘러보기,"), "{}", request.system);
        assert!(!request.system.contains("솜이") && !request.system.contains("2026"));
        assert!(request.cache_system);
        assert_eq!((request.schema.as_ref(), request.max_tokens), (Some(&plan_schema()), config.plan_max_tokens));

        assert_eq!(request.messages.len(), 1);
        assert_eq!(
            request.messages[0].text,
            "지금: 2026-12-05 14:05, 토요일\n\
이번 계획의 길이: 동물마다 약 150초\n\
말: 이번에는 꼭 하고 싶은 말이 있으면 계획 전체에서 2마디까지 건네도 된다. 없으면 하지 않는다.\n\n\
동물:\n\
1번 이름 없는 토끼 — 가만히 서 있다. 할 수 있는 몸짓: wait, look, sniff, groom, doze, sleep, roll, walk, run, startle\n\
2번 솜이(토끼) — 가만히 서 있다. 할 수 있는 몸짓: wait, look, sniff, groom, doze, sleep, roll, walk, run, startle\n\
3번 이름 없는 말티즈 — 엎드려 자고 있다. 할 수 있는 몸짓: wait, look, sniff, groom, doze, sleep, walk, run, startle\n\
같은 자리에 함께 있는 동물(왼쪽부터): 3번·2번\n\n\
방금 있었던 일:\n\
- 사용자가 2번을 쓰다듬어 주었다.\n\
- 집으로 돌아간 동물: 이름 없는 토끼.\n\
- 한동안 자리를 비웠던 사용자가 돌아왔다.\n\n\
최근 대화:\n\
사용자 → 솜이(토끼): 졸려?\n\
이름 없는 말티즈(먼저 건넨 말): 하암"
        );

        // 말을 건넬 때가 아니면 그렇게 적고, 있었던 일과 대화가 없으면 그 칸을 두지 않는다.
        let quiet = prepare(&config, &settings(true, 120), &stage, &[], &[], false).unwrap();
        assert!(quiet.messages[0].text.contains("말: 이번에는 말을 하지 않는다") && quiet.messages[0].text.ends_with("같은 자리에 함께 있는 동물(왼쪽부터): 3번·2번"), "{}", quiet.messages[0].text);
    }

    #[test]
    fn the_cache_is_used_only_when_the_next_request_comes_before_it_expires() {
        let config = AiConfig::default();
        let stage = the_stage();
        assert!(prepare(&config, &settings(true, 299), &stage, &[], &[], false).unwrap().cache_system);
        assert!(!prepare(&config, &settings(true, 300), &stage, &[], &[], false).unwrap().cache_system);
        // 구조화 출력을 받지 않는 모델과 빈 화면으로는 요청을 만들지 않는다.
        assert_eq!(prepare(&config, &settings(false, 120), &stage, &[], &[], false).unwrap_err(), unavailable_reason());
        assert!(prepare(&config, &settings(true, 120), &Stage { actors: Vec::new(), ..stage }, &[], &[], false).is_err());
    }

    #[test]
    fn the_schema_lists_every_gesture_and_makes_only_the_gesture_required() {
        let schema = plan_schema();
        let step = &schema["properties"]["plans"]["items"]["properties"]["steps"]["items"];
        let names: Vec<&str> = step["properties"]["do"]["enum"].as_array().unwrap().iter().map(|name| name.as_str().unwrap()).collect();
        assert_eq!(names, ["wait", "look", "sniff", "groom", "doze", "sleep", "roll", "walk", "run", "startle"]);
        assert_eq!(step["required"], json!(["do"]));
        // 업체의 구조화 출력은 객체마다 additionalProperties: false를 요구하고, 숫자 범위와 배열 길이 제한은 받지 않는다.
        let text = schema.to_string();
        assert_eq!(text.matches("\"additionalProperties\":false").count(), 3);
        for unsupported in ["minimum", "maximum", "maxItems", "minLength", "maxLength"]
        {
            assert!(!text.contains(unsupported), "{}", unsupported);
        }
    }

    #[test]
    fn a_plan_becomes_steps_within_the_limits() {
        let config = AiConfig::default();
        let stage = the_stage();
        let text = json!({ "plans": [
            { "pet": 2, "steps": [
                { "do": "walk", "seconds": 4, "direction": "right" },
                { "do": "look", "seconds": 30, "say": "  오늘은 조용하네  " },
                { "do": "walk", "toward": 3 },
                { "do": "run", "seconds": 60, "toward": 2 },
                { "do": "doze", "seconds": 9000 },
                { "do": "wait", "seconds": 0.2, "direction": "left" },
                { "do": "wait" },
                { "seconds": 3 },
            ] },
            { "pet": 3, "steps": [{ "do": "roll", "seconds": 20, "say": "뒹굴" }, { "do": "sleep", "seconds": 90 }] },
            { "pet": 2, "steps": [{ "do": "startle" }] },
            { "pet": 8, "steps": [{ "do": "look" }] },
            { "pet": 1, "steps": [] },
        ] }).to_string();
        let script = parse_plan(&text, &stage, &config, true).unwrap();
        assert_eq!(script.plans.iter().map(|plan| plan.id).collect::<Vec<_>>(), [5, 9]);
        assert_eq!((script.lines, script.steps()), (2, 9));

        let steps = &script.plans[0].steps;
        assert_eq!(steps[0], PlanStep { gesture: Some(Gesture::Walk), seconds: 4.0, heading: Heading::Right, line: None });
        // 잔동작은 그림 길이만큼만 하므로 적힌 시간을 쓰지 않는다. 말은 다듬어 담고, 떠 있을 시간을 글 길이로 정한다.
        assert_eq!((steps[1].gesture, steps[1].seconds), (Some(Gesture::Fidget(Fidget::Look)), 0.0));
        let line = steps[1].line.as_ref().unwrap();
        assert_eq!((&*line.text, line.left), ("오늘은 조용하네", prompt_service::bubble_seconds("오늘은 조용하네", &config)));
        // 다가가는 걸음은 시간을 적지 않아도 닿을 만큼 걷는다. 제 번호를 가리킨 것은 방향 없이 달린다.
        assert_eq!((steps[2].heading, steps[2].seconds), (Heading::Toward(9), config.plan_approach_max_seconds));
        assert_eq!((steps[3].gesture, steps[3].heading, steps[3].seconds), (Some(Gesture::Run), Heading::Keep, config.plan_run_max_seconds));
        assert_eq!((steps[4].gesture, steps[4].seconds), (Some(Gesture::Lounge(Lounge::Doze)), config.plan_lounge_max_seconds));
        // 서 있기는 방향이 없고, 시간을 적지 않으면 0(펫이 평소 범위에서 뽑는다)이다. 몸짓 이름이 없는 단계는 버린다.
        assert_eq!((steps[5].gesture, steps[5].heading, steps[5].seconds), (None, Heading::Keep, config.plan_step_min_seconds));
        assert_eq!((steps[6].gesture, steps[6].seconds), (None, 0.0));
        assert_eq!(steps.len(), 7);

        // 말티즈에게 없는 뒹굴기는 서 있는 것으로 바꾸고, 그 단계의 말은 살린다.
        let maltese = &script.plans[1].steps;
        assert_eq!((maltese[0].gesture, maltese[0].seconds, maltese[0].line.as_ref().map(|line| &*line.text)), (None, 20.0, Some("뒹굴")));
        assert_eq!(maltese[1].gesture, Some(Gesture::Lounge(Lounge::Sleep)));
    }

    #[test]
    fn lines_are_dropped_past_the_budget_and_steps_past_the_cap() {
        let config = AiConfig { plan_max_lines: 1, plan_max_steps: 3, plan_line_chars: 4, ..AiConfig::default() };
        let stage = the_stage();
        let steps: Vec<Value> = (0..5).map(|index| json!({ "do": "sniff", "say": format!("가나다라마바 {}", index) })).collect();
        let text = json!({ "plans": [{ "pet": 1, "steps": steps }, { "pet": 2, "steps": [{ "do": "look", "say": "나도" }] }] }).to_string();
        let script = parse_plan(&text, &stage, &config, true).unwrap();
        assert_eq!((script.lines, script.plans[0].steps.len()), (1, 3));
        assert_eq!(script.plans[0].steps.iter().map(|step| step.line.as_ref().map(|line| line.text.to_string())).collect::<Vec<_>>(), [Some("가나다라".to_string()), None, None]);
        assert_eq!(script.plans[1].steps[0].line, None);

        // 말을 건넬 때가 아니면 답에 말이 있어도 모두 버린다.
        let quiet = parse_plan(&text, &stage, &config, false).unwrap();
        assert_eq!(quiet.lines, 0);
        assert!(quiet.plans.iter().flat_map(|plan| &plan.steps).all(|step| step.line.is_none()));
    }

    #[test]
    fn an_answer_without_a_usable_plan_is_refused() {
        let config = AiConfig::default();
        let stage = the_stage();
        assert!(parse_plan("죄송하지만 계획을 짤 수 없어.", &stage, &config, true).unwrap_err().contains("JSON"));
        assert!(parse_plan("{\"plan\": []}", &stage, &config, true).unwrap_err().contains("plans"));
        assert!(parse_plan(&json!({ "plans": [{ "pet": 9, "steps": [{ "do": "look" }] }, { "pet": 1, "steps": [{ "seconds": 2 }] }] }).to_string(), &stage, &config, true).unwrap_err().contains("하나도 없다"));
    }
}
