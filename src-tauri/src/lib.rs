mod capture;
mod config;
mod focus;
mod hotkeys;

use capture::{capture_active_window, capture_fullscreen, CaptureResult};
use config::Config;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub config: Mutex<Config>,
    pub last_message: Mutex<String>,
}

#[derive(serde::Serialize)]
struct SettingsDto {
    save_dir: PathBuf,
    last_message: String,
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Arc<AppState>>) -> SettingsDto {
    SettingsDto {
        save_dir: state.config.lock().save_dir.clone(),
        last_message: state.last_message.lock().clone(),
    }
}

#[tauri::command]
fn set_save_dir(
    path: String,
    state: tauri::State<'_, Arc<AppState>>,
    app: AppHandle,
) -> Result<SettingsDto, String> {
    let mut cfg = state.config.lock();
    cfg.save_dir = PathBuf::from(path);
    cfg.ensure_save_dir()?;
    cfg.save()?;
    let dto = SettingsDto {
        save_dir: cfg.save_dir.clone(),
        last_message: state.last_message.lock().clone(),
    };
    let _ = app.emit("settings-changed", &dto);
    Ok(dto)
}

#[tauri::command]
fn pick_save_dir(app: AppHandle, state: tauri::State<'_, Arc<AppState>>) -> Result<SettingsDto, String> {
    let current = state.config.lock().save_dir.clone();
    let picked = app
        .dialog()
        .file()
        .set_directory(current)
        .set_title("Каталог для скриншотов")
        .blocking_pick_folder();

    match picked {
        Some(folder) => {
            let path = folder
                .into_path()
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned();
            set_save_dir(path, state, app)
        }
        None => Ok(SettingsDto {
            save_dir: state.config.lock().save_dir.clone(),
            last_message: state.last_message.lock().clone(),
        }),
    }
}

#[tauri::command]
fn open_save_dir(state: tauri::State<'_, Arc<AppState>>, app: AppHandle) -> Result<(), String> {
    let dir = state.config.lock().save_dir.clone();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn capture_screen_cmd(
    state: tauri::State<'_, Arc<AppState>>,
    app: AppHandle,
) -> Result<CaptureResult, String> {
    let config = state.config.lock().clone();
    // Вне UI-потока: захват своего WebView иначе может зависнуть.
    let result = std::thread::spawn(move || capture_fullscreen(&config))
        .join()
        .map_err(|_| "Поток захвата завершился с ошибкой".to_string())??;
    *state.last_message.lock() = format!("Сохранено: {}", result.path.display());
    let _ = app.emit("capture-saved", &result);
    Ok(result)
}

#[tauri::command]
fn capture_window_cmd(
    state: tauri::State<'_, Arc<AppState>>,
    app: AppHandle,
) -> Result<CaptureResult, String> {
    let config = state.config.lock().clone();
    let result = std::thread::spawn(move || capture_active_window(&config))
        .join()
        .map_err(|_| "Поток захвата завершился с ошибкой".to_string())??;
    *state.last_message.lock() = format!("Сохранено: {}", result.path.display());
    let _ = app.emit("capture-saved", &result);
    Ok(result)
}

fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_i = MenuItem::with_id(app, "show", "Настройки", true, None::<&str>)?;
    let open_i = MenuItem::with_id(app, "open", "Открыть каталог", true, None::<&str>)?;
    let full_i = MenuItem::with_id(app, "full", "Скрин экрана", true, None::<&str>)?;
    let win_i = MenuItem::with_id(app, "window", "Скрин окна", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show_i, &open_i, &full_i, &win_i, &quit_i])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default window icon");

    let _tray = TrayIconBuilder::new()
        .icon(icon)
        .menu(&menu)
        .tooltip("pshooter")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_settings(app),
            "open" => {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    let dir = state.config.lock().save_dir.clone();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = app.opener().open_path(dir.to_string_lossy(), None::<&str>);
                }
            }
            "full" => hotkeys::trigger_fullscreen(app),
            "window" => hotkeys::trigger_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_settings(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = Config::load();
    let _ = config.ensure_save_dir();

    let state = Arc::new(AppState {
        config: Mutex::new(config),
        last_message: Mutex::new(
            "Готово. PrintScreen — экран, Alt+PrintScreen — окно.".to_string(),
        ),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_save_dir,
            pick_save_dir,
            open_save_dir,
            capture_screen_cmd,
            capture_window_cmd
        ])
        .setup(|app| {
            setup_tray(app.handle())?;
            hotkeys::start_listener(app.handle().clone());
            // Показать настройки при первом запуске из dev — удобнее отладка
            #[cfg(debug_assertions)]
            show_settings(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running pshooter");
}
