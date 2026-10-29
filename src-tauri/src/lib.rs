pub(crate) mod logger;

use tauri::{AppHandle, Manager};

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
    // On mobile there is no second window, so this resolves to None and the
    // command does nothing. The frontend can call it unconditionally.
    if let Some(window) = app.get_webview_window(LOG_WINDOW_LABEL) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

// Sets up the log viewer window and ties its lifetime to the main window.
// Desktop only: Android and iOS run a single webview, so there is no second
// window to create there.
#[cfg(desktop)]
fn setup_log_window(app: &tauri::App) -> tauri::Result<()> {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use tauri::{WebviewUrl, WebviewWindowBuilder};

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

    // Shared flag: when the main window is closing, let the log viewer
    // close naturally so WebView2 can clean up (avoids Chrome_WidgetWin
    // unregister error on Windows).
    let shutting_down = Arc::new(AtomicBool::new(false));

    let win = log_window.clone();
    let shutting_down_ref = shutting_down.clone();
    log_window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            if shutting_down_ref.load(Ordering::Relaxed) {
                // App is exiting — allow natural close so WebView2 cleans up.
            } else {
                api.prevent_close();
                let _ = win.hide();
            }
        }
    });

    // When the main window is destroyed, signal shutdown and close the
    // log viewer normally. The event loop then exits once both windows
    // are destroyed, without needing an explicit exit() call.
    let log_win = log_window.clone();
    if let Some(main_window) = app.get_webview_window("main") {
        main_window.on_window_event(move |event| {
            if let tauri::WindowEvent::Destroyed = event {
                shutting_down.store(true, Ordering::Relaxed);
                let _ = log_win.close();
            }
        });
    }

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Desktop: save dialog for the log viewer's export (logger::export_logs).
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        .setup(|app| {
            logger::init(app.handle().clone());

            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&log_dir)?;
            let log_file = log_dir.join(format!("{}.log", app.package_info().name));
            logger::setup(log_file)?;

            #[cfg(desktop)]
            setup_log_window(app)?;

            log::info!("Application started");
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            toggle_log_window,
            test_rust_log,
            logger::relay_log,
            logger::get_log_buffer,
            logger::export_logs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
