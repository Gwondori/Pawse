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
    fern::Dispatch::new()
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
        }))
        .apply()?;
    Ok(())
}

#[tauri::command]
pub fn get_log_buffer() -> Vec<LogEntry> {
    LOG_BUFFER.lock().map(|b| b.clone()).unwrap_or_default()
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
