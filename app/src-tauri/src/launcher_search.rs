use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Manager, WebviewWindow};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    id: String,
    kind: String,
    title: String,
    subtitle: String,
    url: Option<String>,
    profile: Option<String>,
    icon: Option<String>,
    score: i64,
}
#[derive(Serialize)]
pub struct SearchResponse {
    items: Vec<SearchItem>,
    warnings: Vec<String>,
}
#[derive(Clone)]
enum OpenTarget {
    App(PathBuf),
    Chrome { url: String, profile: String },
}
#[derive(Clone)]
struct LocalApp {
    path: PathBuf,
    name: String,
    aliases: Vec<String>,
}
#[derive(Default)]
struct Index {
    apps: Vec<LocalApp>,
    scanned: Option<Instant>,
    targets: HashMap<String, OpenTarget>,
}
#[derive(Default)]
pub struct SearchState(Mutex<Index>, AtomicU64);

fn terms(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}
fn score(query: &str, title: &str, detail: &str) -> Option<i64> {
    let name = title.to_lowercase();
    let searchable = format!("{name} {}", detail.to_lowercase());
    if !terms(query).iter().all(|term| searchable.contains(term)) {
        return None;
    }
    let query = query.trim().to_lowercase();
    Some(if name == query {
        1000
    } else if name.starts_with(&query) {
        800
    } else if name.contains(&query) {
        600
    } else {
        300
    })
}
fn allowed_url(value: &str) -> bool {
    tauri::Url::parse(value)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}
fn scan_folder(folder: &Path, depth: u8, apps: &mut Vec<LocalApp>, seen: &mut HashSet<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "app") {
            if let Ok(canonical) = path.canonicalize() {
                if seen.insert(canonical) {
                    apps.push(platform::app_info(path));
                }
            }
        } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            scan_folder(&path, depth + 1, apps, seen);
        }
    }
}
fn scan_apps() -> Vec<LocalApp> {
    #[cfg(target_os = "windows")]
    return platform::scan_apps();
    #[cfg(not(target_os = "windows"))]
    {
        let mut apps = Vec::new();
        let mut seen = HashSet::new();
        for root in [
            "/Applications",
            "/System/Applications",
            "/System/Library/CoreServices",
        ] {
            scan_folder(Path::new(root), 0, &mut apps, &mut seen);
        }
        if let Some(home) = std::env::var_os("HOME") {
            scan_folder(
                &PathBuf::from(home).join("Applications"),
                0,
                &mut apps,
                &mut seen,
            );
        }
        apps.sort_by(|a, b| a.name.cmp(&b.name));
        apps
    }
}
fn chrome_root() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support/Google/Chrome"))
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(|root| PathBuf::from(root).join("Google/Chrome/User Data"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}
fn profiles(root: &Path) -> Vec<(String, String)> {
    let state = fs::read(root.join("Local State"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let mut profiles = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let folder = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().is_ok_and(|kind| kind.is_dir())
                || !(folder == "Default" || folder.starts_with("Profile "))
            {
                return None;
            }
            let name = state
                .as_ref()
                .and_then(|state| {
                    state
                        .get("profile")?
                        .get("info_cache")?
                        .get(&folder)?
                        .get("name")?
                        .as_str()
                })
                .unwrap_or(&folder)
                .to_owned();
            Some((folder, name))
        })
        .collect::<Vec<_>>();
    profiles.sort();
    profiles.truncate(20);
    profiles
}
fn bookmark_items(
    node: &serde_json::Value,
    query: &str,
    profile: &str,
    profile_name: &str,
    folder: &str,
    depth: usize,
    result: &mut Vec<(SearchItem, OpenTarget)>,
) {
    if depth > 64 || result.len() >= 200 {
        return;
    }
    let title = node
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if let Some(url) = node.get("url").and_then(serde_json::Value::as_str) {
        if !allowed_url(url) {
            return;
        }
        if let Some(score) = score(query, title, &format!("{url} {folder}")) {
            let node_id = node
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(url);
            let id = format!("bookmark:{profile}:{node_id}");
            result.push((
                SearchItem {
                    id,
                    kind: "bookmark".into(),
                    title: if title.is_empty() {
                        url.into()
                    } else {
                        title.into()
                    },
                    subtitle: if folder.is_empty() {
                        "Chrome 书签".into()
                    } else {
                        format!("Chrome 书签 · {folder}")
                    },
                    url: Some(url.into()),
                    profile: Some(profile_name.into()),
                    icon: None,
                    score: score + 20,
                },
                OpenTarget::Chrome {
                    url: url.into(),
                    profile: profile.into(),
                },
            ));
        }
    }
    if let Some(children) = node.get("children").and_then(serde_json::Value::as_array) {
        let next = if title.is_empty() {
            folder.to_owned()
        } else if folder.is_empty() {
            title.to_owned()
        } else {
            format!("{folder} / {title}")
        };
        for child in children {
            bookmark_items(
                child,
                query,
                profile,
                profile_name,
                &next,
                depth + 1,
                result,
            );
        }
    }
}
fn sql_term(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
        .replace('\'', "''")
}
fn history_query(query: &str) -> String {
    let predicates = terms(query)
        .iter()
        .map(|term| {
            format!(
                "(lower(title) LIKE '%{}%' ESCAPE '\\' OR lower(url) LIKE '%{}%' ESCAPE '\\')",
                sql_term(term),
                sql_term(term)
            )
        })
        .collect::<Vec<_>>()
        .join(" AND ");
    format!("SELECT id,title,url,last_visit_time FROM urls WHERE hidden=0 AND (url LIKE 'https://%' OR url LIKE 'http://%') AND {predicates} ORDER BY last_visit_time DESC LIMIT 40;")
}
fn read_history(path: &Path, query: &str) -> Result<Vec<serde_json::Value>, String> {
    #[cfg(target_os = "windows")]
    return platform::read_history(path, query);
    #[cfg(not(target_os = "windows"))]
    {
        let output = Command::new("/usr/bin/sqlite3")
            .args(["-readonly", "-json", "-cmd", ".timeout 100"])
            .arg(path)
            .arg(history_query(query))
            .output()
            .map_err(|_| "无法读取 Chrome 历史，请检查系统 sqlite3。")?;
        let output = if !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("locked")
        {
            read_history_snapshot(path, query)?
        } else {
            output
        };
        if !output.status.success() {
            return Err("Chrome 历史暂时无法读取，请稍后重试，或检查文件访问权限。".into());
        }
        if output.stdout.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_slice(&output.stdout).map_err(|_| "Chrome 历史返回格式无效。".into())
    }
}

struct HistorySnapshot(PathBuf);
impl Drop for HistorySnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn read_history_snapshot(path: &Path, query: &str) -> Result<std::process::Output, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("jstools-chrome-{}-{stamp}", std::process::id()));
    fs::create_dir(&folder).map_err(|_| "无法创建 Chrome 历史读取副本。")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))
            .map_err(|_| "无法设置历史副本权限。")?;
    }
    let cleanup = HistorySnapshot(folder);
    let snapshot = cleanup.0.join("History");
    let wal = path.with_file_name("History-wal");
    for _ in 0..3 {
        let before = fs::metadata(path)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        let wal_before = fs::metadata(&wal)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        fs::copy(path, &snapshot).map_err(|_| "Chrome 历史暂时无法读取，请检查文件访问权限。")?;
        let copied_wal = cleanup.0.join("History-wal");
        if copied_wal.exists() {
            let _ = fs::remove_file(&copied_wal);
        }
        if wal.exists() {
            fs::copy(&wal, cleanup.0.join("History-wal"))
                .map_err(|_| "Chrome 历史正在更新，请重试。")?;
        }
        let after = fs::metadata(path)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        let wal_after = fs::metadata(&wal)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        if before != after || wal_before != wal_after {
            continue;
        }
        let check = Command::new("/usr/bin/sqlite3")
            .args(["-readonly"])
            .arg(&snapshot)
            .arg("PRAGMA quick_check;")
            .output()
            .map_err(|_| "检查 Chrome 历史副本失败。")?;
        if !check.status.success() || String::from_utf8_lossy(&check.stdout).trim() != "ok" {
            continue;
        }
        return Command::new("/usr/bin/sqlite3")
            .args(["-readonly", "-json"])
            .arg(&snapshot)
            .arg(history_query(query))
            .output()
            .map_err(|_| "读取 Chrome 历史副本失败。".into());
    }
    Err("Chrome 历史正在更新，请稍后重试。".into())
}
fn search_chrome(query: &str) -> (Vec<(SearchItem, OpenTarget)>, Vec<String>) {
    let mut result = Vec::new();
    let mut warnings = Vec::new();
    let Some(root) = chrome_root().filter(|path| path.exists()) else {
        return (result, warnings);
    };
    for (profile, name) in profiles(&root) {
        let folder = root.join(&profile);
        let bookmarks = folder.join("Bookmarks");
        if bookmarks.exists() {
            match fs::read(&bookmarks)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            {
                Some(value) => {
                    if let Some(roots) = value.get("roots").and_then(serde_json::Value::as_object) {
                        for node in roots.values() {
                            bookmark_items(node, query, &profile, &name, "", 0, &mut result);
                        }
                    }
                }
                None => warnings.push("Chrome 书签暂时无法读取，请检查文件访问权限。".into()),
            }
        }
        let history = folder.join("History");
        if history.exists() {
            match read_history(&history, query) {
                Ok(rows) => {
                    for row in rows {
                        let Some(url) = row
                            .get("url")
                            .and_then(serde_json::Value::as_str)
                            .filter(|url| allowed_url(url))
                        else {
                            continue;
                        };
                        let title = row
                            .get("title")
                            .and_then(serde_json::Value::as_str)
                            .filter(|title| !title.is_empty())
                            .unwrap_or(url);
                        if let Some(score) = score(query, title, url) {
                            let id = format!(
                                "history:{profile}:{}",
                                row.get("id")
                                    .and_then(serde_json::Value::as_i64)
                                    .unwrap_or(0)
                            );
                            result.push((
                                SearchItem {
                                    id,
                                    kind: "history".into(),
                                    title: title.into(),
                                    subtitle: "Chrome 历史".into(),
                                    url: Some(url.into()),
                                    profile: Some(name.clone()),
                                    icon: None,
                                    score,
                                },
                                OpenTarget::Chrome {
                                    url: url.into(),
                                    profile: profile.clone(),
                                },
                            ));
                        }
                    }
                }
                Err(error) => warnings.push(error),
            }
        }
    }
    warnings.sort();
    warnings.dedup();
    let mut seen = HashSet::new();
    result.retain(|(item, _)| {
        seen.insert((item.kind.clone(), item.url.clone(), item.profile.clone()))
    });
    (result, warnings)
}

#[tauri::command]
pub async fn search_launcher_sources(
    app: tauri::AppHandle,
    query: String,
) -> Result<SearchResponse, String> {
    search_sources(app, query, SearchScope::Applications).await
}

#[tauri::command]
pub async fn search_chrome_sources(
    app: tauri::AppHandle,
    query: String,
) -> Result<SearchResponse, String> {
    search_sources(app, query, SearchScope::Chrome).await
}

#[derive(Clone, Copy)]
enum SearchScope {
    Applications,
    Chrome,
}
type SearchMatches = Vec<(SearchItem, OpenTarget)>;

fn scoped_sources(
    scope: SearchScope,
    query: &str,
    applications: impl FnOnce() -> Result<Vec<LocalApp>, String>,
    chrome: impl FnOnce() -> (SearchMatches, Vec<String>),
) -> Result<(SearchMatches, Vec<String>), String> {
    if matches!(scope, SearchScope::Chrome) {
        return Ok(chrome());
    }
    let results = applications()?
        .iter()
        .filter_map(|item| {
            crate::app_search::score(query, &item.name, &item.aliases).map(|score| {
                (
                    SearchItem {
                        id: format!("app:{}", item.path.display()),
                        kind: "app".into(),
                        title: item.name.clone(),
                        subtitle: "本地应用".into(),
                        url: None,
                        profile: None,
                        icon: None,
                        score: score + 100,
                    },
                    OpenTarget::App(item.path.clone()),
                )
            })
        })
        .collect();
    Ok((results, Vec::new()))
}

async fn search_sources(
    app: tauri::AppHandle,
    query: String,
    scope: SearchScope,
) -> Result<SearchResponse, String> {
    let generation = app.state::<SearchState>().1.fetch_add(1, Ordering::Relaxed) + 1;
    if query.trim().is_empty() || query.chars().count() > 200 {
        return Ok(SearchResponse {
            items: Vec::new(),
            warnings: Vec::new(),
        });
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Ok(SearchResponse {
        items: Vec::new(),
        warnings: vec!["本地检索当前支持 macOS。".into()],
    });
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<SearchState>();
        if state.1.load(Ordering::Relaxed) != generation {
            return Ok(SearchResponse {
                items: Vec::new(),
                warnings: Vec::new(),
            });
        }
        let (mut results, warnings) = scoped_sources(
            scope,
            &query,
            || {
                let mut index = state.0.lock().map_err(|_| "搜索索引暂不可用。")?;
                if index
                    .scanned
                    .is_none_or(|time| time.elapsed() > Duration::from_secs(60))
                {
                    index.apps = scan_apps();
                    index.scanned = Some(Instant::now());
                }
                Ok(index.apps.clone())
            },
            || search_chrome(&query),
        )?;
        if state.1.load(Ordering::Relaxed) != generation {
            return Ok(SearchResponse {
                items: Vec::new(),
                warnings: Vec::new(),
            });
        }
        results.sort_by(|a, b| {
            b.0.score
                .cmp(&a.0.score)
                .then_with(|| a.0.title.cmp(&b.0.title))
        });
        results.truncate(40);
        let mut index = state.0.lock().map_err(|_| "搜索索引暂不可用。")?;
        if index.targets.len() > 5000 {
            index.targets.clear();
        }
        for (item, target) in &mut results {
            if let OpenTarget::App(path) = target {
                item.icon = platform::app_icon(path);
            }
            index.targets.insert(item.id.clone(), target.clone());
        }
        Ok(SearchResponse {
            items: results.into_iter().map(|(item, _)| item).collect(),
            warnings,
        })
    })
    .await
    .map_err(|_| "搜索任务失败，请重试。".to_string())?
}

#[tauri::command]
pub async fn open_launcher_item(
    app: tauri::AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<(), String> {
    if window.label() != "main" && !window.label().starts_with("tool-editor-") {
        return Err("只能从主搜索面板打开结果。".into());
    }
    let target = app
        .state::<SearchState>()
        .0
        .lock()
        .map_err(|_| "搜索索引暂不可用。")?
        .targets
        .get(&id)
        .cloned()
        .ok_or("搜索结果已过期，请重新搜索。")?;
    tauri::async_runtime::spawn_blocking(move || platform::open(&target))
        .await
        .map_err(|_| "打开任务失败。".to_string())??;
    window.hide().map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use base64::Engine;
    use objc2::{rc::autoreleasepool, runtime::AnyObject};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{
        NSBundle, NSDictionary, NSFileManager, NSString, NSStringTransformMandarinToLatin,
        NSStringTransformStripDiacritics,
    };

    pub fn pinyin_aliases(name: &str) -> Vec<String> {
        if !crate::app_search::contains_han(name) {
            return Vec::new();
        }
        autoreleasepool(|_| {
            let mut separated = String::new();
            let mut previous = None;
            for ch in name.chars() {
                let ascii = ch.is_ascii_alphanumeric();
                if previous.is_some_and(|before| before != ascii) {
                    separated.push(' ');
                }
                separated.push(ch);
                previous = Some(ascii);
            }
            let Some(latin) = NSString::from_str(&separated)
                .stringByApplyingTransform_reverse(
                    unsafe { NSStringTransformMandarinToLatin },
                    false,
                )
                .and_then(|latin| {
                    latin.stringByApplyingTransform_reverse(
                        unsafe { NSStringTransformStripDiacritics },
                        false,
                    )
                })
            else {
                return Vec::new();
            };
            let latin = latin.to_string().to_lowercase();
            let original_words: HashSet<_> = name
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase)
                .collect();
            let initials: String = latin
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(|word| {
                    if original_words.contains(word) {
                        word.to_owned()
                    } else {
                        word.chars().next().unwrap().to_string()
                    }
                })
                .collect();
            vec![crate::app_search::compact(&latin), initials, latin]
        })
    }

    fn dictionary_names(dictionary: &NSDictionary<NSString, AnyObject>) -> Vec<String> {
        ["CFBundleDisplayName", "CFBundleName"]
            .iter()
            .filter_map(|key| {
                dictionary
                    .objectForKey(&NSString::from_str(key))?
                    .downcast_ref::<NSString>()
                    .map(|value| value.to_string())
            })
            .filter(|value| !value.trim().is_empty())
            .collect()
    }

    fn chinese_bundle_names(bundle: &NSBundle) -> Vec<String> {
        let Some(resources) = bundle.resourcePath() else {
            return Vec::new();
        };
        let root = PathBuf::from(resources.to_string());
        let mut names = Vec::new();
        // Read the app's actual Chinese localization, independent of JSTools' process language.
        for language in [
            "zh-Hans", "zh_CN", "zh-CN", "zh", "zh-Hant", "zh_TW", "zh-TW", "zh-HK",
        ] {
            let path = root.join(format!("{language}.lproj/InfoPlist.strings"));
            if !path.is_file() {
                continue;
            }
            #[allow(deprecated)]
            let dictionary = unsafe {
                NSDictionary::<NSString, AnyObject>::dictionaryWithContentsOfFile(
                    &NSString::from_str(&path.to_string_lossy()),
                )
            };
            if let Some(dictionary) = dictionary {
                names.extend(dictionary_names(&dictionary));
            }
        }
        names
    }
    pub fn app_icon(path: &Path) -> Option<String> {
        autoreleasepool(|_| {
            let image = NSWorkspace::sharedWorkspace()
                .iconForFile(&NSString::from_str(&path.to_string_lossy()));
            let tiff = image.TIFFRepresentation()?;
            let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
            let png = unsafe {
                bitmap.representationUsingType_properties(
                    NSBitmapImageFileType::PNG,
                    &NSDictionary::new(),
                )
            }?;
            if png.len() > 512 * 1024 {
                return None;
            }
            Some(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png.to_vec())
            ))
        })
    }
    pub fn app_info(path: PathBuf) -> LocalApp {
        let filename = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "应用".into());
        autoreleasepool(|_| {
            let native_path = NSString::from_str(&path.to_string_lossy());
            let display = NSFileManager::defaultManager()
                .displayNameAtPath(&native_path)
                .to_string();
            let display = display
                .strip_suffix(".app")
                .unwrap_or(&display)
                .trim()
                .to_owned();
            let bundle = NSBundle::bundleWithPath(&native_path);
            let mut aliases = vec![filename.clone()];
            if !display.is_empty() {
                aliases.push(display.clone());
            }
            let mut name = None;
            if let Some(bundle) = bundle {
                for dictionary in [bundle.localizedInfoDictionary(), bundle.infoDictionary()]
                    .into_iter()
                    .flatten()
                {
                    for key in ["CFBundleDisplayName", "CFBundleName"] {
                        if let Some(value) = dictionary
                            .objectForKey(&NSString::from_str(key))
                            .and_then(|value| value.downcast::<NSString>().ok())
                        {
                            let value = value.to_string();
                            if !value.is_empty() {
                                if name.is_none() {
                                    name = Some(value.clone());
                                }
                                aliases.push(value);
                            }
                        }
                    }
                }
                if let Some(id) = bundle.bundleIdentifier() {
                    let id = id.to_string();
                    aliases.extend(
                        crate::app_search::common_names(&id)
                            .iter()
                            .map(|name| (*name).to_owned()),
                    );
                    aliases.push(id);
                }
                aliases.extend(chinese_bundle_names(&bundle));
            }
            let name = if crate::app_search::contains_han(&display) {
                display
            } else {
                name.unwrap_or(filename)
            };
            aliases.push(name.clone());
            let mut seen = HashSet::new();
            aliases.retain(|name| seen.insert(name.to_lowercase()));
            let pinyin: Vec<_> = aliases
                .iter()
                .flat_map(|name| pinyin_aliases(name))
                .collect();
            aliases.extend(pinyin);
            let mut seen = HashSet::new();
            aliases.retain(|name| !name.is_empty() && seen.insert(name.to_lowercase()));
            LocalApp {
                path,
                name,
                aliases,
            }
        })
    }
    pub fn open(target: &OpenTarget) -> Result<(), String> {
        let mut command = Command::new("/usr/bin/open");
        match target {
            OpenTarget::App(path) => {
                if !path.exists() {
                    return Err("应用已移动或删除，请重新搜索。".into());
                }
                command.arg(path);
            }
            OpenTarget::Chrome { url, profile } => {
                if !allowed_url(url) {
                    return Err("网页链接无效。".into());
                }
                let executable = autoreleasepool(|_| {
                    NSWorkspace::sharedWorkspace()
                        .URLForApplicationWithBundleIdentifier(&NSString::from_str(
                            "com.google.Chrome",
                        ))
                        .and_then(|url| url.path())
                        .map(|path| {
                            PathBuf::from(path.to_string()).join("Contents/MacOS/Google Chrome")
                        })
                })
                .ok_or("未找到 Chrome，请先安装 Google Chrome。")?;
                Command::new(executable)
                    .args([&format!("--profile-directory={profile}"), "--new-tab", url])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|_| "无法启动 Chrome，请重试。")?;
                return Ok(());
            }
        }
        if command
            .status()
            .map_err(|_| "无法打开搜索结果。")?
            .success()
        {
            Ok(())
        } else {
            Err("打开失败，请确认应用或 Chrome 已安装。".into())
        }
    }
}
#[cfg(target_os = "windows")]
#[path = "launcher_search_windows.rs"]
mod platform;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use super::*;
    pub fn app_icon(_: &Path) -> Option<String> {
        None
    }
    pub fn app_info(path: PathBuf) -> LocalApp {
        LocalApp {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            aliases: Vec::new(),
        }
    }
    pub fn open(_: &OpenTarget) -> Result<(), String> {
        Err("当前平台暂不支持应用启动。".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn chinese_app_names_generate_full_pinyin_and_initials() {
        for (name, full, initials) in [
            ("微信", "weixin", "wx"),
            ("系统设置", "xitongshezhi", "xtsz"),
            ("腾讯QQ", "tengxunqq", "txqq"),
            ("百度AI助手", "baiduaizhushou", "bdaizs"),
        ] {
            let aliases = platform::pinyin_aliases(name);
            assert!(
                aliases.iter().any(|alias| alias == full),
                "{name}: {aliases:?}"
            );
            assert!(
                aliases.iter().any(|alias| alias == initials),
                "{name}: {aliases:?}"
            );
            assert!(crate::app_search::score(full, name, &aliases).is_some());
            assert!(crate::app_search::score(initials, name, &aliases).is_some());
        }
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn indexes_chinese_bundle_names_even_with_english_default_metadata() {
        let directory = std::env::temp_dir().join(format!(
            "jstools-app-name-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = directory.join("EnglishName.app");
        let resources = path.join("Contents/Resources/zh-Hans.lproj");
        fs::create_dir_all(&resources).unwrap();
        fs::write(path.join("Contents/Info.plist"), br#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleName</key><string>EnglishName</string><key>CFBundleDisplayName</key><string>EnglishName</string><key>CFBundleIdentifier</key><string>test.jstools.localized-name</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>"#).unwrap();
        fs::write(
            resources.join("InfoPlist.strings"),
            "\"CFBundleDisplayName\" = \"测试应用\";\n\"CFBundleName\" = \"测试应用\";",
        )
        .unwrap();
        let app = platform::app_info(path);
        for query in ["EnglishName", "测试应用", "ceshiyingyong", "csyy"] {
            assert!(
                crate::app_search::score(query, &app.name, &app.aliases).is_some(),
                "{query}: {:?}",
                app.aliases
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn launcher_search_never_reads_chrome_history_or_bookmarks() {
        let (items, warnings) = scoped_sources(
            SearchScope::Applications,
            "chrome",
            || {
                Ok(vec![LocalApp {
                    path: PathBuf::from("/Applications/Google Chrome.app"),
                    name: "Chrome".into(),
                    aliases: Vec::new(),
                }])
            },
            || panic!("Main search must not access Chrome profiles"),
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0.kind, "app");
        assert!(warnings.is_empty());
    }
    #[test]
    fn chrome_plugin_search_does_not_scan_local_applications() {
        let (items, warnings) = scoped_sources(
            SearchScope::Chrome,
            "docs",
            || panic!("Chrome plugin must not scan apps"),
            || {
                (
                    vec![(
                        SearchItem {
                            id: "bookmark:Default:1".into(),
                            kind: "bookmark".into(),
                            title: "Docs".into(),
                            subtitle: "Chrome 书签".into(),
                            url: Some("https://example.com/docs".into()),
                            profile: Some("个人".into()),
                            icon: None,
                            score: 1000,
                        },
                        OpenTarget::Chrome {
                            url: "https://example.com/docs".into(),
                            profile: "Default".into(),
                        },
                    )],
                    vec!["one unreadable profile".into()],
                )
            },
        )
        .unwrap();
        assert_eq!(items[0].0.kind, "bookmark");
        assert_eq!(items[0].0.profile.as_deref(), Some("个人"));
        assert_eq!(warnings, ["one unreadable profile"]);
    }
    #[test]
    #[ignore = "Reads local application metadata and Chrome profiles; run manually on macOS"]
    fn installed_sources_are_readable() {
        let apps = scan_apps();
        let chrome = apps
            .iter()
            .filter(|app| score("chrome", &app.name, &app.aliases.join(" ")).is_some())
            .count();
        assert!(chrome > 0, "No Chrome application found in test host");
        let root = chrome_root().unwrap();
        let profiles = profiles(&root);
        assert!(!profiles.is_empty());
        let (results, warnings) = search_chrome("github");
        assert!(
            warnings.is_empty(),
            "Local Chrome sources were not readable"
        );
        let bookmarks = results
            .iter()
            .filter(|(item, _)| item.kind == "bookmark")
            .count();
        let history = results
            .iter()
            .filter(|(item, _)| item.kind == "history")
            .count();
        println!("Indexed applications: {}; Chrome matches: {}; Chrome profiles: {}; matching bookmarks: {}; matching history: {}", apps.len(), chrome, profiles.len(), bookmarks, history);
    }
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Reads local application metadata; run manually on macOS"]
    fn installed_applications_match_chinese_and_pinyin() {
        let apps = scan_apps();
        for (filename, queries) in [
            (
                "WeChat.app",
                vec!["微信", "weixin", "wei xin", "wx", "WeChat"],
            ),
            ("Terminal.app", vec!["终端", "zhongduan", "zd", "Terminal"]),
            (
                "System Settings.app",
                vec!["系统设置", "xitongshezhi", "xtsz", "System Settings"],
            ),
            ("Music.app", vec!["音乐", "yinyue", "yy", "Music"]),
        ] {
            let app = apps
                .iter()
                .find(|app| app.path.file_name().is_some_and(|name| name == filename))
                .expect(filename);
            for query in &queries {
                let (items, _) = scoped_sources(
                    SearchScope::Applications,
                    query,
                    || Ok(apps.clone()),
                    || panic!("Must not read Chrome"),
                )
                .unwrap();
                assert!(
                    items.iter().any(
                        |(_, target)| matches!(target, OpenTarget::App(path) if path == &app.path)
                    ),
                    "{filename} not found by {query}: {:?}",
                    app.aliases
                );
            }
            println!(
                "{filename}: {} Chinese/pinyin/English queries passed",
                queries.len()
            );
        }
        println!("Indexed applications: {}", apps.len());
    }
    #[test]
    fn matches_multiple_terms_names_aliases_and_urls_with_exact_priority() {
        assert!(score("visual code", "Visual Studio Code", "com.microsoft.VSCode").is_some());
        assert!(score("github docs", "Document", "https://github.com/docs").is_some());
        assert!(score("absent", "Chrome", "").is_none());
        assert!(
            score("chrome", "Chrome", "").unwrap() > score("chrome", "Chrome Canary", "").unwrap()
        );
    }
    #[test]
    fn bookmark_tree_searches_nested_folders_and_rejects_executable_urls() {
        let root = serde_json::json!({"name":"开发","children":[{"name":"Docs","children":[{"id":"1","name":"Vue 文档","url":"https://vuejs.org"},{"id":"2","name":"bad","url":"javascript:alert(1)"}]}]});
        let mut rows = Vec::new();
        bookmark_items(&root, "vue 开发", "Default", "个人", "", 0, &mut rows);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.title, "Vue 文档");
        assert_eq!(rows[0].0.profile.as_deref(), Some("个人"));
        assert!(!allowed_url("file:///tmp/run.sh"));
        assert!(!allowed_url("javascript:alert(1)"));
    }
    #[test]
    fn history_search_escapes_sql_and_like_wildcards() {
        let sql = history_query("a'b %_");
        assert!(sql.contains("a''b"));
        assert!(sql.contains("\\%\\_"));
        assert!(sql.contains("LIMIT 40"));
        assert!(sql.contains("hidden=0"));
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn sqlite_history_reads_live_database_without_modifying_it() {
        let root = std::env::temp_dir().join(format!(
            "jstools-chrome-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("History");
        let status=Command::new("/usr/bin/sqlite3").arg(&path).arg("CREATE TABLE urls(id INTEGER,title TEXT,url TEXT,last_visit_time INTEGER,hidden INTEGER); INSERT INTO urls VALUES(1,'Vue Docs','https://vuejs.org',10,0),(2,'Hidden','https://hidden.example',20,1),(3,'Unsafe','javascript:alert(1)',30,0);").status().unwrap();
        assert!(status.success());
        let before = fs::read(&path).unwrap();
        let rows = read_history(&path, "vue").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["title"], "Vue Docs");
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn history_snapshot_handles_exclusive_chrome_lock_without_writing_original() {
        use std::io::Write;
        use std::process::Stdio;
        let root = std::env::temp_dir().join(format!(
            "jstools-locked-history-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("History");
        let mut database = Command::new("/usr/bin/sqlite3")
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = database.stdin.take().unwrap();
        input.write_all(b"CREATE TABLE urls(id INTEGER,title TEXT,url TEXT,last_visit_time INTEGER,hidden INTEGER); INSERT INTO urls VALUES(1,'Locked Docs','https://example.com/docs',1,0); BEGIN EXCLUSIVE; SELECT 'ready';\n").unwrap();
        input.flush().unwrap();
        use std::io::{BufRead, BufReader};
        let mut output = BufReader::new(database.stdout.take().unwrap());
        let mut ready = String::new();
        output.read_line(&mut ready).unwrap();
        assert_eq!(ready.trim(), "ready");
        let before = fs::read(&path).unwrap();
        let rows = read_history(&path, "locked").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(fs::read(&path).unwrap(), before);
        input.write_all(b"ROLLBACK;\n.quit\n").unwrap();
        drop(input);
        assert!(database.wait().unwrap().success());
        fs::remove_dir_all(root).unwrap();
    }
}
