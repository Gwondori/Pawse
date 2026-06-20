pub(crate) mod logger;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LOG_WINDOW_LABEL: &str = "log-viewer";

#[tauri::command]
fn test_rust_log() {
    log::debug!("Rust debug 테스트");
    log::info!("Rust info 테스트");
    log::warn!("Rust warn 테스트");
    log::error!("Rust error 테스트");
}

#[tauri::command]
fn toggle_log_window(app: AppHandle) {
    // Window operations (especially WebView2 creation) must run on the main
    // thread on Windows to avoid a deadlock in create_controller.
    // See: https://github.com/tauri-apps/wry/issues/583
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        match handle.get_webview_window(LOG_WINDOW_LABEL) {
            Some(window) => {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            None => {
                if let Err(e) = WebviewWindowBuilder::new(
                    &handle,
                    LOG_WINDOW_LABEL,
                    WebviewUrl::App("/log-viewer".into()),
                )
                .title("Log Viewer")
                .inner_size(900.0, 550.0)
                .build()
                {
                    log::error!("Failed to create log window: {}", e);
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            logger::init(app.handle().clone());

            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&log_dir)?;
            let log_file = log_dir.join(format!("{}.log", app.package_info().name));
            logger::setup(log_file)?;

            log::info!("Application started");
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            toggle_log_window,
            test_rust_log,
            logger::relay_log,
            logger::get_log_buffer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
