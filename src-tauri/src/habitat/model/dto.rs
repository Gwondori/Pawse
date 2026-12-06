//! 오버레이로 전달하는 스냅샷. 좌표는 해당 오버레이(모니터) 좌상단 기준 point이며 CSS px와 같다.

use serde::Serialize;

use crate::world::model::dto::MonitorArea;

/// 트레이 메뉴에 보일 펫과 식구 목록. 바뀔 때만 트레이에 알린다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PopulationView {
    /// 떠나는 중인 펫을 뺀 펫의 실행 중 ID와 문구. 돌려보내기 목록이 된다.
    pub pets: Vec<(u64, String)>,
    /// 식구 ID와 문구, 지금 부를 수 있는지(화면에 없는지). 데려오기 목록의 종 아래에 붙는다.
    pub family: Vec<(u64, String, bool)>,
}

/// 오버레이 창과 담당 모니터의 연결.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayBinding {
    pub label: String,
    pub monitor: MonitorArea,
}

/// 자세. 스프라이트 설정(public/sprites/<종>/sprite.json)의 poses 키와 이름이 같아야 한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pose {
    Idle,
    Walk,
    /// 깡충깡충 달리기.
    Run,
    Fall,
    /// 마우스에 잡혀 매달려 있다.
    Held,
    /// 커서가 몸 위에 머물러 쓰다듬어지고 있다.
    Petted,
    /// 잔동작: 둘러보기.
    Look,
    /// 잔동작: 킁킁거리기.
    Sniff,
    /// 잔동작: 귀 닦기.
    Groom,
    /// 앉아서 졸기.
    Doze,
    /// 엎드려 자기.
    Sleep,
    /// 배를 보이고 누워 뒹굴기.
    Roll,
    /// 클릭에 놀라 제자리에서 뛰어오르기.
    Poked,
    /// 더 높은 발판으로 뛰어오르기 전에 웅크리기.
    Crouch,
    /// 공중에서 솟아오르는 중. 내려오는 중은 Fall이다.
    Jump,
    /// 착지하며 움츠렸다가 일어서기.
    Land,
}

/// 종. 프론트엔드 types/overlay.ts 의 PetSpecies와 이름이 같아야 하고, 그림은 public/sprites/<이름>/sprite.json에서 읽는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeciesView {
    Rabbit,
    Maltese,
}

/// 무늬. 프론트엔드 types/overlay.ts 의 CoatPattern과 이름이 같아야 한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PatternView {
    Solid,
    Dutch,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceKind {
    Window,
    Ground,
    Dock,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetView {
    pub id: u64,
    pub name: Option<String>,
    pub name_visible: bool,
    /// 발에서 이름표를 띄울 머리 꼭대기까지의 높이.
    pub top_height: f64,
    pub species: SpeciesView,
    /// 발 중앙 x.
    pub x: f64,
    /// 발 위치 y(몸의 아랫변).
    pub y: f64,
    /// 몸 가로폭.
    pub size: f64,
    /// 털색(0xRRGGBB).
    pub fur_color: u32,
    pub pattern: PatternView,
    /// 진행 방향(-1 왼쪽, 1 오른쪽).
    pub facing: f64,
    pub pose: Pose,
    /// 자세를 끝내는 마무리 동작(눈 뜨기, 일어나기) 중이다. 그림은 sprite.json의 outro 칸을 한 번 재생한다.
    pub outro: bool,
    /// 지금 하는 말. 머리 위 말풍선으로 그린다.
    pub speech: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceView {
    pub kind: SurfaceKind,
    pub x1: f64,
    pub x2: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySnapshot {
    pub pets: Vec<PetView>,
    /// 발판 표시가 꺼져 있으면 비어 있다.
    pub surfaces: Vec<SurfaceView>,
}
