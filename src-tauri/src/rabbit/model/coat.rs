//! 털옷(털색과 무늬) 모델. 무작위 색 대신 실제 토끼 털색에서 고른 팔레트만 사용한다.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurColor {
    White,
    Cream,
    Fawn,
    Chestnut,
    Chocolate,
    Blue,
    Lilac,
    Black,
}

impl FurColor {
    pub const ALL: [FurColor; 8] = [FurColor::White, FurColor::Cream, FurColor::Fawn, FurColor::Chestnut, FurColor::Chocolate, FurColor::Blue, FurColor::Lilac, FurColor::Black];

    /// 화면에 칠할 색(0xRRGGBB).
    pub fn rgb(self) -> u32 {
        match self
        {
            FurColor::White => 0xF2EFEA,
            FurColor::Cream => 0xE8D9BC,
            FurColor::Fawn => 0xD9A46A,
            FurColor::Chestnut => 0x9A6B47,
            FurColor::Chocolate => 0x5B3A29,
            FurColor::Blue => 0x7A808C,
            FurColor::Lilac => 0xB3A6AE,
            FurColor::Black => 0x2E2B2C,
        }
    }
}

/// 무늬. Solid는 단색, Dutch는 앞쪽 절반이 흰색, Broken은 흰 바탕에 얼룩이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoatPattern {
    Solid,
    Dutch,
    Broken,
}

impl CoatPattern {
    pub const ALL: [CoatPattern; 3] = [CoatPattern::Solid, CoatPattern::Dutch, CoatPattern::Broken];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coat {
    pub color: FurColor,
    pub pattern: CoatPattern,
}
