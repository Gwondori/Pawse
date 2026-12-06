//! 펫의 말투 지시와 장면 설명, 지난 대화를 요청으로 만들고, 받은 답에서 말과 몸짓을 읽는다.

use chrono::{DateTime, Datelike, TimeZone, Weekday};
use serde_json::{json, Value};

use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::{Speaker, Turn};
use crate::ai::model::llm::{LlmMessage, LlmRole};
use crate::pet::model::pet::{Behavior, Fidget, Footing, Gesture, Lounge, Outro, Pet};
use crate::pet::model::species::Species;

/// 몸짓을 하지 않는다는 뜻의 이름.
const NO_ACTION: &str = "none";

/// AI가 고를 수 있는 몸짓의 이름, 그 몸짓, 뜻. 이름은 대화 기록 파일에도 적히므로 바꾸지 않는다.
const ACTIONS: [(&str, Gesture, &str); 9] = [
    ("look", Gesture::Fidget(Fidget::Look), "주위를 둘러보기"),
    ("sniff", Gesture::Fidget(Fidget::Sniff), "킁킁거리기"),
    ("groom", Gesture::Fidget(Fidget::Groom), "귀를 긁거나 닦기"),
    ("doze", Gesture::Lounge(Lounge::Doze), "앉아서 졸기"),
    ("sleep", Gesture::Lounge(Lounge::Sleep), "엎드려 자기"),
    ("roll", Gesture::Lounge(Lounge::Roll), "배를 보이고 뒹굴기"),
    ("walk", Gesture::Walk, "걸어가기"),
    ("run", Gesture::Run, "달려가기"),
    ("startle", Gesture::Startle, "깜짝 놀라 폴짝 뛰기"),
];

/// 요청에 적는 펫 한 마리.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetBrief {
    /// "솜이(토끼)", "이름 없는 말티즈"처럼 적은 이름.
    pub label: String,
    /// 지금 하는 일.
    pub doing: &'static str,
    /// 이 펫이 할 수 있는 몸짓 이름.
    pub actions: Vec<&'static str>,
}

/// 요청에 적는 지금 화면.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub addressed: PetBrief,
    pub others: Vec<PetBrief>,
    /// 사용자의 지금 시각. now_text로 만든다.
    pub now: String,
}

/// 펫의 답에서 읽은 말과 몸짓.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetReply {
    pub say: String,
    pub action: Option<&'static str>,
}

/// 대화에서 펫을 가리키는 이름.
pub fn pet_label(name: Option<&str>, species: Species) -> String {
    match name
    {
        Some(name) => format!("{}({})", name, species.name()),
        None => format!("이름 없는 {}", species.name()),
    }
}

/// 요청에 적을 펫 한 마리를 만든다.
pub fn brief(pet: &Pet, name: Option<&str>) -> PetBrief {
    PetBrief { label: pet_label(name, pet.species), doing: doing(pet), actions: actions_of(pet.species) }
}

/// 펫이 지금 하는 일.
fn doing(pet: &Pet) -> &'static str {
    match pet.footing
    {
        Footing::Held { .. } => "사용자의 손에 들려 있다",
        Footing::Airborne { .. } => "공중에 떠 있다",
        Footing::Grounded { .. } => match pet.behavior
        {
            Behavior::Idle if pet.attention_left > 0.0 => "사용자의 말을 기다리며 서 있다",
            Behavior::Idle => "가만히 서 있다",
            Behavior::Walk => "걷고 있다",
            Behavior::Run => "달리고 있다",
            Behavior::Petted | Behavior::Outro(Outro::Petted) => "쓰다듬어지고 있다",
            Behavior::Fidget(Fidget::Look) => "주위를 둘러보고 있다",
            Behavior::Fidget(Fidget::Sniff) => "킁킁거리고 있다",
            Behavior::Fidget(Fidget::Groom) => "귀를 닦고 있다",
            Behavior::Lounge(Lounge::Doze) => "앉아서 졸고 있다",
            Behavior::Lounge(Lounge::Sleep) => "엎드려 자고 있다",
            Behavior::Lounge(Lounge::Roll) => "배를 보이고 뒹굴고 있다",
            Behavior::Outro(Outro::Lounge(_)) => "쉬다가 막 일어나고 있다",
            Behavior::Poked => "깜짝 놀라 뛰어올랐다",
            Behavior::Crouch(_) => "위로 뛰어오르려고 웅크리고 있다",
            Behavior::Land => "막 착지했다",
            Behavior::Leave { .. } => "집으로 돌아가고 있다",
            Behavior::Enter => "막 화면에 들어오고 있다",
        },
    }
}

fn can(species: Species, gesture: Gesture) -> bool {
    match gesture
    {
        Gesture::Fidget(kind) => species.can_fidget(kind),
        Gesture::Lounge(kind) => species.can_lounge(kind),
        Gesture::Walk | Gesture::Run | Gesture::Startle => true,
    }
}

/// 모든 몸짓 이름. 답의 JSON 스키마에 적는다.
pub fn action_names() -> impl Iterator<Item = &'static str> {
    ACTIONS.iter().map(|(name, _, _)| *name)
}

/// 몸짓 이름과 뜻을 한 줄로 적은 글. 예: look 주위를 둘러보기, sniff 킁킁거리기
pub fn action_glossary() -> String {
    ACTIONS.iter().map(|(name, _, meaning)| format!("{} {}", name, meaning)).collect::<Vec<_>>().join(", ")
}

/// 그 종에 그림이 있는 몸짓 이름.
fn actions_of(species: Species) -> Vec<&'static str> {
    ACTIONS.iter().filter(|(_, gesture, _)| can(species, *gesture)).map(|(name, _, _)| *name).collect()
}

/// 몸짓 이름에 해당하는 몸짓. 모르는 이름이거나 그 종에 그림이 없으면 None이다.
pub fn gesture_of(action: &str, species: Species) -> Option<Gesture> {
    ACTIONS.iter().find(|(name, gesture, _)| *name == action && can(species, *gesture)).map(|(_, gesture, _)| *gesture)
}

/// 답이 따라야 할 JSON 스키마. 종과 상관없이 같아야 업체가 한 번 만든 문법을 다시 쓴다.
pub fn reply_schema() -> Value {
    let names: Vec<&str> = std::iter::once(NO_ACTION).chain(action_names()).collect();
    json!({
        "type": "object",
        "properties": {
            "say": { "type": "string", "description": "말풍선에 띄울 말" },
            "action": { "type": "string", "enum": names, "description": "말과 함께 할 몸짓. 어울리는 것이 없으면 none" },
        },
        "required": ["say", "action"],
        "additionalProperties": false,
    })
}

/// 사용자의 지금 시각을 요청에 적을 글로 만든다. 예: 2026-12-03 14:05, 목요일
pub fn now_text<Tz: TimeZone>(now: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let weekday = match now.weekday()
    {
        Weekday::Mon => "월요일",
        Weekday::Tue => "화요일",
        Weekday::Wed => "수요일",
        Weekday::Thu => "목요일",
        Weekday::Fri => "금요일",
        Weekday::Sat => "토요일",
        Weekday::Sun => "일요일",
    };
    format!("{}, {}", now.format("%Y-%m-%d %H:%M"), weekday)
}

/// 시스템 프롬프트: 기본 말투 지시, 지금 화면, 사용자의 추가 프롬프트 순서다.
/// structured가 true면 말과 몸짓을 JSON으로 답하게 한다(모델이 구조화 출력을 받을 때).
pub fn system_prompt(scene: &Scene, extra: &str, structured: bool) -> String {
    let mut text = String::from(
        "너는 데스크톱 펫 앱의 화면 위에 사는 작은 동물들을 연기한다. 이 동물들은 사용자의 화면 아래쪽과 창 위를 걸어 다니고, 졸고, 귀를 닦으며 지낸다. \
사용자가 그중 한 마리를 두 번 눌러 말을 걸면, 너는 그 동물이 되어 대답한다.\n\n\
대답은 그 동물 머리 위의 작은 말풍선에 뜬다. 말풍선은 좁고 잠시 뒤에 사라지므로 보통 한두 문장이면 충분하다. \
사용자가 자세한 설명을 바랄 때는 더 길게 써도 되지만, 그때도 말풍선에서 읽기 편한 길이로 간추린다. \
마크다운이나 목록 기호는 말풍선에 그대로 보이므로 평범한 문장으로 쓴다.\n\n\
말투는 그 동물답게 작고 다정하게 한다. 사용자가 쓰는 언어로 대답한다. 아래 \"지금 화면\"에 적힌 이름과 종, 하던 일을 자연스럽게 살린다. \
사용자가 정말 궁금한 것을 물으면 아는 만큼 바르게 알려 주고, 모르는 것은 모른다고 한다. 동물인 척하느라 사실을 지어내지는 않는다.\n\n\
지난 대화는 화면의 모든 동물이 함께 기억한다. 사용자의 말 앞에는 누구에게 한 말인지가 괄호 안에 적혀 있다. \
그 앞에 동물이 먼저 건넨 말이 괄호와 함께 적혀 있기도 하다. 사용자가 그 말에 대꾸한 것일 수 있다.",
    );
    if structured
    {
        text.push_str(
            "\n\n대답은 JSON으로 한다. \"say\"에는 말풍선에 띄울 말을 적는다. \"action\"에는 말과 함께 할 몸짓 하나를 적는데, \
지금 말하는 동물이 할 수 있는 몸짓 가운데 말에 어울리는 것이 있을 때만 고르고 없으면 \"none\"으로 둔다. 몸짓의 뜻:",
        );
        text.push_str(&format!(" {}.", action_glossary()));
    }
    text.push_str(&format!("\n\n지금 화면 ({})\n말을 건 동물: {}. {}.", scene.now, scene.addressed.label, scene.addressed.doing));
    if structured
    {
        text.push_str(&format!(" 할 수 있는 몸짓: {}.", scene.addressed.actions.join(", ")));
    }
    let others: Vec<String> = scene.others.iter().map(|pet| format!("{}({})", pet.label, pet.doing)).collect();
    text.push_str(&format!("\n함께 있는 동물: {}", if others.is_empty() { "없음".to_string() } else { others.join(", ") }));
    let extra = extra.trim();
    if !extra.is_empty()
    {
        text.push_str(&format!("\n\n사용자가 덧붙인 부탁:\n{}", extra));
    }
    text
}

/// 사용자의 말 한 차례.
pub fn user_turn(pet: &str, text: &str, at: i64) -> Turn {
    Turn { speaker: Speaker::User, pet: pet.to_string(), text: text.to_string(), action: None, at, unprompted: false }
}

/// 펫의 말 한 차례.
pub fn pet_turn(pet: &str, reply: &PetReply, at: i64) -> Turn {
    Turn { speaker: Speaker::Pet, pet: pet.to_string(), text: reply.say.clone(), action: reply.action.map(str::to_string), at, unprompted: false }
}

/// 펫이 먼저 건넨 말 한 차례. 사용자가 이어서 말을 걸면 무엇에 대꾸하는지 알 수 있게 대화에 남긴다.
pub fn spoken_turn(pet: &str, text: &str, at: i64) -> Turn {
    Turn { speaker: Speaker::Pet, pet: pet.to_string(), text: text.to_string(), action: None, at, unprompted: true }
}

/// 지난 대화의 최근 limit 차례를 요청의 메시지로 만든다. 마지막 차례는 이번에 사용자가 한 말이어야 한다.
/// 메시지는 사용자의 말로 시작해 번갈아 가야 한다. 그래서 앞쪽에 남은 펫의 답은 빼고,
/// 펫이 먼저 건넨 말은 따로 두지 않고 그다음 사용자의 말 앞에 적어 준다.
pub fn messages(turns: &[Turn], limit: usize, structured: bool) -> Vec<LlmMessage> {
    let window = &turns[turns.len().saturating_sub(limit)..];
    let mut messages = Vec::new();
    let mut asides = String::new();
    for turn in window
    {
        match turn.speaker
        {
            Speaker::Pet if turn.unprompted => asides.push_str(&format!("({}: 먼저 건넨 말) {}\n", turn.pet, turn.text)),
            Speaker::User =>
            {
                messages.push(LlmMessage { role: LlmRole::User, text: format!("{}({}에게) {}", asides, turn.pet, turn.text) });
                asides.clear();
            }
            Speaker::Pet if messages.is_empty() => {}
            // 모델이 낸 답과 같은 모양으로 돌려줘야 다음 답도 같은 모양으로 온다.
            Speaker::Pet if structured => messages.push(LlmMessage { role: LlmRole::Assistant, text: json!({ "say": turn.text, "action": turn.action.as_deref().unwrap_or(NO_ACTION) }).to_string() }),
            Speaker::Pet => messages.push(LlmMessage { role: LlmRole::Assistant, text: turn.text.clone() }),
        }
    }
    messages
}

/// 답에서 말과 몸짓을 읽는다. 말이 비어 있으면 None이다.
/// 구조화 출력이어도 거절되거나 중간에 끊긴 답은 JSON이 아닐 수 있다. 그때는 받은 글을 그대로 말로 쓴다.
pub fn parse_reply(text: &str, structured: bool, max_chars: usize) -> Option<PetReply> {
    let parsed = if structured { serde_json::from_str::<Value>(text.trim()).ok().filter(|value| value.get("say").is_some_and(Value::is_string)) } else { None };
    let (say, action) = match &parsed
    {
        Some(value) =>
        {
            let named = value.get("action").and_then(Value::as_str).unwrap_or(NO_ACTION);
            (value["say"].as_str().unwrap_or_default(), ACTIONS.iter().find(|(name, _, _)| *name == named).map(|(name, _, _)| *name))
        }
        None => (text, None),
    };
    let say: String = say.trim().chars().take(max_chars).collect();
    if say.is_empty()
    {
        return None;
    }
    Some(PetReply { say, action })
}

/// 말풍선을 띄워 둘 시간(초). 글이 길수록 오래 둔다.
pub fn bubble_seconds(text: &str, config: &AiConfig) -> f64 {
    (config.bubble_base_seconds + config.bubble_seconds_per_char * text.chars().count() as f64).min(config.bubble_max_seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn scene() -> Scene {
        Scene {
            addressed: PetBrief { label: "솜이(토끼)".to_string(), doing: "사용자의 말을 기다리며 서 있다", actions: actions_of(Species::Rabbit) },
            others: vec![PetBrief { label: "이름 없는 말티즈".to_string(), doing: "걷고 있다", actions: actions_of(Species::Maltese) }],
            now: "2026-12-03 14:05, 목요일".to_string(),
        }
    }

    #[test]
    fn the_prompt_describes_the_scene_and_ends_with_the_users_own_words() {
        let prompt = system_prompt(&scene(), "  반말로 대답해 줘.\n", true);
        assert!(prompt.contains("지금 화면 (2026-12-03 14:05, 목요일)\n말을 건 동물: 솜이(토끼). 사용자의 말을 기다리며 서 있다. 할 수 있는 몸짓: look, sniff, groom, doze, sleep, roll, walk, run, startle.\n함께 있는 동물: 이름 없는 말티즈(걷고 있다)"), "{}", prompt);
        assert!(prompt.contains("몸짓의 뜻: look 주위를 둘러보기, sniff 킁킁거리기,") && prompt.contains("startle 깜짝 놀라 폴짝 뛰기."), "{}", prompt);
        assert!(prompt.ends_with("\n\n사용자가 덧붙인 부탁:\n반말로 대답해 줘."), "{}", prompt);

        // 구조화 출력을 받지 않는 모델에는 JSON과 몸짓 이야기를 하지 않는다.
        let alone = Scene { others: Vec::new(), ..scene() };
        let plain = system_prompt(&alone, " ", false);
        assert!(!plain.contains("JSON") && !plain.contains("몸짓"), "{}", plain);
        assert!(plain.ends_with("말을 건 동물: 솜이(토끼). 사용자의 말을 기다리며 서 있다.\n함께 있는 동물: 없음"), "{}", plain);
    }

    #[test]
    fn the_time_is_written_with_a_korean_weekday() {
        let now = FixedOffset::east_opt(9 * 3600).unwrap().with_ymd_and_hms(2026, 12, 3, 14, 5, 59).unwrap();
        assert_eq!(now_text(&now), "2026-12-03 14:05, 목요일");
    }

    #[test]
    fn only_the_recent_turns_are_sent_and_they_start_with_the_user() {
        let reply = PetReply { say: "킁킁, 안녕!".to_string(), action: Some("sniff") };
        let turns = vec![
            user_turn("솜이(토끼)", "아주 옛날 말", 1),
            pet_turn("솜이(토끼)", &PetReply { say: "옛날 답".to_string(), action: None }, 2),
            user_turn("솜이(토끼)", "안녕", 3),
            pet_turn("솜이(토끼)", &reply, 4),
            user_turn("이름 없는 말티즈", "너는 뭐 해?", 5),
        ];
        let sent = messages(&turns, 4, true);
        assert_eq!(
            sent,
            [
                LlmMessage { role: LlmRole::User, text: "(솜이(토끼)에게) 안녕".to_string() },
                LlmMessage { role: LlmRole::Assistant, text: json!({ "say": "킁킁, 안녕!", "action": "sniff" }).to_string() },
                LlmMessage { role: LlmRole::User, text: "(이름 없는 말티즈에게) 너는 뭐 해?".to_string() },
            ]
        );
        let plain = messages(&turns, 10, false);
        assert_eq!(plain.len(), 5);
        assert_eq!(plain[1], LlmMessage { role: LlmRole::Assistant, text: "옛날 답".to_string() });
        assert_eq!(plain[3].text, "킁킁, 안녕!");
        // 몸짓이 없던 답은 none으로 돌려준다.
        assert_eq!(messages(&turns, 10, true)[1].text, json!({ "say": "옛날 답", "action": "none" }).to_string());
    }

    #[test]
    fn a_line_a_pet_spoke_first_is_noted_ahead_of_the_users_next_words() {
        let turns = vec![
            spoken_turn("솜이(토끼)", "오늘은 햇볕이 좋네", 1),
            user_turn("솜이(토끼)", "그러게", 2),
            pet_turn("솜이(토끼)", &PetReply { say: "같이 쬘래?".to_string(), action: None }, 3),
            spoken_turn("이름 없는 말티즈", "나도!", 4),
            spoken_turn("솜이(토끼)", "하암…", 5),
            user_turn("이름 없는 말티즈", "졸려?", 6),
        ];
        let sent = messages(&turns, 10, false);
        assert_eq!(
            sent,
            [
                LlmMessage { role: LlmRole::User, text: "(솜이(토끼): 먼저 건넨 말) 오늘은 햇볕이 좋네\n(솜이(토끼)에게) 그러게".to_string() },
                LlmMessage { role: LlmRole::Assistant, text: "같이 쬘래?".to_string() },
                LlmMessage { role: LlmRole::User, text: "(이름 없는 말티즈: 먼저 건넨 말) 나도!\n(솜이(토끼): 먼저 건넨 말) 하암…\n(이름 없는 말티즈에게) 졸려?".to_string() },
            ]
        );
        // 요청에 싣는 범위가 답에서 시작하면 그 답은 빼고, 먼저 건넨 말은 살린다.
        let sent = messages(&turns, 4, false);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].text.starts_with("(이름 없는 말티즈: 먼저 건넨 말) 나도!"), "{}", sent[0].text);
    }

    #[test]
    fn a_reply_gives_the_line_and_a_known_gesture() {
        assert_eq!(parse_reply(r#" {"say": " 졸려… ", "action": "doze"} "#, true, 100), Some(PetReply { say: "졸려…".to_string(), action: Some("doze") }));
        assert_eq!(parse_reply(r#"{"say": "안녕", "action": "none"}"#, true, 100), Some(PetReply { say: "안녕".to_string(), action: None }));
        assert_eq!(parse_reply(r#"{"say": "안녕", "action": "backflip"}"#, true, 100), Some(PetReply { say: "안녕".to_string(), action: None }));
        // JSON이 아니거나 구조화 출력을 받지 않는 모델의 답은 글 그대로가 말이다.
        assert_eq!(parse_reply("그건 대답하기 어려워.", true, 100), Some(PetReply { say: "그건 대답하기 어려워.".to_string(), action: None }));
        assert_eq!(parse_reply(r#"{"say": "안녕", "action": "doze"}"#, false, 100).unwrap().action, None);
        assert_eq!(parse_reply("가나다라마바사", false, 3).unwrap().say, "가나다");
        assert_eq!(parse_reply(r#"{"say": "  ", "action": "doze"}"#, true, 100), None);
        assert_eq!(parse_reply(" \n", false, 100), None);
    }

    #[test]
    fn a_gesture_is_offered_only_to_a_species_that_has_its_drawing() {
        assert_eq!(gesture_of("roll", Species::Rabbit), Some(Gesture::Lounge(Lounge::Roll)));
        assert_eq!(gesture_of("roll", Species::Maltese), None);
        assert_eq!(gesture_of("groom", Species::Maltese), Some(Gesture::Fidget(Fidget::Groom)));
        assert_eq!(gesture_of("startle", Species::Maltese), Some(Gesture::Startle));
        assert_eq!(gesture_of("none", Species::Rabbit), None);
        assert!(!actions_of(Species::Maltese).contains(&"roll") && actions_of(Species::Rabbit).contains(&"roll"));
        let names: Vec<String> = reply_schema()["properties"]["action"]["enum"].as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["none", "look", "sniff", "groom", "doze", "sleep", "roll", "walk", "run", "startle"]);
    }

    #[test]
    fn a_longer_line_stays_longer_up_to_the_limit() {
        let config = AiConfig { bubble_base_seconds: 4.0, bubble_seconds_per_char: 0.5, bubble_max_seconds: 10.0, ..AiConfig::default() };
        assert_eq!(bubble_seconds("안녕", &config), 5.0);
        assert_eq!(bubble_seconds(&"가".repeat(100), &config), 10.0);
    }
}
