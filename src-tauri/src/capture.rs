use crate::config::{sanitize_dir_name, timestamp_filename, unique_png_path, Config};
use crate::focus::{
    foreground_app_name, foreground_hwnd, foreground_pid, foreground_window_rect,
};
use image::RgbaImage;
use std::fs;
use std::path::PathBuf;
use xcap::{Monitor, Window};

#[derive(Debug, Clone, serde::Serialize)]
pub struct CaptureResult {
    pub path: PathBuf,
    pub mode: &'static str,
    pub app_name: Option<String>,
}

pub fn capture_fullscreen(config: &Config) -> Result<CaptureResult, String> {
    config.ensure_save_dir()?;
    let image = capture_primary_monitor()?;
    let stem = timestamp_filename();
    let path = unique_png_path(&config.save_dir, &stem);
    image.save(&path).map_err(|e| e.to_string())?;
    Ok(CaptureResult {
        path,
        mode: "fullscreen",
        app_name: None,
    })
}

pub fn capture_active_window(config: &Config) -> Result<CaptureResult, String> {
    config.ensure_save_dir()?;

    let app_name = foreground_app_name().unwrap_or_else(|| "unknown".to_string());
    let folder = sanitize_dir_name(&app_name);
    let dir = config.save_dir.join(&folder);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let image = capture_focused_window_image()?;

    let stem = timestamp_filename();
    let path = unique_png_path(&dir, &stem);
    image.save(&path).map_err(|e| e.to_string())?;

    Ok(CaptureResult {
        path,
        mode: "window",
        app_name: Some(folder),
    })
}

fn capture_primary_monitor() -> Result<RgbaImage, String> {
    let monitors = Monitor::all().map_err(|e| e.to_string())?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary())
        .or_else(|| monitors.first())
        .ok_or_else(|| "Мониторы не найдены".to_string())?;
    monitor.capture_image().map_err(|e| e.to_string())
}

fn capture_focused_window_image() -> Result<RgbaImage, String> {
    let self_pid = std::process::id();
    let is_self = foreground_pid() == Some(self_pid);

    // Свое окно / WebView2: BitBlt с экрана — без PrintWindow (он зависает).
    if is_self {
        return capture_window_region_from_screen()
            .or_else(|e| capture_primary_monitor().map_err(|_| e));
    }

    if let Some(image) = try_xcap_window_capture() {
        return Ok(image);
    }

    capture_window_region_from_screen()
        .or_else(|_| capture_primary_monitor())
        .map_err(|e| format!("Не удалось снять окно: {e}"))
}

fn try_xcap_window_capture() -> Option<RgbaImage> {
    let windows = Window::all().ok()?;
    let hwnd = foreground_hwnd();
    let pid = foreground_pid();

    let focused = hwnd
        .and_then(|id| windows.iter().find(|w| w.id() == id))
        .or_else(|| {
            pid.and_then(|pid| {
                windows
                    .iter()
                    .find(|w| !w.is_minimized() && w.process_id() == pid)
            })
        })?;

    focused.capture_image().ok()
}

fn capture_window_region_from_screen() -> Result<RgbaImage, String> {
    let (x, y, width, height) = window_rect_for_crop()?;

    #[cfg(windows)]
    {
        if let Ok(img) = bitblt_screen_region(x, y, width, height) {
            return Ok(img);
        }
    }

    #[cfg(windows)]
    {
        crop_region_from_monitors(x, y, width, height)
    }
    #[cfg(not(windows))]
    {
        crop_region_from_monitors(x, y, width, height)
    }
}

fn window_rect_for_crop() -> Result<(i32, i32, u32, u32), String> {
    if let Some(rect) = foreground_window_rect() {
        return Ok(rect);
    }

    let windows = Window::all().map_err(|e| e.to_string())?;
    let hwnd = foreground_hwnd();
    let pid = foreground_pid();

    let focused = hwnd
        .and_then(|id| windows.iter().find(|w| w.id() == id))
        .or_else(|| {
            pid.and_then(|pid| {
                windows
                    .iter()
                    .find(|w| !w.is_minimized() && w.process_id() == pid)
            })
        })
        .ok_or_else(|| "Активное окно не найдено".to_string())?;

    Ok((
        focused.x(),
        focused.y(),
        focused.width(),
        focused.height(),
    ))
}

fn crop_region_from_monitors(
    win_x: i32,
    win_y: i32,
    win_w: u32,
    win_h: u32,
) -> Result<RgbaImage, String> {
    use image::imageops;

    if win_w == 0 || win_h == 0 {
        return Err("Нулевой размер окна".to_string());
    }

    let monitors = Monitor::all().map_err(|e| e.to_string())?;
    let mut best: Option<(i64, &Monitor)> = None;

    for monitor in &monitors {
        let mx = monitor.x();
        let my = monitor.y();
        let mw = monitor.width() as i32;
        let mh = monitor.height() as i32;

        let inter_l = win_x.max(mx);
        let inter_t = win_y.max(my);
        let inter_r = (win_x + win_w as i32).min(mx + mw);
        let inter_b = (win_y + win_h as i32).min(my + mh);
        let area = (inter_r - inter_l).max(0) as i64 * (inter_b - inter_t).max(0) as i64;
        if area <= 0 {
            continue;
        }
        if best.map(|(a, _)| area > a).unwrap_or(true) {
            best = Some((area, monitor));
        }
    }

    let monitor = best
        .map(|(_, m)| m)
        .or_else(|| monitors.iter().find(|m| m.is_primary()))
        .or_else(|| monitors.first())
        .ok_or_else(|| "Мониторы не найдены".to_string())?;

    let image = monitor.capture_image().map_err(|e| e.to_string())?;
    let mx = monitor.x();
    let my = monitor.y();
    let mw = monitor.width();
    let mh = monitor.height();

    let left = (win_x - mx).max(0) as u32;
    let top = (win_y - my).max(0) as u32;
    let right = ((win_x + win_w as i32) - mx).max(0) as u32;
    let bottom = ((win_y + win_h as i32) - my).max(0) as u32;

    let left = left.min(mw.saturating_sub(1));
    let top = top.min(mh.saturating_sub(1));
    let crop_w = right.saturating_sub(left).min(mw.saturating_sub(left)).max(1);
    let crop_h = bottom.saturating_sub(top).min(mh.saturating_sub(top)).max(1);

    Ok(imageops::crop_imm(&image, left, top, crop_w, crop_h).to_image())
}

#[cfg(windows)]
fn bitblt_screen_region(x: i32, y: i32, width: u32, height: u32) -> Result<RgbaImage, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HGDIOBJ, SRCCOPY,
    };

    if width == 0 || height == 0 {
        return Err("Нулевой размер окна".to_string());
    }

    let w = width as i32;
    let h = height as i32;

    unsafe {
        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return Err("GetDC failed".to_string());
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(HWND::default(), hdc_screen);
            return Err("CreateCompatibleDC failed".to_string());
        }
        let hbmp = CreateCompatibleBitmap(hdc_screen, w, h);
        if hbmp.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(HWND::default(), hdc_screen);
            return Err("CreateCompatibleBitmap failed".to_string());
        }

        let old = SelectObject(hdc_mem, HGDIOBJ(hbmp.0));
        let ok = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY);
        if ok.is_err() {
            SelectObject(hdc_mem, old);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(HWND::default(), hdc_screen);
            return Err("BitBlt failed".to_string());
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buffer = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            hdc_mem,
            hbmp,
            0,
            height,
            Some(buffer.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);

        if lines == 0 {
            return Err("GetDIBits failed".to_string());
        }

        // BGRA -> RGBA
        for px in buffer.chunks_exact_mut(4) {
            px.swap(0, 2);
        }

        RgbaImage::from_raw(width, height, buffer)
            .ok_or_else(|| "Не удалось собрать изображение".to_string())
    }
}
