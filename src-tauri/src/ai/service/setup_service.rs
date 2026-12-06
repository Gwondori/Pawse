//! AI 설정(키, 모델, 추가 프롬프트)의 파일 글과 값 검사.

use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::{AiFile, Direction, ModelProfile, AI_FILE_VERSION};
use crate::ai::service::plan_service;
use crate::utils::json;

/// 키로 받을 수 있는 가장 긴 길이. 업체 키는 이보다 훨씬 짧다. 실수로 붙여 넣은 긴 글을 걸러 낸다.
const MAX_KEY_CHARS: usize = 512;

pub fn parse(text: &str) -> serde_json::Result<AiFile> {
    serde_json::from_str(text)
}

/// AI 설정 파일 글을 만든다.
pub fn to_text(file: &AiFile) -> String {
    // 문자열, 정수, 참거짓만 있어 직렬화가 실패하지 않는다.
    json::pretty(&AiFile { version: AI_FILE_VERSION, ..file.clone() }).expect("ai settings serialize")
}

/// 사용자가 넣은 키를 다듬어 검사한다. 앞뒤 공백은 버린다.
pub fn checked_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty()
    {
        return Err("키가 비어 있다.".to_string());
    }
    if key.chars().count() > MAX_KEY_CHARS || key.chars().any(|letter| letter.is_whitespace() || letter.is_control())
    {
        return Err("키 모양이 아니다. 업체 콘솔에서 복사한 키만 붙여 넣는다.".to_string());
    }
    Ok(key.to_string())
}

/// 추가 프롬프트를 검사한다. 앞뒤 공백은 버린다.
pub fn checked_prompt(text: &str, max_chars: usize) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > max_chars
    {
        return Err(format!("추가 프롬프트는 {}자까지 쓸 수 있다.", max_chars));
    }
    Ok(text.to_string())
}

/// 업체에게 받은 목록에서 모델을 고른다.
pub fn pick_model(models: &[ModelProfile], id: &str) -> Result<ModelProfile, String> {
    models.iter().find(|model| model.id == id).cloned().ok_or_else(|| "모델 목록에 없는 모델이다. 목록을 새로 받아 다시 고른다.".to_string())
}

/// 새로 받은 목록에 고른 모델이 있으면 그 모델의 옵션을 새 값으로 바꾼다. 바뀌었으면 true를 반환한다.
/// 목록에 없으면(업체가 내렸거나 이 키로는 쓸 수 없으면) 그대로 둔다. 요청할 때 업체가 알려 준다.
pub fn refresh_model(file: &mut AiFile, models: &[ModelProfile]) -> bool {
    let Some(current) = file.model.as_ref() else {
        return false;
    };
    match models.iter().find(|model| model.id == current.id)
    {
        Some(fresh) if fresh != current =>
        {
            file.model = Some(fresh.clone());
            true
        }
        _ => false,
    }
}

/// 키와 모델이 다 있어 대화할 수 있는지.
pub fn ready(file: &AiFile) -> bool {
    file.has_key && file.model.is_some()
}

/// 설정 창에서 보낸 행동 지휘 설정을 검사한다. 범위를 벗어난 값은 받지 않고 이유를 반환한다.
pub fn checked_direction(direction: Direction, config: &AiConfig) -> Result<Direction, String> {
    let within = |value: u32, (min, max): (u32, u32), name: &str, unit: &str| if (min..=max).contains(&value) { Ok(()) } else { Err(format!("{}은 {}{}에서 {}{} 사이로 정한다.", name, min, unit, max, unit)) };
    within(direction.interval_seconds, config.plan_interval_range, "계획을 받는 간격", "초")?;
    within(direction.daily_limit, config.daily_limit_range, "하루 상한", "번")?;
    within(direction.speak_gap_minutes, config.speak_gap_range, "먼저 말을 거는 간격", "분")?;
    Ok(direction)
}

/// 설정 파일에서 읽은 행동 지휘 설정을 범위 안으로 맞춘다. 파일을 손으로 고쳐 간격이 아주 짧아지면 요금이 크게 늘 수 있다.
pub fn fitted_direction(direction: Direction, config: &AiConfig) -> Direction {
    let fit = |value: u32, (min, max): (u32, u32)| value.clamp(min, max);
    Direction {
        interval_seconds: fit(direction.interval_seconds, config.plan_interval_range),
        daily_limit: fit(direction.daily_limit, config.daily_limit_range),
        speak_gap_minutes: fit(direction.speak_gap_minutes, config.speak_gap_range),
        ..direction
    }
}

/// 고른 모델로 행동 지휘를 쓸 수 없으면 그 이유. 계획은 정해진 모양(구조화 출력)으로만 받는다.
pub fn direction_unavailable(file: &AiFile) -> Option<&'static str> {
    file.model.as_ref().filter(|model| !model.structured_outputs).map(|_| plan_service::unavailable_reason())
}

/// 행동 지휘를 켜 두었고 계획을 받을 수 있는지.
pub fn can_direct(file: &AiFile) -> bool {
    ready(file) && file.direction.enabled && direction_unavailable(file).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::dto::Provider;

    fn model(id: &str, low_effort: bool) -> ModelProfile {
        ModelProfile { id: id.to_string(), name: id.to_uppercase(), max_tokens: Some(64_000), low_effort, structured_outputs: true, refusal_fallback: false }
    }

    #[test]
    fn the_file_round_trips_and_missing_fields_fall_back_to_defaults() {
        let file = AiFile { version: 0, provider: Provider::Claude, has_key: true, model: Some(model("model-a", true)), extra_prompt: "반말로".to_string(), direction: Direction::default() };
        let text = to_text(&file);
        assert!(text.contains("\"version\": 1") && text.contains("\"hasKey\": true") && text.contains("\"lowEffort\": true"), "{}", text);
        assert!(!text.to_lowercase().contains("sk-"));
        assert_eq!(parse(&text).unwrap(), AiFile { version: AI_FILE_VERSION, ..file });
        assert_eq!(parse("{}").unwrap(), AiFile::default());
        assert!(!ready(&AiFile::default()));
        assert!(!ready(&AiFile { has_key: true, ..AiFile::default() }));
        assert!(ready(&parse(&text).unwrap()));
    }

    #[test]
    fn direction_settings_stay_within_their_ranges() {
        let config = AiConfig::default();
        let direction = Direction { enabled: true, interval_seconds: 120, daily_limit: 300, speak_first: false, speak_gap_minutes: 10 };
        assert_eq!(checked_direction(direction.clone(), &config).unwrap(), direction);
        assert_eq!(checked_direction(Direction::default(), &config).unwrap(), Direction::default());
        assert!(checked_direction(Direction { interval_seconds: config.plan_interval_range.0 - 1, ..direction.clone() }, &config).unwrap_err().contains("간격"));
        assert!(checked_direction(Direction { daily_limit: config.daily_limit_range.1 + 1, ..direction.clone() }, &config).unwrap_err().contains("하루 상한"));
        assert!(checked_direction(Direction { speak_gap_minutes: 0, ..direction.clone() }, &config).is_err());
        // 손으로 고친 파일의 값은 범위 안으로 맞춘다. 켜고 끄는 값은 그대로 둔다.
        let fitted = fitted_direction(Direction { interval_seconds: 1, daily_limit: 1_000_000, speak_gap_minutes: 0, ..direction.clone() }, &config);
        assert_eq!(fitted, Direction { interval_seconds: config.plan_interval_range.0, daily_limit: config.daily_limit_range.1, speak_gap_minutes: config.speak_gap_range.0, ..direction });
    }

    #[test]
    fn directing_needs_a_key_a_model_that_answers_in_a_fixed_shape_and_the_switch() {
        let on = Direction { enabled: true, ..Direction::default() };
        let file = AiFile { has_key: true, model: Some(model("model-a", true)), direction: on.clone(), ..AiFile::default() };
        assert!(can_direct(&file) && direction_unavailable(&file).is_none());
        assert!(!can_direct(&AiFile { direction: Direction::default(), ..file.clone() }));
        assert!(!can_direct(&AiFile { has_key: false, ..file.clone() }));
        let plain = AiFile { model: Some(ModelProfile { structured_outputs: false, ..model("model-b", true) }), ..file.clone() };
        assert!(!can_direct(&plain) && direction_unavailable(&plain).is_some());
        // 모델을 아직 고르지 않았으면 쓸 수 없는 이유를 따로 말하지 않는다(모델부터 고르면 된다).
        assert!(direction_unavailable(&AiFile::default()).is_none());
    }

    #[test]
    fn a_key_is_trimmed_and_text_that_is_not_a_key_is_refused() {
        assert_eq!(checked_key("  sk-ant-abc_123 \n").unwrap(), "sk-ant-abc_123");
        assert!(checked_key("   ").is_err());
        assert!(checked_key("sk-ant abc").is_err());
        assert!(checked_key(&"k".repeat(MAX_KEY_CHARS + 1)).is_err());
    }

    #[test]
    fn the_extra_prompt_has_a_length_limit() {
        assert_eq!(checked_prompt("  반말로 대답해 줘  ", 20).unwrap(), "반말로 대답해 줘");
        assert!(checked_prompt(&"가".repeat(21), 20).is_err());
        assert_eq!(checked_prompt("", 20).unwrap(), "");
    }

    #[test]
    fn a_model_is_picked_from_the_list_and_its_options_follow_a_new_list() {
        let models = [model("model-a", true), model("model-b", false)];
        assert_eq!(pick_model(&models, "model-b").unwrap(), models[1]);
        assert!(pick_model(&models, "model-x").is_err());
        let mut file = AiFile { model: Some(model("model-b", true)), ..AiFile::default() };
        assert!(refresh_model(&mut file, &models));
        assert_eq!(file.model, Some(model("model-b", false)));
        assert!(!refresh_model(&mut file, &models));
        // 목록에서 사라진 모델은 그대로 둔다.
        assert!(!refresh_model(&mut file, &models[..1]));
        assert_eq!(file.model, Some(model("model-b", false)));
        assert!(!refresh_model(&mut AiFile::default(), &models));
    }
}
