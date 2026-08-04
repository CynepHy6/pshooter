use crate::capture::{capture_active_window, capture_fullscreen};
use crate::AppState;
use rdev::{listen, Event, EventType, Key};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub fn start_listener(app: AppHandle) {
    std::thread::spawn(move || {
        let alt_down = Arc::new(AtomicBool::new(false));
        let alt_flag = alt_down.clone();
        let app_handle = app.clone();

        let callback = move |event: Event| {
            match event.event_type {
                EventType::KeyPress(Key::Alt) | EventType::KeyPress(Key::AltGr) => {
                    alt_flag.store(true, Ordering::SeqCst);
                }
                EventType::KeyRelease(Key::Alt) | EventType::KeyRelease(Key::AltGr) => {
                    alt_flag.store(false, Ordering::SeqCst);
                }
                EventType::KeyPress(Key::PrintScreen) => {
                    let window_mode = alt_flag.load(Ordering::SeqCst);
                    let app2 = app_handle.clone();
                    std::thread::spawn(move || {
                        handle_capture(&app2, window_mode);
                    });
                }
                _ => {}
            }
        };

        if let Err(err) = listen(callback) {
            eprintln!("pshooter: keyboard listener failed: {err:?}");
        }
    });
}

fn handle_capture(app: &AppHandle, window_mode: bool) {
    let state = app.state::<Arc<AppState>>();
    let config = state.config.lock().clone();

    let result = if window_mode {
        capture_active_window(&config)
    } else {
        capture_fullscreen(&config)
    };

    match result {
        Ok(capture) => {
            let msg = format!("Сохранено: {}", capture.path.display());
            *state.last_message.lock() = msg.clone();
            let _ = app.emit("capture-saved", &capture);
            let _ = app.emit("status", msg);
        }
        Err(err) => {
            let msg = format!("Ошибка: {err}");
            *state.last_message.lock() = msg.clone();
            let _ = app.emit("status", msg);
        }
    }
}

pub fn trigger_fullscreen(app: &AppHandle) {
    handle_capture(app, false);
}

pub fn trigger_window(app: &AppHandle) {
    handle_capture(app, true);
}
