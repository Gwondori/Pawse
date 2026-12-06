//! 말 한 번을 주고받는 흐름: 요청 준비와 답 해석. 요청을 보내는 일은 컨트롤러가 이 둘 사이에서 한다.

use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::{AiFile, Turn};
use crate::ai::model::llm::{LlmReply, LlmRequest, LlmStop};
use crate::ai::service::prompt_service::{self, PetReply, Scene};

/// 답을 받기 전에 정해 둔 것.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    pub request: LlmRequest,
    /// 말을 건 펫. "솜이(토끼)"처럼 적는다.
    pub pet: String,
    /// 이번에 사용자가 한 말. 답을 받은 뒤에야 대화 기록에 넣는다.
    pub user: Turn,
    /// 말과 몸짓을 JSON으로 받는다.
    structured: bool,
}

/// 사용자의 말을 검사하고 요청을 만든다. at은 지금의 유닉스 시각(초)이다.
pub fn prepare(config: &AiConfig, settings: &AiFile, turns: &[Turn], scene: &Scene, text: &str, at: i64) -> Result<Exchange, String> {
    let text = text.trim();
    if text.is_empty()
    {
        return Err("할 말이 비어 있다.".to_string());
    }
    if text.chars().count() > config.max_input_chars
    {
        return Err(format!("한 번에 {}자까지 말할 수 있다.", config.max_input_chars));
    }
    let model = settings.model.clone().ok_or("모델을 고르지 않았다. 설정의 AI 탭에서 고른다.")?;
    let structured = model.structured_outputs;
    let user = prompt_service::user_turn(&scene.addressed.label, text, at);
    let mut history = turns.to_vec();
    history.push(user.clone());
    let request = LlmRequest {
        model,
        system: prompt_service::system_prompt(scene, &settings.extra_prompt, structured),
        messages: prompt_service::messages(&history, config.history_turns, structured),
        schema: structured.then(prompt_service::reply_schema),
        max_tokens: config.max_tokens,
        // 지금 화면과 시각이 system에 들어 있어 요청마다 달라진다. 캐시에 두지 않는다.
        cache_system: false,
    };
    Ok(Exchange { request, pet: scene.addressed.label.clone(), user, structured })
}

/// 받은 답에서 펫의 말과 몸짓을 읽고, 대화 기록에 더할 두 차례(사용자의 말, 펫의 말)를 만든다.
/// 답이 거절됐거나 비어 있으면 이유를 반환한다. 이때는 대화 기록에 아무것도 더하지 않는다.
pub fn conclude(config: &AiConfig, exchange: &Exchange, reply: &LlmReply, at: i64) -> Result<(PetReply, [Turn; 2]), String> {
    let parsed = prompt_service::parse_reply(&reply.text, exchange.structured, config.max_reply_chars);
    match (parsed, reply.stop)
    {
        // 거절 대체까지 거절했거나 대체할 모델이 없는 경우다. 거절하며 남긴 글은 답으로 쓰지 않는다.
        (_, LlmStop::Refused) => Err("업체의 안전 장치가 이 말에는 답하지 않았다. 다르게 말해 본다.".to_string()),
        (Some(pet_reply), _) =>
        {
            let turns = [exchange.user.clone(), prompt_service::pet_turn(&exchange.pet, &pet_reply, at)];
            Ok((pet_reply, turns))
        }
        (None, LlmStop::Truncated) => Err("답이 너무 길어 중간에 끊겼다.".to_string()),
        (None, LlmStop::Done) => Err("빈 답이 왔다.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::dto::{ModelProfile, Speaker};
    use crate::ai::model::llm::LlmRole;
    use crate::ai::service::prompt_service::PetBrief;

    fn settings(structured: bool) -> AiFile {
        let model = ModelProfile { id: "model-a".to_string(), name: "Model A".to_string(), max_tokens: None, low_effort: true, structured_outputs: structured, refusal_fallback: false };
        AiFile { has_key: true, model: Some(model), extra_prompt: "반말로".to_string(), ..AiFile::default() }
    }

    fn scene() -> Scene {
        Scene { addressed: PetBrief { label: "솜이(토끼)".to_string(), doing: "가만히 서 있다", actions: vec!["look", "doze"] }, others: Vec::new(), now: "2026-12-03 14:05, 목요일".to_string() }
    }

    fn reply(text: &str, stop: LlmStop) -> LlmReply {
        LlmReply { text: text.to_string(), stop, model: "model-a".to_string(), input_tokens: 10, output_tokens: 5, cache_read_tokens: 0, cache_write_tokens: 0 }
    }

    #[test]
    fn a_line_becomes_a_request_and_its_answer_becomes_two_turns() {
        let config = AiConfig::default();
        let earlier = [prompt_service::user_turn("솜이(토끼)", "안녕", 1), prompt_service::pet_turn("솜이(토끼)", &PetReply { say: "안녕!".to_string(), action: None }, 2)];
        let exchange = prepare(&config, &settings(true), &earlier, &scene(), "  졸려?  ", 30).unwrap();
        assert_eq!(exchange.request.model.id, "model-a");
        assert!(exchange.request.system.contains("말을 건 동물: 솜이(토끼)") && exchange.request.system.ends_with("반말로"));
        assert_eq!(exchange.request.schema, Some(prompt_service::reply_schema()));
        assert_eq!(exchange.request.max_tokens, config.max_tokens);
        assert_eq!(exchange.request.messages.len(), 3);
        assert_eq!((exchange.request.messages[2].role, exchange.request.messages[2].text.as_str()), (LlmRole::User, "(솜이(토끼)에게) 졸려?"));

        let (pet_reply, turns) = conclude(&config, &exchange, &reply(r#"{"say": "응, 졸려…", "action": "doze"}"#, LlmStop::Done), 33).unwrap();
        assert_eq!(pet_reply, PetReply { say: "응, 졸려…".to_string(), action: Some("doze") });
        assert_eq!(turns[0], Turn { speaker: Speaker::User, pet: "솜이(토끼)".to_string(), text: "졸려?".to_string(), action: None, at: 30, unprompted: false });
        assert_eq!(turns[1], Turn { speaker: Speaker::Pet, pet: "솜이(토끼)".to_string(), text: "응, 졸려…".to_string(), action: Some("doze".to_string()), at: 33, unprompted: false });
    }

    #[test]
    fn a_model_without_structured_outputs_gets_no_schema_and_answers_in_plain_text() {
        let config = AiConfig::default();
        let exchange = prepare(&config, &settings(false), &[], &scene(), "안녕", 1).unwrap();
        assert_eq!(exchange.request.schema, None);
        assert!(!exchange.request.system.contains("JSON"));
        let (pet_reply, _) = conclude(&config, &exchange, &reply("안녕! 반가워.", LlmStop::Done), 2).unwrap();
        assert_eq!(pet_reply, PetReply { say: "안녕! 반가워.".to_string(), action: None });
    }

    #[test]
    fn an_empty_or_overlong_line_and_a_missing_model_are_refused_before_sending() {
        let config = AiConfig { max_input_chars: 5, ..AiConfig::default() };
        assert!(prepare(&config, &settings(true), &[], &scene(), "   ", 1).is_err());
        assert!(prepare(&config, &settings(true), &[], &scene(), "가나다라마바", 1).is_err());
        assert!(prepare(&config, &settings(true), &[], &scene(), "가나다라마", 1).is_ok());
        assert!(prepare(&config, &AiFile::default(), &[], &scene(), "안녕", 1).unwrap_err().contains("모델"));
    }

    #[test]
    fn a_refused_or_empty_answer_leaves_no_turns() {
        let config = AiConfig::default();
        let exchange = prepare(&config, &settings(true), &[], &scene(), "안녕", 1).unwrap();
        assert!(conclude(&config, &exchange, &reply("", LlmStop::Refused), 2).unwrap_err().contains("안전 장치"));
        assert!(conclude(&config, &exchange, &reply("죄송하지만 답할 수 없다.", LlmStop::Refused), 2).is_err());
        assert!(conclude(&config, &exchange, &reply("", LlmStop::Done), 2).unwrap_err().contains("빈 답"));
        assert!(conclude(&config, &exchange, &reply("  ", LlmStop::Truncated), 2).unwrap_err().contains("끊겼다"));
        // 중간에 끊겼어도 읽을 말이 있으면 그 말을 쓴다.
        assert_eq!(conclude(&config, &exchange, &reply("안녕, 나는", LlmStop::Truncated), 2).unwrap().0.say, "안녕, 나는");
    }
}
