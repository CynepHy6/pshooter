use std::path::Path;

/// Имя приложения в фокусе (stem процесса, например `chrome`).
pub fn foreground_app_name() -> Option<String> {
    #[cfg(windows)]
    {
        windows_foreground_app_name()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn foreground_hwnd() -> Option<u32> {
    #[cfg(windows)]
    {
        windows_foreground_hwnd()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn foreground_pid() -> Option<u32> {
    #[cfg(windows)]
    {
        windows_foreground_pid()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// (x, y, width, height) экрана в физических пикселях.
pub fn foreground_window_rect() -> Option<(i32, i32, u32, u32)> {
    #[cfg(windows)]
    {
        windows_foreground_window_rect()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn windows_foreground_hwnd() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || hwnd.0 as isize == 0 {
            None
        } else {
            Some(hwnd.0 as usize as u32)
        }
    }
}

#[cfg(windows)]
fn windows_foreground_pid() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || hwnd.0 as isize == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            None
        } else {
            Some(pid)
        }
    }
}

#[cfg(windows)]
fn windows_foreground_app_name() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let pid = windows_foreground_pid()?;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        if ok.is_err() || size == 0 {
            return None;
        }

        let path = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
    }
}

#[cfg(windows)]
fn windows_foreground_window_rect() -> Option<(i32, i32, u32, u32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || hwnd.0 as isize == 0 {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        if width == 0 || height == 0 {
            return None;
        }
        Some((rect.left, rect.top, width, height))
    }
}
