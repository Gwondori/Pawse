//! Claude(Anthropic) Messages API 어댑터. 공식 Rust SDK가 없어 HTTP로 직접 부른다.
//!
//! 모델 이름을 코드에 적어 두지 않는다. 쓸 수 있는 모델과 모델별 옵션(생각 깊이, 구조화 출력, 거절 대체)은 모델 목록(GET /v1/models)에서 읽는다.
//! 생각(thinking) 설정과 표본 추출 값(temperature 등)은 보내지 않는다. 모델마다 받는 값이 달라서, 비워 두는 것이 모든 모델에서 통한다.

use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::{RequestBuilder, Url};
use serde_json::{json, Map, Value};

use super::{BoxFuture, LlmClient};
use crate::ai::model::config::AiConfig;
use crate::ai::model::dto::ModelProfile;
use crate::ai::model::llm::{LlmError, LlmReply, LlmRequest, LlmRole, LlmStop};

const BASE_URL: &str = "https://api.anthropic.com";
const MESSAGES_PATH: &str = "/v1/messages";
const MODELS_PATH: &str = "/v1/models";
const API_VERSION: &str = "2026-10-21";
/// 안전 장치가 거절한 요청을 업체가 고른 다른 모델로 다시 답하게 하는 기능(fallbacks: "default")의 베타 이름.
/// 이 헤더를 붙여 모델 목록을 받으면 모델마다 대체할 수 있는 모델(allowed_fallback_models)이 함께 온다.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// 모델 목록 한 쪽의 크기(API의 최댓값)와, 끝없이 넘기지 않기 위한 쪽 수 한도.
const MODELS_PAGE_SIZE: &str = "1000";
const MAX_MODEL_PAGES: usize = 10;
/// 오류 응답이 JSON이 아닐 때(프록시의 차단 화면 등) 이유로 남기는 글자 수.
const SNIPPET_CHARS: usize = 160;

pub struct ClaudeClient {
    http: reqwest::Client,
    base_url: String,
    config: AiConfig,
}

impl ClaudeClient {
    /// OS의 프록시 설정과 인증서 저장소를 쓰는 클라이언트를 만든다.
    pub fn new(config: &AiConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder().connect_timeout(config.connect_timeout).user_agent(config.user_agent).build().map_err(|error| format!("HTTP 클라이언트를 만들지 못했다: {}", describe(&error)))?;
        Ok(Self { http, base_url: BASE_URL.to_string(), config: config.clone() })
    }

    fn headers(key: &str, beta: Option<&str>) -> Result<HeaderMap, LlmError> {
        // 헤더에 넣을 수 없는 글자가 든 키는 올바른 키가 아니다.
        let mut key = HeaderValue::from_str(key).map_err(|_| LlmError::Auth)?;
        key.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert("x-api-key", key);
        headers.insert("anthropic-version", HeaderValue::from_static(API_VERSION));
        if let Some(beta) = beta
        {
            headers.insert("anthropic-beta", HeaderValue::from_str(beta).map_err(|error| LlmError::Malformed(error.to_string()))?);
        }
        Ok(headers)
    }

    /// 요청을 보내고 JSON 답을 받는다. 일시적인 실패는 잠시 기다렸다가 다시 보낸다.
    async fn send(&self, build: impl Fn() -> RequestBuilder) -> Result<Value, LlmError> {
        let mut attempt = 0;
        loop
        {
            let (error, wait) = match build().send().await
            {
                Ok(response) =>
                {
                    let status = response.status().as_u16();
                    let should_retry = header_text(response.headers(), "x-should-retry").and_then(|value| value.parse::<bool>().ok());
                    let retry_after = header_text(response.headers(), "retry-after").and_then(|value| value.parse::<f64>().ok());
                    let request_id = header_text(response.headers(), "request-id").unwrap_or_default();
                    let text = response.text().await.map_err(|error| network_error(&error))?;
                    if (200..300).contains(&status)
                    {
                        return serde_json::from_str(&text).map_err(|error| LlmError::Malformed(error.to_string()));
                    }
                    let error = error_of(status, &text);
                    log::warn!("Claude 요청 실패: 상태 {}, 요청 ID {}, {}", status, request_id, error);
                    if !should_retry.unwrap_or(error.retryable() || matches!(status, 408 | 409))
                    {
                        return Err(error);
                    }
                    (error, retry_after)
                }
                Err(error) =>
                {
                    let error = network_error(&error);
                    log::warn!("Claude 요청 실패: {}", error);
                    if !error.retryable()
                    {
                        return Err(error);
                    }
                    (error, None)
                }
            };
            if attempt >= self.config.max_retries
            {
                return Err(error);
            }
            let backoff = self.config.retry_base.saturating_mul(2u32.saturating_pow(attempt));
            let delay = wait.filter(|seconds| seconds.is_finite() && *seconds >= 0.0).map(Duration::from_secs_f64).unwrap_or(backoff).min(self.config.retry_cap);
            attempt += 1;
            tokio::time::sleep(delay).await;
        }
    }

    async fn list(&self, key: &str, beta: Option<&str>) -> Result<Vec<ModelProfile>, LlmError> {
        let headers = Self::headers(key, beta)?;
        let mut profiles = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MAX_MODEL_PAGES
        {
            let mut params = vec![("limit", MODELS_PAGE_SIZE.to_string())];
            if let Some(after) = &after
            {
                params.push(("after_id", after.clone()));
            }
            let url = Url::parse_with_params(&format!("{}{}", self.base_url, MODELS_PATH), &params).map_err(|error| LlmError::Malformed(error.to_string()))?;
            let body = self.send(|| self.http.get(url.clone()).headers(headers.clone()).timeout(self.config.list_timeout)).await?;
            let (mut page, next) = parse_models(&body)?;
            profiles.append(&mut page);
            match next
            {
                Some(cursor) => after = Some(cursor),
                None => break,
            }
        }
        Ok(profiles)
    }
}

impl LlmClient for ClaudeClient {
    fn list_models<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Vec<ModelProfile>, LlmError>> {
        Box::pin(async move {
            // 거절 대체 베타를 쓸 수 없는 계정이면 헤더 때문에 요청이 거부된다. 그때는 헤더 없이 다시 받는다(거절 대체는 쓰지 않게 된다).
            match self.list(key, Some(FALLBACK_BETA)).await
            {
                Err(LlmError::BadRequest(reason)) =>
                {
                    log::info!("거절 대체 정보 없이 모델 목록을 다시 받는다: {}", reason);
                    self.list(key, None).await
                }
                other => other,
            }
        })
    }

    fn complete<'a>(&'a self, key: &'a str, request: &'a LlmRequest) -> BoxFuture<'a, Result<LlmReply, LlmError>> {
        Box::pin(async move {
            let headers = Self::headers(key, request.model.refusal_fallback.then_some(FALLBACK_BETA))?;
            let body = message_body(request);
            let url = format!("{}{}", self.base_url, MESSAGES_PATH);
            let value = self.send(|| self.http.post(&url).headers(headers.clone()).timeout(self.config.request_timeout).json(&body)).await?;
            parse_reply(&value, &request.model.id)
        })
    }
}

fn header_text(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get(name).and_then(|value| value.to_str().ok()).map(|value| value.trim().to_string())
}

/// 연결 단계의 실패는 망 문제로, 연결된 뒤 답을 기다리다 끝난 것은 시간 초과로 본다.
fn network_error(error: &reqwest::Error) -> LlmError {
    if error.is_timeout() && !error.is_connect()
    {
        LlmError::Timeout
    }
    else
    {
        LlmError::Network(describe(error))
    }
}

/// 오류와 그 원인을 한 줄로 잇는다. reqwest의 겉 문구만으로는 인증서·프록시 같은 진짜 이유가 보이지 않는다.
fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source
    {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text)
        {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

/// Messages API 요청 본문을 만든다. 모델이 받는 옵션만 넣는다.
fn message_body(request: &LlmRequest) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|message| {
            let role = match message.role
            {
                LlmRole::User => "user",
                LlmRole::Assistant => "assistant",
            };
            json!({ "role": role, "content": message.text })
        })
        .collect();
    let max_tokens = request.model.max_tokens.map_or(request.max_tokens, |limit| limit.min(request.max_tokens));
    let mut body = Map::new();
    body.insert("model".to_string(), json!(request.model.id));
    body.insert("max_tokens".to_string(), json!(max_tokens));
    if !request.system.is_empty()
    {
        // 캐시에 둘 때는 글 블록으로 보내고 그 블록에 표시를 붙인다. 표시 앞까지(여기서는 system 전체)가 캐시에 들어간다.
        let system = if request.cache_system { json!([{ "type": "text", "text": request.system, "cache_control": { "type": "ephemeral" } }]) } else { json!(request.system) };
        body.insert("system".to_string(), system);
    }
    body.insert("messages".to_string(), Value::Array(messages));
    let mut output = Map::new();
    if request.model.low_effort
    {
        output.insert("effort".to_string(), json!("low"));
    }
    if let Some(schema) = request.schema.as_ref().filter(|_| request.model.structured_outputs)
    {
        output.insert("format".to_string(), json!({ "type": "json_schema", "schema": schema }));
    }
    if !output.is_empty()
    {
        body.insert("output_config".to_string(), Value::Object(output));
    }
    if request.model.refusal_fallback
    {
        body.insert("fallbacks".to_string(), json!("default"));
    }
    Value::Object(body)
}

/// Messages API 답에서 글과 끝난 이유를 읽는다. 생각 블록과 대체 표시 블록은 건너뛰고 글 블록만 잇는다.
fn parse_reply(body: &Value, requested_model: &str) -> Result<LlmReply, LlmError> {
    let stop = match body.get("stop_reason").and_then(Value::as_str)
    {
        Some("refusal") => LlmStop::Refused,
        Some("max_tokens") => LlmStop::Truncated,
        Some(_) => LlmStop::Done,
        None => return Err(LlmError::Malformed("답에 stop_reason이 없다".to_string())),
    };
    let blocks = body.get("content").and_then(Value::as_array).ok_or_else(|| LlmError::Malformed("답에 content가 없다".to_string()))?;
    let text: String = blocks.iter().filter(|block| block.get("type").and_then(Value::as_str) == Some("text")).filter_map(|block| block.get("text").and_then(Value::as_str)).collect();
    let usage = |name: &str| body.get("usage").and_then(|usage| usage.get(name)).and_then(Value::as_u64).unwrap_or(0);
    Ok(LlmReply {
        text,
        stop,
        model: body.get("model").and_then(Value::as_str).unwrap_or(requested_model).to_string(),
        input_tokens: usage("input_tokens"),
        output_tokens: usage("output_tokens"),
        cache_read_tokens: usage("cache_read_input_tokens"),
        cache_write_tokens: usage("cache_creation_input_tokens"),
    })
}

/// 모델 목록 한 쪽을 읽는다. 다음 쪽이 있으면 그 쪽을 받을 때 쓸 커서를 함께 반환한다.
fn parse_models(body: &Value) -> Result<(Vec<ModelProfile>, Option<String>), LlmError> {
    let items = body.get("data").and_then(Value::as_array).ok_or_else(|| LlmError::Malformed("모델 목록에 data가 없다".to_string()))?;
    let profiles = items.iter().filter_map(model_profile).collect();
    let has_more = body.get("has_more").and_then(Value::as_bool).unwrap_or(false);
    let next = body.get("last_id").and_then(Value::as_str).filter(|_| has_more).map(str::to_string);
    Ok((profiles, next))
}

/// 모델 하나와 그 모델이 받는 옵션. 서비스가 끝난(retired) 모델과 ID가 없는 항목은 뺀다.
fn model_profile(item: &Value) -> Option<ModelProfile> {
    let id = item.get("id").and_then(Value::as_str)?;
    if item.get("lifecycle").and_then(Value::as_str) == Some("retired")
    {
        return None;
    }
    let supported = |value: &Value| value.get("supported").and_then(Value::as_bool).unwrap_or(false);
    let capabilities = &item["capabilities"];
    Some(ModelProfile {
        id: id.to_string(),
        name: item.get("display_name").and_then(Value::as_str).unwrap_or(id).to_string(),
        max_tokens: item.get("max_tokens").and_then(Value::as_u64).filter(|limit| *limit > 0).map(|limit| u32::try_from(limit).unwrap_or(u32::MAX)),
        low_effort: supported(&capabilities["effort"]) && supported(&capabilities["effort"]["low"]),
        structured_outputs: supported(&capabilities["structured_outputs"]),
        refusal_fallback: item.get("allowed_fallback_models").and_then(Value::as_array).is_some_and(|models| !models.is_empty()),
    })
}

/// 실패한 응답의 상태 코드와 본문에서 이유를 읽는다.
/// 본문이 API의 오류 형식이 아니면 업체가 아니라 중간의 프록시나 보안 장비가 답한 것으로 본다.
fn error_of(status: u16, text: &str) -> LlmError {
    let body: Option<Value> = serde_json::from_str(text).ok();
    let detail = body.as_ref().filter(|body| body.get("type").and_then(Value::as_str) == Some("error")).and_then(|body| body.get("error"));
    let Some(detail) = detail else {
        let snippet: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SNIPPET_CHARS).collect();
        return LlmError::Network(format!("업체의 오류 형식이 아닌 {} 응답이 왔다. 프록시나 보안 장비가 막았을 수 있다: {}", status, snippet));
    };
    let kind = detail.get("type").and_then(Value::as_str).unwrap_or_default();
    let message = detail.get("message").and_then(Value::as_str).unwrap_or(kind).to_string();
    match status
    {
        401 => LlmError::Auth,
        402 => LlmError::Billing,
        403 => LlmError::Permission(message),
        404 if kind == "not_found_error" => LlmError::ModelNotFound,
        429 => LlmError::RateLimited,
        529 => LlmError::Overloaded,
        500..=599 => LlmError::Server(status, message),
        _ => LlmError::BadRequest(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::model::llm::LlmMessage;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    fn profile() -> ModelProfile {
        ModelProfile { id: "model-a".to_string(), name: "Model A".to_string(), max_tokens: Some(8_000), low_effort: true, structured_outputs: true, refusal_fallback: true }
    }

    fn request(model: ModelProfile) -> LlmRequest {
        LlmRequest {
            model,
            system: "너는 토끼다.".to_string(),
            messages: vec![LlmMessage { role: LlmRole::User, text: "안녕".to_string() }, LlmMessage { role: LlmRole::Assistant, text: "안녕!".to_string() }, LlmMessage { role: LlmRole::User, text: "뭐 해?".to_string() }],
            schema: Some(json!({ "type": "object" })),
            max_tokens: 16_000,
            cache_system: false,
        }
    }

    #[test]
    fn the_body_carries_only_the_options_the_model_takes() {
        let body = message_body(&request(profile()));
        assert_eq!(
            body,
            json!({
                "model": "model-a",
                "max_tokens": 8_000,
                "system": "너는 토끼다.",
                "messages": [{ "role": "user", "content": "안녕" }, { "role": "assistant", "content": "안녕!" }, { "role": "user", "content": "뭐 해?" }],
                "output_config": { "effort": "low", "format": { "type": "json_schema", "schema": { "type": "object" } } },
                "fallbacks": "default",
            })
        );
        // 옵션을 받지 않는 모델에는 넣지 않고, 생각 설정과 표본 추출 값은 어느 모델에도 넣지 않는다.
        let plain = ModelProfile { max_tokens: None, low_effort: false, structured_outputs: false, refusal_fallback: false, ..profile() };
        let body = message_body(&request(plain));
        let mut keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["max_tokens", "messages", "model", "system"]);
        assert_eq!(body["max_tokens"], 16_000);
    }

    #[test]
    fn a_system_prompt_that_stays_the_same_is_marked_for_the_cache() {
        let body = message_body(&LlmRequest { cache_system: true, ..request(profile()) });
        assert_eq!(body["system"], json!([{ "type": "text", "text": "너는 토끼다.", "cache_control": { "type": "ephemeral" } }]));
        // 캐시 표시는 system에만 붙는다. 메시지는 요청마다 달라 캐시에 두지 않는다.
        assert_eq!(body["messages"][0], json!({ "role": "user", "content": "안녕" }));
        assert!(body.get("cache_control").is_none());
    }

    #[test]
    fn a_reply_joins_its_text_blocks_and_tells_why_it_ended() {
        let body = json!({
            "model": "model-b",
            "stop_reason": "end_turn",
            "content": [{ "type": "thinking", "thinking": "" }, { "type": "fallback", "from": { "model": "model-a" }, "to": { "model": "model-b" } }, { "type": "text", "text": "{\"say\":" }, { "type": "text", "text": "\"안녕\"}" }],
            "usage": { "input_tokens": 120, "output_tokens": 30, "cache_read_input_tokens": 900, "cache_creation_input_tokens": 40 },
        });
        assert_eq!(parse_reply(&body, "model-a").unwrap(), LlmReply { text: "{\"say\":\"안녕\"}".to_string(), stop: LlmStop::Done, model: "model-b".to_string(), input_tokens: 120, output_tokens: 30, cache_read_tokens: 900, cache_write_tokens: 40 });
        let refused = json!({ "stop_reason": "refusal", "content": [], "stop_details": { "type": "refusal", "category": "cyber" } });
        assert_eq!(parse_reply(&refused, "model-a").unwrap().stop, LlmStop::Refused);
        assert_eq!(parse_reply(&refused, "model-a").unwrap().model, "model-a");
        assert_eq!(parse_reply(&json!({ "stop_reason": "max_tokens", "content": [{ "type": "text", "text": "안" }] }), "model-a").unwrap().stop, LlmStop::Truncated);
        assert!(matches!(parse_reply(&json!({ "content": [] }), "model-a"), Err(LlmError::Malformed(_))));
    }

    #[test]
    fn the_model_list_tells_which_options_each_model_takes() {
        let body = json!({
            "data": [
                {
                    "type": "model", "id": "model-a", "display_name": "Model A", "lifecycle": "active", "max_tokens": 128_000,
                    "capabilities": { "effort": { "supported": true, "low": { "supported": true } }, "structured_outputs": { "supported": true } },
                    "allowed_fallback_models": ["model-b"],
                },
                { "type": "model", "id": "model-old", "display_name": "Model Old", "lifecycle": "deprecated", "max_tokens": 0, "capabilities": { "effort": { "supported": false, "low": { "supported": true } }, "structured_outputs": { "supported": false } }, "allowed_fallback_models": [] },
                { "type": "model", "id": "model-gone", "lifecycle": "retired" },
                { "type": "model", "id": "model-bare" },
            ],
            "has_more": true,
            "first_id": "model-a",
            "last_id": "model-bare",
        });
        let (profiles, next) = parse_models(&body).unwrap();
        assert_eq!(next.as_deref(), Some("model-bare"));
        assert_eq!(profiles[0], ModelProfile { id: "model-a".to_string(), name: "Model A".to_string(), max_tokens: Some(128_000), low_effort: true, structured_outputs: true, refusal_fallback: true });
        assert_eq!(profiles[1], ModelProfile { id: "model-old".to_string(), name: "Model Old".to_string(), max_tokens: None, low_effort: false, structured_outputs: false, refusal_fallback: false });
        assert_eq!(profiles[2], ModelProfile { id: "model-bare".to_string(), name: "model-bare".to_string(), max_tokens: None, low_effort: false, structured_outputs: false, refusal_fallback: false });
        assert_eq!(profiles.len(), 3);
        let (_, next) = parse_models(&json!({ "data": [], "has_more": false, "last_id": "x" })).unwrap();
        assert_eq!(next, None);
        assert!(matches!(parse_models(&json!({})), Err(LlmError::Malformed(_))));
    }

    #[test]
    fn a_failed_response_becomes_a_reason_the_user_can_act_on() {
        let api = |kind: &str, message: &str| json!({ "type": "error", "error": { "type": kind, "message": message }, "request_id": "req_1" }).to_string();
        assert_eq!(error_of(401, &api("authentication_error", "invalid x-api-key")), LlmError::Auth);
        assert_eq!(error_of(402, &api("billing_error", "no credit")), LlmError::Billing);
        assert_eq!(error_of(403, &api("permission_error", "not allowed")), LlmError::Permission("not allowed".to_string()));
        assert_eq!(error_of(404, &api("not_found_error", "model: model-x")), LlmError::ModelNotFound);
        assert_eq!(error_of(429, &api("rate_limit_error", "slow down")), LlmError::RateLimited);
        assert_eq!(error_of(529, &api("overloaded_error", "busy")), LlmError::Overloaded);
        assert_eq!(error_of(500, &api("api_error", "oops")), LlmError::Server(500, "oops".to_string()));
        assert_eq!(error_of(400, &api("invalid_request_error", "bad beta")), LlmError::BadRequest("bad beta".to_string()));
        // 회사 프록시의 차단 화면처럼 API의 오류 형식이 아닌 응답은 망 문제로 알린다.
        let blocked = error_of(403, "<html>\n<body>Access   Denied by policy</body></html>");
        assert!(matches!(&blocked, LlmError::Network(reason) if reason.contains("403") && reason.contains("Access Denied by policy")), "{:?}", blocked);
    }

    /// 정해 둔 응답을 차례로 돌려주는 한 번짜리 HTTP 서버. 받은 요청(헤더와 본문)을 모아 반환한다.
    fn serve(responses: Vec<(u16, Vec<(&'static str, &'static str)>, String)>) -> (String, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, headers, body) in responses
            {
                let (mut stream, _) = listener.accept().unwrap();
                let mut received = Vec::new();
                let mut buffer = [0u8; 4096];
                loop
                {
                    let count = stream.read(&mut buffer).unwrap();
                    if count == 0
                    {
                        break;
                    }
                    received.extend_from_slice(&buffer[..count]);
                    // 헤더는 ASCII라 글에서 찾은 위치가 바이트 위치와 같다.
                    let text = String::from_utf8_lossy(&received).to_string();
                    if let Some(header_end) = text.find("\r\n\r\n")
                    {
                        let length = text[..header_end].lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|value| value.trim().parse::<usize>().unwrap())).unwrap_or(0);
                        if received.len() >= header_end + 4 + length
                        {
                            break;
                        }
                    }
                }
                requests.push(String::from_utf8_lossy(&received).to_string());
                let extra: String = headers.iter().map(|(name, value)| format!("{}: {}\r\n", name, value)).collect();
                let response = format!("HTTP/1.1 {} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{}\r\n{}", status, body.len(), extra, body);
                stream.write_all(response.as_bytes()).unwrap();
            }
            requests
        });
        (format!("http://{}", address), handle)
    }

    fn client(base_url: String) -> ClaudeClient {
        let config = AiConfig { retry_base: Duration::from_millis(1), ..AiConfig::default() };
        // 시험 서버는 이 컴퓨터에 있으므로 시스템 프록시를 거치지 않는다.
        let http = reqwest::Client::builder().no_proxy().user_agent(config.user_agent).build().unwrap();
        ClaudeClient { http, base_url, config }
    }

    #[test]
    fn a_message_is_sent_with_the_key_and_version_and_retried_when_the_server_is_busy() {
        let busy = json!({ "type": "error", "error": { "type": "overloaded_error", "message": "busy" } }).to_string();
        let answer = json!({ "model": "model-a", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "안녕!" }], "usage": { "input_tokens": 9, "output_tokens": 3 } }).to_string();
        let (base_url, server) = serve(vec![(529, vec![("retry-after", "0")], busy), (200, vec![], answer)]);
        let client = client(base_url);
        let request = request(profile());
        let reply = tauri::async_runtime::block_on(client.complete("sk-test-key", &request)).unwrap();
        assert_eq!((reply.text.as_str(), reply.stop, reply.output_tokens), ("안녕!", LlmStop::Done, 3));
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        let sent = requests[1].to_ascii_lowercase();
        assert!(sent.starts_with("post /v1/messages http/1.1"), "{}", sent);
        for header in ["x-api-key: sk-test-key", "anthropic-version: 2026-10-21", "anthropic-beta: server-side-fallback-2026-07-01", "user-agent: desktop-pet", "content-type: application/json"]
        {
            assert!(sent.contains(header), "{} 가 없다: {}", header, sent);
        }
        let body: Value = serde_json::from_str(requests[1].split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body, message_body(&request));
    }

    #[test]
    fn a_wrong_key_fails_at_once_and_a_model_without_fallback_sends_no_beta_header() {
        let denied = json!({ "type": "error", "error": { "type": "authentication_error", "message": "invalid x-api-key" } }).to_string();
        let (base_url, server) = serve(vec![(401, vec![], denied)]);
        let client = client(base_url);
        let request = request(ModelProfile { refusal_fallback: false, ..profile() });
        assert_eq!(tauri::async_runtime::block_on(client.complete("sk-wrong", &request)), Err(LlmError::Auth));
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(!requests[0].to_ascii_lowercase().contains("anthropic-beta"));
        // 헤더에 넣을 수 없는 키는 보내지도 않는다.
        assert_eq!(tauri::async_runtime::block_on(client.complete("sk\nbroken", &request)), Err(LlmError::Auth));
    }

    #[test]
    fn the_model_list_follows_pages_and_falls_back_when_the_beta_header_is_refused() {
        let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "Unexpected value(s) for the `anthropic-beta` header." } }).to_string();
        let first = json!({ "data": [{ "id": "model-a", "display_name": "Model A" }], "has_more": true, "last_id": "model-a" }).to_string();
        let second = json!({ "data": [{ "id": "model-b", "display_name": "Model B" }], "has_more": false, "last_id": "model-b" }).to_string();
        let (base_url, server) = serve(vec![(400, vec![], refused), (200, vec![], first), (200, vec![], second)]);
        let client = client(base_url);
        let profiles = tauri::async_runtime::block_on(client.list_models("sk-test-key")).unwrap();
        assert_eq!(profiles.iter().map(|profile| profile.id.as_str()).collect::<Vec<_>>(), ["model-a", "model-b"]);
        let requests = server.join().unwrap();
        let lines: Vec<String> = requests.iter().map(|request| request.lines().next().unwrap().to_ascii_lowercase()).collect();
        assert_eq!(lines, ["get /v1/models?limit=1000 http/1.1", "get /v1/models?limit=1000 http/1.1", "get /v1/models?limit=1000&after_id=model-a http/1.1"]);
        assert!(requests[0].to_ascii_lowercase().contains("anthropic-beta"));
        assert!(!requests[1].to_ascii_lowercase().contains("anthropic-beta"));
    }

    #[test]
    fn an_unreachable_server_is_reported_as_a_network_problem() {
        // 아무도 듣지 않는 포트. 묶었다가 바로 닫아 빈 포트 번호를 얻는다.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let client = client(format!("http://127.0.0.1:{}", port));
        let error = tauri::async_runtime::block_on(client.list_models("sk-test-key")).unwrap_err();
        assert!(matches!(error, LlmError::Network(_)), "{:?}", error);
    }
}
