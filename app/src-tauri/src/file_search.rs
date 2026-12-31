use notify::Watcher;
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchFile {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub directory: bool,
    pub size: u64,
    pub modified: u64,
    #[serde(skip)]
    text: String,
}
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub scope: String,
    pub indexing: bool,
    pub restoring: bool,
    pub syncing: bool,
    pub full_access: bool,
    pub count: usize,
    pub elapsed_ms: u64,
    pub backend: String,
    pub warning: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub files: Vec<SearchFile>,
    pub total: usize,
    pub elapsed_ms: u64,
    pub status: IndexStatus,
}
#[derive(Default)]
struct Index {
    entries: HashMap<u64, SearchFile>,
    paths: HashMap<String, u64>,
    grams: HashMap<String, Vec<u64>>,
    next: u64,
    status: IndexStatus,
}
pub struct FileSearchState {
    index: Arc<Mutex<Index>>,
    generation: Arc<AtomicU64>,
    lifecycle: Mutex<()>,
    access: Mutex<IndexAccess>,
}
impl Default for FileSearchState {
    fn default() -> Self {
        Self {
            index: Arc::new(Mutex::new(Index::default())),
            generation: Arc::new(AtomicU64::new(0)),
            lifecycle: Mutex::new(()),
            access: Mutex::new(IndexAccess::default()),
        }
    }
}
fn grams(value: &str) -> HashSet<String> {
    let chars = value.chars().collect::<Vec<_>>();
    chars
        .windows(3)
        .map(|window| window.iter().collect())
        .collect()
}
fn search_text(name: &str) -> String {
    let mut pinyin = String::new();
    let mut initials = String::new();
    for character in name.chars() {
        if let Some(py) = character.to_pinyin() {
            pinyin.push_str(py.plain());
            initials.push(py.first_letter().chars().next().unwrap());
        } else {
            pinyin.push(character);
            initials.push(character);
        }
    }
    format!(
        "{} {} {}",
        name.to_lowercase(),
        pinyin.to_lowercase(),
        initials.to_lowercase()
    )
}
impl Index {
    #[cfg(target_os = "windows")]
    fn insert_fast(&mut self, path: PathBuf, name: String, directory: bool) {
        let path = path.to_string_lossy().into_owned();
        self.remove(&path);
        self.next += 1;
        let id = self.next;
        let text = search_text(&name);
        for gram in grams(&text) {
            self.grams.entry(gram).or_default().push(id);
        }
        self.paths.insert(path.clone(), id);
        self.entries.insert(
            id,
            SearchFile {
                id,
                name,
                path,
                directory,
                size: 0,
                modified: 0,
                text,
            },
        );
        self.status.count = self.entries.len();
    }
    fn remove(&mut self, path: &str) {
        if let Some(id) = self.paths.remove(path) {
            if let Some(entry) = self.entries.remove(&id) {
                for gram in grams(&entry.text) {
                    if let Some(ids) = self.grams.get_mut(&gram) {
                        if let Ok(at) = ids.binary_search(&id) {
                            ids.remove(at);
                        }
                        if ids.is_empty() {
                            self.grams.remove(&gram);
                        }
                    }
                }
            }
        }
    }
    fn insert(&mut self, path: &Path) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            self.remove(&path.to_string_lossy());
            return;
        };
        if meta.file_type().is_symlink() {
            return;
        }
        let Some(name) = path.file_name() else { return };
        let name = name.to_string_lossy().into_owned();
        let path = path.to_string_lossy().into_owned();
        if let Some(id) = self.paths.get(&path) {
            if self.entries.get(id).is_some_and(|entry| {
                entry.name == name
                    && entry.modified
                        == meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0)
                    && entry.size == meta.len()
            }) {
                return;
            }
        }
        self.remove(&path);
        self.next += 1;
        let id = self.next;
        let text = search_text(&name);
        for gram in grams(&text) {
            self.grams.entry(gram).or_default().push(id);
        }
        self.paths.insert(path.clone(), id);
        self.entries.insert(
            id,
            SearchFile {
                id,
                name,
                path,
                directory: meta.is_dir(),
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
                text,
            },
        );
        self.status.count = self.entries.len();
    }
    fn query_regex(
        &self,
        pattern: &str,
        kind: &str,
        sort: &str,
        offset: usize,
    ) -> Result<SearchResult, String> {
        let start = Instant::now();
        let regex = regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|e| format!("正则表达式无效：{e}"))?;
        let mut matched = self
            .entries
            .values()
            .filter(|entry| {
                (kind != "files" || !entry.directory)
                    && (kind != "folders" || entry.directory)
                    && regex.is_match(&entry.name)
            })
            .collect::<Vec<_>>();
        match sort {
            "modified" => matched
                .sort_unstable_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name))),
            "size" => {
                matched.sort_unstable_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)))
            }
            _ => matched.sort_unstable_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path))),
        }
        Ok(SearchResult {
            total: matched.len(),
            files: matched
                .into_iter()
                .skip(offset)
                .take(100)
                .cloned()
                .collect(),
            elapsed_ms: start.elapsed().as_millis() as u64,
            status: self.status.clone(),
        })
    }
    fn query(&self, query: &str, kind: &str, sort: &str, offset: usize) -> SearchResult {
        let start = Instant::now();
        let terms = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let wanted = terms
            .iter()
            .flat_map(|term| grams(term))
            .collect::<HashSet<_>>();
        let mut sets = Vec::new();
        for gram in &wanted {
            let Some(ids) = self.grams.get(gram) else {
                return SearchResult {
                    files: vec![],
                    total: 0,
                    elapsed_ms: start.elapsed().as_millis() as u64,
                    status: self.status.clone(),
                };
            };
            sets.push(ids);
        }
        sets.sort_by_key(|ids| ids.len());
        let mut matched = if let Some(smallest) = sets.first() {
            smallest
                .iter()
                .filter(|id| sets.iter().skip(1).all(|set| set.binary_search(id).is_ok()))
                .filter_map(|id| self.entries.get(id))
                .collect::<Vec<_>>()
        } else {
            self.entries.values().collect::<Vec<_>>()
        };
        matched.retain(|entry| {
            (kind != "files" || !entry.directory)
                && (kind != "folders" || entry.directory)
                && terms.iter().all(|term| entry.text.contains(term))
        });
        match sort {
            "modified" => matched
                .sort_unstable_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name))),
            "size" => {
                matched.sort_unstable_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)))
            }
            _ => matched.sort_unstable_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path))),
        }
        let total = matched.len();
        SearchResult {
            files: matched
                .into_iter()
                .skip(offset)
                .take(100)
                .cloned()
                .collect(),
            total,
            elapsed_ms: start.elapsed().as_millis() as u64,
            status: self.status.clone(),
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct IndexAccess {
    full_access: bool,
    selected_scope: Option<PathBuf>,
}
impl IndexAccess {
    fn permits(&self, path: &Path) -> bool {
        if !cfg!(target_os = "macos") || self.full_access {
            return true;
        }
        let home = scope_default();
        let protected = [
            "Desktop",
            "Documents",
            "Downloads",
            "Library",
            "Pictures",
            "Movies",
            "Music",
        ];
        let blocked = protected
            .iter()
            .any(|name| path.starts_with(home.join(name)))
            || path.starts_with("/Volumes");
        !blocked
            || self.selected_scope.as_ref().is_some_and(|root| {
                (protected
                    .iter()
                    .any(|name| root.starts_with(home.join(name)))
                    || root.starts_with("/Volumes"))
                    && path.starts_with(root)
            })
    }
}
fn full_disk_access_granted() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    // Full Disk Access has no request API. Opening the TCC database is a
    // permission-only probe: never read its contents, never request consent.
    [
        scope_default().join("Library/Application Support/com.apple.TCC/TCC.db"),
        PathBuf::from("/Library/Application Support/com.apple.TCC/TCC.db"),
    ]
    .iter()
    .any(|path| fs::File::open(path).is_ok())
}
fn load_access<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> IndexAccess {
    app.path()
        .app_data_dir()
        .ok()
        .and_then(|p| fs::read(p.join("file-index-access.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
fn save_access<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    access: &IndexAccess,
) -> Result<(), String> {
    let folder = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let temp = folder.join("file-index-access.tmp");
    fs::write(
        &temp,
        serde_json::to_vec(access).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    crate::persistence::replace(&temp, &folder.join("file-index-access.json"))
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn file_index_permissions(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if cfg!(target_os = "macos") {
        app.opener()
            .open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
                None::<&str>,
            )
            .map_err(|e| e.to_string())
    } else {
        Err("此权限入口仅用于 macOS。".into())
    }
}
fn scope_default() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
fn refresh_path(index: &Arc<Mutex<Index>>, path: &Path, access: &IndexAccess) {
    if !access.permits(path) {
        return;
    }
    if !path.exists() {
        let prefix = path.to_string_lossy().into_owned();
        let mut value = index.lock().unwrap();
        let remove = value
            .paths
            .keys()
            .filter(|p| *p == &prefix || Path::new(p).starts_with(path))
            .cloned()
            .collect::<Vec<_>>();
        for path in remove {
            value.remove(&path);
        }
        value.status.count = value.entries.len();
        return;
    }
    let known = index
        .lock()
        .unwrap()
        .paths
        .contains_key(&path.to_string_lossy().into_owned());
    index.lock().unwrap().insert(path);
    if path.is_dir() && !known {
        for entry in walkdir::WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| access.permits(entry.path()))
            .filter_map(Result::ok)
        {
            index.lock().unwrap().insert(entry.path());
        }
    }
}
fn save_cache<R: tauri::Runtime>(app: &tauri::AppHandle<R>, index: &Arc<Mutex<Index>>) {
    if let Ok(folder) = app.path().app_data_dir() {
        let _ = fs::create_dir_all(&folder);
        let value = index.lock().unwrap();
        if let Ok(bytes) = serde_json::to_vec(&(
            value.status.scope.clone(),
            value.entries.values().collect::<Vec<_>>(),
        )) {
            drop(value);
            let temp = folder.join("file-index.tmp");
            if fs::write(&temp, bytes).is_ok() {
                let _ = crate::persistence::replace(&temp, &folder.join("file-index.json"));
            }
        }
    }
}
struct CacheEntries<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
    index: &'a Arc<Mutex<Index>>,
}
impl<'de, R: tauri::Runtime> serde::de::DeserializeSeed<'de> for CacheEntries<'_, R> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}
impl<'de, R: tauri::Runtime> serde::de::Visitor<'de> for CacheEntries<'_, R> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("saved index entries")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let mut batch = Vec::with_capacity(2000);
        while let Some(mut entry) = seq.next_element::<SearchFile>()? {
            entry.text = search_text(&entry.name);
            batch.push(entry);
            if batch.len() == 2000 {
                restore_batch(self.index, &mut batch);
                let _ = self.app.emit("file-index-changed", ());
            }
        }
        restore_batch(self.index, &mut batch);
        Ok(())
    }
}
fn restore_batch(index: &Arc<Mutex<Index>>, batch: &mut Vec<SearchFile>) {
    let mut value = index.lock().unwrap();
    for mut entry in batch.drain(..) {
        // IDs are process-local. Assign ascending IDs so compact postings stay sorted.
        if value.paths.contains_key(&entry.path) {
            continue;
        }
        value.next += 1;
        entry.id = value.next;
        for gram in grams(&entry.text) {
            value.grams.entry(gram).or_default().push(entry.id);
        }
        value.paths.insert(entry.path.clone(), entry.id);
        value.entries.insert(entry.id, entry);
    }
    value.status.count = value.entries.len();
}
struct CacheRoot<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
    index: &'a Arc<Mutex<Index>>,
}
impl<'de, R: tauri::Runtime> serde::de::Visitor<'de> for CacheRoot<'_, R> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("saved index scope and entries")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let scope = seq
            .next_element::<String>()?
            .ok_or_else(|| serde::de::Error::custom("missing index scope"))?;
        {
            let mut value = self.index.lock().unwrap();
            value.status.scope = scope;
            value.status.restoring = true;
            value.status.backend = "正在分批恢复已保存索引".into();
        }
        seq.next_element_seed(CacheEntries {
            app: self.app,
            index: self.index,
        })?
        .ok_or_else(|| serde::de::Error::custom("missing entries"))?;
        Ok(())
    }
}
fn load_cache<R: tauri::Runtime>(app: &tauri::AppHandle<R>, index: &Arc<Mutex<Index>>) {
    use serde::Deserializer;
    if let Ok(folder) = app.path().app_data_dir() {
        if let Ok(file) = fs::File::open(folder.join("file-index.json")) {
            index.lock().unwrap().status.restoring = true;
            let mut deserializer = serde_json::Deserializer::from_reader(
                std::io::BufReader::with_capacity(1024 * 1024, file),
            );
            let result = deserializer
                .deserialize_tuple(2, CacheRoot { app, index })
                .and_then(|_| deserializer.end());
            let mut value = index.lock().unwrap();
            value.status.restoring = false;
            if let Err(error) = result {
                value.status.warning = Some(format!("索引缓存读取失败，原文件保留：{error}"));
            } else {
                value.status.backend = "已恢复本地索引".into();
            }
        }
    }
}
fn build<R: tauri::Runtime>(app: tauri::AppHandle<R>, scope: PathBuf, resume: bool) {
    let state = app.state::<FileSearchState>();
    let generation = state.generation.fetch_add(1, Ordering::Relaxed) + 1;
    let counter = state.generation.clone();
    let index = state.index.clone();
    let scope_text = scope.to_string_lossy().into_owned();
    let app_data = app.path().app_data_dir().ok();
    let access = state.access.lock().unwrap().clone();
    {
        let mut value = index.lock().unwrap();
        if value.status.scope != scope_text {
            *value = Index::default();
        }
        value.status = IndexStatus {
            scope: scope_text,
            indexing: !resume,
            syncing: resume,
            full_access: access.full_access,
            count: value.entries.len(),
            backend: if cfg!(target_os = "macos") {
                "Spotlight 预索引 + FSEvents + 内存三元组索引"
            } else {
                "文件系统索引 + ReadDirectoryChangesW + 内存三元组索引"
            }
            .into(),
            ..Default::default()
        };
    }
    let _ = app.emit("file-index-changed", ());
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut seen = HashSet::new();
        #[cfg(target_os = "windows")]
        let mut journal = crate::file_index_windows::query_journal(&scope).ok();
        let (tx, rx) = std::sync::mpsc::channel();
        let watcher = notify::recommended_watcher(move |result| {
            let _ = tx.send(result);
        });
        let mut watcher = watcher.ok();
        if watcher
            .as_mut()
            .is_none_or(|w| w.watch(&scope, notify::RecursiveMode::Recursive).is_err())
        {
            index.lock().unwrap().status.warning =
                Some("无法监听此目录的文件变更，请手动重建索引。".into());
        }
        #[cfg(target_os = "macos")]
        if !resume {
            use std::io::BufRead;
            if let Ok(mut child) = std::process::Command::new("/usr/bin/mdfind")
                .args(["-0", "-onlyin"])
                .arg(&scope)
                .arg("kMDItemFSName = '*'")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                if let Some(stdout) = child.stdout.take() {
                    let mut reader = std::io::BufReader::new(stdout);
                    let mut bytes = Vec::new();
                    loop {
                        bytes.clear();
                        if reader.read_until(0, &mut bytes).unwrap_or(0) == 0 {
                            break;
                        }
                        if counter.load(Ordering::Relaxed) != generation {
                            let _ = child.kill();
                            break;
                        }
                        if bytes.last() == Some(&0) {
                            bytes.pop();
                        }
                        let path = PathBuf::from(String::from_utf8_lossy(&bytes).into_owned());
                        if app_data
                            .as_ref()
                            .is_some_and(|folder| path.starts_with(folder))
                        {
                            continue;
                        }
                        if !access.permits(&path) {
                            continue;
                        }
                        seen.insert(path.to_string_lossy().into_owned());
                        index.lock().unwrap().insert(&path);
                    }
                }
                let _ = child.wait();
            }
        }
        #[allow(unused_mut)]
        let mut fast = false;
        #[cfg(target_os = "windows")]
        if !resume {
            match crate::file_index_windows::enumerate(&scope, || {
                counter.load(Ordering::Relaxed) != generation
            }) {
                Ok(files) => {
                    let mut value = index.lock().unwrap();
                    for (path, name, directory) in files {
                        if app_data
                            .as_ref()
                            .is_some_and(|folder| path.starts_with(folder))
                        {
                            continue;
                        }
                        if !access.permits(&path) {
                            continue;
                        }
                        seen.insert(path.to_string_lossy().into_owned());
                        value.insert_fast(path, name, directory);
                    }
                    value.status.backend =
                        "NTFS MFT + USN Journal / ReadDirectoryChangesW + 内存三元组索引".into();
                    fast = true;
                }
                Err(message) => index.lock().unwrap().status.warning = Some(message),
            }
        }
        let mut batch = Vec::new();
        let mut errors = 0usize;
        if !fast {
            for entry in walkdir::WalkDir::new(&scope)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    if !access.permits(entry.path()) {
                        return false;
                    }
                    !app_data
                        .as_ref()
                        .is_some_and(|folder| entry.path().starts_with(folder))
                })
            {
                if counter.load(Ordering::Relaxed) != generation {
                    return;
                }
                match entry {
                    Ok(entry) => {
                        seen.insert(entry.path().to_string_lossy().into_owned());
                        batch.push(entry.into_path())
                    }
                    Err(_) => errors += 1,
                };
                if batch.len() >= 500 {
                    let mut value = index.lock().unwrap();
                    for path in batch.drain(..) {
                        value.insert(&path);
                    }
                    value.status.elapsed_ms = start.elapsed().as_millis() as u64;
                    drop(value);
                    let _ = app.emit("file-index-changed", ());
                }
            }
        }
        if counter.load(Ordering::Relaxed) != generation {
            return;
        }
        {
            let mut value = index.lock().unwrap();
            for path in batch {
                value.insert(&path);
            }
            let removed = value
                .paths
                .keys()
                .filter(|path| access.permits(Path::new(path)) && !seen.contains(*path))
                .cloned()
                .collect::<Vec<_>>();
            for path in removed {
                value.remove(&path);
            }
            value.status.count = value.entries.len();
            value.status.indexing = false;
            value.status.syncing = false;
            value.status.elapsed_ms = start.elapsed().as_millis() as u64;
            if errors > 0 {
                value.status.warning = Some(format!("{errors} 个目录或文件无法访问，已跳过。"));
            }
        }
        if counter.load(Ordering::Relaxed) != generation {
            return;
        }
        save_cache(&app, &index);
        let _ = app.emit("file-index-changed", ());
        let mut last_cache = Instant::now();
        let mut cache_dirty = false;
        while counter.load(Ordering::Relaxed) == generation {
            #[cfg(target_os = "windows")]
            if fast {
                if let Some(ref mut cursor) = journal {
                    match crate::file_index_windows::read_journal(&scope, cursor) {
                        Ok(changes) => {
                            if !changes.is_empty() {
                                cache_dirty = true;
                                for change in changes {
                                    if app_data
                                        .as_ref()
                                        .is_some_and(|folder| change.path.starts_with(folder))
                                    {
                                        continue;
                                    }
                                    if change.removed {
                                        let mut value = index.lock().unwrap();
                                        let removed = value
                                            .paths
                                            .keys()
                                            .filter(|path| {
                                                Path::new(path).starts_with(&change.path)
                                            })
                                            .cloned()
                                            .collect::<Vec<_>>();
                                        for path in removed {
                                            value.remove(&path);
                                        }
                                        value.status.count = value.entries.len();
                                    } else {
                                        refresh_path(&index, &change.path, &access);
                                    }
                                }
                                let _ = app.emit("file-index-changed", ());
                            }
                        }
                        Err(message) => {
                            index.lock().unwrap().status.warning = Some(message);
                            journal = None;
                        }
                    }
                }
            }
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(event)) => {
                    let mut changed = false;
                    for path in event.paths {
                        if app_data
                            .as_ref()
                            .is_some_and(|folder| path.starts_with(folder))
                        {
                            continue;
                        }
                        refresh_path(&index, &path, &access);
                        if !access.permits(&path) {
                            continue;
                        }
                        changed = true;
                    }
                    if !changed {
                        continue;
                    }
                    cache_dirty = true;
                    let _ = app.emit("file-index-changed", ());
                }
                Ok(Err(_)) => {
                    index.lock().unwrap().status.warning =
                        Some("文件变更事件丢失，请点击重建索引。".into());
                    let _ = app.emit("file-index-changed", ());
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            if cache_dirty && last_cache.elapsed() >= Duration::from_secs(5) {
                save_cache(&app, &index);
                last_cache = Instant::now();
                cache_dirty = false;
            }
        }
    });
}
fn current_scope(state: &FileSearchState) -> PathBuf {
    let value = state.index.lock().unwrap();
    if value.status.scope.is_empty() {
        scope_default()
    } else {
        PathBuf::from(&value.status.scope)
    }
}
fn ensure_started<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> IndexStatus {
    let state = app.state::<FileSearchState>();
    let _serial = state.lifecycle.lock().unwrap();
    if state.generation.load(Ordering::Relaxed) == 0 {
        let mut access = load_access(app);
        if cfg!(target_os = "macos") {
            access.full_access = full_disk_access_granted();
        }
        *state.access.lock().unwrap() = access;
        load_cache(app, &state.index);
        let resume = !state.index.lock().unwrap().status.scope.is_empty();
        if resume {
            build(app.clone(), current_scope(&state), true);
        } else {
            state.generation.store(1, Ordering::Relaxed);
        }
    }
    if cfg!(target_os = "macos") {
        let granted = full_disk_access_granted();
        let changed = {
            let mut access = state.access.lock().unwrap();
            let changed = access.full_access != granted;
            access.full_access = granted;
            changed
        };
        if changed && !state.index.lock().unwrap().status.scope.is_empty() {
            build(app.clone(), current_scope(&state), true);
        }
    }
    let mut status = state.index.lock().unwrap().status.clone();
    status.full_access = state.access.lock().unwrap().full_access;
    status
}
#[tauri::command]
pub fn file_index_status(state: tauri::State<FileSearchState>) -> IndexStatus {
    let mut status = state.index.lock().unwrap().status.clone();
    status.full_access = full_disk_access_granted();
    status
}
#[tauri::command]
pub fn file_index_permission_status() -> bool {
    full_disk_access_granted()
}
#[tauri::command]
pub async fn file_index_ensure(app: tauri::AppHandle) -> Result<IndexStatus, String> {
    tauri::async_runtime::spawn_blocking(move || ensure_started(&app))
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn file_index_start(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<FileSearchState>();
        let _serial = state.lifecycle.lock().unwrap();
        if state.generation.load(Ordering::Relaxed) == 0 {
            let mut access = load_access(&app);
            if cfg!(target_os = "macos") {
                access.full_access = full_disk_access_granted();
            }
            *state.access.lock().unwrap() = access;
            load_cache(&app, &state.index);
        }
        if state.index.lock().unwrap().status.scope.is_empty() {
            return;
        }
        build(app.clone(), current_scope(&state), false);
    })
    .await
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn file_index_scope(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择文件索引目录")
            .pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(path) = path {
        let state = app.state::<FileSearchState>();
        let _serial = state.lifecycle.lock().unwrap();
        let mut access = load_access(&app);
        access.selected_scope = Some(path.clone());
        if cfg!(target_os = "macos") {
            access.full_access = full_disk_access_granted();
        }
        save_access(&app, &access)?;
        *state.access.lock().unwrap() = access;
        build(app.clone(), path, false);
    }
    Ok(())
}
#[tauri::command]
pub async fn file_search_query(
    app: tauri::AppHandle,
    query: String,
    kind: String,
    sort: String,
    offset: usize,
    regex_mode: Option<bool>,
) -> Result<SearchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<FileSearchState>();
        let value = state.index.lock().map_err(|_| "文件索引暂不可用。")?;
        let mut result = if regex_mode.unwrap_or(false) {
            value.query_regex(&query, &kind, &sort, offset)?
        } else {
            value.query(&query, &kind, &sort, offset)
        };
        drop(value);
        for file in &mut result.files {
            if file.size == 0 && state.access.lock().unwrap().permits(Path::new(&file.path)) {
                if let Ok(meta) = fs::metadata(&file.path) {
                    file.size = meta.len();
                    file.modified = meta
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|duration| duration.as_secs())
                        .unwrap_or(0);
                }
            }
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn file_search_open(
    app: tauri::AppHandle,
    state: tauri::State<FileSearchState>,
    id: u64,
    reveal: bool,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = state
        .index
        .lock()
        .unwrap()
        .entries
        .get(&id)
        .map(|e| e.path.clone())
        .ok_or("文件已不在索引中，请刷新。")?;
    if reveal {
        app.opener()
            .reveal_item_in_dir(path)
            .map_err(|e| e.to_string())
    } else {
        app.opener()
            .open_path(path, None::<&str>)
            .map_err(|e| e.to_string())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trigram_index_searches_multilingual_names_and_pinyin() {
        let folder = std::env::temp_dir().join(format!("jstools-index-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        for name in ["中文工程.json", "测试图片.png", "report.txt"] {
            fs::write(folder.join(name), b"test").unwrap()
        }
        let mut index = Index::default();
        for file in fs::read_dir(&folder).unwrap() {
            index.insert(&file.unwrap().path());
        }
        assert_eq!(index.query("中文", "all", "name", 0).total, 1);
        assert_eq!(index.query("zhongwen", "all", "name", 0).total, 1);
        assert_eq!(index.query("cs png", "all", "name", 0).total, 1);
        assert_eq!(index.query("report", "folders", "name", 0).total, 0);
        index.remove(&folder.join("report.txt").to_string_lossy());
        assert_eq!(index.query("report", "all", "name", 0).total, 0);
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn restart_restores_cache_and_reopening_does_not_restart_the_watcher() {
        let key = uuid::Uuid::new_v4().simple().to_string();
        let folder = std::env::temp_dir().join(format!("jstools-index-restart-{key}"));
        fs::create_dir_all(&folder).unwrap();
        let old = folder.join("中文工程.json");
        fs::write(&old, b"{}").unwrap();
        let make_app = || {
            let mut context = tauri::test::mock_context(tauri::test::noop_assets());
            context.config_mut().identifier = format!("com.jstools.index-test-{key}");
            let app = tauri::test::mock_builder().build(context).unwrap();
            app.manage(FileSearchState::default());
            app
        };
        let first = make_app();
        let state = first.state::<FileSearchState>();
        state.index.lock().unwrap().status.scope = folder.to_string_lossy().into_owned();
        state.index.lock().unwrap().insert(&old);
        save_cache(first.handle(), &state.index);
        let cache = first.path().app_data_dir().unwrap();
        assert!(cache.join("file-index.json").exists());
        drop(state);
        drop(first);
        fs::write(folder.join("离线新增.txt"), b"offline").unwrap();
        let restarted = make_app();
        let status = ensure_started(restarted.handle());
        assert!(!status.indexing);
        assert!(status.count >= 1);
        let state = restarted.state::<FileSearchState>();
        assert_eq!(
            state
                .index
                .lock()
                .unwrap()
                .query("zhongwen", "all", "name", 0)
                .total,
            1
        );
        let generation = state.generation.load(Ordering::Relaxed);
        for _ in 0..10 {
            ensure_started(restarted.handle());
        }
        assert_eq!(state.generation.load(Ordering::Relaxed), generation);
        let deadline = Instant::now() + Duration::from_secs(10);
        while state.index.lock().unwrap().status.syncing && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!state.index.lock().unwrap().status.syncing);
        assert_eq!(
            state
                .index
                .lock()
                .unwrap()
                .query("离线新增", "all", "name", 0)
                .total,
            1
        );
        state.generation.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(600));
        fs::remove_dir_all(folder).unwrap();
        fs::remove_dir_all(cache).unwrap();
    }
    #[test]
    fn safe_scan_requires_explicit_selection_for_protected_directories() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let home = scope_default();
        let safe = IndexAccess::default();
        assert!(!safe.permits(&home.join("Documents/test.txt")));
        assert!(!safe.permits(&home.join("Library/Mail/mail.db")));
        assert!(safe.permits(&home.join("work/test.txt")));
        let selected = IndexAccess {
            selected_scope: Some(home.join("Documents")),
            ..Default::default()
        };
        assert!(selected.permits(&home.join("Documents/test.txt")));
        assert!(!selected.permits(&home.join("Library/Mail/mail.db")));
    }
    #[test]
    fn regex_matches_names_case_insensitively_and_paginates() {
        let mut index = Index::default();
        for id in 0..250u64 {
            let name = format!("Report-{id:03}.JSON");
            index.entries.insert(
                id,
                SearchFile {
                    id,
                    name: name.clone(),
                    path: format!("/data/{name}"),
                    directory: false,
                    size: id,
                    modified: 0,
                    text: search_text(&name),
                },
            );
        }
        let a = index
            .query_regex(r"^report-\d+\.(json|yaml)$", "files", "name", 0)
            .unwrap();
        let b = index.query_regex(r"\.json$", "files", "name", 100).unwrap();
        assert_eq!(a.total, 250);
        assert_eq!(a.files.len(), 100);
        assert_eq!(b.files.len(), 100);
        assert!(a
            .files
            .iter()
            .all(|x| !b.files.iter().any(|y| y.id == x.id)));
        assert_eq!(
            index
                .query_regex("JSON$", "folders", "name", 0)
                .unwrap()
                .total,
            0
        );
        assert!(index
            .query_regex("[", "all", "name", 0)
            .err()
            .unwrap()
            .contains("正则"));
    }
    #[test]
    #[ignore = "Read-only verification of a user-specified existing cache"]
    fn real_large_cache_streams_and_remains_searchable() {
        use serde::Deserializer;
        let Some(path) = std::env::var_os("JSTOOLS_VERIFY_CACHE") else {
            return;
        };
        let app = tauri::test::mock_app();
        let index = Arc::new(Mutex::new(Index::default()));
        let started = Instant::now();
        let progress_index = index.clone();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let progress_done = done.clone();
        let progress = std::thread::spawn(move || {
            while !progress_done.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(2));
                let started = Instant::now();
                let value = progress_index.lock().unwrap();
                println!(
                    "Restored {} entries; status lock {} ms",
                    value.entries.len(),
                    started.elapsed().as_millis()
                );
            }
        });
        let file = fs::File::open(path).unwrap();
        let mut decoder = serde_json::Deserializer::from_reader(std::io::BufReader::with_capacity(
            1024 * 1024,
            file,
        ));
        decoder
            .deserialize_tuple(
                2,
                CacheRoot {
                    app: app.handle(),
                    index: &index,
                },
            )
            .unwrap();
        decoder.end().unwrap();
        done.store(true, Ordering::Relaxed);
        progress.join().unwrap();
        let value = index.lock().unwrap();
        println!(
            "Complete: {} entries in {} ms; xiaodong matches {}",
            value.entries.len(),
            started.elapsed().as_millis(),
            value.query("xiaodong", "all", "name", 0).total
        );
        assert!(value.entries.len() > 1_000_000);
        assert!(value.query("xiaodong", "all", "name", 0).total > 0);
    }
    #[test]
    fn indexed_query_on_100000_files() {
        let mut index = Index::default();
        for id in 0..100000u64 {
            let name = format!("document-{id:06}.txt");
            let text = search_text(&name);
            for gram in grams(&text) {
                index.grams.entry(gram).or_default().push(id);
            }
            index.entries.insert(
                id,
                SearchFile {
                    id,
                    name,
                    path: format!("/data/document-{id:06}.txt"),
                    directory: false,
                    size: id,
                    modified: 0,
                    text,
                },
            );
        }
        let result = index.query("document-099999", "files", "name", 0);
        println!(
            "100000 indexed records: selective query {} ms",
            result.elapsed_ms
        );
        assert_eq!(result.total, 1);
        assert!(
            result.elapsed_ms < 500,
            "query took {}ms",
            result.elapsed_ms
        );
    }
}
