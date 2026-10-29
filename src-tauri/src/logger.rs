use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

use tauri::{AppHandle, Emitter};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static LOG_BUFFER: Mutex<Vec<LogEntry>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(0);
// The log file fern writes to. The log viewer can export a copy of it.
static LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

const BUFFER_LIMIT: usize = 10_000;

pub(crate) fn init(handle: AppHandle) {
    let _ = APP_HANDLE.set(handle);
}

#[derive(serde::Serialize, Clone)]
pub struct LogEntry {
    pub id: u64,
    pub level: String,
    pub message: String,
    pub timestamp: String,
    pub source: String,
}

// Sets fern as the global logger. Must be called after init().
pub(crate) fn setup(log_file: PathBuf) -> Result<(), fern::InitError> {
    let _ = LOG_FILE.set(log_file.clone());
    let dispatch = fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{} {:<5} {}] {}",
                chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ"),
                record.level(),
                record.target(),
                message
            ))
        })
        .level(log::LevelFilter::Warn)
        .level_for("tauri_mantine_template_lib", log::LevelFilter::Debug)
        .level_for("frontend", log::LevelFilter::Debug)
        .chain(std::io::stdout())
        .chain(fern::log_file(log_file)?)
        .chain(fern::Output::call(|record| {
            // Targets with "::" are Rust module paths; others are custom source strings.
            let source = if record.target().contains("::") {
                "rust"
            } else {
                record.target()
            };
            let entry = LogEntry {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                level: record.level().to_string().to_lowercase(),
                message: record.args().to_string(),
                timestamp: chrono::Utc::now().to_rfc3339(),
                source: source.to_string(),
            };

            if let Ok(mut buf) = LOG_BUFFER.lock() {
                if buf.len() >= BUFFER_LIMIT {
                    buf.drain(0..BUFFER_LIMIT / 10); // drop oldest 10 %
                }
                buf.push(entry.clone());
            }

            if let Some(handle) = APP_HANDLE.get().cloned() {
                tauri::async_runtime::spawn(async move {
                    let _ = handle.emit("log-entry", entry);
                });
            }
        }));

    // Native platform log sinks. Plain stdout is not reliably captured on device
    // (Console.app needs os_log; adb logcat needs liblog), so forward each record
    // to the OS log tools as well. Desktop keeps just the chains above.
    #[cfg(any(target_os = "ios", target_os = "android"))]
    let dispatch = dispatch.chain(fern::Output::call(native_sink));

    dispatch.apply()?;
    Ok(())
}

// iOS: forward to the unified log (os_log) so Console.app / Xcode show the entry.
#[cfg(target_os = "ios")]
fn native_sink(record: &log::Record) {
    use oslog::OsLog;

    static OS_LOG: OnceLock<OsLog> = OnceLock::new();
    let os_log = OS_LOG.get_or_init(|| OsLog::new(env!("CARGO_PKG_NAME"), "app"));
    let message = format!("[{}] {}", record.target(), record.args());

    // os_log suppresses Info/Debug from the live stream by default, so app Info
    // logs map up to Default to stay visible in Console.app without extra toggles.

    match record.level() {
        log::Level::Error => os_log.with_level(oslog::Level::Error, &message),
        log::Level::Warn => os_log.with_level(oslog::Level::Default, &message),
        log::Level::Info => os_log.with_level(oslog::Level::Default, &message),
        log::Level::Debug | log::Level::Trace => os_log.with_level(oslog::Level::Debug, &message),
    }
}

// Android: forward to logcat via liblog so `adb logcat` shows the entry.
#[cfg(target_os = "android")]
fn native_sink(record: &log::Record) {
    use std::ffi::CString;
    use std::os::raw::c_char;

    extern "C" {
        fn __android_log_write(prio: i32, tag: *const c_char, text: *const c_char) -> i32;
    }

    // liblog priorities: 2=VERBOSE 3=DEBUG 4=INFO 5=WARN 6=ERROR
    let prio = match record.level() {
        log::Level::Error => 6,
        log::Level::Warn => 5,
        log::Level::Info => 4,
        log::Level::Debug => 3,
        log::Level::Trace => 2,
    };
    let tag = CString::new(record.target()).unwrap_or_else(|_| CString::new("app").unwrap());
    let text = CString::new(record.args().to_string())
        .unwrap_or_else(|_| CString::new("<log message contained NUL>").unwrap());

    // Safety: liblog copies the strings during the call; the pointers stay valid.
    unsafe {
        __android_log_write(prio, tag.as_ptr(), text.as_ptr());
    }
}

#[tauri::command]
pub fn get_log_buffer() -> Vec<LogEntry> {
    LOG_BUFFER.lock().map(|b| b.clone()).unwrap_or_default()
}

// What the log viewer exports.
#[derive(serde::Deserialize, Debug, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum ExportScope {
    // The lines the viewer currently shows (level filter and search applied),
    // formatted by the viewer and passed in `lines`.
    Visible,
    // A copy of the whole log file, including earlier runs.
    File,
}

impl ExportScope {
    fn file_tag(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::File => "full",
        }
    }
}

// Exports logs from the log viewer. The save dialog opens here, so the webview
// never hands over a file path to write. Returns the saved path, or None when
// the dialog was cancelled. Desktop only: phones have no log viewer window.
#[tauri::command]
pub async fn export_logs(window: tauri::WebviewWindow, scope: ExportScope, lines: Vec<String>) -> Result<Option<String>, String> {
    #[cfg(desktop)]
    {
        tauri::async_runtime::spawn_blocking(move || save_export(&window, scope, &lines))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(mobile)]
    {
        let _ = (window, scope, lines);
        Err("log export is only available on desktop".into())
    }
}

#[cfg(desktop)]
fn save_export(window: &tauri::WebviewWindow, scope: ExportScope, lines: &[String]) -> Result<Option<String>, String> {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;

    let name = format!(
        "{}-{}-{}.log",
        window.app_handle().package_info().name,
        scope.file_tag(),
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let Some(picked) = window
        .dialog()
        .file()
        .set_parent(window)
        .set_file_name(name)
        .add_filter("Log", &["log", "txt"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    match scope {
        ExportScope::Visible => {
            let mut text = lines.join("\n");
            text.push('\n');
            std::fs::write(&path, text)
        }
        ExportScope::File => {
            let source = LOG_FILE.get().ok_or("log file is not set up")?;
            std::fs::copy(source, &path).map(|_| ())
        }
    }
    .map_err(|e| e.to_string())?;
    log::info!("logs exported ({:?}, {} lines given): {}", scope, lines.len(), path.display());
    Ok(Some(path.display().to_string()))
}

// Convenience aliases — identical to log::* but discoverable as a set.
#[macro_export]
macro_rules! log_debug { ($($arg:tt)*) => { log::debug!($($arg)*) }; }
#[macro_export]
macro_rules! log_info  { ($($arg:tt)*) => { log::info!($($arg)*)  }; }
#[macro_export]
macro_rules! log_warn  { ($($arg:tt)*) => { log::warn!($($arg)*)  }; }
#[macro_export]
macro_rules! log_error { ($($arg:tt)*) => { log::error!($($arg)*) }; }

// Receives log entries from the frontend, writes them through the same pipeline.
#[tauri::command]
pub fn relay_log(level: String, message: String, source: String) {
    let lvl = match level.as_str() {
        "debug" => log::Level::Debug,
        "warn" => log::Level::Warn,
        "error" => log::Level::Error,
        _ => log::Level::Info,
    };
    // Use source as the log target so the fern chain picks it up as-is.
    log::log!(target: source.as_str(), lvl, "{}", message);
}
