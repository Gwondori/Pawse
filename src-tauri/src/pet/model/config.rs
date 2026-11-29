//! 시뮬레이션 설정.

use rand::Rng;

use crate::pet::model::pet::{Lounge, Outro};
use crate::pet::model::species::Species;

/// 초 단위 범위. 이 범위에서 균등 분포로 값을 뽑는다.
#[derive(Debug, Clone, Copy)]
pub struct SecondsRange {
    pub min: f64,
    pub max: f64,
}

impl SecondsRange {
    pub fn sample(&self, rng: &mut impl Rng) -> f64 {
        if self.min < self.max
        {
            rng.gen_range(self.min..self.max)
        }
        else
        {
            self.min
        }
    }
}

/// 머리(귀 포함)가 차지하는 영역. 발 위치 기준이고 값은 몸 가로폭 대비 비율이다.
/// front는 바라보는 쪽, back은 반대쪽으로 뻗은 거리, top과 bottom은 발에서 위로 잰 윗변과 아랫변의 높이이다.
#[derive(Debug, Clone, Copy)]
pub struct HeadArea {
    pub front: f64,
    pub back: f64,
    pub top: f64,
    pub bottom: f64,
}

/// 펫끼리 상호작용(코 인사, 따라가기·술래잡기, 같이 낮잠, 뛰어넘기)과 몸 간격 설정.
/// 이름이 _ratio로 끝나는 값은 몸 가로폭(body_size) 대비 비율이다. 빈도 판정은 프레임 수 대신 초 단위로 한다.
/// 상호작용은 같은 발판의 이어진 구간에 함께 있는 두 개체 사이에서만 일어난다.
#[derive(Debug, Clone)]
pub struct SocialConfig {
    /// 두 개체 중심이 이 거리보다 가까워야 상호작용을 시작한다.
    pub notice_ratio: f64,
    /// 서 있거나 걷는 둘이 이 거리 안으로 들어오면 서로 마주 보고 킁킁거린다(코 인사). 확률 없이 매 틱 확인한다.
    /// 토끼 둘 기준이다. 몸이 넓은 종은 넓어진 몸폭의 절반씩만큼 더 멀리서 인사한다(몸 사이 틈은 같다).
    pub greeting_ratio: f64,
    /// 몸과 몸 사이에 남기는 여유. 두 개체 중심 사이의 최소 거리는 두 몸폭의 절반을 더한 값에 이 값을 더한 것이다.
    pub gap_ratio: f64,
    /// 앉거나 누운 몸(일어나는 중 포함)의 가로폭. 앉거나 눕는 그림은 서 있는 그림보다 넓다.
    pub lounge_width_ratio: f64,
    /// 같이 낮잠을 잘 때 두 개체 중심 사이의 거리. 누운 둘의 최소 거리보다 작으면 최소 거리를 쓴다.
    pub nap_gap_ratio: f64,
    /// 따라가는 개체가 앞선 개체 뒤에 두는 거리. 이 거리 안에 들어오면 따라가기를 끝낸다.
    pub follow_gap_ratio: f64,
    /// 둘이 이 거리보다 멀어지면 상호작용을 끝낸다.
    /// 낮잠 합류는 이 거리를 걷는 데 드는 시간 안에 상대 옆에 도착하지 못하면 그만둔다.
    pub release_ratio: f64,
    /// 상호작용이 끝나거나 마우스 입력(잡기, 클릭, 쓰다듬기, 커서 킁킁)으로 끊긴 뒤 다시 참여하기까지 기다리는 시간(초).
    pub cooldown: f64,
    /// 놀이·낮잠 합류·뛰어넘기를 시도하는 간격(초). 아래 확률은 시도할 때마다 한 번씩 판정한다. 코 인사는 이 간격과 관계없다.
    pub attempt_interval: f64,
    /// 둘 다 발판 위에서 서 있거나 움직이는 중일 때 놀이(따라가기 또는 술래잡기)를 시작할 확률.
    pub play_chance: f64,
    /// 놀이를 시작할 때 따라가기 대신 술래잡기를 고를 확률.
    pub chase_chance: f64,
    /// 상대가 졸거나 자고 있을 때 그 옆 빈자리로 걸어가 같은 자세로 쉴 확률.
    pub nap_chance: f64,
    /// 따라가기와 술래잡기를 이어가는 시간.
    pub play_time: SecondsRange,
    /// 술래를 바꾸는 간격(초). 쫓기는 쪽이 구간 끝에 닿을 참이면 그 전에 바꿔 반대로 달린다.
    pub tag_seconds: f64,
    /// 뛰어넘기 조건이 맞았을 때 실제로 뛸 확률.
    pub hop_chance: f64,
    /// 걷거나 달려서 다가가는 상대와의 거리가 hop_min_ratio에서 hop_trigger_ratio 사이일 때 뛰어넘을 수 있다.
    /// 착지점은 상대 너머 hop_trigger_ratio 거리이다.
    pub hop_min_ratio: f64,
    pub hop_trigger_ratio: f64,
    /// 뛰어넘을 때 발에서 위로 솟는 높이. 뛰는 동안 귀 끝이 지나갈 높이에 다른 발판이 경로를 가로지르면 뛰지 않는다.
    pub hop_height_ratio: f64,
}

impl Default for SocialConfig {
    fn default() -> Self {
        Self {
            notice_ratio: 4.0,
            greeting_ratio: 1.3,
            gap_ratio: 0.1,
            lounge_width_ratio: 1.5,
            nap_gap_ratio: 1.65,
            follow_gap_ratio: 1.5,
            release_ratio: 6.0,
            cooldown: 20.0,
            attempt_interval: 2.0,
            play_chance: 0.3,
            chase_chance: 0.5,
            nap_chance: 0.6,
            play_time: SecondsRange { min: 4.0, max: 8.0 },
            tag_seconds: 2.0,
            hop_chance: 0.25,
            hop_min_ratio: 2.2,
            hop_trigger_ratio: 2.5,
            hop_height_ratio: 2.5,
        }
    }
}

/// 켜 둔 동안 펫이 저절로 놀러 오고 돌아가는 설정.
/// 간격마다 한 번씩, 펫 수가 최대보다 적으면 한 마리가 놀러 오거나 최소보다 많으면 한 마리가 돌아간다(둘 다 되면 반반).
/// 직접 데려오거나 돌려보내 범위를 벗어나도 그대로 두고, 이후 오가면서 범위 안으로 돌아온다. 최소와 최대가 같으면 그 수에 머문다.
#[derive(Debug, Clone)]
pub struct VisitConfig {
    pub min_population: usize,
    pub max_population: usize,
    /// 한 번 오가고 다음에 오가기까지의 시간(초).
    pub interval: SecondsRange,
    /// 앱을 켤 때와 저절로 놀러 올 때, 화면에 없는 식구가 있으면 식구가 올 확률(0~1). 나머지는 새 손님이 온다.
    pub family_chance: f64,
}

impl Default for VisitConfig {
    fn default() -> Self {
        Self { min_population: 1, max_population: 3, interval: SecondsRange { min: 180.0, max: 600.0 }, family_chance: 0.5 }
    }
}

/// 시뮬레이션 수치 모음. 거리 단위는 point, 시간 단위는 초이다.
#[derive(Debug, Clone)]
pub struct SimConfig {
    /// 펫끼리 상호작용과 몸 간격.
    pub social: SocialConfig,
    /// 저절로 놀러 오고 돌아가기.
    pub visits: VisitConfig,
    pub gravity: f64,
    pub max_fall_speed: f64,
    /// 걸음 한 주기 동안 나아가는 거리(몸 가로폭 대비 비율). 걷는 속도는 몸 가로폭 x 이 값 / walk_cycle_seconds 이다.
    /// 스프라이트 걷기 프레임은 이동 거리로 넘기므로 속도와 관계없이 발이 미끄러지지 않는다.
    /// 그림이 그려진 빠르기 그대로 재생되려면 sprite.json의 walk.stepRatio x 한 주기 칸 수로 맞춘다.
    pub walk_stride_ratio: f64,
    /// 걸음 한 주기의 길이(초). 걷기 그림의 한 주기 칸 수 / 그림의 fps로 맞춘다.
    pub walk_cycle_seconds: f64,
    /// 달리기 한 주기 동안 나아가는 거리(몸 가로폭 대비)와 한 주기의 길이(초). 걷기와 같은 방법으로 sprite.json의 run에 맞춘다.
    pub run_stride_ratio: f64,
    pub run_cycle_seconds: f64,
    /// 가장자리에서 뛰어내릴 때 위로 튀어 오르는 속도. 가로 속도는 이 높이로 돌아올 때 몸 전체가 발판 끝을 지나도록 정한다.
    /// 0이면 발판 끝을 넘지 못하므로 뛰어내리지 않고 돌아선다.
    pub hop_speed: f64,
    /// 다음 행동을 고를 때 옆에 뛰어오를 만한 더 높은 발판이 있으면 뛰어오를 확률.
    pub jump_chance: f64,
    /// 걷거나 달리다가 더 높은 발판(Dock, 낮은 창) 아래로 들어서려 할 때 그 위로 뛰어오를 확률. 나머지는 그 뒤로 지나간다.
    pub jump_ahead_chance: f64,
    /// 뛰어오를 발판의 높이 범위(발에서 위로, point). 너무 낮으면 뛸 필요가 없고, 너무 높으면 닿지 않는다.
    pub jump_min_rise: f64,
    pub jump_max_rise: f64,
    /// 뛰어오를 수 있는 가로 거리(point).
    pub jump_reach: f64,
    /// 뛰어오를 때 착지할 발판보다 이만큼 더 높이 솟는다(point).
    pub jump_clearance: f64,
    /// 뛰어오르기 전 웅크리는 시간과 착지 뒤 움츠렸다 일어서는 시간(초). sprite.json crouch, land의 칸 수 / fps로 맞춘다.
    pub crouch_seconds: f64,
    pub land_seconds: f64,
    /// 화면에 그리는 토끼 몸 가로폭(point). 다른 종은 이 값의 Species::size_ratio배다. 걷기·달리기 속도와 펫 사이 거리도 이 값을 기준으로 한다.
    /// 그림이 흐려지지 않으려면 에셋의 몸 가로폭(px)이 그 종의 몸 가로폭 x 화면 배율(레티나 2) 이상이어야 한다.
    pub body_size: f64,
    pub idle_time: SecondsRange,
    pub walk_time: SecondsRange,
    pub run_time: SecondsRange,
    /// 행동을 새로 고를 때 걷기(또는 달리기)를 고를 확률.
    pub walk_chance: f64,
    /// 걷기를 고를 때 대신 달릴 확률.
    pub run_chance: f64,
    /// 걷기를 고를 때 방향을 바꿀 확률.
    pub turn_chance: f64,
    /// 걷지 않기로 했을 때 앉거나 누워 오래 쉴(졸기, 잠, 뒹굴기) 확률.
    pub lounge_chance: f64,
    /// 앉거나 누워 있는 시간. 앉거나 눕는 그림(sprite.json의 intro)보다 길어야 한다. 일어나는 시간은 따로 더해진다.
    pub lounge_time: SecondsRange,
    /// 걷지도 오래 쉬지도 않기로 했을 때 그냥 서 있는 대신 잔동작(둘러보기, 킁킁, 귀 닦기)을 할 확률.
    pub fidget_chance: f64,
    /// 잔동작 한 번의 길이(초). 그림이 끝까지 재생되어 서 있는 자세로 돌아온 뒤 다음 행동으로 넘어가도록
    /// sprite.json의 해당 자세 칸 수 / fps로 맞춘다.
    pub fidget_seconds: f64,
    /// 마무리 동작의 길이(초). 이 시간 동안 제자리에 머문다. sprite.json 해당 자세의 outro 칸 수 / fps로 맞춘다.
    pub petted_outro_seconds: f64,
    pub doze_outro_seconds: f64,
    pub sleep_outro_seconds: f64,
    pub roll_outro_seconds: f64,
    /// 몸 앞쪽이 발판 가장자리에 닿았을 때 뛰어내릴 확률(나머지는 돌아선다).
    pub edge_drop_chance: f64,
    /// 머리(귀 포함)가 차지하는 영역. 쓰다듬기는 커서가 이 안에서 왔다 갔다 할 때만 된다.
    pub head_area: HeadArea,
    /// 쓰다듬는 몸짓: 커서가 머리 위에서 한 방향으로 stroke_min_travel(point) 넘게 움직였다가 방향을 바꾸는 것을
    /// stroke_turns번 하면 쓰다듬기로 본다. 커서를 올려 두거나 한 번 지나가기만 해서는 쓰다듬지 않는다.
    pub stroke_min_travel: f64,
    pub stroke_turns: u32,
    /// 쓰다듬다가 커서가 이 시간(초) 넘게 멈추면 그만둔 것으로 보고 처음부터 다시 센다.
    pub stroke_pause: f64,
    /// 쓰다듬기를 그만둔 뒤에도 쓰다듬어지던 자세로 남아 있는 시간(초).
    pub petting_linger: f64,
    /// 커서가 이만큼 움직이지 않으면 사람이 쓰고 있지 않은 것으로 보고 가까이 있어도 킁킁거리지 않는다(초).
    /// 세워 둔 커서에 계속 반응하지 않게 한다.
    pub cursor_patience: f64,
    /// 커서가 몸 중심에서 이 거리(point) 안으로 오면(몸 위 포함) 커서 쪽을 보고 킁킁거린다.
    pub sniff_distance: f64,
    /// 커서를 한 번 킁킁거린 뒤 다시 반응하기까지 기다리는 시간(초).
    pub sniff_cooldown: f64,
    /// 클릭에 놀라 뛰어오르는 동작의 길이(초). sprite.json poked의 칸 수 / fps로 맞춘다.
    pub poked_seconds: f64,
    /// 가장 낮은 화면 아래로 이만큼 더 떨어지면 길을 잃은 것으로 보고 다시 떨어뜨린다.
    pub rescue_margin: f64,
    /// 처음 실행할 때 데려오는 펫 수.
    pub initial_population: usize,
    /// 앱을 켤 때와 저절로 놀러 올 때 이 종들 중에서 같은 확률로 고른다. 비어 있으면 모든 종에서 고른다.
    /// 트레이 메뉴로는 종을 골라 데려온다.
    pub visiting_species: Vec<Species>,
    /// 처음 실행할 때 데려오는 펫이 여럿이면 첫 펫 뒤로 이 간격(초)을 두고 한 마리씩 들어온다(등장 방법은 놀러 올 때와 같다).
    /// 들어올 자리가 다른 펫으로 다 막혀 있으면 빌 때까지 기다린다. 최대가 0이면 들어오지 않고 한꺼번에 바닥 위에서 떨어진다.
    pub founder_interval: SecondsRange,
    /// 화면 옆에서 뛰어 들어올 때 착지점보다 이만큼(몸 가로폭 대비) 높이 솟는다. 0이면 뛰어 들어오지 않는다.
    pub leap_in_rise_ratio: f64,
    /// 트레이로 데려온 펫(과 founder_interval이 0일 때 처음 펫)은 화면 아래쪽 발판(바닥이나 Dock) 위 이 높이(몸 가로폭 대비)에서 나타나 떨어진다.
    /// 앱을 켤 때와 저절로 놀러 올 때는 화면 옆이나 위에서 들어온다(lifecycle_service::Entrance).
    pub spawn_drop_ratio: f64,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            social: SocialConfig::default(),
            visits: VisitConfig::default(),
            gravity: 1800.0,
            max_fall_speed: 1400.0,
            // 토끼 걷기 그림(calm-walk) 한 주기 17칸을 그려진 빠르기(8fps)로 재생하는 값이다(stepRatio 0.048 x 17칸, 17칸 / 8fps).
            // 약 31pt/s로 걷는다.
            walk_stride_ratio: 0.816,
            walk_cycle_seconds: 2.125,
            // 토끼 질주 그림(fast-sprint) 한 주기 16칸을 그려진 빠르기(8fps)로 재생하는 값이다(stepRatio 0.45 x 16칸, 16칸 / 8fps).
            // 약 288pt/s로 달린다.
            run_stride_ratio: 7.2,
            run_cycle_seconds: 2.0,
            hop_speed: 260.0,
            jump_chance: 0.3,
            jump_ahead_chance: 0.5,
            jump_min_rise: 20.0,
            jump_max_rise: 180.0,
            jump_reach: 160.0,
            jump_clearance: 24.0,
            // 토끼 점프 그림(jump-cycle) 웅크리기 2~7번 6칸, 착지 18~23번 6칸 / 8fps.
            crouch_seconds: 0.75,
            land_seconds: 0.75,
            body_size: 80.0,
            idle_time: SecondsRange { min: 1.5, max: 5.0 },
            walk_time: SecondsRange { min: 2.0, max: 6.0 },
            run_time: SecondsRange { min: 1.5, max: 3.0 },
            walk_chance: 0.6,
            run_chance: 0.15,
            turn_chance: 0.5,
            lounge_chance: 0.2,
            lounge_time: SecondsRange { min: 8.0, max: 20.0 },
            fidget_chance: 0.5,
            // 토끼 잔동작 그림(look-around, sniff, ear-clean)은 모두 32칸이고 8fps로 재생한다.
            fidget_seconds: 4.0,
            // 토끼 마무리 동작 칸 수 / 8fps. 눈 뜨기 4칸, 졸다 깨어 일어나기 12칸, 자다 일어나기 16칸, 뒹굴다 일어나기 6칸.
            petted_outro_seconds: 0.5,
            doze_outro_seconds: 1.5,
            sleep_outro_seconds: 2.0,
            roll_outro_seconds: 0.75,
            edge_drop_chance: 0.35,
            // 토끼 서 있는 그림에서 머리와 귀는 발에서 앞으로 0.45, 뒤로 0.23, 위로 0.5~1.55 몸폭 범위에 있다. 조금 넉넉히 잡았다.
            head_area: HeadArea { front: 0.5, back: 0.25, top: 1.5, bottom: 0.45 },
            stroke_min_travel: 6.0,
            stroke_turns: 2,
            stroke_pause: 0.4,
            petting_linger: 0.8,
            cursor_patience: 3.0,
            sniff_distance: 110.0,
            sniff_cooldown: 20.0,
            // 토끼 찔림 점프 그림(poke-jump-reaction) 2~27번 26칸 / 8fps.
            poked_seconds: 3.25,
            rescue_margin: 400.0,
            initial_population: 1,
            visiting_species: Species::ALL.to_vec(),
            founder_interval: SecondsRange { min: 1.0, max: 3.0 },
            leap_in_rise_ratio: 0.75,
            spawn_drop_ratio: 1.0,
        }
    }
}

impl SimConfig {
    /// 마무리 동작의 길이(초).
    pub fn outro_seconds(&self, outro: Outro) -> f64 {
        match outro
        {
            Outro::Petted => self.petted_outro_seconds,
            Outro::Lounge(Lounge::Doze) => self.doze_outro_seconds,
            Outro::Lounge(Lounge::Sleep) => self.sleep_outro_seconds,
            Outro::Lounge(Lounge::Roll) => self.roll_outro_seconds,
        }
    }
}
