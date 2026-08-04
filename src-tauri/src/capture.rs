use crate::config::{sanitize_dir_name, timestamp_filename, unique_png_path, Config};
use crate::focus::{foreground_app_name, foreground_hwnd};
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

    let image = capture_focused_window_image()
        .or_else(|_| capture_primary_monitor())
        .map_err(|e| format!("Не удалось снять окно: {e}"))?;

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
    let windows = Window::all().map_err(|e| e.to_string())?;
    let hwnd = foreground_hwnd();

    let focused = if let Some(id) = hwnd {
        windows.iter().find(|w| w.id() == id)
    } else {
        None
    };

    let focused = focused
        .or_else(|| windows.iter().find(|w| !w.is_minimized()))
        .ok_or_else(|| "Активное окно не найдено".to_string())?;

    focused.capture_image().map_err(|e| e.to_string())
}
