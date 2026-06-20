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
    if let Some(window) = app.get_webview_window(LOG_WINDOW_LABEL) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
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

            // Pre-create the log viewer window (hidden) during setup so that
            // WebView2 initialises on the main thread before the event loop
            // starts. Creating it later from an IPC command handler deadlocks
            // on Windows (wry#583).
            let log_window = WebviewWindowBuilder::new(
                app,
                LOG_WINDOW_LABEL,
                WebviewUrl::App("/log-viewer".into()),
            )
            .title("Log Viewer")
            .inner_size(900.0, 550.0)
            .visible(false)
            .build()?;

            // Intercept the close button so the window hides instead of being
            // destroyed — keeps the pre-created window alive for reuse.
            let win = log_window.clone();
            log_window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = win.hide();
                }
            });

            // Exit the process when the main window is closed. The hidden log
            // viewer window would otherwise keep the event loop alive forever.
            let handle = app.handle().clone();
            if let Some(main_window) = app.get_webview_window("main") {
                main_window.on_window_event(move |event| {
                    if let tauri::WindowEvent::Destroyed = event {
                        handle.exit(0);
                    }
                });
            }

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
