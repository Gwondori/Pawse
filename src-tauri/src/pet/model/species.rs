//! 동물 종. 종마다 그림(public/sprites/<종>/sprite.json)과 그림이 있는 동작, 몸 모양이 다르다.
//! 걷기·달리기 속도는 모든 종이 같고(SimConfig::body_size 기준), 몸 가로폭은 종마다 body_size의 size_ratio배다.
//! 종마다 그림의 stepRatio를 이 속도와 몸 가로폭에 맞춘다.

use crate::pet::model::coat::{CoatPattern, FurColor};
use crate::pet::model::config::{HeadArea, SimConfig};
use crate::pet::model::pet::{Fidget, Lounge};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Species {
    Rabbit,
    Maltese,
}

/// 말티즈 몸 가로폭(꼬리 포함)은 토끼 몸 가로폭의 1.5배다. 토끼와 나란히 서면 말티즈 얼굴이 토끼 얼굴 높이쯤 온다(사용자 선택).
const MALTESE_SIZE_RATIO: f64 = 1.5;
/// 말티즈 서 있는 그림(idle 0번 칸)에서 잰 몸 높이. 몸 가로폭(꼬리 포함 307px) 대비 189px이다.
const MALTESE_HEIGHT_RATIO: f64 = 0.65;
/// 말티즈 서 있는 그림에서 머리(귀 포함)는 발에서 앞으로 0.48, 뒤로 0.1, 위로 0.24~0.62 몸폭 범위에 있다. 조금 넉넉히 잡았다.
const MALTESE_HEAD_AREA: HeadArea = HeadArea { front: 0.5, back: 0.15, top: 0.65, bottom: 0.2 };
/// 말티즈가 앉거나 눕는 자세. 강아지에는 뒹굴기 그림을 넣지 않는다(사용자 결정).
const MALTESE_LOUNGES: [Lounge; 2] = [Lounge::Doze, Lounge::Sleep];

impl Species {
    pub const ALL: [Species; 2] = [Species::Rabbit, Species::Maltese];

    /// 메뉴와 로그에 쓰는 이름.
    pub fn name(self) -> &'static str {
        match self
        {
            Species::Rabbit => "토끼",
            Species::Maltese => "말티즈",
        }
    }

    /// 그림이 있는 잔동작. 없는 잔동작은 고르지 않는다(커서 킁킁, 코 인사 포함).
    pub fn fidgets(self) -> &'static [Fidget] {
        match self
        {
            Species::Rabbit | Species::Maltese => &Fidget::ALL,
        }
    }

    /// 그림이 있는 앉거나 눕는 자세. 없는 자세로는 쉬지 않는다(같이 낮잠 포함).
    pub fn lounges(self) -> &'static [Lounge] {
        match self
        {
            Species::Rabbit => &Lounge::ALL,
            Species::Maltese => &MALTESE_LOUNGES,
        }
    }

    pub fn can_fidget(self, fidget: Fidget) -> bool {
        self.fidgets().contains(&fidget)
    }

    pub fn can_lounge(self, lounge: Lounge) -> bool {
        self.lounges().contains(&lounge)
    }

    /// 몸 가로폭(SimConfig::body_size, 토끼 몸 가로폭) 대비 이 종의 몸 가로폭.
    pub fn size_ratio(self) -> f64 {
        match self
        {
            Species::Rabbit => 1.0,
            Species::Maltese => MALTESE_SIZE_RATIO,
        }
    }

    /// 화면에서 이 종의 몸 가로폭(point). 그림은 이 폭에 맞춰 그린다.
    pub fn body_size(self, config: &SimConfig) -> f64 {
        config.body_size * self.size_ratio()
    }

    /// 서 있는 몸의 높이(point).
    pub fn body_height(self, config: &SimConfig) -> f64 {
        self.body_size(config) * self.height_ratio()
    }

    /// 발에서 머리 꼭대기(귀 끝)까지의 높이(point). 펫끼리 겹침 판정에 쓴다.
    pub fn top_height(self, config: &SimConfig) -> f64 {
        self.body_size(config) * self.head_area(config).top
    }

    /// 서 있는 몸의 높이(몸 가로폭 대비). 잡기·찌르기 판정에 쓴다.
    /// 토끼는 귀를 뺀 몸통 높이가 몸폭과 비슷해 정사각형으로 본다. 귀는 머리 영역(head_area)에 들어 있다.
    pub fn height_ratio(self) -> f64 {
        match self
        {
            Species::Rabbit => 1.0,
            Species::Maltese => MALTESE_HEIGHT_RATIO,
        }
    }

    /// 머리(귀 포함)가 차지하는 영역(몸 가로폭 대비). 쓰다듬기 판정에 쓴다. 토끼는 설정 창에서 고칠 수 있는 SimConfig::head_area이다.
    pub fn head_area(self, config: &SimConfig) -> HeadArea {
        match self
        {
            Species::Rabbit => config.head_area,
            Species::Maltese => MALTESE_HEAD_AREA,
        }
    }

    /// 털옷 후보. 스프라이트는 칠해진 색 그대로 그리므로, 그림이 없을 때 쓰는 대체 그래픽의 색이다.
    pub fn coats(self) -> (&'static [FurColor], &'static [CoatPattern]) {
        match self
        {
            Species::Rabbit => (&FurColor::ALL, &CoatPattern::ALL),
            Species::Maltese => (&[FurColor::White], &[CoatPattern::Solid]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rabbits_have_every_move_and_maltese_only_the_drawn_ones() {
        assert!(Fidget::ALL.iter().all(|fidget| Species::Rabbit.can_fidget(*fidget)));
        assert!(Lounge::ALL.iter().all(|lounge| Species::Rabbit.can_lounge(*lounge)));
        assert!(Fidget::ALL.iter().all(|fidget| Species::Maltese.can_fidget(*fidget)));
        assert_eq!(Species::Maltese.lounges(), [Lounge::Doze, Lounge::Sleep]);
        assert!(!Species::Maltese.can_lounge(Lounge::Roll));
    }

    #[test]
    fn the_rabbit_head_follows_the_settings() {
        let config = SimConfig { head_area: HeadArea { front: 0.9, back: 0.1, top: 2.0, bottom: 1.0 }, ..SimConfig::default() };
        assert_eq!(Species::Rabbit.head_area(&config).top, 2.0);
        assert_eq!(Species::Maltese.head_area(&config).top, MALTESE_HEAD_AREA.top);
    }

    #[test]
    fn each_species_scales_its_body_from_the_rabbit_size() {
        let config = SimConfig { body_size: 100.0, ..SimConfig::default() };
        assert_eq!(Species::Rabbit.body_size(&config), 100.0);
        assert_eq!(Species::Maltese.body_size(&config), 100.0 * MALTESE_SIZE_RATIO);
        assert_eq!(Species::Maltese.body_height(&config), 100.0 * MALTESE_SIZE_RATIO * MALTESE_HEIGHT_RATIO);
        assert_eq!(Species::Rabbit.top_height(&config), 100.0 * config.head_area.top);
    }

    #[test]
    fn the_maltese_head_sits_inside_its_body_height() {
        let head = MALTESE_HEAD_AREA;
        assert!(head.bottom < head.top && head.top <= Species::Maltese.height_ratio());
    }
}
