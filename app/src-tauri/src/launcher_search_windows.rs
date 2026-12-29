use super::*;
use crate::windows_support as win;
use pinyin::ToPinyin;

pub fn aliases(name: &str) -> Vec<String> {
    let mut full = String::new();
    let mut initials = String::new();
    for character in name.chars() {
        if let Some(syllable) = character.to_pinyin() {
            full.push_str(syllable.plain());
            initials.push(syllable.plain().chars().next().unwrap());
        } else if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                full.push(lower);
                initials.push(lower);
            }
        }
    }
    vec![full, initials]
}
pub fn app_info(path: PathBuf) -> LocalApp {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut names = aliases(&name);
    names.push(path.to_string_lossy().into_owned());
    for (english, chinese) in [
        ("wechat", "微信"),
        ("weixin", "微信"),
        ("qq", "腾讯QQ"),
        ("feishu", "飞书"),
        ("lark", "飞书"),
        ("chrome", "谷歌浏览器"),
    ] {
        if name.to_lowercase().contains(english) {
            names.push(chinese.into());
            names.extend(aliases(chinese));
        }
    }
    LocalApp {
        name,
        path,
        aliases: names,
    }
}
pub fn scan_apps() -> Vec<LocalApp> {
    fn scan(root: &Path, depth: usize, result: &mut Vec<LocalApp>, seen: &mut HashSet<PathBuf>) {
        if depth > 6 || result.len() >= 3000 {
            return;
        }
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                scan(&path, depth + 1, result, seen);
            } else if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ["lnk", "url", "exe"].contains(&ext.to_lowercase().as_str()))
            {
                if seen.insert(path.clone()) {
                    result.push(app_info(path));
                }
            }
        }
    }
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for (variable, suffix) in [
        ("APPDATA", "Microsoft/Windows/Start Menu/Programs"),
        ("PROGRAMDATA", "Microsoft/Windows/Start Menu/Programs"),
        ("USERPROFILE", "Desktop"),
        ("PUBLIC", "Desktop"),
    ] {
        if let Some(root) = std::env::var_os(variable) {
            scan(&PathBuf::from(root).join(suffix), 0, &mut result, &mut seen);
        }
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    // Include packaged/UWP applications, which often have no .lnk file.
    if let Ok(output) = win::no_console(std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding = [Text.UTF8Encoding]::new(); Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress"])).output() {
        if output.status.success() { if let Ok(value)=serde_json::from_slice::<serde_json::Value>(&output.stdout) { let items=value.as_array().cloned().unwrap_or_else(||vec![value]); for item in items { if let (Some(name),Some(id))=(item["Name"].as_str(),item["AppID"].as_str()) { if !id.contains('!') {continue;} let path=PathBuf::from(format!("shell:AppsFolder\\{id}")); if seen.insert(path.clone()) { result.push(LocalApp {path,name:name.into(),aliases:aliases(name)}); } } } } }
    }
    result
}
pub fn app_icon(path: &Path) -> Option<String> {
    win::thumbnail(path, true)
}
fn chrome_executable() -> Option<PathBuf> {
    for variable in ["LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)"] {
        if let Some(root) = std::env::var_os(variable) {
            let executable = PathBuf::from(root).join("Google/Chrome/Application/chrome.exe");
            if executable.is_file() {
                return Some(executable);
            }
        }
    }
    None
}
pub fn open(target: &OpenTarget) -> Result<(), String> {
    match target {
        OpenTarget::App(path) => {
            if !path.is_file() && !path.to_string_lossy().starts_with("shell:AppsFolder\\") {
                return Err("应用已移动或删除，请重新搜索。".into());
            }
            win::shell_open(path)
        }
        OpenTarget::Chrome { url, profile } => {
            if !allowed_url(url)
                || !(profile == "Default"
                    || profile.starts_with("Profile ")
                        && profile[8..].chars().all(|ch| ch.is_ascii_digit()))
            {
                return Err("网页或浏览器配置无效。".into());
            }
            let executable =
                chrome_executable().ok_or("未找到 Chrome，请先安装 Google Chrome。")?;
            win::no_console(std::process::Command::new(executable).args([
                format!("--profile-directory={profile}"),
                "--new-tab".into(),
                url.clone(),
            ]))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "无法启动 Chrome。".into())
        }
    }
}
fn query_history(path: &Path, query: &str) -> Result<Vec<serde_json::Value>, String> {
    let connection =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| "Chrome 历史暂时无法读取，请检查文件权限。")?;
    connection
        .busy_timeout(Duration::from_millis(100))
        .map_err(|_| "Chrome 历史读取失败。")?;
    let mut statement = connection
        .prepare(&history_query(query))
        .map_err(|_| "Chrome 历史数据库格式无效。")?;
    let rows = statement.query_map([],|row| Ok(serde_json::json!({"id":row.get::<_,i64>(0)?,"title":row.get::<_,String>(1)?,"url":row.get::<_,String>(2)?,"last_visit_time":row.get::<_,i64>(3)?}))).map_err(|_|"Chrome 历史读取失败。")?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Chrome 历史读取失败。".into())
}
pub fn read_history(path: &Path, query: &str) -> Result<Vec<serde_json::Value>, String> {
    if let Ok(rows) = query_history(path, query) {
        return Ok(rows);
    }
    let folder = std::env::temp_dir().join(format!(
        "jstools-chrome-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&folder).map_err(|_| "无法创建 Chrome 历史读取副本。")?;
    let cleanup = HistorySnapshot(folder);
    let snapshot = cleanup.0.join("History");
    for _ in 0..3 {
        let wal = path.with_file_name("History-wal");
        let stamp = |path: &Path| {
            fs::metadata(path)
                .ok()
                .map(|meta| (meta.len(), meta.modified().ok()))
        };
        let before = (stamp(path), stamp(&wal));
        fs::copy(path, &snapshot).map_err(|_| "Chrome 历史正在更新，请稍后重试。")?;
        let copied_wal = cleanup.0.join("History-wal");
        if copied_wal.exists() {
            let _ = fs::remove_file(&copied_wal);
        }
        if wal.exists() {
            fs::copy(&wal, &copied_wal).map_err(|_| "Chrome 历史正在更新，请稍后重试。")?;
        }
        if before != (stamp(path), stamp(&wal)) {
            continue;
        }
        if let Ok(rows) = query_history(&snapshot, query) {
            return Ok(rows);
        }
    }
    Err("Chrome 历史正在更新，请稍后重试。".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_names_match_chinese_pinyin_and_mixed_ascii() {
        for (name, full, initial) in [
            ("微信", "weixin", "wx"),
            ("腾讯QQ", "tengxunqq", "txqq"),
            ("Visual Studio Code", "visualstudiocode", "visualstudiocode"),
        ] {
            let values = aliases(name);
            assert_eq!(values, [full, initial]);
            assert!(crate::app_search::score(initial, name, &values).is_some());
        }
    }
    #[test]
    fn history_queries_use_local_sqlite_and_keep_unicode() {
        let path =
            std::env::temp_dir().join(format!("jstools-sqlite-test-{}.db", std::process::id()));
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE urls(id INTEGER,title TEXT,url TEXT,last_visit_time INTEGER,hidden INTEGER); INSERT INTO urls VALUES(1,'中文书签','https://example.com',100,0);").unwrap();
        }
        let rows = query_history(&path, "中文").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["title"], "中文书签");
        fs::remove_file(path).unwrap();
    }
}
