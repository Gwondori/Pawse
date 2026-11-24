//! 사용자가 이름을 지어 준 식구. 실행 중의 펫 ID와 별개인 ID로 다시 찾아온 식구를 알아본다.
//! 저장 형식은 settings/adapter/family_file.rs가 따로 정한다. 여기 타입은 파일 형식을 모른다.

use super::coat::Coat;
use super::species::Species;

/// 이름의 최대 길이(유니코드 문자 수).
pub const MAX_NAME_CHARS: usize = 32;
/// 식구 ID의 상한(제외). 프론트엔드 number가 정확히 담는 정수 범위 안에 둔다.
pub const FAMILY_ID_LIMIT: u64 = 1 << f64::MANTISSA_DIGITS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyMember {
    pub id: u64,
    pub name: String,
    pub species: Species,
    pub coat: Coat,
}

/// 식구 ID로 쓸 수 있는 값인지 본다. 0은 쓰지 않는다.
pub fn is_family_id(id: u64) -> bool {
    id != 0 && id < FAMILY_ID_LIMIT
}

/// 양끝 공백은 지우고, 빈 이름·제어 문자·너무 긴 이름은 거절한다. 같은 이름은 허용한다.
pub fn checked_name(name: &str) -> Result<String, String> {
    if name.chars().any(char::is_control)
    {
        return Err("이름에는 줄바꿈이나 제어 문자를 넣을 수 없다.".to_string());
    }
    let name = name.trim();
    if name.is_empty()
    {
        return Err("이름이 비어 있다.".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS
    {
        return Err(format!("이름은 {}자까지 쓸 수 있다.", MAX_NAME_CHARS));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_korean_and_emoji_but_reject_empty_control_and_long_text() {
        assert_eq!(checked_name("  솜이 🐇  ").unwrap(), "솜이 🐇");
        for name in ["  ", "솜\n이", "솜\0이", &"가".repeat(MAX_NAME_CHARS + 1)]
        {
            assert!(checked_name(name).is_err());
        }
        assert!(checked_name(&"가".repeat(MAX_NAME_CHARS)).is_ok());
    }

    #[test]
    fn family_ids_stay_inside_the_frontend_integer_range() {
        assert!(!is_family_id(0));
        assert!(is_family_id(1));
        assert!(is_family_id(FAMILY_ID_LIMIT - 1));
        assert!(!is_family_id(FAMILY_ID_LIMIT));
    }
}
