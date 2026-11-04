//! 설정 파일을 읽고 쓴다.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 앱 설정 폴더 아래의 설정 파일.
pub struct SettingsFileStore {
    path: PathBuf,
}

impl SettingsFileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 파일 내용을 읽는다. 파일이 없으면(처음 실행) None이다.
    pub fn read(&self) -> io::Result<Option<String>> {
        match fs::read_to_string(&self.path)
        {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// 파일 내용을 바꾼다. 쓰는 도중에 앱이 꺼져도 이전 내용이 남도록 임시 파일에 쓴 뒤 이름을 바꾼다.
    pub fn write(&self, text: &str) -> io::Result<()> {
        if let Some(parent) = self.path.parent()
        {
            fs::create_dir_all(parent)?;
        }
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> SettingsFileStore {
        let directory = std::env::temp_dir().join(format!("pawse-settings-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&directory);
        SettingsFileStore::new(directory.join("nested").join("settings.json"))
    }

    #[test]
    fn missing_file_reads_as_none() {
        assert_eq!(store("missing").read().unwrap(), None);
    }

    #[test]
    fn write_creates_folders_and_replaces_the_content() {
        let store = store("write");
        store.write("first").unwrap();
        store.write("second").unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some("second"));
        let mut temporary = store.path().as_os_str().to_owned();
        temporary.push(".tmp");
        assert!(!PathBuf::from(temporary).exists());
        let _ = fs::remove_dir_all(store.path().parent().unwrap().parent().unwrap());
    }
}
