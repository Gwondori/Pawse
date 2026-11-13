//! 설정 값을 검사하고 설정 파일 내용, 시뮬레이션 수치, 설정 창 내용 사이를 오간다.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::pet::model::config::SimConfig;
use crate::settings::model::dto::{FieldUnit, FieldView, GroupView, SettingsFile, SETTINGS_VERSION};
use crate::settings::service::sim_fields::{self, SimField, GROUP_ORDER, ORDERED_PAIRS};

/// 값이 기본값과 이만큼(상대 오차) 가까우면 기본값으로 본다. 설정 창의 백분율 환산에서 생기는 오차를 흡수한다.
const DEFAULT_TOLERANCE: f64 = 1e-9;
/// 분 단위 값의 오류 메시지를 만들 때 쓴다. 값은 초로 저장한다.
const SECONDS_PER_MINUTE: f64 = 60.0;

/// 받을 수 없는 설정 값. 메시지는 설정 창에 그대로 보인다.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsError {
    UnknownKey(String),
    Locked(&'static str),
    NotFinite(&'static str),
    OutOfRange { label: &'static str, range: String },
    NotInteger(&'static str),
    Order { lower: &'static str, upper: &'static str },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self
        {
            Self::UnknownKey(key) => write!(f, "알 수 없는 설정 키다: {}", key),
            Self::Locked(label) => write!(f, "'{}' 값은 그림에 맞춘 값이라 고칠 수 없다.", label),
            Self::NotFinite(label) => write!(f, "'{}' 값이 숫자가 아니다.", label),
            Self::OutOfRange { label, range } => write!(f, "'{}' 값은 {} 사이여야 한다.", label, range),
            Self::NotInteger(label) => write!(f, "'{}' 값은 정수여야 한다.", label),
            Self::Order { lower, upper } => write!(f, "'{}' 값이 '{}' 값보다 클 수 없다.", lower, upper),
        }
    }
}

/// 기본값과 다른 수치. 키는 sim_fields의 키이다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    overrides: BTreeMap<String, f64>,
}

impl Settings {
    /// 설정 파일 내용으로 만든다. 쓸 수 없는 값(알 수 없는 키, 잠긴 값, 범위 밖, 짝이 맞지 않는 값)은 경고를 남기고 기본값을 쓴다.
    /// 짝은 모든 값을 넣은 뒤에 검사한다. 파일의 키 순서에 따라 결과가 달라지지 않게 하기 위해서다.
    pub fn from_file(file: &SettingsFile) -> Self {
        if file.version > SETTINGS_VERSION
        {
            log::warn!("설정 파일이 더 새 형식(버전 {})이다. 아는 값만 읽는다.", file.version);
        }
        let mut overrides = BTreeMap::new();
        for (key, value) in &file.sim
        {
            match check_value(key, *value)
            {
                Ok(field) => put(&mut overrides, field, *value),
                Err(error) => log::warn!("설정 파일의 {} = {} 를 쓰지 않는다: {}", key, value, error),
            }
        }
        let config = build_config(&overrides);
        for (lower, upper) in ORDERED_PAIRS
        {
            if let Err(error) = check_pair(&config, lower, upper)
            {
                log::warn!("설정 파일의 {}, {} 를 쓰지 않는다: {}", lower, upper, error);
                overrides.remove(lower);
                overrides.remove(upper);
            }
        }
        Self { overrides }
    }

    /// 설정 파일에 쓸 내용.
    pub fn to_file(&self) -> SettingsFile {
        SettingsFile { version: SETTINGS_VERSION, sim: self.overrides.clone() }
    }

    /// 기본값에 바뀐 값을 덮은 시뮬레이션 수치.
    pub fn sim_config(&self) -> SimConfig {
        build_config(&self.overrides)
    }

    /// 수치 하나를 바꾼다. 받을 수 없는 값이면 아무것도 바꾸지 않는다.
    pub fn set(&mut self, key: &str, value: f64) -> Result<(), SettingsError> {
        let field = check_value(key, value)?;
        let mut overrides = self.overrides.clone();
        put(&mut overrides, field, value);
        check_order(&build_config(&overrides))?;
        self.overrides = overrides;
        Ok(())
    }

    /// 수치들을 기본값으로 되돌린다. 되돌린 값이 짝으로 묶인 다른 값과 맞지 않으면 아무것도 바꾸지 않는다.
    pub fn reset(&mut self, keys: &[String]) -> Result<(), SettingsError> {
        let mut overrides = self.overrides.clone();
        for key in keys
        {
            let field = sim_fields::find(key).ok_or_else(|| SettingsError::UnknownKey(key.clone()))?;
            overrides.remove(field.key);
        }
        check_order(&build_config(&overrides))?;
        self.overrides = overrides;
        Ok(())
    }

    /// 설정 창에 보여 줄 수치 묶음.
    pub fn groups(&self) -> Vec<GroupView> {
        let config = self.sim_config();
        let defaults = SimConfig::default();
        GROUP_ORDER.iter().map(|&group| GroupView {
            id: group,
            label: sim_fields::group_label(group).to_string(),
            fields: sim_fields::fields().iter().filter(|field| field.group == group).map(|field| view(field, &config, &defaults)).collect(),
        }).collect()
    }
}

/// 설정 파일 내용을 읽는다.
pub fn parse(text: &str) -> serde_json::Result<SettingsFile> {
    serde_json::from_str(text)
}

/// 설정 파일 내용을 사람이 읽기 좋은 JSON(들여쓰기 4칸)으로 만든다.
pub fn to_text(file: &SettingsFile) -> String {
    let mut buffer = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    // 문자열 키와 f64 값만 있어 직렬화가 실패하지 않는다. NaN·무한대는 check_value에서 걸러진다.
    file.serialize(&mut serializer).expect("settings serialize");
    let mut text = String::from_utf8(buffer).expect("serde_json writes UTF-8");
    text.push('\n');
    text
}

fn check_value(key: &str, value: f64) -> Result<&'static SimField, SettingsError> {
    let field = sim_fields::find(key).ok_or_else(|| SettingsError::UnknownKey(key.to_string()))?;
    if field.locked
    {
        return Err(SettingsError::Locked(field.label));
    }
    if !value.is_finite()
    {
        return Err(SettingsError::NotFinite(field.label));
    }
    if value < field.min || value > field.max
    {
        return Err(SettingsError::OutOfRange { label: field.label, range: range_text(field) });
    }
    if field.integer && value.fract() != 0.0
    {
        return Err(SettingsError::NotInteger(field.label));
    }
    Ok(field)
}

fn check_order(config: &SimConfig) -> Result<(), SettingsError> {
    ORDERED_PAIRS.iter().try_for_each(|(lower, upper)| check_pair(config, lower, upper))
}

fn check_pair(config: &SimConfig, lower: &str, upper: &str) -> Result<(), SettingsError> {
    let (Some(lower), Some(upper)) = (sim_fields::find(lower), sim_fields::find(upper)) else {
        return Ok(());
    };
    if lower.get(config) > upper.get(config)
    {
        return Err(SettingsError::Order { lower: lower.label, upper: upper.label });
    }
    Ok(())
}

/// 기본값과 같으면 지우고, 다르면 넣는다.
fn put(overrides: &mut BTreeMap<String, f64>, field: &SimField, value: f64) {
    let default = field.get(&SimConfig::default());
    if (value - default).abs() <= DEFAULT_TOLERANCE * default.abs().max(1.0)
    {
        overrides.remove(field.key);
    }
    else
    {
        overrides.insert(field.key.to_string(), value);
    }
}

fn build_config(overrides: &BTreeMap<String, f64>) -> SimConfig {
    let mut config = SimConfig::default();
    for (key, value) in overrides
    {
        if let Some(field) = sim_fields::find(key)
        {
            field.set(&mut config, *value);
        }
    }
    config
}

fn view(field: &SimField, config: &SimConfig, defaults: &SimConfig) -> FieldView {
    FieldView {
        key: field.key.to_string(),
        label: field.label.to_string(),
        description: field.description.to_string(),
        unit: field.unit,
        value: field.get(config),
        default_value: field.get(defaults),
        min: field.min,
        max: field.max,
        step: field.step,
        integer: field.integer,
        locked: field.locked,
    }
}

/// 오류 메시지에 쓰는 범위. 백분율과 분은 설정 창과 같은 단위로 쓴다.
fn range_text(field: &SimField) -> String {
    match field.unit
    {
        FieldUnit::Percent => format!("{}~{}%", field.min * 100.0, field.max * 100.0),
        FieldUnit::Minutes => format!("{}~{}분", field.min / SECONDS_PER_MINUTE, field.max / SECONDS_PER_MINUTE),
        _ => format!("{}~{}", field.min, field.max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(entries: &[(&str, f64)]) -> SettingsFile {
        SettingsFile { version: SETTINGS_VERSION, sim: entries.iter().map(|(key, value)| (key.to_string(), *value)).collect() }
    }

    #[test]
    fn empty_file_gives_defaults() {
        let settings = Settings::from_file(&SettingsFile::default());
        assert_eq!(settings.sim_config().body_size, SimConfig::default().body_size);
        assert!(settings.to_file().sim.is_empty());
    }

    #[test]
    fn file_values_override_defaults() {
        let settings = Settings::from_file(&file(&[("body_size", 100.0), ("social.notice_ratio", 6.0), ("stroke_turns", 3.0), ("initial_population", 2.0)]));
        let config = settings.sim_config();
        assert_eq!(config.body_size, 100.0);
        assert_eq!(config.social.notice_ratio, 6.0);
        assert_eq!(config.stroke_turns, 3);
        assert_eq!(config.initial_population, 2);
    }

    #[test]
    fn unusable_file_values_fall_back_to_defaults() {
        let settings = Settings::from_file(&file(&[("no_such_key", 1.0), ("walk_cycle_seconds", 9.0), ("walk_chance", 2.0), ("stroke_turns", 2.5), ("gravity", 2000.0)]));
        let config = settings.sim_config();
        let defaults = SimConfig::default();
        assert_eq!(config.walk_cycle_seconds, defaults.walk_cycle_seconds);
        assert_eq!(config.walk_chance, defaults.walk_chance);
        assert_eq!(config.stroke_turns, defaults.stroke_turns);
        assert_eq!(config.gravity, 2000.0);
        assert_eq!(settings.to_file().sim.keys().collect::<Vec<_>>(), vec!["gravity"]);
    }

    #[test]
    fn file_pairs_are_checked_after_every_value_is_in() {
        // 키 순서로는 hop_min_ratio가 먼저 들어가 기본 hop_trigger_ratio(2.5)보다 커지지만, 둘을 다 넣으면 맞는다.
        let settings = Settings::from_file(&file(&[("social.hop_min_ratio", 3.0), ("social.hop_trigger_ratio", 4.0)]));
        assert_eq!(settings.sim_config().social.hop_min_ratio, 3.0);
        assert_eq!(settings.sim_config().social.hop_trigger_ratio, 4.0);
    }

    #[test]
    fn mismatched_file_pair_drops_both_values() {
        let settings = Settings::from_file(&file(&[("walk_time.min", 10.0), ("walk_time.max", 5.0), ("gravity", 2000.0)]));
        let config = settings.sim_config();
        let defaults = SimConfig::default();
        assert_eq!(config.walk_time.min, defaults.walk_time.min);
        assert_eq!(config.walk_time.max, defaults.walk_time.max);
        assert_eq!(config.gravity, 2000.0);
    }

    #[test]
    fn set_keeps_only_values_that_differ_from_defaults() {
        let mut settings = Settings::default();
        settings.set("social.play_chance", 0.5).unwrap();
        assert_eq!(settings.to_file().sim.get("social.play_chance"), Some(&0.5));
        // 설정 창은 백분율을 100으로 나눠 보낸다. 기본값으로 돌아오면 파일에서 빠진다.
        settings.set("social.play_chance", 30.0 / 100.0).unwrap();
        assert!(settings.to_file().sim.is_empty());
    }

    #[test]
    fn set_rejects_values_it_cannot_use() {
        let mut settings = Settings::default();
        assert_eq!(settings.set("nope", 1.0), Err(SettingsError::UnknownKey("nope".into())));
        assert!(matches!(settings.set("land_seconds", 1.0), Err(SettingsError::Locked(_))));
        assert!(matches!(settings.set("gravity", f64::NAN), Err(SettingsError::NotFinite(_))));
        assert!(matches!(settings.set("walk_chance", 1.5), Err(SettingsError::OutOfRange { .. })));
        assert!(matches!(settings.set("stroke_turns", 2.5), Err(SettingsError::NotInteger(_))));
        assert!(matches!(settings.set("walk_time.min", 10.0), Err(SettingsError::Order { .. })));
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn range_error_shows_percent_for_chances() {
        let mut settings = Settings::default();
        let error = settings.set("walk_chance", 1.5).unwrap_err();
        assert_eq!(error.to_string(), "'걷기 확률' 값은 0~100% 사이여야 한다.");
    }

    #[test]
    fn reset_returns_values_to_defaults_unless_a_pair_breaks() {
        let mut settings = Settings::default();
        settings.set("walk_time.max", 20.0).unwrap();
        settings.set("walk_time.min", 10.0).unwrap();
        settings.set("gravity", 2000.0).unwrap();
        // 최대만 되돌리면 기본 최대(6초)가 최소(10초)보다 작아진다.
        assert!(matches!(settings.reset(&["walk_time.max".into()]), Err(SettingsError::Order { .. })));
        assert_eq!(settings.sim_config().walk_time.max, 20.0);
        settings.reset(&["walk_time.min".into(), "walk_time.max".into()]).unwrap();
        assert_eq!(settings.to_file().sim.keys().collect::<Vec<_>>(), vec!["gravity"]);
        assert!(matches!(settings.reset(&["nope".into()]), Err(SettingsError::UnknownKey(_))));
    }

    #[test]
    fn groups_show_current_and_default_values() {
        let mut settings = Settings::default();
        settings.set("body_size", 100.0).unwrap();
        let groups = settings.groups();
        assert_eq!(groups.len(), GROUP_ORDER.len());
        let body = groups.iter().flat_map(|group| &group.fields).find(|field| field.key == "body_size").unwrap();
        assert_eq!(body.value, 100.0);
        assert_eq!(body.default_value, SimConfig::default().body_size);
        assert_eq!(groups.iter().map(|group| group.fields.len()).sum::<usize>(), sim_fields::fields().len());
    }

    #[test]
    fn file_text_round_trips() {
        let original = file(&[("body_size", 100.0), ("social.play_time.max", 12.5)]);
        let text = to_text(&original);
        assert!(text.contains("\n    \"sim\": {\n        \"body_size\": 100.0,"), "{}", text);
        assert_eq!(parse(&text).unwrap(), original);
    }

    #[test]
    fn missing_fields_in_file_read_as_empty() {
        assert_eq!(parse("{}").unwrap(), SettingsFile::default());
    }
}
