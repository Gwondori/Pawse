//! 이름 지은 식구만 별도 파일(family.json)에 저장한다. 읽지 못한 파일은 덮어쓰지 않는다.
//! 파일에 적는 종·털색·무늬 이름은 여기서 정한다. 모델 쪽 이름을 바꿔도 파일 형식은 바뀌지 않는다.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
use crate::pet::model::family::{checked_name, is_family_id, FamilyMember};
use crate::pet::model::species::Species;
use super::settings_file::SettingsFileStore;

/// 파일 형식 버전. 형식을 바꾸면 올린다. 모르는 버전의 파일은 읽지 않고 덮어쓰지도 않는다.
const FAMILY_VERSION: u32 = 1;

/// 파일 전체. 모델과 따로 두어 파일 형식을 여기서만 정한다.
#[derive(Debug, Serialize, Deserialize)]
struct FamilyRecord {
    version: u32,
    members: Vec<MemberRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MemberRecord {
    id: u64,
    name: String,
    species: String,
    coat: CoatRecord,
}

#[derive(Debug, Serialize, Deserialize)]
struct CoatRecord {
    color: String,
    pattern: String,
}

fn species_key(species: Species) -> &'static str {
    match species
    {
        Species::Rabbit => "rabbit",
        Species::Maltese => "maltese",
    }
}

fn color_key(color: FurColor) -> &'static str {
    match color
    {
        FurColor::White => "white",
        FurColor::Cream => "cream",
        FurColor::Fawn => "fawn",
        FurColor::Chestnut => "chestnut",
        FurColor::Chocolate => "chocolate",
        FurColor::Blue => "blue",
        FurColor::Lilac => "lilac",
        FurColor::Black => "black",
    }
}

fn pattern_key(pattern: CoatPattern) -> &'static str {
    match pattern
    {
        CoatPattern::Solid => "solid",
        CoatPattern::Dutch => "dutch",
        CoatPattern::Broken => "broken",
    }
}

/// 파일에 적힌 이름에 맞는 값을 찾는다. 모르는 이름이면 오류 문구를 돌려준다.
fn from_key<T: Copy>(all: &[T], key_of: fn(T) -> &'static str, key: &str, what: &str) -> Result<T, String> {
    all.iter().copied().find(|value| key_of(*value) == key).ok_or_else(|| format!("식구 파일에 모르는 {}이 있다: {}", what, key))
}

fn to_record(member: &FamilyMember) -> MemberRecord {
    MemberRecord {
        id: member.id,
        name: member.name.clone(),
        species: species_key(member.species).to_string(),
        coat: CoatRecord { color: color_key(member.coat.color).to_string(), pattern: pattern_key(member.coat.pattern).to_string() },
    }
}

fn from_record(record: MemberRecord) -> Result<FamilyMember, String> {
    Ok(FamilyMember {
        id: record.id,
        name: checked_name(&record.name)?,
        species: from_key(&Species::ALL, species_key, &record.species, "종")?,
        coat: Coat {
            color: from_key(&FurColor::ALL, color_key, &record.coat.color, "털색")?,
            pattern: from_key(&CoatPattern::ALL, pattern_key, &record.coat.pattern, "무늬")?,
        },
    })
}

/// 파일 내용을 식구 목록으로 읽는다. 버전이 다르거나, ID가 잘못되었거나 겹치거나, 이름·종·털옷이 잘못되면 오류다.
fn parse(text: &str) -> Result<Vec<FamilyMember>, String> {
    let file: FamilyRecord = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if file.version != FAMILY_VERSION
    {
        return Err(format!("지원하지 않는 식구 파일 버전이다: {}", file.version));
    }
    let mut ids = HashSet::new();
    file.members.into_iter().map(|record| {
        if !is_family_id(record.id) || !ids.insert(record.id)
        {
            return Err(format!("식구 ID가 잘못되었거나 겹친다: {}", record.id));
        }
        from_record(record)
    }).collect()
}

/// 식구 목록을 사람이 읽기 좋은 JSON(들여쓰기 4칸)으로 만든다.
fn to_text(members: &[FamilyMember]) -> Result<String, String> {
    let file = FamilyRecord { version: FAMILY_VERSION, members: members.iter().map(to_record).collect() };
    let mut buffer = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    file.serialize(&mut serializer).map_err(|error| error.to_string())?;
    buffer.push(b'\n');
    String::from_utf8(buffer).map_err(|error| error.to_string())
}

pub struct FamilyStore {
    store: SettingsFileStore,
    pub load_error: Option<String>,
}

impl FamilyStore {
    pub fn load(store: SettingsFileStore) -> (Self, Vec<FamilyMember>) {
        let result = store.read().map_err(|error| error.to_string()).and_then(|text| text.map(|text| parse(&text)).transpose());
        let (members, load_error) = match result
        {
            Ok(members) => (members.unwrap_or_default(), None),
            Err(error) =>
            {
                log::error!("식구 파일을 읽지 못했다({}): {}", store.path().display(), error);
                (Vec::new(), Some(error))
            }
        };
        (Self { store, load_error }, members)
    }

    /// 저장이 성공한 뒤에만 무리에 반영한다. 실패하면 이전 이름과 식구 목록을 유지한다.
    pub fn save(&self, members: &[FamilyMember]) -> Result<(), String> {
        if let Some(error) = &self.load_error
        {
            return Err(format!("기존 식구 파일을 읽지 못해 저장하지 않았다. {} ({})", error, self.path()));
        }
        let text = to_text(members)?;
        self.store.write(&text).map_err(|error| format!("식구를 저장하지 못했다. 이전 이름을 유지한다: {}", error))
    }

    pub fn path(&self) -> String {
        self.store.path().display().to_string()
    }

    #[cfg(test)]
    pub fn test_store(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("pawse-family-{}-{}.json", std::process::id(), name));
        let _ = std::fs::remove_file(&path);
        Self { store: SettingsFileStore::new(path), load_error: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member() -> FamilyMember {
        FamilyMember { id: 7, name: "솜이".to_string(), species: Species::Maltese, coat: Coat { color: FurColor::Cream, pattern: CoatPattern::Dutch } }
    }

    #[test]
    fn unreadable_family_is_reported_and_never_overwritten() {
        let store = FamilyStore::test_store("corrupt");
        let path = store.path();
        std::fs::write(&path, "broken family").unwrap();
        let (store, family) = FamilyStore::load(SettingsFileStore::new(path.clone().into()));
        assert!(family.is_empty());
        assert!(store.load_error.is_some());
        assert!(store.save(&[]).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken family");
        std::fs::remove_file(path).unwrap();
    }

    /// 파일 형식이 바뀌면 이미 저장된 식구를 못 읽는다. 형식을 바꿀 때는 버전을 올리고 이 테스트도 고친다.
    #[test]
    fn the_file_format_is_fixed_and_reads_back() {
        let text = to_text(&[member()]).unwrap();
        let expected = "{\n    \"version\": 1,\n    \"members\": [\n        {\n            \"id\": 7,\n            \"name\": \"솜이\",\n            \"species\": \"maltese\",\n            \"coat\": {\n                \"color\": \"cream\",\n                \"pattern\": \"dutch\"\n            }\n        }\n    ]\n}\n";
        assert_eq!(text, expected);
        assert_eq!(parse(&text).unwrap(), vec![member()]);
    }

    #[test]
    fn every_species_and_coat_has_its_own_file_name() {
        for species in Species::ALL
        {
            assert_eq!(from_key(&Species::ALL, species_key, species_key(species), "종"), Ok(species));
        }
        for color in FurColor::ALL
        {
            assert_eq!(from_key(&FurColor::ALL, color_key, color_key(color), "털색"), Ok(color));
        }
        for pattern in CoatPattern::ALL
        {
            assert_eq!(from_key(&CoatPattern::ALL, pattern_key, pattern_key(pattern), "무늬"), Ok(pattern));
        }
    }

    #[test]
    fn wrong_files_are_rejected_instead_of_silently_replaced() {
        let valid = to_text(&[member()]).unwrap();
        for broken in [
            "broken".to_string(),
            valid.replace("\"version\": 1", "\"version\": 2"),
            valid.replace("\"maltese\"", "\"hamster\""),
            valid.replace("\"cream\"", "\"green\""),
            valid.replace("\"id\": 7", "\"id\": 0"),
            valid.replace("\"솜이\"", "\"  \""),
        ]
        {
            assert!(parse(&broken).is_err(), "{}", broken);
        }
        let twice = to_text(&[member(), member()]).unwrap();
        assert!(parse(&twice).is_err(), "같은 ID가 두 번 나오면 안 된다");
    }
}
