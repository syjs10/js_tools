use crate::settings::{Retention, SettingsState};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager};

const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_RECENT: usize = 200;
const MAX_FAVORITES: usize = 50;
const RECENT_INPUT_MS: u64 = 60_000;

#[derive(Default)]
struct ObservedClipboard {
    version: Option<String>,
    text: Option<String>,
    copied_at: Option<u64>,
}
#[derive(Default)]
pub struct RecentClipboard(Mutex<ObservedClipboard>);

impl ObservedClipboard {
    fn observe(
        &mut self,
        version: String,
        payload: Option<&Payload>,
        baseline_at: Option<u64>,
        now: u64,
    ) {
        if self.version.as_ref() == Some(&version) {
            return;
        }
        let first = self.version.is_none();
        self.version = Some(version);
        self.text = payload
            .filter(|value| {
                value.kind == ClipboardKind::Text
                    && !value.text.trim().is_empty()
                    && value.text.len() <= MAX_TEXT_BYTES
            })
            .map(|value| value.text.clone());
        self.copied_at = if self.text.is_some() {
            if first {
                baseline_at
            } else {
                Some(now)
            }
        } else {
            None
        };
    }
    fn recent(&self, now: u64) -> Option<String> {
        let copied_at = self.copied_at?;
        if now.checked_sub(copied_at)? <= RECENT_INPUT_MS {
            self.text.clone()
        } else {
            None
        }
    }
}

fn sample_current(
    app: &tauri::AppHandle,
    state: &ClipboardHistory,
    enabled: bool,
    previous: Option<&str>,
    now: u64,
) -> Result<(String, Option<Payload>), String> {
    let recent = app.state::<RecentClipboard>();
    let mut observed = recent.0.lock().map_err(|_| "当前剪贴板暂不可用。")?;
    // Serialize system reads with the observer: a delayed poll must not replace a newer wake-up sample.
    let (version, payload) = platform::read(enabled, previous)?;
    let baseline_at = if observed.version.is_none() {
        let history = state.history.lock().map_err(|_| "剪贴板历史暂不可用。")?;
        payload.as_ref().and_then(|value| {
            history
                .entries
                .first()
                .filter(|entry| entry.kind == ClipboardKind::Text && entry.text == value.text)
                .map(|entry| entry.copied_at)
        })
    } else {
        None
    };
    observed.observe(version.clone(), payload.as_ref(), baseline_at, now);
    Ok((version, payload))
}

#[tauri::command]
pub async fn recent_clipboard_input(app: tauri::AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ClipboardHistory>();
        let settings = app
            .state::<SettingsState>()
            .value
            .lock()
            .map_err(|_| "设置暂不可用。")?
            .clipboard
            .clone();
        if !state
            .history
            .lock()
            .map_err(|_| "剪贴板历史暂不可用。")?
            .enabled
            || settings.retention.text == 0
            || state.load_failed
        {
            return Ok(None);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        // Sample the current system clipboard too, so an image, file or concealed copy cannot reuse older text.
        sample_current(&app, &state, true, None, now)?;
        Ok(app
            .state::<RecentClipboard>()
            .0
            .lock()
            .map_err(|_| "当前剪贴板暂不可用。")?
            .recent(now))
    })
    .await
    .map_err(|_| "读取最近剪贴板内容失败。".to_string())?
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardKind {
    #[default]
    Text,
    Image,
    File,
}

#[derive(Clone)]
pub(super) struct Payload {
    kind: ClipboardKind,
    text: String,
    image: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SourceApp {
    pub name: String,
    pub bundle_id: Option<String>,
    pub icon: Option<String>,
    pub inferred: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub copied_at: u64,
    pub favorite: bool,
    pub copy_count: u32,
    #[serde(default)]
    pub kind: ClipboardKind,
    #[serde(default)]
    pub image_base64: Option<String>,
    #[serde(default)]
    pub source_app: Option<SourceApp>,
}

fn public_entry(entry: &ClipboardEntry) -> ClipboardEntry {
    let mut result = ClipboardEntry {
        id: entry.id,
        text: entry.text.clone(),
        copied_at: entry.copied_at,
        favorite: entry.favorite,
        copy_count: entry.copy_count,
        kind: entry.kind,
        image_base64: None,
        source_app: entry.source_app.clone(),
    };
    if result.kind == ClipboardKind::File {
        result.text = result
            .text
            .lines()
            .map(crate::file_preview::display_name)
            .collect::<Vec<_>>()
            .join("\n");
    }
    result
}
fn matches_entry(entry: &ClipboardEntry, terms: &[String], filter: &str) -> bool {
    let kind_matches = match filter {
        "favorites" => entry.favorite,
        "images" => entry.kind == ClipboardKind::Image,
        "files" => entry.kind == ClipboardKind::File,
        "links" => {
            entry.kind == ClipboardKind::Text && {
                let text = entry.text.trim().to_lowercase();
                (text.starts_with("https://") || text.starts_with("http://"))
                    && !text.chars().any(char::is_whitespace)
            }
        }
        _ => true,
    };
    if !kind_matches {
        return false;
    }
    if terms.is_empty() {
        return true;
    }
    let text = if entry.kind == ClipboardKind::File {
        entry
            .text
            .lines()
            .map(crate::file_preview::display_name)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        entry.text.clone()
    };
    let searchable = format!(
        "{} {}",
        text,
        entry
            .source_app
            .as_ref()
            .map_or("", |source| source.name.as_str())
    )
    .to_lowercase();
    terms.iter().all(|term| searchable.contains(term))
}

fn keep_entry(entry: &ClipboardEntry, now: u64, retention: &Retention) -> bool {
    if entry.favorite {
        return true;
    }
    let days = match entry.kind {
        ClipboardKind::Text => retention.text,
        ClipboardKind::Image => retention.image,
        ClipboardKind::File => retention.file,
    };
    days == u32::MAX
        || (days != 0 && now.saturating_sub(entry.copied_at) < u64::from(days) * 86400000)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct History {
    entries: Vec<ClipboardEntry>,
    enabled: bool,
    next_id: u64,
    max_entries: usize,
    revision: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            enabled: true,
            next_id: 1,
            max_entries: MAX_RECENT,
            revision: 0,
        }
    }
}

impl History {
    #[cfg(test)]
    fn record(&mut self, text: String, now: u64) -> bool {
        self.record_payload(
            Payload {
                kind: ClipboardKind::Text,
                text,
                image: None,
            },
            now,
        )
    }
    #[cfg(test)]
    fn record_payload(&mut self, payload: Payload, now: u64) -> bool {
        self.record_from(payload, now, None)
    }
    fn record_from(&mut self, payload: Payload, now: u64, source_app: Option<SourceApp>) -> bool {
        let Payload { text, kind, image } = payload;
        if !self.enabled
            || text.trim().is_empty()
            || text.len() > MAX_TEXT_BYTES
            || image
                .as_ref()
                .is_some_and(|data| data.len() > 12 * 1024 * 1024)
        {
            return false;
        }
        let entry = if let Some(index) = self.entries.iter().position(|entry| {
            entry.kind == kind && entry.text == text && entry.image_base64 == image
        }) {
            let mut entry = self.entries.remove(index);
            entry.copied_at = now;
            entry.copy_count = entry.copy_count.saturating_add(1);
            entry.source_app = source_app;
            entry
        } else {
            let id = self.next_id;
            self.next_id = self.next_id.saturating_add(1);
            ClipboardEntry {
                id,
                text,
                copied_at: now,
                favorite: false,
                copy_count: 1,
                kind,
                image_base64: image,
                source_app,
            }
        };
        self.entries.insert(0, entry);
        self.trim();
        true
    }

    fn prune(&mut self, now: u64, retention: &Retention) -> bool {
        let old = self.entries.len();
        self.entries
            .retain(|entry| keep_entry(entry, now, retention));
        old != self.entries.len()
    }
    fn trim(&mut self) {
        if self.max_entries == 0 {
            return;
        }
        let mut recent = 0;
        self.entries.retain(|entry| {
            if entry.favorite {
                true
            } else {
                recent += 1;
                recent <= self.max_entries
            }
        });
    }

    fn favorite(&mut self, id: u64, favorite: bool) -> Result<(), String> {
        if favorite
            && self.entries.iter().filter(|entry| entry.favorite).count() >= MAX_FAVORITES
            && self
                .entries
                .iter()
                .any(|entry| entry.id == id && !entry.favorite)
        {
            return Err("最多收藏 50 条，请先取消部分收藏。".into());
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| "这条记录已不存在。".to_string())?;
        entry.favorite = favorite;
        self.trim();
        Ok(())
    }
}

pub struct ClipboardHistory {
    history: Mutex<History>,
    path: PathBuf,
    error: Mutex<Option<String>>,
    load_failed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardSnapshot {
    entries: Vec<ClipboardEntry>,
    enabled: bool,
    error: Option<String>,
    total: usize,
    history_count: usize,
    favorite_count: usize,
    recent_count: usize,
    has_more: bool,
    revision: u64,
    reset: bool,
}

impl ClipboardHistory {
    #[cfg(test)]
    fn snapshot(&self) -> Result<ClipboardSnapshot, String> {
        self.page("", "all", 0, 50, None)
    }
    fn page(
        &self,
        query: &str,
        filter: &str,
        offset: usize,
        limit: usize,
        revision: Option<u64>,
    ) -> Result<ClipboardSnapshot, String> {
        let history = self.history.lock().map_err(|_| "剪贴板历史暂不可用。")?;
        let reset = offset > 0 && revision != Some(history.revision);
        let offset = if reset { 0 } else { offset };
        let limit = limit.clamp(1, 50);
        let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        let matches = history
            .entries
            .iter()
            .filter(|entry| matches_entry(entry, &terms, filter))
            .collect::<Vec<_>>();
        let entries = matches
            .iter()
            .skip(offset)
            .take(limit)
            .map(|entry| public_entry(entry))
            .collect::<Vec<_>>();
        let total = matches.len();
        Ok(ClipboardSnapshot {
            entries,
            enabled: history.enabled,
            error: self
                .error
                .lock()
                .map_err(|_| "剪贴板状态暂不可用。")?
                .clone(),
            total,
            history_count: history.entries.len(),
            favorite_count: history
                .entries
                .iter()
                .filter(|entry| entry.favorite)
                .count(),
            recent_count: history
                .entries
                .iter()
                .filter(|entry| !entry.favorite)
                .count(),
            has_more: offset.saturating_add(limit) < total,
            revision: history.revision,
            reset,
        })
    }

    fn save(&self, history: &History) -> Result<(), String> {
        let temporary = self.path.with_extension("json.tmp");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|_| "无法保存剪贴板历史，请检查应用数据目录。")?;
        use std::io::Write;
        file.write_all(&serde_json::to_vec(history).map_err(|_| "剪贴板历史序列化失败。")?)
            .and_then(|_| file.sync_all())
            .map_err(|_| "剪贴板历史写入失败。")?;
        fs::rename(&temporary, &self.path).map_err(|_| "剪贴板历史保存失败。".to_string())
    }

    fn update(
        &self,
        action: impl FnOnce(&mut History) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.load_failed {
            return Err(
                "历史文件读取失败，已停止记录以保留原文件；请检查应用数据目录后重启。".into(),
            );
        }
        let mut current = self.history.lock().map_err(|_| "剪贴板历史暂不可用。")?;
        let mut next = current.clone();
        action(&mut next)?;
        next.revision = next.revision.saturating_add(1);
        self.save(&next)?;
        *current = next;
        Ok(())
    }
}

#[tauri::command]
pub fn clipboard_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    query: Option<String>,
    filter: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
    revision: Option<u64>,
) -> Result<ClipboardSnapshot, String> {
    prune_now(&app)?;
    let filter = filter.as_deref().unwrap_or("all");
    if !["all", "favorites", "links", "images", "files"].contains(&filter) {
        return Err("筛选类型无效。".into());
    }
    state.page(
        query.as_deref().unwrap_or(""),
        filter,
        offset.unwrap_or(0),
        limit.unwrap_or(50),
        revision,
    )
}

#[tauri::command]
pub fn clipboard_favorite(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    id: u64,
    favorite: bool,
) -> Result<(), String> {
    state.update(|history| history.favorite(id, favorite))?;
    let _ = app.emit("clipboard-history-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clipboard_delete(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    id: u64,
) -> Result<(), String> {
    state.update(|history| {
        history.entries.retain(|entry| entry.id != id);
        Ok(())
    })?;
    let _ = app.emit("clipboard-history-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clipboard_clear(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
) -> Result<(), String> {
    state.update(|history| {
        history.entries.retain(|entry| entry.favorite);
        Ok(())
    })?;
    let _ = app.emit("clipboard-history-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clipboard_set_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    enabled: bool,
) -> Result<(), String> {
    state.update(|history| {
        history.enabled = enabled;
        Ok(())
    })?;
    let _ = app.emit("clipboard-history-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clipboard_copy(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    id: u64,
) -> Result<(), String> {
    prune_now(&app)?;
    let entry = state
        .history
        .lock()
        .map_err(|_| "剪贴板历史暂不可用。")?
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .cloned()
        .ok_or("这条记录已不存在。")?;
    platform::write_entry(&entry)
}

#[tauri::command]
pub async fn clipboard_paste(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
) -> Result<(), String> {
    if window.label() != "main" && !window.label().starts_with("tool-editor-") {
        return Err("只能从剪贴板面板粘贴。".into());
    }
    let restore = window.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let paste = app.state::<crate::clipboard_paste::PasteState>();
        let _guard = paste.begin()?;
        prune_now(&app)?;
        let state = app.state::<ClipboardHistory>();
        let entry = state
            .history
            .lock()
            .map_err(|_| "剪贴板历史暂不可用。")?
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .cloned()
            .ok_or("这条记录已不存在。")?;
        paste.paste(
            &app,
            || platform::write_entry(&entry),
            || {
                window.hide().map_err(|error| error.to_string())?;
                if window.label() != "main" {
                    if let Some(main) = app.get_webview_window("main") {
                        main.hide().map_err(|error| error.to_string())?;
                    }
                }
                Ok(())
            },
        )
    })
    .await
    .map_err(|_| "粘贴任务失败，请重试。".to_string())?;
    if result.is_err() && !restore.is_visible().unwrap_or(false) {
        let _ = restore.show();
        let _ = restore.set_focus();
    }
    result
}
#[tauri::command]
pub fn clipboard_preview(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    id: u64,
) -> Result<Option<String>, String> {
    prune_now(&app)?;
    let history = state.history.lock().map_err(|_| "剪贴板历史暂不可用。")?;
    let entry = history
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .ok_or("这条记录已不存在。")?;
    Ok(entry
        .image_base64
        .as_ref()
        .map(|data| format!("data:image/png;base64,{data}")))
}

#[tauri::command]
pub async fn clipboard_file_preview(
    app: tauri::AppHandle,
    state: tauri::State<'_, ClipboardHistory>,
    id: u64,
    index: usize,
) -> Result<crate::file_preview::FilePreview, String> {
    prune_now(&app)?;
    let path = {
        let history = state.history.lock().map_err(|_| "剪贴板历史暂不可用。")?;
        let entry = history
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .ok_or("这条记录已不存在。")?;
        if entry.kind != ClipboardKind::File {
            return Err("这条记录不是文件。".into());
        }
        std::path::PathBuf::from(entry.text.lines().nth(index).ok_or("文件记录已不存在。")?)
    };
    tauri::async_runtime::spawn_blocking(move || crate::file_preview::read(&path))
        .await
        .map_err(|_| "文件预览失败。".to_string())?
}
pub fn prune_now(app: &tauri::AppHandle) -> Result<(), String> {
    let settings = app
        .state::<SettingsState>()
        .value
        .lock()
        .map_err(|_| "设置暂不可用。")?
        .clipboard
        .clone();
    let state = app.state::<ClipboardHistory>();
    if state.load_failed {
        return Ok(());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut next = state.history.lock().map_err(|_| "历史暂不可用。")?;
    let needs_update = next.max_entries != settings.max_entries
        || next
            .entries
            .iter()
            .any(|entry| !keep_entry(entry, now, &settings.retention))
        || (settings.max_entries != 0
            && next.entries.iter().filter(|entry| !entry.favorite).count() > settings.max_entries);
    if !needs_update {
        return Ok(());
    }
    let mut updated = next.clone();
    let old_len = updated.entries.len();
    updated.max_entries = settings.max_entries;
    let expired = updated.prune(now, &settings.retention);
    updated.trim();
    if expired || updated.entries.len() != old_len || updated.max_entries != next.max_entries {
        updated.revision = updated.revision.saturating_add(1);
        state.save(&updated)?;
        *next = updated;
        let _ = app.emit("clipboard-history-changed", ());
    }
    Ok(())
}

pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let directory = app.path().app_data_dir()?;
    fs::create_dir_all(&directory)?;
    let path = directory.join("clipboard-history.json");
    let loaded = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<History>(&bytes)
            .map_err(|_| "历史文件格式无效，已暂停记录并保留原文件。".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
        Err(_) => Err("无法读取历史文件，已暂停记录并保留原文件。".into()),
    };
    let load_failed = loaded.is_err();
    let error = loaded.as_ref().err().cloned();
    let mut history = loaded.unwrap_or_else(|_| History {
        enabled: false,
        ..History::default()
    });
    history.next_id = history.next_id.max(
        history
            .entries
            .iter()
            .map(|entry| entry.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1),
    );
    let settings = app
        .state::<SettingsState>()
        .value
        .lock()
        .unwrap()
        .clipboard
        .clone();
    history.max_entries = settings.max_entries;
    history.prune(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        &settings.retention,
    );
    history.trim();
    app.manage(ClipboardHistory {
        history: Mutex::new(history),
        path,
        error: Mutex::new(error),
        load_failed,
    });
    app.manage(RecentClipboard::default());
    // Establish a baseline at startup without treating an old system clipboard as a fresh copy.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let _ = sample_current(
        app.handle(),
        &app.state::<ClipboardHistory>(),
        true,
        None,
        now,
    );
    let app = app.handle().clone();
    std::thread::Builder::new()
        .name("clipboard-history".into())
        .spawn(move || {
            let mut previous = app
                .state::<RecentClipboard>()
                .0
                .lock()
                .ok()
                .and_then(|value| value.version.clone());
            let mut ticks = 0;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                app.state::<crate::clipboard_paste::PasteState>().observe();
                ticks += 1;
                if ticks % 60 == 0 {
                    if let Err(error) = prune_now(&app) {
                        *app.state::<ClipboardHistory>().error.lock().unwrap() = Some(error);
                    }
                }
                let state = app.state::<ClipboardHistory>();
                if state.load_failed {
                    continue;
                }
                let enabled = state
                    .history
                    .lock()
                    .map(|history| history.enabled)
                    .unwrap_or(false);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                match sample_current(&app, &state, enabled, previous.as_deref(), now) {
                    Ok((version, text)) => {
                        let changed = previous.as_ref() != Some(&version);
                        previous = Some(version);
                        let mut notify = false;
                        if let Ok(mut error) = state.error.lock() {
                            notify = error.take().is_some();
                        }
                        if changed && enabled {
                            if let Some(text) = text {
                                let now = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_millis() as u64;
                                let retention = app
                                    .state::<SettingsState>()
                                    .value
                                    .lock()
                                    .unwrap()
                                    .clipboard
                                    .retention
                                    .clone();
                                let days = match text.kind {
                                    ClipboardKind::Text => retention.text,
                                    ClipboardKind::Image => retention.image,
                                    ClipboardKind::File => retention.file,
                                };
                                if days != 0
                                    && !text.text.trim().is_empty()
                                    && text.text.len() <= MAX_TEXT_BYTES
                                {
                                    let source_app = platform::source_app();
                                    match state.update(|history| {
                                        history.record_from(text, now, source_app);
                                        Ok(())
                                    }) {
                                        Ok(()) => notify = true,
                                        Err(error) => {
                                            if let Ok(mut current) = state.error.lock() {
                                                *current = Some(error);
                                            }
                                            notify = true;
                                        }
                                    }
                                }
                            }
                        }
                        if notify {
                            let _ = app.emit("clipboard-history-changed", ());
                        }
                    }
                    Err(message) => {
                        if let Ok(mut error) = state.error.lock() {
                            if error.as_ref() != Some(&message) {
                                *error = Some(message);
                                let _ = app.emit("clipboard-history-changed", ());
                            }
                        }
                    }
                }
            }
        })?;
    Ok(())
}

#[cfg(target_os = "macos")]
#[path = "clipboard_macos.rs"]
mod platform;

#[cfg(target_os = "windows")]
mod platform {
    pub fn source_app() -> Option<super::SourceApp> {
        None
    }
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
        fn GetDesktopWindow() -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalAlloc(flags: u32, size: usize) -> *mut c_void;
        fn GlobalSize(memory: *mut c_void) -> usize;
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    }
    struct Board;
    impl Drop for Board {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    fn open() -> Result<Board, String> {
        if unsafe { OpenClipboard(GetDesktopWindow()) } == 0 {
            Err("系统剪贴板正忙，请稍后重试。".into())
        } else {
            Ok(Board)
        }
    }
    pub fn read(
        enabled: bool,
        previous: Option<&str>,
    ) -> Result<(String, Option<super::Payload>), String> {
        let version = unsafe { GetClipboardSequenceNumber() }.to_string();
        if !enabled || previous == Some(version.as_str()) {
            return Ok((version, None));
        }
        let _board = open()?;
        if unsafe { IsClipboardFormatAvailable(13) } == 0 {
            return Ok((version, None));
        }
        unsafe {
            let handle = GetClipboardData(13);
            let pointer = GlobalLock(handle) as *const u16;
            if pointer.is_null() {
                return Err("无法读取系统剪贴板。".into());
            }
            let length = GlobalSize(handle) / 2;
            if length > super::MAX_TEXT_BYTES {
                GlobalUnlock(handle);
                return Ok((version, None));
            }
            let data = std::slice::from_raw_parts(pointer, length);
            let end = data.iter().position(|value| *value == 0).unwrap_or(length);
            let text = String::from_utf16_lossy(&data[..end]);
            GlobalUnlock(handle);
            Ok((
                version,
                Some(super::Payload {
                    kind: super::ClipboardKind::Text,
                    text,
                    image: None,
                }),
            ))
        }
    }
    pub fn write_entry(entry: &super::ClipboardEntry) -> Result<(), String> {
        if entry.kind != super::ClipboardKind::Text {
            return Err("此平台暂不支持图片或文件复制。".into());
        }
        let text = &entry.text;
        let _board = open()?;
        let data: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = GlobalAlloc(2, data.len() * 2);
            if handle.is_null() {
                return Err("剪贴板内存分配失败。".into());
            }
            let pointer = GlobalLock(handle) as *mut u16;
            if pointer.is_null() {
                GlobalFree(handle);
                return Err("剪贴板写入失败。".into());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), pointer, data.len());
            GlobalUnlock(handle);
            if EmptyClipboard() == 0 || SetClipboardData(13, handle).is_null() {
                GlobalFree(handle);
                return Err("剪贴板写入失败。".into());
            }
            Ok(())
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn source_app() -> Option<super::SourceApp> {
        None
    }
    use std::{
        hash::{Hash, Hasher},
        io::Write,
        process::{Command, Stdio},
    };
    pub fn read(
        enabled: bool,
        previous: Option<&str>,
    ) -> Result<(String, Option<super::Payload>), String> {
        if !enabled {
            return Ok((previous.unwrap_or("paused").into(), None));
        }
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let output = if wayland {
            Command::new("wl-paste")
                .args(["--no-newline", "--type", "text"])
                .output()
        } else {
            Command::new("xclip")
                .args(["-selection", "clipboard", "-o"])
                .output()
        }
        .map_err(|_| "读取剪贴板需要安装 wl-clipboard（Wayland）或 xclip（X11）。")?;
        if !output.status.success() {
            return Ok(("empty".into(), None));
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        output.stdout.hash(&mut hasher);
        let version = hasher.finish().to_string();
        let text = if previous != Some(version.as_str()) {
            String::from_utf8(output.stdout).ok()
        } else {
            None
        };
        Ok((
            version,
            text.map(|text| super::Payload {
                kind: super::ClipboardKind::Text,
                text,
                image: None,
            }),
        ))
    }
    pub fn write_entry(entry: &super::ClipboardEntry) -> Result<(), String> {
        if entry.kind != super::ClipboardKind::Text {
            return Err("此平台暂不支持图片或文件复制。".into());
        }
        let text = &entry.text;
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let mut command = if wayland {
            Command::new("wl-copy")
        } else {
            let mut command = Command::new("xclip");
            command.args(["-selection", "clipboard"]);
            command
        };
        let mut child = command
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| "写入剪贴板需要安装 wl-clipboard 或 xclip。")?;
        child
            .stdin
            .take()
            .ok_or("剪贴板写入失败。")?
            .write_all(text.as_bytes())
            .map_err(|_| "剪贴板写入失败。")?;
        if child.wait().map_err(|_| "剪贴板写入失败。")?.success() {
            Ok(())
        } else {
            Err("剪贴板写入失败。".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text_payload(text: &str) -> Payload {
        Payload {
            kind: ClipboardKind::Text,
            text: text.into(),
            image: None,
        }
    }
    #[test]
    fn recent_clipboard_uses_copy_time_and_never_refreshes_age_on_read() {
        let mut observed = ObservedClipboard::default();
        observed.observe("baseline".into(), Some(&text_payload("old")), None, 100_000);
        assert!(observed.recent(100_000).is_none());
        observed.observe(
            "copy".into(),
            Some(&text_payload("{\n\"a\":1\n}")),
            None,
            110_000,
        );
        assert_eq!(observed.recent(170_000).as_deref(), Some("{\n\"a\":1\n}"));
        assert!(observed.recent(170_001).is_none());
        observed.observe(
            "copy".into(),
            Some(&text_payload("{\n\"a\":1\n}")),
            None,
            180_000,
        );
        assert!(observed.recent(180_000).is_none());
        observed.observe(
            "recopy".into(),
            Some(&text_payload("{\n\"a\":1\n}")),
            None,
            180_000,
        );
        assert!(observed.recent(180_000).is_some());
    }
    #[test]
    fn existing_clipboard_requires_known_copy_time_and_current_text_type() {
        let mut observed = ObservedClipboard::default();
        observed.observe(
            "1".into(),
            Some(&text_payload("recent")),
            Some(50_000),
            100_000,
        );
        assert_eq!(observed.recent(100_000).as_deref(), Some("recent"));
        for (version, payload) in [
            ("2", None),
            (
                "3",
                Some(Payload {
                    kind: ClipboardKind::Image,
                    text: "image".into(),
                    image: Some("AA==".into()),
                }),
            ),
            (
                "4",
                Some(Payload {
                    kind: ClipboardKind::File,
                    text: "/tmp/report.json".into(),
                    image: None,
                }),
            ),
            ("5", Some(text_payload(" \n "))),
        ] {
            observed.observe(version.into(), payload.as_ref(), None, 100_001);
            assert!(observed.recent(100_001).is_none());
        }
        let mut expired = ObservedClipboard::default();
        expired.observe("1".into(), Some(&text_payload("old")), Some(1), 100_000);
        assert!(expired.recent(100_000).is_none());
        let mut future = ObservedClipboard::default();
        future.observe(
            "1".into(),
            Some(&text_payload("future")),
            Some(100_001),
            100_000,
        );
        assert!(future.recent(100_000).is_none());
    }
    #[test]
    fn custom_capacity_and_unlimited_preserve_favorites_and_migrate_old_history() {
        let mut history: History =
            serde_json::from_str(r#"{"entries":[],"enabled":true,"nextId":1}"#).unwrap();
        assert_eq!(history.max_entries, 200);
        history.max_entries = 0;
        for index in 0..325 {
            history.record(format!("record {index}"), index);
        }
        assert_eq!(history.entries.len(), 325);
        history.favorite(1, true).unwrap();
        history.max_entries = 3;
        history.trim();
        assert_eq!(history.entries.len(), 4);
        assert_eq!(
            history
                .entries
                .iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            vec![325, 324, 323, 1]
        );
        history.favorite(1, false).unwrap();
        assert_eq!(history.entries.len(), 3);
    }
    #[test]
    fn paginated_history_returns_fifty_entries_and_searches_beyond_first_page() {
        let (folder, store) = test_store();
        store
            .update(|history| {
                history.max_entries = 0;
                for index in 0..125 {
                    history.record(format!("record {index:03}"), index);
                }
                history.favorite(1, true)?;
                Ok(())
            })
            .unwrap();
        let first = store.page("", "all", 0, 500, None).unwrap();
        let second = store.page("", "all", 50, 50, Some(first.revision)).unwrap();
        let last = store
            .page("", "all", 100, 50, Some(first.revision))
            .unwrap();
        assert_eq!(
            (
                first.entries.len(),
                second.entries.len(),
                last.entries.len()
            ),
            (50, 50, 25)
        );
        assert!(first.has_more && second.has_more && !last.has_more);
        assert_eq!(
            (
                first.total,
                first.history_count,
                first.favorite_count,
                first.recent_count
            ),
            (125, 125, 1, 124)
        );
        let ids = first
            .entries
            .iter()
            .chain(&second.entries)
            .chain(&last.entries)
            .map(|entry| entry.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, (1..=125).rev().collect::<Vec<_>>());
        let found = store.page("record 000", "all", 0, 50, None).unwrap();
        assert_eq!(found.entries[0].id, 1);
        assert_eq!(found.total, 1);
        let favorites = store.page("", "favorites", 0, 50, None).unwrap();
        assert_eq!(favorites.entries[0].id, 1);
        assert_eq!(favorites.total, 1);
        assert!(!favorites.has_more);
        store
            .update(|history| {
                history.record("new item".into(), 126);
                Ok(())
            })
            .unwrap();
        let reset = store.page("", "all", 50, 50, Some(first.revision)).unwrap();
        assert!(reset.reset);
        assert_eq!(reset.entries[0].text, "new item");
        assert_eq!(reset.revision, first.revision + 1);
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn file_pages_search_names_and_sources_and_do_not_send_image_data() {
        let (folder, store) = test_store();
        store
            .update(|history| {
                history.record_from(
                    Payload {
                        kind: ClipboardKind::File,
                        text: "/Users/private-folder/report.pdf".into(),
                        image: None,
                    },
                    1,
                    Some(SourceApp {
                        name: "Finder".into(),
                        bundle_id: None,
                        icon: None,
                        inferred: false,
                    }),
                );
                history.record_payload(
                    Payload {
                        kind: ClipboardKind::Image,
                        text: "PNG 图片".into(),
                        image: Some("AA==".into()),
                    },
                    2,
                );
                Ok(())
            })
            .unwrap();
        let found = store.page("REPORT finder", "files", 0, 50, None).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.entries[0].text, "report.pdf");
        assert_eq!(
            store
                .page("private-folder", "all", 0, 50, None)
                .unwrap()
                .total,
            0
        );
        let images = store.page("", "images", 0, 50, None).unwrap();
        assert_eq!(images.total, 1);
        assert!(images.entries[0].image_base64.is_none());
        assert_eq!(
            store.history.lock().unwrap().entries[0]
                .image_base64
                .as_deref(),
            Some("AA==")
        );
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn latest_copy_updates_source_without_losing_favorite() {
        let mut history = History::default();
        let payload = Payload {
            kind: ClipboardKind::Text,
            text: "same".into(),
            image: None,
        };
        let chrome = SourceApp {
            name: "Chrome".into(),
            bundle_id: Some("com.google.Chrome".into()),
            icon: Some("data:image/png;base64,AA==".into()),
            inferred: false,
        };
        history.record_from(payload.clone(), 1, Some(chrome));
        history.favorite(1, true).unwrap();
        let editor = SourceApp {
            name: "Code".into(),
            bundle_id: Some("com.microsoft.VSCode".into()),
            icon: None,
            inferred: true,
        };
        history.record_from(payload, 2, Some(editor.clone()));
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].source_app, Some(editor.clone()));
        assert!(history.entries[0].favorite);
        assert_eq!(history.entries[0].copy_count, 2);
        let restored: History =
            serde_json::from_slice(&serde_json::to_vec(&history).unwrap()).unwrap();
        assert_eq!(restored.entries[0].source_app, Some(editor));
    }
    #[test]
    fn file_snapshot_uses_names_and_preserves_original_paths_for_copying() {
        let (folder, store) = test_store();
        store
            .update(|history| {
                history.record_payload(
                    Payload {
                        kind: ClipboardKind::File,
                        text:
                            "/Users/example/Documents/report.pdf\n/Users/example/Desktop/image.png"
                                .into(),
                        image: None,
                    },
                    1,
                );
                Ok(())
            })
            .unwrap();
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.entries[0].text, "report.pdf\nimage.png");
        assert!(store.history.lock().unwrap().entries[0]
            .text
            .starts_with("/Users/example/"));
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn retention_expires_each_type_and_keeps_favorites() {
        let mut history = History::default();
        let day = 86400000;
        history.record("text".into(), 0);
        history.record_payload(
            Payload {
                kind: ClipboardKind::Image,
                text: "picture".into(),
                image: Some("AA==".into()),
            },
            0,
        );
        history.record_payload(
            Payload {
                kind: ClipboardKind::File,
                text: "/tmp/file".into(),
                image: None,
            },
            0,
        );
        history.record("favorite".into(), 0);
        history.favorite(4, true).unwrap();
        let retention = Retention {
            text: 30,
            image: 7,
            file: 1,
        };
        assert!(history.prune(day, &retention));
        assert_eq!(history.entries.len(), 3);
        assert!(history.prune(7 * day, &retention));
        assert_eq!(history.entries.len(), 2);
        assert!(history.prune(30 * day, &retention));
        assert_eq!(history.entries.len(), 1);
        assert!(history.entries[0].favorite);
    }
    #[test]
    fn retention_zero_forever_and_duplicate_refresh() {
        let mut history = History::default();
        history.record("old".into(), 0);
        history.record("old".into(), 86400000);
        assert!(!history.prune(
            86400001,
            &Retention {
                text: 1,
                image: 1,
                file: 1
            }
        ));
        assert!(!history.prune(
            u64::MAX,
            &Retention {
                text: u32::MAX,
                image: 0,
                file: 0
            }
        ));
        assert!(history.prune(
            86400001,
            &Retention {
                text: 0,
                image: 0,
                file: 0
            }
        ));
        assert!(history.entries.is_empty());
    }
    #[test]
    fn legacy_text_entries_migrate_and_images_deduplicate_by_content() {
        let restored: ClipboardEntry = serde_json::from_str(
            r#"{"id":1,"text":"old","copiedAt":1,"favorite":false,"copyCount":1}"#,
        )
        .unwrap();
        assert!(restored.kind == ClipboardKind::Text);
        assert!(restored.image_base64.is_none());
        let mut history = History::default();
        for data in ["AA==", "AQ==", "AA=="] {
            history.record_payload(
                Payload {
                    kind: ClipboardKind::Image,
                    text: "PNG 图片".into(),
                    image: Some(data.into()),
                },
                1,
            );
        }
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].copy_count, 2);
        let saved: History =
            serde_json::from_slice(&serde_json::to_vec(&history).unwrap()).unwrap();
        assert_eq!(saved.entries[0].image_base64.as_deref(), Some("AA=="));
    }
    fn test_store() -> (PathBuf, ClipboardHistory) {
        let folder = std::env::temp_dir().join(format!(
            "jstools-history-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&folder).unwrap();
        let store = ClipboardHistory {
            history: Mutex::new(History::default()),
            path: folder.join("history.json"),
            error: Mutex::new(None),
            load_failed: false,
        };
        (folder, store)
    }
    #[test]
    fn disk_updates_are_atomic_and_clear_keeps_favorites() {
        let (folder, store) = test_store();
        store
            .update(|history| {
                history.record("keep".into(), 1);
                history.favorite(1, true)?;
                history.record("remove".into(), 2);
                Ok(())
            })
            .unwrap();
        store
            .update(|history| {
                history.entries.retain(|entry| entry.favorite);
                Ok(())
            })
            .unwrap();
        let restored: History = serde_json::from_slice(&fs::read(&store.path).unwrap()).unwrap();
        assert_eq!(restored.entries.len(), 1);
        assert_eq!(restored.entries[0].text, "keep");
        assert!(restored.entries[0].favorite);
        assert!(!store.path.with_extension("json.tmp").exists());
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn failed_save_preserves_existing_in_memory_history() {
        let (folder, store) = test_store();
        store
            .update(|history| {
                history.record("old".into(), 1);
                Ok(())
            })
            .unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(store
            .update(|history| {
                history.record("new".into(), 2);
                Ok(())
            })
            .is_err());
        let history = store.history.lock().unwrap();
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].text, "old");
    }
    #[test]
    fn duplicates_move_to_front_and_preserve_favorites() {
        let mut history = History::default();
        history.record("中文 🚀".into(), 1);
        let id = history.entries[0].id;
        history.favorite(id, true).unwrap();
        history.record("second".into(), 2);
        history.record("中文 🚀".into(), 3);
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].id, id);
        assert!(history.entries[0].favorite);
        assert_eq!(history.entries[0].copy_count, 2);
        assert_eq!(history.entries[0].copied_at, 3);
    }
    #[test]
    fn paused_empty_and_oversized_text_are_not_recorded() {
        let mut history = History::default();
        assert!(!history.record("  \n".into(), 1));
        assert!(!history.record("x".repeat(MAX_TEXT_BYTES + 1), 1));
        history.enabled = false;
        assert!(!history.record("text".into(), 1));
        assert!(history.entries.is_empty());
    }
    #[test]
    fn bounded_history_keeps_favorites() {
        let mut history = History::default();
        history.record("keep".into(), 1);
        let id = history.entries[0].id;
        history.favorite(id, true).unwrap();
        for index in 0..250 {
            history.record(index.to_string(), index);
        }
        assert_eq!(history.entries.len(), MAX_RECENT + 1);
        assert!(history
            .entries
            .iter()
            .any(|entry| entry.id == id && entry.favorite));
        assert_eq!(history.entries[0].text, "249");
    }
    #[test]
    fn persistence_round_trip_keeps_pause_text_and_ids() {
        let mut history = History::default();
        history.record("line\n\t\"🚀\"".into(), 42);
        history.enabled = false;
        let restored: History =
            serde_json::from_slice(&serde_json::to_vec(&history).unwrap()).unwrap();
        assert!(!restored.enabled);
        assert_eq!(restored.entries[0].text, history.entries[0].text);
        assert_eq!(restored.next_id, 2);
    }
}
