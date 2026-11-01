//! 펫 개체 모델.

use crate::pet::model::coat::Coat;
use crate::world::model::dto::SurfaceKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    Idle,
    Walk,
    /// 커서가 몸 위에 머물러 쓰다듬어지고 있다. 커서가 떠난 뒤에도 잠깐 이어진다.
    Petted,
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
    pub coat: Coat,
    pub x: f64,
    pub y: f64,
    pub facing: Facing,
    pub behavior: Behavior,
    /// 현재 행동의 남은 시간(초).
    pub behavior_left: f64,
    pub footing: Footing,
}

impl Pet {
    pub fn is_grounded(&self) -> bool {
        matches!(self.footing, Footing::Grounded { .. })
    }

    pub fn is_airborne(&self) -> bool {
        matches!(self.footing, Footing::Airborne { .. })
    }

    pub fn is_held(&self) -> bool {
        matches!(self.footing, Footing::Held { .. })
    }
}
