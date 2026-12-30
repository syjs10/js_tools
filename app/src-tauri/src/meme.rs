use base64::{engine::general_purpose::STANDARD, Engine};
use scraper::{Html, Selector};
use serde::Serialize;
use std::{
    collections::{hash_map::DefaultHasher, HashSet},
    fs,
    hash::{Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
const MAX_BYTES: u64 = 8 * 1024 * 1024;
static DOWNLOADS: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemeItem {
    id: String,
    title: String,
    url: String,
    page_url: String,
    provider: String,
    animated: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemePage {
    items: Vec<MemeItem>,
    has_more: bool,
    page: u32,
    provider: String,
}
fn site(provider: &str) -> Result<&'static str, String> {
    match provider {
        "doutula" => Ok("https://www.doutula.com"),
        "fabiaoqing" => Ok("https://fabiaoqing.com"),
        _ => Err("表情包来源无效。".into()),
    }
}
fn search_url(query: &str, provider: &str, page: u32) -> Result<url::Url, String> {
    let base = site(provider)?;
    if query.trim().is_empty() {
        return Err("输入关键词搜索表情包。".into());
    }
    if query.chars().count() > 200 {
        return Err("表情包搜索关键词最多 200 字，请缩短关键词。".into());
    }
    if page == 0 || page > 1000 {
        return Err("搜索页码无效。".into());
    }
    let mut url = url::Url::parse(base).unwrap();
    if provider == "doutula" {
        url.set_path("/search");
        url.query_pairs_mut()
            .append_pair("type", "photo")
            .append_pair("more", "1")
            .append_pair("keyword", query.trim())
            .append_pair("page", &page.to_string());
    } else {
        url.path_segments_mut().unwrap().extend([
            "search",
            "bqb",
            "keyword",
            query.trim(),
            "type",
            "bq",
            "page",
            &format!("{page}.html"),
        ]);
    }
    Ok(url)
}
fn media_url(value: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(value).map_err(|_| "表情图片地址无效。")?;
    let hosts = [
        "img.doutupk.com",
        "doutula-oss.oss-cn-hongkong.aliyuncs.com",
        "img.soutula.com",
        "wx1.sinaimg.cn",
        "wx2.sinaimg.cn",
        "wx3.sinaimg.cn",
        "wx4.sinaimg.cn",
        "ww1.sinaimg.cn",
        "ww2.sinaimg.cn",
        "ww3.sinaimg.cn",
        "ww4.sinaimg.cn",
    ];
    let extension = url
        .path()
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !hosts.contains(&url.host_str().unwrap_or(""))
        || !["png", "jpg", "jpeg", "gif", "webp"].contains(&extension.as_str())
    {
        return Err("图片来源或格式不受支持。".into());
    }
    Ok(url)
}
fn parse_page(body: &str, provider: &str, page: u32) -> Result<MemePage, String> {
    let base = url::Url::parse(site(provider)?).unwrap();
    let html = Html::parse_document(body);
    let anchors = Selector::parse(if provider == "doutula" {
        ".search-result a[href*='/photo/']"
    } else {
        "#bqb a[href*='/biaoqing/detail/']"
    })
    .unwrap();
    let images = Selector::parse("img").unwrap();
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for anchor in html.select(&anchors) {
        let Some(page_url) = anchor.value().attr("href").and_then(|v| base.join(v).ok()) else {
            continue;
        };
        if page_url.host_str() != base.host_str() {
            continue;
        }
        for image in anchor.select(&images) {
            let class = image.value().attr("class").unwrap_or("");
            if !(class.contains("image_dtb") || class.contains("bqppsearch")) {
                continue;
            }
            let Some(raw) = image
                .value()
                .attr("data-original")
                .or_else(|| image.value().attr("src"))
            else {
                continue;
            };
            let Some(url) = base.join(raw).ok().and_then(|u| media_url(u.as_str()).ok()) else {
                continue;
            };
            let value = url.to_string();
            if !seen.insert(value.clone()) {
                continue;
            }
            let title = image
                .value()
                .attr("alt")
                .or_else(|| image.value().attr("title"))
                .unwrap_or("表情包")
                .trim()
                .chars()
                .take(180)
                .collect::<String>();
            items.push(MemeItem {
                id: value.clone(),
                title,
                url: value.clone(),
                page_url: page_url.to_string(),
                provider: provider.into(),
                animated: url.path().to_ascii_lowercase().ends_with(".gif"),
            });
        }
    }
    let links = Selector::parse("a[href]").unwrap();
    let has_more = html.select(&links).any(|a| {
        a.value()
            .attr("href")
            .and_then(|v| base.join(v).ok())
            .is_some_and(|u| {
                u.host_str() == base.host_str()
                    && (if provider == "doutula" {
                        u.query_pairs()
                            .any(|(k, v)| k == "page" && v == (page + 1).to_string())
                    } else {
                        u.path().ends_with(&format!("/page/{}.html", page + 1))
                    })
            })
    });
    if items.is_empty() && !body.contains("search-result-page") && !body.contains("id=\"bqb\"") {
        return Err("网站暂未返回表情结果，可能需要验证，请切换来源后重试。".into());
    }
    Ok(MemePage {
        items,
        has_more,
        page,
        provider: provider.into(),
    })
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn fetch(url: &url::Url, max: u64) -> Result<Vec<u8>, String> {
    let temp = Temp(std::env::temp_dir().join(format!(
        "jstools-meme-{}-{}.download",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let mut command = Command::new("curl");
    #[cfg(target_os = "windows")]
    crate::windows_support::no_console(&mut command);
    let referer = if url.host_str().is_some_and(|host| host == "img.soutula.com" || host.ends_with(".sinaimg.cn")) {
        "https://fabiaoqing.com/"
    } else { "https://www.doutula.com/" };
    command.args(["--referer", referer]);
    let output = command
        .args([
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--connect-timeout",
            "8",
            "--max-time",
            "20",
            "--max-filesize",
            &max.to_string(),
            "--user-agent",
            "JSTools/0.1 (desktop meme search)",
            "--output",
        ])
        .arg(&temp.0)
        .args(["--write-out", "%{http_code}", url.as_str()])
        .output()
        .map_err(|_| "无法启动网络请求。")?;
    if !output.status.success() {
        return Err(match output.status.code() {
            Some(28) => "表情包请求超时，请稍后重试。",
            Some(63) => "表情图片过大，最多支持 8 MB。",
            _ => "无法连接表情包网站，请检查网络或切换来源。",
        }
        .into());
    }
    let status = String::from_utf8_lossy(&output.stdout);
    if status.trim() != "200" {
        return Err(match status.trim() {
            "429" => "网站请求过于频繁，请稍后重试或切换来源。".into(),
            "403" => "网站暂时拒绝访问，请切换来源。".into(),
            _ => format!("表情包网站暂不可用（HTTP {}）。", status.trim()),
        });
    }
    if fs::metadata(&temp.0)
        .map_err(|_| "无法读取下载内容。")?
        .len()
        > max
    {
        return Err("下载内容过大。".into());
    }
    fs::read(&temp.0).map_err(|_| "无法读取下载内容。".into())
}
static SEARCH_CACHE: Mutex<Vec<(String, MemePage, std::time::Instant)>> = Mutex::new(Vec::new());
#[tauri::command]
pub async fn search_memes(query: String, provider: String, page: u32) -> Result<MemePage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let url = search_url(&query, &provider, page)?;
        let key = url.to_string();
        let mut cache = SEARCH_CACHE.lock().map_err(|_| "搜索状态暂不可用。")?;
        if let Some((_, result, _)) = cache
            .iter()
            .find(|(k, _, time)| k == &key && time.elapsed() < Duration::from_secs(120))
        {
            return Ok(result.clone());
        }
        let body = fetch(&url, 4 * 1024 * 1024)?;
        let text = String::from_utf8(body).map_err(|_| "网站响应编码无效。")?;
        let result = parse_page(&text, &provider, page)?;
        if cache.len() >= 16 {
            cache.remove(0);
        }
        cache.push((key, result.clone(), std::time::Instant::now()));
        Ok(result)
    })
    .await
    .map_err(|_| "表情搜索失败。".to_string())?
}
fn image_reader(bytes: &[u8]) -> Result<image::ImageReader<Cursor<&[u8]>>, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "表情图片格式无效。")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader)
}
fn cached_image(
    app: &tauri::AppHandle,
    raw: &str,
) -> Result<(Vec<u8>, PathBuf, image::ImageFormat), String> {
    let url = media_url(raw)?;
    let _serial = DOWNLOADS.lock().map_err(|_| "图片下载状态暂不可用。")?;
    let folder = app
        .path()
        .app_cache_dir()
        .map_err(|_| "无法读取缓存目录。")?
        .join("memes");
    fs::create_dir_all(&folder).map_err(|_| "无法创建图片缓存。")?;
    let mut hash = DefaultHasher::new();
    url.as_str().hash(&mut hash);
    let ext = url.path().rsplit('.').next().unwrap().to_ascii_lowercase();
    let path = folder.join(format!("{:016x}.{ext}", hash.finish()));
    let bytes = if path.exists() {
        fs::read(&path).map_err(|_| "无法读取表情缓存。")?
    } else {
        let bytes = fetch(&url, MAX_BYTES)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("表情图片过大。".into());
        }
        let reader = image_reader(&bytes)?;
        let (w, h) = reader.into_dimensions().map_err(|_| "表情图片无法读取。")?;
        if w > 4096 || h > 4096 {
            return Err("表情图片尺寸过大。".into());
        }
        fs::write(&path, &bytes).map_err(|_| "无法保存表情图片。")?;
        bytes
    };
    if bytes.len() as u64 > MAX_BYTES {
        return Err("表情图片过大。".into());
    }
    let format = image::guess_format(&bytes).map_err(|_| "表情图片格式无效。")?;
    if ![
        image::ImageFormat::Png,
        image::ImageFormat::Jpeg,
        image::ImageFormat::Gif,
        image::ImageFormat::WebP,
    ]
    .contains(&format)
    {
        return Err("表情图片格式不受支持。".into());
    }
    // Retain the most recent 160 files, including those just put on the clipboard.
    let mut files = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (entry.path(), meta.modified().unwrap_or(UNIX_EPOCH)))
        })
        .collect::<Vec<_>>();
    files.sort_by_key(|(_, time)| *time);
    let remove = files.len().saturating_sub(160);
    for (old, time) in files.into_iter().take(remove) {
        if old != path
            && SystemTime::now().duration_since(time).unwrap_or_default()
                > Duration::from_secs(86400)
        {
            let _ = fs::remove_file(old);
        }
    }
    Ok((bytes, path, format))
}
#[tauri::command]
pub async fn meme_preview(app: tauri::AppHandle, url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (bytes, _, format) = cached_image(&app, &url)?;
        Ok(format!(
            "data:{};base64,{}",
            format.to_mime_type(),
            STANDARD.encode(bytes)
        ))
    })
    .await
    .map_err(|_| "图片预览失败。".to_string())?
}
#[tauri::command]
pub async fn paste_meme(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    url: String,
    title: String,
    mode: String,
) -> Result<(), String> {
    if window.label() != "main" && !window.label().starts_with("tool-editor-") {
        return Err("只能从工具面板粘贴表情。".into());
    }
    if !["auto", "image", "file"].contains(&mode.as_str()) {
        return Err("表情粘贴方式无效。".into());
    }
    let restore = window.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let paste = app.state::<crate::clipboard_paste::PasteState>();
        let _guard = paste.begin()?;
        let (bytes, path, format) = cached_image(&app, &url)?;
        let file = mode == "file" || (mode == "auto" && format == image::ImageFormat::Gif);
        let image_base64 = if file {
            None
        } else {
            let bitmap = image_reader(&bytes)?
                .decode()
                .map_err(|_| "表情图片解码失败。")?;
            let mut png = Cursor::new(Vec::new());
            bitmap
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(|_| "表情图片转换失败。")?;
            Some(STANDARD.encode(png.into_inner()))
        };
        let entry = crate::clipboard::ClipboardEntry {
            id: 0,
            text: if file {
                path.to_string_lossy().into_owned()
            } else {
                title
            },
            copied_at: 0,
            favorite: false,
            copy_count: 1,
            kind: if file {
                crate::clipboard::ClipboardKind::File
            } else {
                crate::clipboard::ClipboardKind::Image
            },
            image_base64,
            source_app: None,
        };
        paste.paste(
            &app,
            || crate::clipboard::write_external_entry(&entry),
            || {
                window.hide().map_err(|e| e.to_string())?;
                if window.label() != "main" {
                    if let Some(main) = app.get_webview_window("main") {
                        main.hide().map_err(|e| e.to_string())?;
                    }
                }
                Ok(())
            },
        )
    })
    .await
    .map_err(|_| "表情粘贴失败。".to_string())?;
    if result.is_err() && !restore.is_visible().unwrap_or(false) {
        let _ = restore.show();
        let _ = restore.set_focus();
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_https_image_sources_are_accepted() {
        assert!(media_url("https://img.doutupk.com/a.gif").is_ok());
        for s in [
            "http://img.doutupk.com/a.gif",
            "https://img.doutupk.com.evil.com/a.gif",
            "https://127.0.0.1/a.png",
            "https://user:password@img.soutula.com/a.jpg",
            "https://img.soutula.com:444/a.jpg",
            "https://img.soutula.com/a.svg",
        ] {
            assert!(media_url(s).is_err());
        }
    }
    #[test]
    fn search_encodes_keywords_without_injecting_query_or_path() {
        let url = search_url("开心&x=1 / 😀", "doutula", 2).unwrap();
        assert_eq!(
            url.query_pairs().find(|(k, _)| k == "keyword").unwrap().1,
            "开心&x=1 / 😀"
        );
        let url = search_url("../开心", "fabiaoqing", 1).unwrap();
        assert!(url.as_str().contains("..%2F"));
        assert!(search_url("", "doutula", 1).is_err());
    }
    #[test]
    fn parse_filters_icons_deduplicates_and_tracks_pagination() {
        let html = r#"<div id="search-result-page" class="search-result"><a href="/photo/1"><img class="gif" src="/gif.png"><img class="image_dtb" src="https://img.doutupk.com/a.gif" alt="开心 &amp; 好"></a><a href="/photo/2"><img class="image_dtb" src="https://img.doutupk.com/a.gif"></a><a href="/search?page=2" rel="next">Next</a></div>"#;
        let result = parse_page(html, "doutula", 1).unwrap();
        assert_eq!(result.items.len(), 1);
        assert!(result.has_more);
        assert!(result.items[0].animated);
        assert_eq!(result.items[0].title, "开心 & 好");
        let html = r#"<div id="bqb"><a href="/biaoqing/detail/id/1.html"><img class="bqppsearch lazy" src="/transparent.gif" data-original="https://img.soutula.com/a.jpg" title="猫"></a></div>"#;
        let result = parse_page(html, "fabiaoqing", 1).unwrap();
        assert_eq!(result.items[0].title, "猫");
        assert!(!result.has_more);
        assert!(parse_page("verify captcha", "doutula", 1).is_err());
    }
    #[test]
    fn images_decode_to_png_without_losing_dimensions() {
        let bitmap = image::DynamicImage::new_rgba8(2, 3);
        let mut png = Cursor::new(Vec::new());
        bitmap.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let decoded = image_reader(png.get_ref()).unwrap().decode().unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 3));
    }
    #[test]
    #[ignore = "Reads public meme search pages; no clipboard mutation"]
    fn live_sources() {
        for source in ["doutula", "fabiaoqing"] {
            let url = search_url("开心", source, 1).unwrap();
            let body = fetch(&url, 4 * 1024 * 1024).unwrap();
            let page = parse_page(std::str::from_utf8(&body).unwrap(), source, 1).unwrap();
            assert!(!page.items.is_empty());
            let first = page.items.iter().find(|item| !item.animated).unwrap();
            let bytes = fetch(&media_url(&first.url).unwrap(), MAX_BYTES).unwrap();
            let bitmap = image_reader(&bytes).unwrap().decode().unwrap();
            assert!(bitmap.width() > 0 && bitmap.height() > 0);
            println!("{source}: {} memes", page.items.len());
        }
    }
}
