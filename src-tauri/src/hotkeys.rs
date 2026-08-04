use crate::capture::{capture_active_window, capture_fullscreen};
use crate::AppState;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();
static CAPTURE_BUSY: AtomicBool = AtomicBool::new(false);
static LAST_TRIGGER_MS: AtomicU64 = AtomicU64::new(0);

pub fn start_listener(app: AppHandle) {
    let _ = APP.set(app.clone());

    #[cfg(windows)]
    {
        std::thread::spawn(windows_hook_thread);
    }

    #[cfg(not(windows))]
    {
        std::thread::spawn(move || rdev_listener(app));
    }
}

fn should_trigger() -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let prev = LAST_TRIGGER_MS.load(Ordering::SeqCst);
    if now.saturating_sub(prev) < 400 {
        return false;
    }
    LAST_TRIGGER_MS.store(now, Ordering::SeqCst);
    true
}

fn queue_capture(window_mode: bool) {
    if !should_trigger() {
        return;
    }
    if CAPTURE_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(app) = APP.get().cloned() else {
        CAPTURE_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    std::thread::spawn(move || {
        handle_capture(&app, window_mode);
        CAPTURE_BUSY.store(false, Ordering::SeqCst);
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

#[cfg(windows)]
fn windows_hook_thread() {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_SNAPSHOT};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, SetWindowsHookExW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
        WH_KEYBOARD_LL, WM_KEYUP, WM_SYSKEYUP,
    };

    unsafe extern "system" fn hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code as u32 == HC_ACTION {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if info.vkCode == VK_SNAPSHOT.0 as u32 {
                let kind = wparam.0 as u32;
                // PrintScreen на Windows часто приходит только как KEYUP / SYSKEYUP.
                if kind == WM_KEYUP || kind == WM_SYSKEYUP {
                    let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                    queue_capture(alt);
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe {
        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), None, 0) {
            Ok(h) => h,
            Err(err) => {
                eprintln!("pshooter: SetWindowsHookExW failed: {err}");
                return;
            }
        };
        let _ = hook;

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            // pump
        }
    }
}

#[cfg(not(windows))]
fn rdev_listener(app: AppHandle) {
    use rdev::{listen, Event, EventType, Key};

    let _ = APP.set(app);
    let alt_down = Arc::new(AtomicBool::new(false));
    let alt_flag = alt_down.clone();

    let callback = move |event: Event| {
        match event.event_type {
            EventType::KeyPress(Key::Alt) | EventType::KeyPress(Key::AltGr) => {
                alt_flag.store(true, Ordering::SeqCst);
            }
            EventType::KeyRelease(Key::Alt) | EventType::KeyRelease(Key::AltGr) => {
                alt_flag.store(false, Ordering::SeqCst);
            }
            // PrintScreen на части систем только как KeyRelease.
            EventType::KeyPress(Key::PrintScreen) | EventType::KeyRelease(Key::PrintScreen) => {
                queue_capture(alt_flag.load(Ordering::SeqCst));
            }
            _ => {}
        }
    };

    if let Err(err) = listen(callback) {
        eprintln!("pshooter: keyboard listener failed: {err:?}");
    }
}
