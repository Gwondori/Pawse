//! 대화 기록의 파일 글과 길이 관리.

use crate::ai::model::dto::{ConversationFile, Turn, CONVERSATION_VERSION};
use crate::utils::json;

/// 대화 기록 파일을 읽는다. 모르는 버전이면 이유를 반환한다.
pub fn parse(text: &str) -> Result<Vec<Turn>, String> {
    let file: ConversationFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if file.version != CONVERSATION_VERSION
    {
        return Err(format!("대화 기록 파일의 버전({})을 모른다", file.version));
    }
    Ok(file.turns)
}

/// 대화 기록 파일 글을 만든다.
pub fn to_text(turns: &[Turn]) -> String {
    // 문자열과 정수만 있어 직렬화가 실패하지 않는다.
    json::pretty(&ConversationFile { version: CONVERSATION_VERSION, turns: turns.to_vec() }).expect("conversation serialize")
}

/// 새 차례들을 더하고, 한도를 넘으면 오래된 것부터 버린다.
pub fn append(turns: &mut Vec<Turn>, new: impl IntoIterator<Item = Turn>, cap: usize) {
    turns.extend(new);
    if turns.len() > cap
    {
        turns.drain(..turns.len() - cap);
    }
}

/// 가장 최근의 count 차례.
pub fn recent(turns: &[Turn], count: usize) -> &[Turn] {
    &turns[turns.len().saturating_sub(count)..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::dto::Speaker;

    fn turn(speaker: Speaker, text: &str) -> Turn {
        Turn { speaker, pet: "솜이(토끼)".to_string(), text: text.to_string(), action: None, at: 1_700_000_000, unprompted: false }
    }

    #[test]
    fn the_file_text_round_trips_and_an_unknown_version_is_refused() {
        let turns = vec![turn(Speaker::User, "안녕"), Turn { action: Some("sniff".to_string()), ..turn(Speaker::Pet, "킁킁, 안녕!") }];
        let text = to_text(&turns);
        assert!(text.starts_with("{\n    \"version\": 1,\n    \"turns\": [\n"), "{}", text);
        assert_eq!(parse(&text).unwrap(), turns);
        // 몸짓이 없는 차례에는 action을 적지 않는다.
        assert_eq!(text.matches("\"action\"").count(), 1);
        assert!(parse(&text.replace("\"version\": 1", "\"version\": 9")).unwrap_err().contains("버전"));
        assert!(parse("{").is_err());
    }

    #[test]
    fn the_oldest_turns_are_dropped_past_the_cap() {
        let mut turns = vec![turn(Speaker::User, "1"), turn(Speaker::Pet, "2")];
        append(&mut turns, [turn(Speaker::User, "3"), turn(Speaker::Pet, "4")], 3);
        assert_eq!(turns.iter().map(|turn| turn.text.as_str()).collect::<Vec<_>>(), ["2", "3", "4"]);
        assert_eq!(recent(&turns, 2).iter().map(|turn| turn.text.as_str()).collect::<Vec<_>>(), ["3", "4"]);
        assert_eq!(recent(&turns, 10).len(), 3);
    }
}
