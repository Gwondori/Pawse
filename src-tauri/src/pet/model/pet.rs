//! 펫 개체 모델.

use std::sync::Arc;

use crate::pet::model::coat::Coat;
use crate::pet::model::species::Species;
use crate::world::model::dto::SurfaceKey;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Behavior {
    Idle,
    Walk,
    /// 깡충깡충 빠르게 달린다. 걷기보다 짧게 한다.
    Run,
    /// 커서가 몸 위에 머물러 쓰다듬어지고 있다. 커서가 떠난 뒤에도 잠깐 이어진다.
    Petted,
    /// 쉬는 동안 제자리에서 하는 잔동작. 서 있는 자세로 시작해 서 있는 자세로 끝난다.
    Fidget(Fidget),
    /// 앉거나 누워 오래 쉰다. 시간이 다 되거나 쓰다듬으면 일어난다(Outro).
    Lounge(Lounge),
    /// 앞 행동의 마무리 동작(눈 뜨기, 일어나기). 이 동안은 제자리에 있고, 끝나면 다음 행동을 고른다.
    Outro(Outro),
    /// 클릭(찔림)에 놀라 제자리에서 뛰어올랐다가 내려온다.
    Poked,
    /// 더 높은 발판으로 뛰어오르려고 웅크린다. 끝나면 정해 둔 속도로 뛰어오른다.
    Crouch(Launch),
    /// 떨어지거나 뛰어내린 뒤 착지하며 움츠렸다가 일어선다.
    Land,
    /// 돌려보내져 화면 끝으로 달려 나간다. 다른 펫을 피하지 않고, 발판 끝에서 아래 발판이 있으면 뛰어내린다.
    /// off_edge는 아래 발판이 없는 화면 끝을 넘어선 뒤다. 이때는 발판 없이 그 높이로 화면 밖까지 달린다.
    Leave { off_edge: bool },
    /// 저절로 놀러 와서 화면 밖에서 바닥 높이로 걸어 들어온다. 발판 밖에서도 그 높이로 걷고 다른 펫을 피하지 않는다.
    /// 몸 전체가 발판 위에 올라서면 보통 걷기로 바뀐다.
    Enter,
}

/// 뛰어오르는 순간의 속도(point/s). vy가 음수면 위로 향한다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Launch {
    pub vx: f64,
    pub vy: f64,
}

/// 앉거나 누워 쉬는 방법.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lounge {
    /// 앉아서 꾸벅꾸벅 존다.
    Doze,
    /// 엎드려 잔다.
    Sleep,
    /// 배를 보이고 누워 뒹군다.
    Roll,
}

impl Lounge {
    pub const ALL: [Lounge; 3] = [Lounge::Doze, Lounge::Sleep, Lounge::Roll];
}

/// 마무리 동작이 있는 행동.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outro {
    /// 쓰다듬기가 끝나 감았던 눈을 뜬다.
    Petted,
    /// 앉거나 누워 있다가 일어난다.
    Lounge(Lounge),
}

/// 잔동작 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fidget {
    /// 위와 뒤, 반대쪽을 둘러본다.
    Look,
    /// 코를 들고 킁킁거린다.
    Sniff,
    /// 귀를 내려 앞발로 닦는다.
    Groom,
}

impl Fidget {
    pub const ALL: [Fidget; 3] = [Fidget::Look, Fidget::Sniff, Fidget::Groom];
}

/// 밖에서 시키는 몸짓. 대화의 답과 함께 고르거나, 행동 계획이 차례로 시킨다.
/// 종에 그 그림이 없으면 하지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Fidget(Fidget),
    Lounge(Lounge),
    Walk,
    Run,
    /// 제자리에서 폴짝 뛰어오른다. 클릭에 놀랄 때와 같은 그림이다.
    Startle,
}

/// 펫이 지금 하는 말. 머리 위 말풍선으로 보인다.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub text: Arc<str>,
    /// 말풍선이 남아 있을 시간(초).
    pub left: f64,
}

/// 계획의 한 단계에서 걷거나 달릴 방향.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heading {
    /// 지금 바라보는 쪽 그대로.
    Keep,
    Left,
    Right,
    /// 이 ID의 펫이 있는 쪽. 코 인사를 나눌 만큼 가까워지면 멈춘다.
    Toward(u64),
}

/// 밖에서 짜 준 계획의 한 단계. 하던 행동이 끝날 때마다 하나씩 시작한다.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanStep {
    /// 할 몸짓. None이면 제자리에 서 있는다.
    pub gesture: Option<Gesture>,
    /// 이어 갈 시간(초). 0이면 평소에 고르던 범위에서 뽑는다. 잔동작과 놀라 뛰기는 그림 길이만큼만 하므로 쓰지 않는다.
    pub seconds: f64,
    /// 걷거나 달릴 방향.
    pub heading: Heading,
    /// 이 단계를 시작하면서 할 말.
    pub line: Option<Speech>,
}

/// 펫에게 남은 계획. 펫은 매 틱 복제되므로 단계 목록은 공유하고 다음 차례만 따로 둔다.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    steps: Arc<[PlanStep]>,
    next: usize,
}

impl Plan {
    /// 단계가 하나도 없으면 None이다.
    pub fn new(steps: Vec<PlanStep>) -> Option<Self> {
        (!steps.is_empty()).then(|| Self { steps: steps.into(), next: 0 })
    }

    /// 다음에 할 단계.
    pub fn peek(&self) -> Option<&PlanStep> {
        self.steps.get(self.next)
    }

    /// 아직 하지 않은 단계 수.
    #[cfg(test)]
    pub fn remaining(&self) -> usize {
        self.steps.len().saturating_sub(self.next)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    Left,
    Right,
}

impl Facing {
    /// 진행 방향 부호(왼쪽 -1, 오른쪽 +1).
    pub fn sign(self) -> f64 {
        match self
        {
            Facing::Left => -1.0,
            Facing::Right => 1.0,
        }
    }

    pub fn reversed(self) -> Self {
        match self
        {
            Facing::Left => Facing::Right,
            Facing::Right => Facing::Left,
        }
    }
}

/// 펫의 지지 상태.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Footing {
    /// 발판 위에 서 있다. 발판이 움직여도 x는 그대로 두고 높이만 발판을 따라간다.
    Grounded { surface: SurfaceKey },
    /// 공중에 있다. 속도 단위는 point/s이다.
    Airborne { vx: f64, vy: f64 },
    /// 마우스에 잡혀 있다. dx, dy는 잡은 지점(커서)에서 발 위치까지의 거리이다.
    Held { dx: f64, dy: f64 },
}

/// 펫 개체. 위치(x, y)는 발 중앙의 전역 point 좌표이다.
#[derive(Debug, Clone, PartialEq)]
pub struct Pet {
    pub id: u64,
    /// 실행 중 ID와 별개인 영구 식구 ID. 이름 없는 손님은 None이다.
    pub family_id: Option<u64>,
    pub species: Species,
    pub coat: Coat,
    pub x: f64,
    pub y: f64,
    pub facing: Facing,
    pub behavior: Behavior,
    /// 현재 행동의 남은 시간(초).
    pub behavior_left: f64,
    pub footing: Footing,
    /// 가까이 온 커서에 다시 반응(킁킁)하기까지 남은 시간(초).
    pub curiosity_cooldown: f64,
    /// 돌려보내기로 해서 떠나는 중이다. 하던 동작(일어나기, 착지 등)을 마치면 화면 끝으로 달려 나가고, 화면을 벗어나면 무리에서 빠진다.
    /// 떠나는 펫은 마우스와 다른 펫에 반응하지 않는다.
    pub departing: bool,
    /// 지금 하는 말. 시간이 다 되면 사라진다.
    pub speech: Option<Speech>,
    /// 말을 걸어온 사용자를 기다리는 남은 시간(초). 이 동안은 하던 동작이 끝나도 돌아다니지 않고 제자리에 서 있는다.
    pub attention_left: f64,
    /// 밖에서 짜 준 계획 가운데 아직 하지 않은 단계들. 없으면 다음 행동을 무작위로 고른다.
    pub plan: Option<Plan>,
}

impl Pet {
    /// 계획의 다음 단계를 꺼낸다. 마지막 단계를 꺼내면 계획이 비워진다.
    pub fn take_step(&mut self) -> Option<PlanStep> {
        let plan = self.plan.as_mut()?;
        let step = plan.steps.get(plan.next).cloned();
        plan.next += 1;
        if plan.next >= plan.steps.len()
        {
            self.plan = None;
        }
        step
    }

    pub fn is_grounded(&self) -> bool {
        matches!(self.footing, Footing::Grounded { .. })
    }

    #[cfg(test)]
    pub fn is_airborne(&self) -> bool {
        matches!(self.footing, Footing::Airborne { .. })
    }

    pub fn is_held(&self) -> bool {
        matches!(self.footing, Footing::Held { .. })
    }

    /// 화면을 드나드는 중이다(떠나는 중이거나 걸어 들어오는 중). 이때는 마우스와 다른 펫과의 상호작용에서 빠진다.
    pub fn is_passing(&self) -> bool {
        self.departing || self.behavior == Behavior::Enter
    }
}
