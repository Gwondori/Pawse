//! 사람이 읽고 고칠 수 있는 JSON 파일 글.

use serde::Serialize;

/// 값을 들여쓰기 4칸의 JSON 글로 만든다. 끝에 줄바꿈을 붙인다.
pub fn pretty<T: Serialize>(value: &T) -> serde_json::Result<String> {
    let mut buffer = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    value.serialize(&mut serializer)?;
    // serde_json은 UTF-8만 쓴다. 버퍼를 복사하지 않고 그대로 글로 바꾼다.
    let mut text = String::from_utf8(buffer).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    struct Sample {
        name: &'static str,
        turns: Vec<u32>,
    }

    #[test]
    fn values_are_written_with_four_space_indents_and_a_final_newline() {
        let text = pretty(&Sample { name: "솜이", turns: vec![1] }).unwrap();
        assert_eq!(text, "{\n    \"name\": \"솜이\",\n    \"turns\": [\n        1\n    ]\n}\n");
    }
}
