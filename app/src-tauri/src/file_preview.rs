use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::{fs, io::Read, path::Path};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub name: String,
    pub file_type: String,
    pub size: u64,
    pub kind: String,
    pub text: Option<String>,
    pub image: Option<String>,
    pub truncated: bool,
    pub message: Option<String>,
}

pub fn display_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("文件")
        .to_string()
}
fn is_text(extension: &str) -> bool {
    matches!(
        extension,
        "txt"
            | "md"
            | "markdown"
            | "json"
            | "jsonl"
            | "log"
            | "csv"
            | "tsv"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "js"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "jsx"
            | "vue"
            | "rs"
            | "go"
            | "py"
            | "java"
            | "c"
            | "cpp"
            | "h"
            | "sh"
            | "sql"
            | "ini"
            | "conf"
            | "env"
            | "svg"
            | "srt"
    )
}

pub fn read(path: &Path) -> Result<FilePreview, String> {
    let name = display_name(&path.to_string_lossy());
    let metadata = fs::metadata(path).map_err(|_| "文件已移动、删除或无法访问。")?;
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mut preview = FilePreview {
        name,
        file_type: if metadata.is_dir() {
            "文件夹".into()
        } else if extension.is_empty() {
            "文件".into()
        } else {
            extension.to_uppercase()
        },
        size: metadata.len(),
        kind: "unsupported".into(),
        text: None,
        image: None,
        truncated: false,
        message: None,
    };
    if metadata.is_dir() {
        let mut names = fs::read_dir(path)
            .map_err(|_| "无法读取文件夹。")?
            .take(101)
            .filter_map(|item| item.ok())
            .map(|item| item.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        preview.truncated = names.len() > 100;
        names.truncate(100);
        names.sort();
        preview.kind = "text".into();
        preview.text = Some(names.join("\n"));
        return Ok(preview);
    }
    if !metadata.is_file() {
        return Err("此项目无法预览。".into());
    }
    if is_text(&extension) || extension.is_empty() {
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|_| "文件无法读取。")?
            .take(256 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "文件读取失败。")?;
        preview.truncated = bytes.len() > 256 * 1024;
        bytes.truncate(256 * 1024);
        if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
            let little = bytes[0] == 0xFF;
            let words = bytes[2..]
                .chunks_exact(2)
                .map(|pair| {
                    if little {
                        u16::from_le_bytes([pair[0], pair[1]])
                    } else {
                        u16::from_be_bytes([pair[0], pair[1]])
                    }
                })
                .collect::<Vec<_>>();
            preview.text = Some(String::from_utf16_lossy(&words));
        } else if !bytes.contains(&0) {
            preview.text = Some(
                String::from_utf8_lossy(&bytes)
                    .trim_start_matches('\u{feff}')
                    .to_string(),
            );
        }
        if preview.text.is_some() {
            preview.kind = "text".into();
            return Ok(preview);
        }
    }
    let mime = match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        _ => None,
    };
    if let Some(mime) = mime {
        if metadata.len() <= 12 * 1024 * 1024 {
            let bytes = fs::read(path).map_err(|_| "图片无法读取。")?;
            preview.kind = "image".into();
            preview.image = Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)));
        } else {
            preview.message = Some("图片较大，暂不加载预览。".into());
        }
        return Ok(preview);
    }
    if matches!(
        extension.as_str(),
        "pdf"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "pages"
            | "numbers"
            | "key"
            | "rtf"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "avif"
            | "psd"
            | "mp4"
            | "mov"
            | "m4v"
            | "mp3"
            | "m4a"
            | "wav"
    ) {
        if let Some(data) = thumbnail(path) {
            preview.kind = "image".into();
            preview.image = Some(data);
            preview.message = Some("系统缩略预览".into());
            return Ok(preview);
        }
    }
    preview.message = Some("此文件类型暂无可用预览。".into());
    Ok(preview)
}

#[cfg(target_os = "macos")]
fn thumbnail(path: &Path) -> Option<String> {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let folder = std::env::temp_dir().join(format!(
        "jstools-preview-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&folder).ok()?;
    let result = (|| {
        let mut child = Command::new("/usr/bin/qlmanage")
            .arg("-t")
            .args(["-s", "1000", "-o"])
            .arg(&folder)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let start = Instant::now();
        loop {
            match child.try_wait().ok()? {
                Some(status) => {
                    if !status.success() {
                        return None;
                    }
                    break;
                }
                None if start.elapsed() > Duration::from_secs(4) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                None => std::thread::sleep(Duration::from_millis(30)),
            }
        }
        let png = fs::read_dir(&folder)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|ext| ext == "png"))?;
        if fs::metadata(&png).ok()?.len() > 8 * 1024 * 1024 {
            return None;
        }
        Some(format!(
            "data:image/png;base64,{}",
            STANDARD.encode(fs::read(png).ok()?)
        ))
    })();
    let _ = fs::remove_dir_all(folder);
    result
}
#[cfg(target_os = "windows")]
fn thumbnail(path: &Path) -> Option<String> {
    crate::windows_support::thumbnail(path, false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn thumbnail(_: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder() -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "jstools-file-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&folder).unwrap();
        folder
    }
    #[test]
    fn filenames_handle_both_platforms_and_never_show_directories() {
        assert_eq!(
            display_name("/Users/name/Documents/report.pdf"),
            "report.pdf"
        );
        assert_eq!(display_name(r"C:\Users\name\图片.png"), "图片.png");
        assert_eq!(display_name("/tmp/folder/"), "folder");
    }
    #[test]
    fn text_and_unicode_preview_return_basename_and_content() {
        let folder = folder();
        let path = folder.join("中文.json");
        fs::write(&path, "{\"中文\":\"🚀\"}").unwrap();
        let preview = read(&path).unwrap();
        assert_eq!(preview.name, "中文.json");
        assert_eq!(preview.kind, "text");
        assert_eq!(preview.text.as_deref(), Some("{\"中文\":\"🚀\"}"));
        assert!(!preview.truncated);
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn large_text_is_bounded_and_utf16_is_decoded() {
        let folder = folder();
        let path = folder.join("big.log");
        fs::write(&path, "x".repeat(300 * 1024)).unwrap();
        let preview = read(&path).unwrap();
        assert!(preview.truncated);
        assert_eq!(preview.text.unwrap().len(), 256 * 1024);
        let path = folder.join("utf16.txt");
        let mut bytes = vec![0xFF, 0xFE];
        for word in "你好🚀".encode_utf16() {
            bytes.extend(word.to_le_bytes());
        }
        fs::write(&path, bytes).unwrap();
        assert_eq!(read(&path).unwrap().text.as_deref(), Some("你好🚀"));
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn raster_images_use_data_urls_and_unknown_types_have_explicit_fallback() {
        let folder = folder();
        let path = folder.join("test.png");
        fs::write(&path, [137, 80, 78, 71]).unwrap();
        let preview = read(&path).unwrap();
        assert_eq!(preview.kind, "image");
        assert!(preview.image.unwrap().starts_with("data:image/png;base64,"));
        let path = folder.join("unknown.bin");
        fs::write(&path, [0, 1, 2]).unwrap();
        let preview = read(&path).unwrap();
        assert_eq!(preview.kind, "unsupported");
        assert!(preview.message.is_some());
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn directory_preview_lists_names_and_missing_files_have_no_path_in_error() {
        let folder = folder();
        fs::write(folder.join("a.txt"), "a").unwrap();
        let preview = read(&folder).unwrap();
        assert_eq!(preview.file_type, "文件夹");
        assert_eq!(preview.text.as_deref(), Some("a.txt"));
        let error = read(&folder.join("missing.pdf")).err().unwrap();
        assert!(!error.contains(&folder.to_string_lossy().to_string()));
        fs::remove_dir_all(folder).unwrap();
    }
}
