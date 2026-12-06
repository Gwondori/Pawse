//! 업체에 보낸 요청 수와 토큰 수를 센다. 오늘 치와 처음부터의 합계를 따로 둔다.

use crate::ai::model::dto::{Tally, Tokens, UsageFile, USAGE_VERSION};
use crate::ai::model::llm::LlmReply;
use crate::utils::json;

/// 요청의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Chat,
    Plan,
}

pub fn parse(text: &str) -> serde_json::Result<UsageFile> {
    serde_json::from_str(text)
}

/// 사용량 파일 글을 만든다.
pub fn to_text(file: &UsageFile) -> String {
    // 문자열과 정수만 있어 직렬화가 실패하지 않는다.
    json::pretty(&UsageFile { version: USAGE_VERSION, ..file.clone() }).expect("usage serialize")
}

/// day(2026-12-05 형식)가 적혀 있는 날과 다르면 오늘 치를 비운다. 처음 적는 것이면 시작한 날도 적는다.
pub fn roll(file: &mut UsageFile, day: &str) {
    if file.since.is_empty()
    {
        file.since = day.to_string();
    }
    if file.day != day
    {
        file.day = day.to_string();
        file.today = Tally::default();
    }
}

fn add(tally: &mut Tally, call: Call, tokens: &Tokens) {
    match call
    {
        Call::Chat => tally.chats += 1,
        Call::Plan => tally.plans += 1,
    }
    tally.tokens.input += tokens.input;
    tally.tokens.output += tokens.output;
    tally.tokens.cache_read += tokens.cache_read;
    tally.tokens.cache_write += tokens.cache_write;
}

/// 요청 하나를 센다. 답을 받지 못한 요청은 횟수만 센다(하루 상한은 보낸 횟수로 따진다).
pub fn record(file: &mut UsageFile, day: &str, call: Call, reply: Option<&LlmReply>) {
    roll(file, day);
    let tokens = reply.map(|reply| Tokens { input: reply.input_tokens, output: reply.output_tokens, cache_read: reply.cache_read_tokens, cache_write: reply.cache_write_tokens }).unwrap_or_default();
    add(&mut file.today, call, &tokens);
    add(&mut file.total, call, &tokens);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::llm::LlmStop;

    fn reply(input: u64, output: u64, cache_read: u64, cache_write: u64) -> LlmReply {
        LlmReply { text: String::new(), stop: LlmStop::Done, model: "model-a".to_string(), input_tokens: input, output_tokens: output, cache_read_tokens: cache_read, cache_write_tokens: cache_write }
    }

    #[test]
    fn requests_add_up_for_the_day_and_since_the_start() {
        let mut file = UsageFile::default();
        record(&mut file, "2026-12-05", Call::Plan, Some(&reply(100, 400, 0, 900)));
        record(&mut file, "2026-12-05", Call::Plan, Some(&reply(120, 380, 900, 0)));
        record(&mut file, "2026-12-05", Call::Chat, Some(&reply(50, 20, 0, 0)));
        // 답을 받지 못한 요청은 횟수만 센다.
        record(&mut file, "2026-12-05", Call::Plan, None);
        let expected = Tally { chats: 1, plans: 3, tokens: Tokens { input: 270, output: 800, cache_read: 900, cache_write: 900 } };
        assert_eq!((file.today, file.total, file.day.as_str(), file.since.as_str()), (expected, expected, "2026-12-05", "2026-12-05"));

        // 날이 바뀌면 오늘 치만 비우고 합계는 이어 간다.
        record(&mut file, "2026-12-06", Call::Chat, Some(&reply(10, 5, 0, 0)));
        assert_eq!(file.today, Tally { chats: 1, plans: 0, tokens: Tokens { input: 10, output: 5, cache_read: 0, cache_write: 0 } });
        assert_eq!((file.total.chats, file.total.plans, file.total.tokens.output), (2, 3, 805));
        assert_eq!((file.day.as_str(), file.since.as_str()), ("2026-12-06", "2026-12-05"));
    }

    #[test]
    fn looking_at_the_usage_on_a_new_day_clears_yesterdays_count() {
        let mut file = UsageFile::default();
        record(&mut file, "2026-12-05", Call::Plan, None);
        roll(&mut file, "2026-12-05");
        assert_eq!(file.today.plans, 1);
        roll(&mut file, "2026-12-06");
        assert_eq!((file.today.plans, file.total.plans), (0, 1));
    }

    #[test]
    fn the_file_round_trips_and_missing_fields_fall_back_to_zero() {
        let mut file = UsageFile::default();
        record(&mut file, "2026-12-05", Call::Plan, Some(&reply(1, 2, 3, 4)));
        let text = to_text(&file);
        assert!(text.contains("\"version\": 1") && text.contains("\"cacheRead\": 3") && text.contains("\"since\": \"2026-12-05\""), "{}", text);
        assert_eq!(parse(&text).unwrap(), UsageFile { version: USAGE_VERSION, ..file });
        assert_eq!(parse("{}").unwrap(), UsageFile::default());
    }
}
