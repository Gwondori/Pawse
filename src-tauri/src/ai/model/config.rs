//! AI 대화의 수치와 한도.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct AiConfig {
    /// 업체 서버에 연결되기를 기다리는 최대 시간.
    pub connect_timeout: Duration,
    /// 답 하나를 기다리는 최대 시간. 이 동안 펫은 생각하는 말풍선을 띄우고 서 있는다.
    pub request_timeout: Duration,
    /// 모델 목록을 기다리는 최대 시간.
    pub list_timeout: Duration,
    /// 일시적인 실패(사용 한도, 과부하, 연결 실패)에 다시 시도하는 횟수.
    pub max_retries: u32,
    /// 다시 시도하기 전에 기다리는 시간. 시도할 때마다 두 배가 되고 retry_cap을 넘지 않는다.
    pub retry_base: Duration,
    pub retry_cap: Duration,
    /// 답의 최대 토큰 수. 모델이 생각하는 데 쓰는 토큰도 여기에 들어서 넉넉히 둔다. 모델의 한도가 더 작으면 그 한도를 쓴다.
    pub max_tokens: u32,
    /// 요청에 싣는 지난 대화의 최대 차례 수(사용자의 말과 펫의 말을 각각 한 차례로 센다).
    pub history_turns: usize,
    /// 파일에 남기는 지난 대화의 최대 차례 수. 넘으면 오래된 것부터 버린다.
    pub stored_turns: usize,
    /// 대화창에 보여 주는 지난 대화의 최대 차례 수.
    pub shown_turns: usize,
    /// 사용자가 한 번에 보낼 수 있는 글자 수.
    pub max_input_chars: usize,
    /// 설정 창의 추가 프롬프트 글자 수.
    pub max_prompt_chars: usize,
    /// 펫의 말 한 번의 최대 글자 수. 넘는 부분은 버린다.
    pub max_reply_chars: usize,
    /// 말풍선이 떠 있는 시간(초): 기본 시간에 글자 수만큼 더하고, 최대 시간을 넘지 않는다.
    pub bubble_base_seconds: f64,
    pub bubble_seconds_per_char: f64,
    pub bubble_max_seconds: f64,
    /// 답을 받지 못한 이유를 말풍선에 띄워 두는 시간(초).
    pub error_bubble_seconds: f64,
    /// 대화창을 열었을 때 펫이 사용자의 말을 기다리며 서 있는 시간(초).
    pub attend_seconds: f64,
    /// 답을 기다리는 동안 말풍선에 띄우는 글.
    pub thinking_text: &'static str,
    /// 요청에 붙이는 클라이언트 이름. 앱이나 사용자를 알 수 있는 내용은 넣지 않는다.
    pub user_agent: &'static str,
    /// 행동 지휘가 계획을 받을 때인지 살펴보는 간격.
    pub director_tick: Duration,
    /// 지휘가 켜진 뒤(앱을 켠 뒤 포함) 첫 계획을 받기까지 기다리는 시간(초). 처음 펫들이 들어올 틈을 준다.
    pub plan_warmup_seconds: f64,
    /// 사용자가 끼어든 일(쓰다듬기, 누르기, 들었다 놓기)이나 새 펫이 온 일 뒤에 새 계획을 받기까지 기다리는 시간(초). 그 일이 끝날 틈을 준다.
    pub plan_settle_seconds: f64,
    /// 계획 요청 사이의 최소 간격(초). 끼어드는 일이 잦아도 이보다 자주 받지 않는다.
    pub plan_min_gap_seconds: f64,
    /// 계획 하나가 채우는 시간은 받는 간격의 이 배수다. 다음 계획이 오기 전에 단계가 떨어지지 않게 조금 길게 받는다.
    pub plan_cover_ratio: f64,
    /// 커서가 이만큼(초) 움직이지 않으면 사용자가 자리에 없는 것으로 보고 계획을 받지 않는다.
    pub idle_seconds: f64,
    /// 계획 답의 최대 토큰 수. 모델이 생각하는 데 쓰는 토큰도 여기에 든다.
    pub plan_max_tokens: u32,
    /// 계획 요청에 적는 최근 대화의 최대 차례 수.
    pub plan_history_turns: usize,
    /// 계획 하나에서 펫 한 마리가 받는 단계의 최대 수. 넘는 단계는 버린다.
    pub plan_max_steps: usize,
    /// 계획 하나에서 펫들이 먼저 건넬 수 있는 말의 수. 넘는 말은 버린다.
    pub plan_max_lines: usize,
    /// 먼저 건네는 말 하나와, 계획 요청에 적는 대화 한 줄의 최대 글자 수.
    pub plan_line_chars: usize,
    /// 계획 단계에서 받는 시간(초)의 범위. 모델이 적은 시간을 이 안으로 맞춘다.
    pub plan_step_min_seconds: f64,
    pub plan_wait_max_seconds: f64,
    pub plan_walk_max_seconds: f64,
    pub plan_run_max_seconds: f64,
    pub plan_lounge_max_seconds: f64,
    /// 다른 펫에게 걸어서 다가가는 단계의 최대 시간(초). 가까워지면 그 전에 멈춘다.
    pub plan_approach_max_seconds: f64,
    /// 설정 창에서 고칠 수 있는 범위(최소, 최대): 계획 간격(초), 하루 상한(번), 먼저 말 거는 간격(분).
    pub plan_interval_range: (u32, u32),
    pub daily_limit_range: (u32, u32),
    pub speak_gap_range: (u32, u32),
    /// 업체가 캐시에 둔 프롬프트를 유지하는 시간. 계획 간격이 이보다 짧을 때만 캐시에 둔다(길면 쓰기 값만 더 든다).
    pub cache_ttl: Duration,
}

impl AiConfig {
    /// 답 하나를 기다릴 수 있는 가장 긴 시간(초). 다시 시도하는 시간까지 넣는다.
    /// 그동안 펫은 생각하는 말풍선을 띄우고 서 있고, 답이나 실패 이유가 오면 그것으로 바뀐다.
    pub fn longest_wait(&self) -> f64 {
        (self.request_timeout + self.retry_cap).as_secs_f64() * f64::from(self.max_retries + 1)
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(60),
            list_timeout: Duration::from_secs(20),
            max_retries: 2,
            retry_base: Duration::from_millis(500),
            retry_cap: Duration::from_secs(5),
            max_tokens: 16_000,
            history_turns: 40,
            stored_turns: 200,
            shown_turns: 12,
            max_input_chars: 2_000,
            max_prompt_chars: 2_000,
            max_reply_chars: 2_000,
            bubble_base_seconds: 4.0,
            bubble_seconds_per_char: 0.12,
            bubble_max_seconds: 40.0,
            error_bubble_seconds: 6.0,
            attend_seconds: 30.0,
            thinking_text: "…",
            user_agent: "desktop-pet",
            director_tick: Duration::from_secs(1),
            plan_warmup_seconds: 15.0,
            plan_settle_seconds: 6.0,
            plan_min_gap_seconds: 30.0,
            plan_cover_ratio: 1.25,
            idle_seconds: 300.0,
            plan_max_tokens: 6_000,
            plan_history_turns: 6,
            plan_max_steps: 12,
            plan_max_lines: 2,
            plan_line_chars: 200,
            plan_step_min_seconds: 1.0,
            plan_wait_max_seconds: 60.0,
            plan_walk_max_seconds: 15.0,
            plan_run_max_seconds: 5.0,
            plan_lounge_max_seconds: 300.0,
            plan_approach_max_seconds: 30.0,
            plan_interval_range: (60, 900),
            daily_limit_range: (10, 2_000),
            speak_gap_range: (1, 240),
            cache_ttl: Duration::from_secs(300),
        }
    }
}
