//! 설정 파일 형식과 설정 창에 보내는 값.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 설정 파일 형식의 버전. 형식이 바뀌면 올리고, 읽을 때 이전 형식을 옮긴다.
pub const SETTINGS_VERSION: u32 = 1;

/// 설정 파일 내용. 시뮬레이션 수치는 기본값과 다른 것만 키("social.notice_ratio" 등)별로 저장한다.
/// 기본값만 저장하지 않으므로 코드의 기본값을 바꾸면 사용자가 고치지 않은 값에는 그대로 반영된다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub sim: BTreeMap<String, f64>,
}

/// 수치 묶음. 설정 창에서 Start는 기본 탭에, 나머지는 고급 탭에 묶음별로 보인다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldGroup {
    Start,
    Body,
    Move,
    Rest,
    Jump,
    Mouse,
    Social,
}

/// 수치의 단위. Percent는 0~1 값을 설정 창에서 백분율로 보여 준다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldUnit {
    Percent,
    Seconds,
    /// 분. 값은 초로 저장하고 설정 창에서 분으로 보여 준다.
    Minutes,
    Points,
    /// 몸 가로폭 대비 비율.
    BodyRatio,
    /// point/초.
    Speed,
    /// point/초².
    Acceleration,
    /// 횟수.
    Times,
    /// 마리 수.
    Pets,
}

/// 설정 창에 보여 줄 수치 하나.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldView {
    pub key: String,
    pub label: String,
    pub description: String,
    pub unit: FieldUnit,
    pub value: f64,
    pub default_value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub integer: bool,
    /// 그림 길이에 맞춘 값이라 고칠 수 없다.
    pub locked: bool,
}

/// 설정 창에 보여 줄 수치 묶음.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupView {
    pub id: FieldGroup,
    pub label: String,
    pub fields: Vec<FieldView>,
}

/// 로그인할 때 자동 실행 상태.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartView {
    pub enabled: bool,
    /// 상태를 읽지 못했으면 그 이유.
    pub error: Option<String>,
    /// 개발 빌드다. 자동 실행을 켜면 개발용 실행 파일이 등록된다.
    pub dev_build: bool,
}

/// 설정 창 전체 내용.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub autostart: AutostartView,
    pub groups: Vec<GroupView>,
    /// 설정 파일 위치.
    pub file_path: String,
    /// 마지막 저장이 실패했으면 그 이유. 값은 적용됐지만 다음 실행에는 남지 않는다.
    pub save_error: Option<String>,
}
