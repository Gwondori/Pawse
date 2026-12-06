pub(crate) mod logger;

#[cfg(desktop)]
mod ai;
mod core;
#[cfg(desktop)]
mod habitat;
mod pet;
#[cfg(desktop)]
mod settings;
mod utils;
mod world;

use tauri::{AppHandle, Manager};

#[cfg(desktop)]
const MAIN_WINDOW_LABEL: &str = "main";
const LOG_WINDOW_LABEL: &str = "log-viewer";

// Set once the main window is destroyed. The log viewer then closes for real
// instead of hiding.
#[cfg(desktop)]
static MAIN_WINDOW_DESTROYED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn test_rust_log() {
    log::debug!("Rust debug 테스트");
    log::info!("Rust info 테스트");
    log::warn!("Rust warn 테스트");
    log::error!("Rust error 테스트");
}

// Async on purpose: the first call creates the log viewer window, and
// building a window from a sync command deadlocks on Windows (wry#583).
#[tauri::command]
async fn toggle_log_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window(LOG_WINDOW_LABEL) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
        return;
    }
    // On mobile there is no second window, so the command does nothing.
    // The frontend can call it unconditionally.
    #[cfg(desktop)]
    if let Err(e) = open_log_window(&app) {
        log::warn!("log window open failed: {}", e);
    }
}

// Creates the log viewer window on first use. Pre-creating it (hidden) in
// setup put a second WebView2 on the startup path and kept the main window
// blank for seconds on Windows.
#[cfg(desktop)]
fn open_log_window(app: &AppHandle) -> tauri::Result<()> {
    use std::sync::atomic::Ordering;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    let log_window = WebviewWindowBuilder::new(app, LOG_WINDOW_LABEL, WebviewUrl::App("/log-viewer".into()))
        .title("Log Viewer")
        .inner_size(900.0, 550.0)
        .build()?;

    // Closing only hides the viewer while the app runs. Once the main window
    // is gone, let it close naturally so WebView2 cleans up (avoids
    // Chrome_WidgetWin unregister error on Windows).
    let win = log_window.clone();
    log_window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            if !MAIN_WINDOW_DESTROYED.load(Ordering::Relaxed) {
                api.prevent_close();
                let _ = win.hide();
            }
        }
    });
    Ok(())
}

// Ties the log viewer's lifetime to the main window: when the main window is
// destroyed, signal shutdown and close the log viewer (if it was opened)
// normally. The event loop then exits once both windows are destroyed,
// without needing an explicit exit() call.
#[cfg(desktop)]
fn close_log_window_with_main(app: &tauri::App) {
    use std::sync::atomic::Ordering;

    let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    let handle = app.handle().clone();
    main_window.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            MAIN_WINDOW_DESTROYED.store(true, Ordering::Relaxed);
            if let Some(log_window) = handle.get_webview_window(LOG_WINDOW_LABEL) {
                let _ = log_window.close();
            }
        }
    });
}

// 트레이 메뉴에서 로그 뷰어를 연다. 창 생성은 동기 컨텍스트에서 막힐 수 있으므로 비동기로 넘긴다.
#[cfg(desktop)]
fn request_log_window(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(toggle_log_window(handle));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // 실행(개발 중 재시작 포함)할 때 사용자가 쓰고 있던 앱의 포커스를 가져오지 않는다.
    // 오버레이와 트레이만 있는 앱이라 활성화될 필요가 없다. 로그 뷰어를 열 때는 그 창이 직접 포커스를 가져간다.
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    // Desktop: save dialog for the log viewer's export (logger::export_logs).
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    // 설정 창의 로그인할 때 자동 실행(settings::adapter::autostart). macOS는 LaunchAgent로 등록한다.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_autostart::Builder::new().build());
    builder
        .setup(|app| {
            logger::init(app.handle().clone());

            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&log_dir)?;
            let log_file = log_dir.join(format!("{}.log", app.package_info().name));
            logger::setup(log_file)?;

            #[cfg(desktop)]
            close_log_window_with_main(app);

            // 창 없이 트레이로만 동작하므로 Dock 아이콘을 숨긴다.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            #[cfg(desktop)]
            {
                let config = settings::load(app.handle())?;
                let actions = habitat::controller::tray::TrayActions { open_settings: settings::controller::window::request, open_log_viewer: request_log_window };
                let ai_state = ai::start(app.handle())?;
                let talk = Box::new(ai::controller::talk::ChatTalk::new(app.handle(), ai_state.clone()));
                habitat::start(app.handle(), config, actions, talk)?;
                // 모니터를 찾지 못해 서식지가 시작되지 않았으면 지휘할 펫도 없다.
                if let Some(habitat_state) = app.try_state::<std::sync::Arc<habitat::HabitatState>>()
                {
                    ai::controller::director::start(ai_state, habitat_state.inner().clone());
                }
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
            logger::export_logs,
            habitat::controller::commands::subscribe_snapshot,
            habitat::controller::pet_menu::open_pet_menu,
            settings::controller::commands::get_settings,
            settings::controller::commands::update_setting,
            settings::controller::commands::reset_settings,
            settings::controller::commands::set_autostart,
            settings::controller::family::get_family,
            settings::controller::family::get_pet_name,
            settings::controller::family::name_pet,
            settings::controller::family::rename_family,
            settings::controller::family::forget_family,
            ai::controller::commands::get_ai_settings,
            ai::controller::commands::set_ai_key,
            ai::controller::commands::clear_ai_key,
            ai::controller::commands::refresh_ai_models,
            ai::controller::commands::set_ai_model,
            ai::controller::commands::set_ai_prompt,
            ai::controller::commands::set_ai_direction,
            ai::controller::commands::clear_ai_memory,
            ai::controller::commands::get_chat,
            ai::controller::commands::send_chat,
            ai::controller::window::set_chat_expanded,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
