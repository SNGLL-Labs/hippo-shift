use std::io::Cursor;

use base64::{Engine, engine::general_purpose::STANDARD};
use forge_core::ids::new_id;
use forge_storage::models::ChatAttachmentRow;
use image::ImageFormat;
use serde::Serialize;
use tauri::State;

use crate::{commands::helpers::fail, state::AppState};

const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_PREVIEW_WIDTH: u32 = 1920;

#[derive(Debug, Serialize)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Debug, Serialize)]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub app_name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
pub struct ScreenshotCapture {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
}

#[tauri::command]
pub async fn screenshot_monitors() -> Result<Vec<MonitorInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let monitors = xcap::Monitor::all().map_err(|error| error.to_string())?;
        Ok(monitors
            .iter()
            .filter_map(|monitor| {
                Some(MonitorInfo {
                    id: monitor.id().ok()?,
                    name: monitor
                        .friendly_name()
                        .or_else(|_| monitor.name())
                        .unwrap_or_else(|_| "Monitor".into()),
                    width: monitor.width().ok()?,
                    height: monitor.height().ok()?,
                    primary: monitor.is_primary().unwrap_or(false),
                })
            })
            .collect())
    })
    .await
    .map_err(fail)?
}

#[tauri::command]
pub async fn screenshot_windows() -> Result<Vec<WindowInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let windows = xcap::Window::all().map_err(|error| error.to_string())?;
        Ok(windows
            .iter()
            .filter_map(|window| {
                if window.is_minimized().unwrap_or(false) {
                    return None;
                }
                let title = window.title().ok()?;
                if title.trim().is_empty() {
                    return None;
                }
                Some(WindowInfo {
                    id: window.id().ok()?,
                    title,
                    app_name: window.app_name().unwrap_or_default(),
                    width: window.width().ok()?,
                    height: window.height().ok()?,
                })
            })
            .take(80)
            .collect())
    })
    .await
    .map_err(fail)?
}

#[tauri::command]
pub async fn screenshot_capture(
    kind: String,
    target_id: Option<u32>,
) -> Result<ScreenshotCapture, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let image = match kind.as_str() {
            "window" => {
                let id = target_id.ok_or_else(|| "choose a window".to_string())?;
                let windows = xcap::Window::all().map_err(|error| error.to_string())?;
                let window = windows
                    .iter()
                    .find(|window| window.id().ok() == Some(id))
                    .ok_or_else(|| "window is no longer available".to_string())?;
                window.capture_image().map_err(|error| error.to_string())?
            }
            "monitor" | "full" => {
                let monitors = xcap::Monitor::all().map_err(|error| error.to_string())?;
                let monitor = target_id
                    .and_then(|id| monitors.iter().find(|m| m.id().ok() == Some(id)))
                    .or_else(|| monitors.iter().find(|m| m.is_primary().unwrap_or(false)))
                    .or_else(|| monitors.first())
                    .ok_or_else(|| "no monitor is available".to_string())?;
                monitor.capture_image().map_err(|error| error.to_string())?
            }
            other => return Err(format!("unknown capture kind: {other}")),
        };
        let (source_width, source_height) = image.dimensions();
        let image = if source_width > MAX_PREVIEW_WIDTH {
            let height = (source_height as f64 * MAX_PREVIEW_WIDTH as f64 / source_width as f64)
                .round()
                .max(1.0) as u32;
            image::imageops::resize(
                &image,
                MAX_PREVIEW_WIDTH,
                height,
                image::imageops::FilterType::Lanczos3,
            )
        } else {
            image
        };
        let (width, height) = image.dimensions();
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        Ok(ScreenshotCapture {
            data_url: format!("data:image/png;base64,{}", STANDARD.encode(png)),
            width,
            height,
            source_width,
            source_height,
        })
    })
    .await
    .map_err(fail)?
}

#[tauri::command]
pub async fn chat_attachment_save(
    state: State<'_, AppState>,
    conversation_id: String,
    data_url: String,
    annotations_json: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
) -> Result<ChatAttachmentRow, String> {
    state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let (meta, payload) = data_url
        .split_once(',')
        .ok_or_else(|| "invalid image data".to_string())?;
    if !meta.starts_with("data:image/png;base64") {
        return Err("only PNG screenshots can be attached".into());
    }
    let bytes = STANDARD
        .decode(payload)
        .map_err(|error| format!("invalid PNG data: {error}"))?;
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(format!(
            "the screenshot is larger than {} MiB",
            MAX_ATTACHMENT_BYTES / 1024 / 1024
        ));
    }
    let folder = state
        .paths
        .data_dir
        .join("chat-attachments")
        .join(&conversation_id);
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let file = folder.join(format!("{}-{}.png", new_id(), unix_millis()));
    forge_platform::fsx::atomic_write(&file, &bytes).map_err(fail)?;
    let sha = forge_platform::fsx::sha256_bytes(&bytes);
    state
        .db
        .chat_attachment_create(
            &conversation_id,
            None,
            "screenshot",
            &file.to_string_lossy(),
            Some(&sha),
            width,
            height,
            annotations_json.as_deref(),
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn chat_attachment_data(
    state: State<'_, AppState>,
    attachment_id: String,
) -> Result<String, String> {
    let attachment = state
        .db
        .chat_attachment_get(&attachment_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "attachment not found".to_string())?;
    let bytes = std::fs::read(&attachment.path).map_err(fail)?;
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err("the attachment is too large to preview".into());
    }
    Ok(format!(
        "data:{};base64,{}",
        mime_for_path(std::path::Path::new(&attachment.path)),
        STANDARD.encode(bytes)
    ))
}

#[tauri::command]
pub async fn chat_attachment_import(
    state: State<'_, AppState>,
    conversation_id: String,
    filename: String,
    data_url: String,
) -> Result<ChatAttachmentRow, String> {
    state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let (meta, payload) = data_url
        .split_once(',')
        .ok_or_else(|| "invalid file data".to_string())?;
    let mime = meta
        .strip_prefix("data:")
        .and_then(|value| value.strip_suffix(";base64"))
        .ok_or_else(|| "only base64 data URLs can be attached".to_string())?;
    let extension = safe_extension(&filename, mime)?;
    let kind = if mime.starts_with("image/") {
        "image"
    } else {
        "document"
    };
    let bytes = STANDARD
        .decode(payload)
        .map_err(|error| format!("invalid file data: {error}"))?;
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(format!(
            "the file is larger than {} MiB",
            MAX_ATTACHMENT_BYTES / 1024 / 1024
        ));
    }
    let (width, height) = if kind == "image" {
        image::load_from_memory(&bytes)
            .map(|image| {
                (
                    Some(i64::from(image.width())),
                    Some(i64::from(image.height())),
                )
            })
            .unwrap_or((None, None))
    } else {
        (None, None)
    };
    let folder = state
        .paths
        .data_dir
        .join("chat-attachments")
        .join(&conversation_id);
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let file = folder.join(format!(
        "{}-{}-{}.{}",
        new_id(),
        unix_millis(),
        safe_stem(&filename),
        extension
    ));
    forge_platform::fsx::atomic_write(&file, &bytes).map_err(fail)?;
    let sha = forge_platform::fsx::sha256_bytes(&bytes);
    state
        .db
        .chat_attachment_create(
            &conversation_id,
            None,
            kind,
            &file.to_string_lossy(),
            Some(&sha),
            width,
            height,
            None,
        )
        .await
        .map_err(fail)
}

fn safe_stem(filename: &str) -> String {
    let stem = std::path::Path::new(filename)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let cleaned: String = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | ' ') {
                character
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "file".to_string()
    } else {
        cleaned
    }
}

fn safe_extension(filename: &str, mime: &str) -> Result<&'static str, String> {
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let allowed = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/markdown" => "md",
        "text/csv" => "csv",
        "application/json" => "json",
        "application/zip" => "zip",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/octet-stream" => match extension.as_str() {
            "doc" => "doc",
            "xls" => "xls",
            "ppt" => "ppt",
            "log" => "log",
            "yaml" | "yml" => "yaml",
            "txt" => "txt",
            "md" => "md",
            "csv" => "csv",
            "json" => "json",
            "zip" => "zip",
            _ => return Err("unsupported document type".into()),
        },
        _ => return Err(format!("unsupported attachment type: {mime}")),
    };
    Ok(allowed)
}

fn mime_for_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        _ => "application/octet-stream",
    }
}

fn unix_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or_default()
}
