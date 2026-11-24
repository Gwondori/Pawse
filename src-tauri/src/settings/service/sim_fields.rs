//! 설정 창에서 보여 주고 고치는 시뮬레이션 수치 목록. 키, 설명, 범위, 잠금 여부와 SimConfig 접근을 한곳에 둔다.
//! SimConfig에 필드를 더하면 여기에도 더한다. 빠뜨리면 테스트 every_sim_config_field_is_listed가 컴파일되지 않는다.

use std::sync::OnceLock;

use crate::pet::model::config::SimConfig;
use crate::settings::model::dto::{FieldGroup, FieldUnit};

type Getter = fn(&SimConfig) -> f64;
type Setter = fn(&mut SimConfig, f64);
type Access = (&'static str, Getter, Setter);

/// 설정 창에 묶음을 보여 주는 순서.
pub const GROUP_ORDER: [FieldGroup; 7] = [FieldGroup::Start, FieldGroup::Body, FieldGroup::Move, FieldGroup::Rest, FieldGroup::Jump, FieldGroup::Mouse, FieldGroup::Social];

/// 앞의 값이 뒤의 값보다 클 수 없는 짝.
pub const ORDERED_PAIRS: [(&str, &str); 11] = [
    ("visits.min_population", "visits.max_population"),
    ("visits.interval.min", "visits.interval.max"),
    ("founder_interval.min", "founder_interval.max"),
    ("idle_time.min", "idle_time.max"),
    ("walk_time.min", "walk_time.max"),
    ("run_time.min", "run_time.max"),
    ("lounge_time.min", "lounge_time.max"),
    ("jump_min_rise", "jump_max_rise"),
    ("head_area.bottom", "head_area.top"),
    ("social.play_time.min", "social.play_time.max"),
    ("social.hop_min_ratio", "social.hop_trigger_ratio"),
];

/// 수치 하나의 설명과 SimConfig 접근.
pub struct SimField {
    /// SimConfig 안의 필드 경로. 설정 파일의 키로도 쓴다.
    pub key: &'static str,
    pub group: FieldGroup,
    pub unit: FieldUnit,
    pub label: &'static str,
    pub description: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub integer: bool,
    /// 그림 길이에 맞춘 값이라 고칠 수 없다. 설정 파일에 있어도 무시한다.
    pub locked: bool,
    get: Getter,
    set: Setter,
}

impl SimField {
    pub fn get(&self, config: &SimConfig) -> f64 {
        (self.get)(config)
    }

    pub fn set(&self, config: &mut SimConfig, value: f64) {
        (self.set)(config, value)
    }

    fn locked(mut self) -> Self {
        self.locked = true;
        self
    }
}

/// SimConfig 필드 경로로 키와 읽기·쓰기 함수를 만든다. 정수 필드에는 값 검사를 거친 정수만 들어온다.
macro_rules! access {
    ($a:ident) => {
        (stringify!($a), (|c: &SimConfig| c.$a as f64) as Getter, (|c: &mut SimConfig, v: f64| c.$a = v as _) as Setter)
    };
    ($a:ident . $b:ident) => {
        (concat!(stringify!($a), ".", stringify!($b)), (|c: &SimConfig| c.$a.$b as f64) as Getter, (|c: &mut SimConfig, v: f64| c.$a.$b = v as _) as Setter)
    };
    ($a:ident . $b:ident . $c:ident) => {
        (concat!(stringify!($a), ".", stringify!($b), ".", stringify!($c)), (|c: &SimConfig| c.$a.$b.$c as f64) as Getter, (|c: &mut SimConfig, v: f64| c.$a.$b.$c = v as _) as Setter)
    };
}

/// range는 (최솟값, 최댓값, 설정 창에서 한 번에 바뀌는 양)이다.
fn field(access: Access, group: FieldGroup, unit: FieldUnit, range: (f64, f64, f64), label: &'static str, description: &'static str) -> SimField {
    let (key, get, set) = access;
    let (min, max, step) = range;
    let integer = matches!(unit, FieldUnit::Times | FieldUnit::Pets);
    SimField { key, group, unit, label, description, min, max, step, integer, locked: false, get, set }
}

/// 묶음의 이름.
pub fn group_label(group: FieldGroup) -> &'static str {
    match group
    {
        FieldGroup::Start => "시작",
        FieldGroup::Body => "몸",
        FieldGroup::Move => "걷기와 달리기",
        FieldGroup::Rest => "쉬기와 잔동작",
        FieldGroup::Jump => "점프와 낙하",
        FieldGroup::Mouse => "마우스 반응",
        FieldGroup::Social => "펫끼리",
    }
}

/// 키로 수치를 찾는다.
pub fn find(key: &str) -> Option<&'static SimField> {
    fields().iter().find(|field| field.key == key)
}

/// 모든 수치. 묶음 안에서는 이 순서로 보인다.
pub fn fields() -> &'static [SimField] {
    static FIELDS: OnceLock<Vec<SimField>> = OnceLock::new();
    FIELDS.get_or_init(build)
}

fn build() -> Vec<SimField> {
    use FieldGroup::{Body, Jump, Mouse, Move, Rest, Social, Start};
    use FieldUnit::{Acceleration, BodyRatio, Minutes, Percent, Pets, Points, Seconds, Speed, Times};

    const CHANCE: (f64, f64, f64) = (0.0, 1.0, 0.01);
    vec![
        field(access!(initial_population), Start, Pets, (1.0, 10.0, 1.0), "처음 데려올 펫 수", "앱을 켤 때 데려오는 펫 수. 다음 실행부터 적용된다. 지금 더 데려오거나 돌려보내려면 트레이 메뉴나 펫 오른쪽 클릭 메뉴를 쓴다."),
        field(access!(visits.min_population), Start, Pets, (1.0, 10.0, 1.0), "저절로 오가는 펫 수(최소)", "켜 둔 동안 가끔 한 마리씩 놀러 오거나 돌아간다. 펫 수가 최소보다 많을 때만 돌아간다. 최소와 최대를 같게 두면 그 수에 머문다."),
        field(access!(visits.max_population), Start, Pets, (1.0, 10.0, 1.0), "저절로 오가는 펫 수(최대)", "펫 수가 최대보다 적을 때만 놀러 온다. 직접 데려와 최대보다 많아지면 그 뒤로는 하나씩 돌아가기만 한다."),
        field(access!(visits.interval.min), Start, Minutes, (60.0, 7200.0, 30.0), "오가는 간격(최소)", "한 마리가 오가고 다음에 오가기까지의 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(visits.interval.max), Start, Minutes, (60.0, 7200.0, 30.0), "오가는 간격(최대)", "한 마리가 오가고 다음에 오가기까지의 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(visits.family_chance), Start, Percent, CHANCE, "식구가 찾아올 확률", "앱을 켤 때와 저절로 놀러 올 때, 화면에 없는 식구가 있으면 이 확률로 식구 중 하나가 온다. 나머지는 새 손님이 온다. 트레이 데려오기에서는 식구를 이름으로 골라 부를 수 있다."),

        field(access!(body_size), Body, Points, (40.0, 160.0, 1.0), "몸 크기", "화면에 그리는 토끼의 몸 가로폭. 다른 종은 이 값에 종마다 정해진 배율을 곱한 크기로 그린다. 그림의 몸 가로폭(px)이 그려지는 크기 × 화면 배율보다 작으면 그림이 흐려진다."),

        field(access!(walk_chance), Move, Percent, CHANCE, "걷기 확률", "행동을 새로 고를 때 걷기(또는 달리기)를 고를 확률."),
        field(access!(run_chance), Move, Percent, CHANCE, "달리기 확률", "걷기를 고를 때 대신 달릴 확률."),
        field(access!(turn_chance), Move, Percent, CHANCE, "방향 바꾸기 확률", "걷기를 고를 때 방향을 바꿀 확률."),
        field(access!(walk_time.min), Move, Seconds, (0.5, 60.0, 0.5), "걷는 시간(최소)", "한 번 걸을 때 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(walk_time.max), Move, Seconds, (0.5, 60.0, 0.5), "걷는 시간(최대)", "한 번 걸을 때 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(run_time.min), Move, Seconds, (0.5, 30.0, 0.5), "달리는 시간(최소)", "한 번 달릴 때 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(run_time.max), Move, Seconds, (0.5, 30.0, 0.5), "달리는 시간(최대)", "한 번 달릴 때 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(idle_time.min), Move, Seconds, (0.0, 60.0, 0.5), "서 있는 시간(최소)", "걷지 않기로 했을 때 그냥 서 있는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(idle_time.max), Move, Seconds, (0.0, 60.0, 0.5), "서 있는 시간(최대)", "걷지 않기로 했을 때 그냥 서 있는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(edge_drop_chance), Move, Percent, CHANCE, "가장자리에서 뛰어내릴 확률", "몸 앞쪽이 발판 끝에 닿았을 때 아래에 받아 줄 발판이 있으면 뛰어내릴 확률. 나머지는 돌아선다."),
        field(access!(hop_speed), Move, Speed, (0.0, 1000.0, 10.0), "뛰어내릴 때 튀어 오르는 속도", "발판 끝에서 뛰어내릴 때 위로 튀어 오르는 속도. 0이면 발판 끝을 넘지 못해 뛰어내리지 않고 돌아선다."),
        field(access!(walk_stride_ratio), Move, BodyRatio, (0.0, 20.0, 0.001), "걸음 폭", "걸음 한 주기 동안 나아가는 거리. 걷기 그림의 발 디딤 간격(sprite.json walk.stepRatio × 한 주기 칸 수)에 맞춘 값이다.").locked(),
        field(access!(walk_cycle_seconds), Move, Seconds, (0.0, 20.0, 0.001), "걸음 주기", "걸음 한 주기의 길이. 걷기 그림의 한 주기 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(run_stride_ratio), Move, BodyRatio, (0.0, 20.0, 0.001), "달리기 폭", "달리기 한 주기 동안 나아가는 거리. 달리기 그림의 발 디딤 간격에 맞춘 값이다.").locked(),
        field(access!(run_cycle_seconds), Move, Seconds, (0.0, 20.0, 0.001), "달리기 주기", "달리기 한 주기의 길이. 달리기 그림의 한 주기 칸 수 / fps에 맞춘 값이다.").locked(),

        field(access!(lounge_chance), Rest, Percent, CHANCE, "앉거나 누워 쉴 확률", "걷지 않기로 했을 때 졸기·잠·뒹굴기로 오래 쉴 확률."),
        field(access!(lounge_time.min), Rest, Seconds, (2.0, 300.0, 1.0), "앉거나 누워 있는 시간(최소)", "앉거나 누워 있는 시간. 앉거나 눕는 그림보다 길어야 한다. 일어나는 시간은 따로 더해진다."),
        field(access!(lounge_time.max), Rest, Seconds, (2.0, 300.0, 1.0), "앉거나 누워 있는 시간(최대)", "앉거나 누워 있는 시간. 앉거나 눕는 그림보다 길어야 한다. 일어나는 시간은 따로 더해진다."),
        field(access!(fidget_chance), Rest, Percent, CHANCE, "잔동작 확률", "걷지도 오래 쉬지도 않을 때 그냥 서 있는 대신 둘러보기·킁킁·귀 닦기를 할 확률."),
        field(access!(fidget_seconds), Rest, Seconds, (0.0, 20.0, 0.001), "잔동작 길이", "잔동작 한 번의 길이. 잔동작 그림의 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(petted_outro_seconds), Rest, Seconds, (0.0, 20.0, 0.001), "쓰다듬기 뒤 눈 뜨는 시간", "쓰다듬기가 끝나고 눈을 뜨는 동작의 길이. 그림의 outro 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(doze_outro_seconds), Rest, Seconds, (0.0, 20.0, 0.001), "졸다 일어나는 시간", "졸다가 일어나는 동작의 길이. 그림의 outro 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(sleep_outro_seconds), Rest, Seconds, (0.0, 20.0, 0.001), "자다 일어나는 시간", "자다가 일어나는 동작의 길이. 그림의 outro 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(roll_outro_seconds), Rest, Seconds, (0.0, 20.0, 0.001), "뒹굴다 일어나는 시간", "뒹굴다가 일어나는 동작의 길이. 그림의 outro 칸 수 / fps에 맞춘 값이다.").locked(),

        field(access!(jump_chance), Jump, Percent, CHANCE, "옆 발판으로 뛰어오를 확률", "다음 행동을 고를 때 옆에 뛰어오를 만한 더 높은 발판이 있으면 뛰어오를 확률."),
        field(access!(jump_ahead_chance), Jump, Percent, CHANCE, "앞 발판으로 뛰어오를 확률", "걷거나 달리다가 더 높은 발판(Dock, 낮은 창) 아래로 들어서려 할 때 그 위로 뛰어오를 확률. 나머지는 그 뒤로 지나간다."),
        field(access!(jump_min_rise), Jump, Points, (0.0, 500.0, 5.0), "뛰어오를 최소 높이", "발에서 위로 잰 높이. 이보다 낮은 발판은 뛰어오를 필요가 없다고 본다."),
        field(access!(jump_max_rise), Jump, Points, (0.0, 1000.0, 5.0), "뛰어오를 최대 높이", "발에서 위로 잰 높이. 이보다 높은 발판에는 닿지 않는다."),
        field(access!(jump_reach), Jump, Points, (0.0, 1000.0, 5.0), "뛰어오를 가로 거리", "뛰어오를 수 있는 가로 거리."),
        field(access!(jump_clearance), Jump, Points, (0.0, 200.0, 1.0), "점프 여유 높이", "뛰어오를 때 착지할 발판보다 이만큼 더 높이 솟는다."),
        field(access!(gravity), Jump, Acceleration, (200.0, 6000.0, 50.0), "중력", "떨어질 때 빨라지는 정도."),
        field(access!(max_fall_speed), Jump, Speed, (100.0, 5000.0, 50.0), "최대 낙하 속도", "떨어지는 속도가 이보다 빨라지지 않는다."),
        field(access!(spawn_drop_ratio), Jump, BodyRatio, (0.0, 10.0, 0.1), "나타나는 높이", "트레이로 데려온 펫이 화면 아래쪽 발판(바닥이나 Dock) 위 이 높이에서 나타나 떨어진다. 앱을 켤 때와 저절로 놀러 올 때는 화면 옆이나 위에서 들어온다."),
        field(access!(founder_interval.min), Jump, Seconds, (0.0, 30.0, 0.5), "처음 펫이 나타나는 간격(최소)", "앱을 켤 때 데려오는 펫이 여럿이면 첫 펫 뒤로 이 간격을 두고 한 마리씩 들어온다. 최소와 최대 사이에서 무작위로 고른다. 최대가 0이면 들어오지 않고 한꺼번에 바닥 위에서 떨어진다."),
        field(access!(founder_interval.max), Jump, Seconds, (0.0, 30.0, 0.5), "처음 펫이 나타나는 간격(최대)", "앱을 켤 때 데려오는 펫이 여럿이면 첫 펫 뒤로 이 간격을 두고 한 마리씩 들어온다. 최소와 최대 사이에서 무작위로 고른다. 최대가 0이면 들어오지 않고 한꺼번에 바닥 위에서 떨어진다."),
        field(access!(leap_in_rise_ratio), Jump, BodyRatio, (0.0, 5.0, 0.05), "뛰어 들어올 때 솟는 높이", "화면 옆에서 화면 끝 가까운 창이나 Dock으로 뛰어 들어올 때 착지점보다 이만큼 높이 솟는다. 0이면 뛰어 들어오지 않는다."),
        field(access!(rescue_margin), Jump, Points, (50.0, 3000.0, 50.0), "길 잃음 판정 거리", "가장 낮은 화면 아래로 이만큼 더 떨어지면 길을 잃은 것으로 보고 다시 떨어뜨린다."),
        field(access!(crouch_seconds), Jump, Seconds, (0.0, 20.0, 0.001), "웅크리는 시간", "뛰어오르기 전에 웅크리는 시간. 그림의 crouch 칸 수 / fps에 맞춘 값이다.").locked(),
        field(access!(land_seconds), Jump, Seconds, (0.0, 20.0, 0.001), "착지 시간", "착지한 뒤 움츠렸다 일어서는 시간. 그림의 land 칸 수 / fps에 맞춘 값이다.").locked(),

        field(access!(head_area.front), Mouse, BodyRatio, (0.0, 3.0, 0.05), "토끼 머리 영역: 앞", "쓰다듬기 판정에 쓰는 토끼 머리(귀 포함) 영역. 발에서 바라보는 쪽으로 뻗은 거리. 말티즈는 그림에서 잰 값을 쓴다."),
        field(access!(head_area.back), Mouse, BodyRatio, (0.0, 3.0, 0.05), "토끼 머리 영역: 뒤", "쓰다듬기 판정에 쓰는 토끼 머리 영역. 발에서 반대쪽으로 뻗은 거리."),
        field(access!(head_area.top), Mouse, BodyRatio, (0.0, 3.0, 0.05), "토끼 머리 영역: 위", "발에서 위로 잰 토끼 머리 영역 윗변(귀 끝)의 높이. 펫끼리 몸이 겹치는지 볼 때 모든 펫의 키로도 쓴다."),
        field(access!(head_area.bottom), Mouse, BodyRatio, (0.0, 3.0, 0.05), "토끼 머리 영역: 아래", "발에서 위로 잰 토끼 머리 영역 아랫변의 높이."),
        field(access!(stroke_min_travel), Mouse, Points, (1.0, 50.0, 1.0), "쓰다듬는 최소 거리", "커서가 머리 위에서 한 방향으로 이만큼 넘게 움직였다가 방향을 바꿔야 한 번으로 센다."),
        field(access!(stroke_turns), Mouse, Times, (1.0, 10.0, 1.0), "쓰다듬기 방향 전환 횟수", "커서가 머리 위에서 방향을 이만큼 바꾸면 쓰다듬기로 본다."),
        field(access!(stroke_pause), Mouse, Seconds, (0.1, 5.0, 0.1), "쓰다듬다 멈춰도 되는 시간", "쓰다듬다가 커서가 이보다 오래 멈추면 그만둔 것으로 보고 처음부터 다시 센다."),
        field(access!(petting_linger), Mouse, Seconds, (0.0, 10.0, 0.1), "쓰다듬기 여운", "쓰다듬기를 그만둔 뒤에도 쓰다듬어지던 자세로 남아 있는 시간."),
        field(access!(cursor_patience), Mouse, Seconds, (0.0, 60.0, 0.5), "커서를 무시하기까지의 시간", "커서가 이만큼 움직이지 않으면 사람이 쓰고 있지 않은 것으로 보고 가까이 있어도 킁킁거리지 않는다."),
        field(access!(sniff_distance), Mouse, Points, (0.0, 500.0, 5.0), "커서 킁킁 거리", "커서가 몸 중심에서 이 거리 안으로 오면(몸 위 포함) 커서 쪽을 보고 킁킁거린다."),
        field(access!(sniff_cooldown), Mouse, Seconds, (0.0, 300.0, 1.0), "커서 킁킁 대기", "커서를 한 번 킁킁거린 뒤 다시 반응하기까지 기다리는 시간."),
        field(access!(poked_seconds), Mouse, Seconds, (0.0, 20.0, 0.001), "클릭에 놀라는 시간", "클릭에 놀라 뛰어오르는 동작의 길이. 그림의 poked 칸 수 / fps에 맞춘 값이다.").locked(),

        field(access!(social.notice_ratio), Social, BodyRatio, (0.5, 20.0, 0.1), "알아차리는 거리", "두 펫 중심이 이 거리보다 가까워야 상호작용을 시작한다. 같은 발판의 이어진 구간에 있어야 한다."),
        field(access!(social.greeting_ratio), Social, BodyRatio, (0.5, 5.0, 0.05), "코 인사 거리", "서 있거나 걷는 둘이 이 거리 안으로 들어오면 서로 마주 보고 킁킁거린다. 확률 없이 바로 한다."),
        field(access!(social.gap_ratio), Social, BodyRatio, (0.0, 2.0, 0.05), "몸 사이 여유", "몸과 몸 사이에 남기는 여유. 두 펫 중심 사이의 최소 거리는 두 몸폭의 절반을 더한 값에 이 값을 더한 것이다."),
        field(access!(social.lounge_width_ratio), Social, BodyRatio, (0.5, 3.0, 0.05), "앉거나 누운 몸 너비", "앉거나 누운 몸(일어나는 중 포함)의 가로폭. 앉거나 눕는 그림은 서 있는 그림보다 넓다."),
        field(access!(social.nap_gap_ratio), Social, BodyRatio, (0.5, 5.0, 0.05), "같이 낮잠 간격", "같이 낮잠을 잘 때 두 펫 중심 사이의 거리. 누운 둘의 최소 거리보다 작으면 최소 거리를 쓴다."),
        field(access!(social.follow_gap_ratio), Social, BodyRatio, (0.5, 10.0, 0.1), "따라가기 간격", "따라가는 펫이 앞선 펫 뒤에 두는 거리. 이 거리 안에 들어오면 따라가기를 끝낸다."),
        field(access!(social.release_ratio), Social, BodyRatio, (1.0, 30.0, 0.5), "상호작용을 끝내는 거리", "둘이 이 거리보다 멀어지면 상호작용을 끝낸다. 낮잠 합류는 이 거리를 걷는 시간 안에 도착하지 못하면 그만둔다."),
        field(access!(social.cooldown), Social, Seconds, (0.0, 600.0, 1.0), "다시 어울리기까지의 시간", "상호작용이 끝나거나 마우스 입력으로 끊긴 뒤 다시 참여하기까지 기다리는 시간."),
        field(access!(social.attempt_interval), Social, Seconds, (0.1, 60.0, 0.1), "어울리기 시도 간격", "놀이·낮잠 합류·뛰어넘기를 시도하는 간격. 아래 확률은 시도할 때마다 판정한다. 코 인사와는 관계없다."),
        field(access!(social.play_chance), Social, Percent, CHANCE, "놀이 확률", "둘 다 서 있거나 움직이는 중일 때 놀이(따라가기 또는 술래잡기)를 시작할 확률."),
        field(access!(social.chase_chance), Social, Percent, CHANCE, "술래잡기 확률", "놀이를 시작할 때 따라가기 대신 술래잡기를 고를 확률."),
        field(access!(social.nap_chance), Social, Percent, CHANCE, "같이 낮잠 확률", "상대가 졸거나 자고 있을 때 그 옆 빈자리로 걸어가 같은 자세로 쉴 확률."),
        field(access!(social.play_time.min), Social, Seconds, (0.5, 60.0, 0.5), "놀이 시간(최소)", "따라가기와 술래잡기를 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(social.play_time.max), Social, Seconds, (0.5, 60.0, 0.5), "놀이 시간(최대)", "따라가기와 술래잡기를 이어가는 시간. 최소와 최대 사이에서 무작위로 고른다."),
        field(access!(social.tag_seconds), Social, Seconds, (0.5, 30.0, 0.5), "술래 교대 간격", "술래를 바꾸는 간격. 쫓기는 쪽이 구간 끝에 닿을 참이면 그 전에 바꿔 반대로 달린다."),
        field(access!(social.hop_chance), Social, Percent, CHANCE, "뛰어넘기 확률", "뛰어넘기 조건이 맞았을 때 실제로 뛸 확률."),
        field(access!(social.hop_min_ratio), Social, BodyRatio, (0.5, 10.0, 0.05), "뛰어넘기 시작 거리(최소)", "걷거나 달려서 다가가는 상대와의 거리가 최소와 최대 사이일 때 뛰어넘을 수 있다."),
        field(access!(social.hop_trigger_ratio), Social, BodyRatio, (0.5, 10.0, 0.05), "뛰어넘기 시작 거리(최대)", "걷거나 달려서 다가가는 상대와의 거리가 최소와 최대 사이일 때 뛰어넘을 수 있다. 착지점은 상대 너머 이 거리이다."),
        field(access!(social.hop_height_ratio), Social, BodyRatio, (0.5, 10.0, 0.1), "뛰어넘기 높이", "뛰어넘을 때 발에서 위로 솟는 높이. 뛰는 동안 귀 끝이 지나갈 높이에 다른 발판이 경로를 가로지르면 뛰지 않는다."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::config::{HeadArea, SecondsRange, SocialConfig, VisitConfig};

    /// SimConfig에 필드가 생기면 여기서 컴파일 오류가 난다. 새 필드를 build()에 더한 뒤 이 목록에도 더한다.
    #[test]
    fn every_sim_config_field_is_listed() {
        let SimConfig {
            social: SocialConfig {
                notice_ratio: _,
                greeting_ratio: _,
                gap_ratio: _,
                lounge_width_ratio: _,
                nap_gap_ratio: _,
                follow_gap_ratio: _,
                release_ratio: _,
                cooldown: _,
                attempt_interval: _,
                play_chance: _,
                chase_chance: _,
                nap_chance: _,
                play_time: SecondsRange { min: _, max: _ },
                tag_seconds: _,
                hop_chance: _,
                hop_min_ratio: _,
                hop_trigger_ratio: _,
                hop_height_ratio: _,
            },
            visits: VisitConfig { min_population: _, max_population: _, interval: SecondsRange { min: _, max: _ }, family_chance: _ },
            gravity: _,
            max_fall_speed: _,
            walk_stride_ratio: _,
            walk_cycle_seconds: _,
            run_stride_ratio: _,
            run_cycle_seconds: _,
            hop_speed: _,
            jump_chance: _,
            jump_ahead_chance: _,
            jump_min_rise: _,
            jump_max_rise: _,
            jump_reach: _,
            jump_clearance: _,
            crouch_seconds: _,
            land_seconds: _,
            body_size: _,
            idle_time: SecondsRange { min: _, max: _ },
            walk_time: SecondsRange { min: _, max: _ },
            run_time: SecondsRange { min: _, max: _ },
            walk_chance: _,
            run_chance: _,
            turn_chance: _,
            lounge_chance: _,
            lounge_time: SecondsRange { min: _, max: _ },
            fidget_chance: _,
            fidget_seconds: _,
            petted_outro_seconds: _,
            doze_outro_seconds: _,
            sleep_outro_seconds: _,
            roll_outro_seconds: _,
            edge_drop_chance: _,
            head_area: HeadArea { front: _, back: _, top: _, bottom: _ },
            stroke_min_travel: _,
            stroke_turns: _,
            stroke_pause: _,
            petting_linger: _,
            cursor_patience: _,
            sniff_distance: _,
            sniff_cooldown: _,
            poked_seconds: _,
            rescue_margin: _,
            initial_population: _,
            // 수치가 아니어서 설정 창에 두지 않는다. 종은 트레이 메뉴에서 골라 데려온다.
            visiting_species: _,
            founder_interval: SecondsRange { min: _, max: _ },
            leap_in_rise_ratio: _,
            spawn_drop_ratio: _,
        } = SimConfig::default();
        // 위에서 펼친 수치의 개수(SecondsRange와 HeadArea는 안쪽 값마다 하나, visiting_species는 빼고).
        assert_eq!(fields().len(), 77);
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<_> = fields().iter().map(|field| field.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), fields().len());
    }

    #[test]
    fn each_field_reads_back_what_it_writes() {
        for (index, field) in fields().iter().enumerate()
        {
            let mut config = SimConfig::default();
            // 정수 필드에도 맞도록 정수를 쓴다. 다른 필드는 그대로 두고 이 필드만 바뀌어야 한다.
            let value = 1000.0 + index as f64;
            field.set(&mut config, value);
            assert_eq!(field.get(&config), value, "{}", field.key);
            for other in fields().iter().filter(|other| other.key != field.key)
            {
                assert_eq!(other.get(&config), other.get(&SimConfig::default()), "{}를 쓰면 {}가 바뀐다", field.key, other.key);
            }
        }
    }

    #[test]
    fn defaults_fit_their_ranges() {
        let config = SimConfig::default();
        for field in fields()
        {
            let value = field.get(&config);
            assert!(field.min <= value && value <= field.max, "{} 기본값 {}가 범위 {}~{} 밖이다", field.key, value, field.min, field.max);
            assert!(!field.integer || value.fract() == 0.0, "{}", field.key);
        }
    }

    #[test]
    fn ordered_pairs_name_real_fields_and_hold_by_default() {
        let config = SimConfig::default();
        for (lower, upper) in ORDERED_PAIRS
        {
            let lower = find(lower).unwrap();
            let upper = find(upper).unwrap();
            assert!(lower.get(&config) <= upper.get(&config), "{} > {}", lower.key, upper.key);
        }
    }

    #[test]
    fn values_tied_to_sprite_lengths_are_locked() {
        let locked: Vec<_> = fields().iter().filter(|field| field.locked).map(|field| field.key).collect();
        for key in ["walk_stride_ratio", "walk_cycle_seconds", "run_stride_ratio", "run_cycle_seconds", "crouch_seconds", "land_seconds", "fidget_seconds", "petted_outro_seconds", "doze_outro_seconds", "sleep_outro_seconds", "roll_outro_seconds", "poked_seconds"]
        {
            assert!(locked.contains(&key), "{}", key);
        }
        assert_eq!(locked.len(), 12);
    }

    #[test]
    fn every_group_has_fields() {
        for group in GROUP_ORDER
        {
            assert!(fields().iter().any(|field| field.group == group), "{:?}", group);
        }
    }
}
