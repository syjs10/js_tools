use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::PathBuf,
    sync::Mutex,
};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::autostart;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Retention {
    pub text: u32,
    pub image: u32,
    pub file: u32,
}
impl Default for Retention {
    fn default() -> Self {
        Self {
            text: 30,
            image: 7,
            file: 7,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipboardSettings {
    pub shortcut: String,
    /// 0 means unlimited. Favorites do not count towards this limit.
    pub max_entries: usize,
    pub retention: Retention,
}
impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            shortcut: "CmdOrCtrl+Shift+KeyV".into(),
            max_entries: 200,
            retention: Retention::default(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub wake_shortcut: String,
    pub detach_shortcut: String,
    pub autostart: bool,
    pub disabled_tools: Vec<String>,
    pub clipboard: ClipboardSettings,
    pub plugins: BTreeMap<String, serde_json::Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            wake_shortcut: "Alt+Space".into(),
            detach_shortcut: "CmdOrCtrl+Shift+Enter".into(),
            autostart: false,
            disabled_tools: Vec::new(),
            clipboard: ClipboardSettings::default(),
            plugins: BTreeMap::new(),
        }
    }
}
fn migrate_default_shortcuts(settings: &mut Settings) -> bool {
    let defaults = Settings::default();
    let mut changed = false;
    if settings.wake_shortcut == "Alt+KeyT"
        && settings.clipboard.shortcut != defaults.wake_shortcut
        && settings.detach_shortcut != defaults.wake_shortcut
    {
        settings.wake_shortcut = defaults.wake_shortcut;
        changed = true;
    }
    if settings.clipboard.shortcut == "Alt+KeyV"
        && settings.wake_shortcut != defaults.clipboard.shortcut
        && settings.detach_shortcut != defaults.clipboard.shortcut
    {
        settings.clipboard.shortcut = defaults.clipboard.shortcut;
        changed = true;
    }
    changed
}
pub struct SettingsState {
    pub value: Mutex<Settings>,
    serial: Mutex<()>,
    path: PathBuf,
    pub shortcut_error: Mutex<Option<String>>,
    autostart_error: Mutex<Option<String>>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub settings: Settings,
    pub shortcut_error: Option<String>,
    pub autostart_enabled: bool,
    pub autostart_error: Option<String>,
}

pub fn validate(settings: &Settings) -> Result<Vec<Shortcut>, String> {
    let tools = [
        "file-search",
        "lan",
        "mindmap",
        "whiteboard",
        "qrcode",
        "json",
        "diff",
        "clipboard",
        "base64",
        "url",
        "timestamp",
        "translate",
        "chrome",
        "data-convert",
        "word-count",
        "token-count",
        "regex",
        "uuid",
        "hash",
        "base-convert",
        "yaml",
        "markdown",
        "meme",
        "todo",
    ];
    let mut unique = HashSet::new();
    if settings
        .disabled_tools
        .iter()
        .any(|id| !tools.contains(&id.as_str()) || !unique.insert(id))
    {
        return Err("工具开启设置无效。".into());
    }
    if settings.clipboard.max_entries > 1_000_000 {
        return Err("最多条数请输入 1 到 1000000，或选择不限制。".into());
    }
    for days in [
        settings.clipboard.retention.text,
        settings.clipboard.retention.image,
        settings.clipboard.retention.file,
    ] {
        if ![0, 1, 7, 30, 90, 365, u32::MAX].contains(&days) {
            return Err("保存时间选项无效。".into());
        }
    }
    let mut shortcuts = Vec::new();
    for value in [&settings.wake_shortcut, &settings.clipboard.shortcut] {
        let shortcut: Shortcut = value.parse().map_err(|_| "快捷键无效，请使用录制功能。")?;
        use tauri_plugin_global_shortcut::Modifiers;
        if !shortcut
            .mods
            .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
        {
            return Err("快捷键必须包含 Ctrl、Option/Alt 或 Cmd。".into());
        }
        shortcuts.push(shortcut);
    }
    if shortcuts[0] == shortcuts[1] {
        return Err("软件唤醒和剪贴板快捷键不能相同。".into());
    }
    // This shortcut is handled by the focused tool window, not registered globally.
    let detach: Shortcut = settings
        .detach_shortcut
        .parse()
        .map_err(|_| "独立窗口快捷键无效，请使用录制功能。")?;
    use tauri_plugin_global_shortcut::Modifiers;
    if !detach
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err("独立窗口快捷键必须包含 Ctrl、Option/Alt 或 Cmd。".into());
    }
    if shortcuts.contains(&detach) {
        return Err("独立窗口快捷键不能与唤醒快捷键相同。".into());
    }
    let allowed = tools;
    for (id, value) in &settings.plugins {
        if !allowed.contains(&id.as_str()) || !value.is_object() {
            return Err("插件设置无效。".into());
        }
        let fields = if id == "json" {
            vec!["indent", "wrap"]
        } else if id == "diff" {
            vec!["wrap", "collapse"]
        } else if id == "translate" {
            vec!["source", "target", "autoTranslate"]
        } else if id == "meme" {
            vec!["provider", "pasteMode"]
        } else if id == "timestamp" {
            vec!["operation", "timeZone", "unit"]
        } else if id == "yaml" {
            vec!["indent", "wrap"]
        } else if !["base64", "url"].contains(&id.as_str()) {
            vec![]
        } else {
            vec!["operation"]
        };
        if value
            .as_object()
            .unwrap()
            .keys()
            .any(|field| !fields.contains(&field.as_str()))
        {
            return Err("插件设置字段无效。".into());
        }
        if id == "json"
            && value
                .get("indent")
                .is_some_and(|v| ![2, 4].contains(&v.as_u64().unwrap_or(0)))
        {
            return Err("JSON 缩进无效。".into());
        }
        if id == "json" && value.get("wrap").is_some_and(|v| !v.is_boolean()) {
            return Err("JSON 折行设置无效。".into());
        }
        if id == "yaml"
            && (value
                .get("indent")
                .is_some_and(|v| ![2, 4].contains(&v.as_u64().unwrap_or(0)))
                || value.get("wrap").is_some_and(|v| !v.is_boolean()))
        {
            return Err("YAML 设置无效。".into());
        }
        if id == "translate" {
            let languages = [
                "zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "ru", "pt", "it",
            ];
            if value.get("autoTranslate").is_some_and(|v| !v.is_boolean()) {
                return Err("自动翻译设置无效。".into());
            }
            for (key, default) in [("source", "auto"), ("target", "smart")] {
                if value.get(key).is_some_and(|v| {
                    !v.as_str()
                        .is_some_and(|code| code == default || languages.contains(&code))
                }) {
                    return Err("翻译语言设置无效。".into());
                }
            }
        }
        if id == "meme" {
            for (field, allowed) in [
                ("provider", &["doutula", "fabiaoqing"][..]),
                ("pasteMode", &["auto", "image", "file"][..]),
            ] {
                if value
                    .get(field)
                    .is_some_and(|v| !v.as_str().is_some_and(|s| allowed.contains(&s)))
                {
                    return Err("表情包设置无效。".into());
                }
            }
        }
        if id == "timestamp" {
            if value.get("unit").is_some_and(|unit| {
                !unit.as_str().is_some_and(|unit| {
                    ["auto", "seconds", "milliseconds", "nanoseconds"].contains(&unit)
                })
            }) {
                return Err("时间戳输入单位无效。".into());
            }
            if value.get("timeZone").is_some_and(|zone| {
                !zone.as_str().is_some_and(|zone| {
                    !zone.is_empty()
                        && zone.len() <= 100
                        && zone
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || "/_+-".contains(ch))
                        && (zone == "system" || zone == "UTC" || zone.contains('/'))
                })
            }) {
                return Err("时间戳时区无效。".into());
            }
        }
        if id == "diff"
            && ["wrap", "collapse"]
                .iter()
                .any(|key| value.get(key).is_some_and(|v| !v.is_boolean()))
        {
            return Err("Diff 设置无效。".into());
        }
        if let Some(operation) = value.get("operation") {
            let accepted = match id.as_str() {
                "base64" | "url" => vec!["encode", "decode"],
                "timestamp" => vec![
                    "seconds-to-date",
                    "milliseconds-to-date",
                    "date-to-seconds",
                    "date-to-milliseconds",
                ],
                _ => vec![],
            };
            if !operation.as_str().is_some_and(|v| accepted.contains(&v)) {
                return Err("默认操作无效。".into());
            }
        }
    }
    Ok(shortcuts)
}
fn write(path: &PathBuf, settings: &Settings) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(settings).map_err(|_| "设置序列化失败。")?,
    )
    .map_err(|_| "无法保存设置。")?;
    crate::persistence::replace(&temporary, path).map_err(|_| "无法保存设置。".into())
}
fn handler(
    app: &tauri::AppHandle,
    shortcut: &Shortcut,
    event: tauri_plugin_global_shortcut::ShortcutEvent,
) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    #[cfg(target_os = "windows")]
    crate::windows_support::diagnostic("Global shortcut pressed");
    let value = app.state::<SettingsState>().value.lock().unwrap().clone();
    if value.wake_shortcut.parse::<Shortcut>().ok().as_ref() == Some(shortcut) {
        crate::toggle_main_window(app);
    }
    if !value.disabled_tools.iter().any(|id| id == "clipboard")
        && value.clipboard.shortcut.parse::<Shortcut>().ok().as_ref() == Some(shortcut)
    {
        crate::show_launcher(app, "open-clipboard");
    }
}
pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let directory = app.path().app_data_dir()?;
    fs::create_dir_all(&directory)?;
    let path = directory.join("settings.json");
    let mut value = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<Settings>(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => return Err(e.into()),
    };
    let migrated = migrate_default_shortcuts(&mut value);
    validate(&value)?;
    if migrated {
        write(&path, &value)?;
    }
    // Preserve the saved preference. Upgrade only an owned legacy registration
    // requested by that preference, and honor explicit OS disable overrides.
    // A missing GUI domain or migration failure must not prevent startup.
    let autostart_error = autostart::reconcile_startup(app.handle(), value.autostart).err();
    app.manage(SettingsState {
        value: Mutex::new(value.clone()),
        serial: Mutex::new(()),
        path,
        shortcut_error: Mutex::new(None),
        autostart_error: Mutex::new(autostart_error),
    });
    for shortcut in validate(&value)? {
        if app
            .global_shortcut()
            .on_shortcut(shortcut, handler)
            .is_err()
        {
            *app.state::<SettingsState>().shortcut_error.lock().unwrap() =
                Some("快捷键被占用，请在设置中重新绑定。".into());
            #[cfg(target_os = "windows")]
            crate::windows_support::diagnostic("Global shortcut registration failed");
        } else {
            #[cfg(target_os = "windows")]
            crate::windows_support::diagnostic(&format!(
                "Global shortcut registered id={}",
                shortcut.id()
            ));
        }
    }
    Ok(())
}
#[tauri::command]
pub fn get_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, SettingsState>,
) -> Result<SettingsSnapshot, String> {
    let _serial = state.serial.lock().map_err(|_| "设置暂不可用。")?;
    let settings = state.value.lock().map_err(|_| "设置暂不可用。")?.clone();
    // Desired preference survives a stale/missing job; actual status is separate.
    let autostart = autostart::is_enabled(&app);
    Ok(SettingsSnapshot {
        settings,
        autostart_enabled: autostart.as_ref().copied().unwrap_or(false),
        autostart_error: autostart
            .err()
            .or_else(|| state.autostart_error.lock().ok().and_then(|e| e.clone())),
        shortcut_error: state
            .shortcut_error
            .lock()
            .map_err(|_| "快捷键状态暂不可用。")?
            .clone(),
    })
}
fn rebind_shortcuts(
    old: &[Shortcut],
    wanted: &[Shortcut],
    is_registered: impl Fn(&Shortcut) -> bool,
    register: impl Fn(Shortcut) -> Result<(), String>,
    unregister: impl Fn(Shortcut) -> Result<(), String>,
    persist: impl Fn(bool) -> Result<(), String>,
) -> Result<(), String> {
    let registered: HashSet<_> = old
        .iter()
        .filter(|shortcut| is_registered(shortcut))
        .map(|shortcut| shortcut.id())
        .collect();
    let mut staged = Vec::new();
    for shortcut in wanted {
        if !registered.contains(&shortcut.id()) {
            if register(*shortcut).is_err() {
                let mut restored = true;
                for shortcut in staged {
                    restored &= unregister(shortcut).is_ok();
                }
                return Err(if restored {
                    "快捷键被其他程序占用，原设置已保留。"
                } else {
                    "快捷键绑定失败，临时绑定清理失败，请重启后检查。"
                }
                .into());
            }
            staged.push(*shortcut);
        }
    }
    if let Err(error) = persist(true) {
        let mut restored = true;
        for shortcut in staged {
            restored &= unregister(shortcut).is_ok();
        }
        return Err(if restored {
            error
        } else {
            format!("{error} 临时绑定清理失败，请重启。")
        });
    }
    let mut removed = Vec::new();
    for shortcut in old
        .iter()
        .filter(|shortcut| registered.contains(&shortcut.id()) && !wanted.contains(shortcut))
    {
        if unregister(*shortcut).is_err() {
            let mut restored = true;
            for shortcut in removed {
                restored &= register(shortcut).is_ok();
            }
            for shortcut in staged {
                restored &= unregister(shortcut).is_ok();
            }
            restored &= persist(false).is_ok();
            return Err(if restored {
                "原快捷键释放失败，已恢复原设置。"
            } else {
                "快捷键更新失败，恢复未完成，请重启后重新绑定。"
            }
            .into());
        }
        removed.push(*shortcut);
    }
    Ok(())
}

#[tauri::command]
pub async fn save_settings(app: tauri::AppHandle, settings: Settings) -> Result<(), String> {
    let wanted = validate(&settings)?;
    let state = app.state::<SettingsState>();
    let _serial = state.serial.lock().map_err(|_| "设置正在保存。")?;
    let previous = state.value.lock().map_err(|_| "设置暂不可用。")?.clone();
    let old = validate(&previous)?;
    let original_autostart = autostart::Snapshot::capture(&app)?;
    rebind_shortcuts(
        &old,
        &wanted,
        |shortcut| app.global_shortcut().is_registered(*shortcut),
        |shortcut| {
            app.global_shortcut()
                .on_shortcut(shortcut, handler)
                .map_err(|error| error.to_string())
        },
        |shortcut| {
            app.global_shortcut()
                .unregister(shortcut)
                .map_err(|error| error.to_string())
        },
        |next| {
            let value = if next { &settings } else { &previous };
            persist_autostart(
                settings.autostart,
                |enabled| {
                    if next {
                        autostart::set_enabled(&app, enabled)
                    } else {
                        original_autostart.restore(&app)
                    }
                },
                || original_autostart.restore(&app),
                || write(&state.path, value),
            )
        },
    )?;
    *state.value.lock().map_err(|_| "设置暂不可用。")? = settings;
    *state.shortcut_error.lock().unwrap() = None;
    *state
        .autostart_error
        .lock()
        .map_err(|_| "启动状态暂不可用。")? = None;
    let _ = app.emit("settings-changed", ());
    crate::clipboard::prune_now(&app)
        .map_err(|error| format!("设置已保存，但历史清理失败：{error}"))?;
    Ok(())
}

fn persist_autostart(
    desired: bool,
    set: impl Fn(bool) -> Result<(), String>,
    restore: impl Fn() -> Result<(), String>,
    save: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    // Reconcile even when enabled already: repairs stale targets and migrates
    // an owned legacy agent. The manager avoids reloading a valid current job.
    if let Err(error) = set(desired) {
        return Err(match restore() {
            Ok(()) => error,
            Err(rollback) => format!("{error} 原开机启动状态恢复失败：{rollback}"),
        });
    }
    if let Err(error) = save() {
        if let Err(rollback) = restore() {
            return Err(format!("{error} 开机启动恢复失败：{rollback}"));
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn defaults_and_legacy_shortcuts_are_valid_and_custom_bindings_survive() {
        let defaults = Settings::default();
        assert_eq!(defaults.wake_shortcut, "Alt+Space");
        assert_eq!(defaults.clipboard.shortcut, "CmdOrCtrl+Shift+KeyV");
        validate(&defaults).unwrap();
        let mut legacy: Settings = serde_json::from_str(
            r#"{"wakeShortcut":"Alt+KeyT","clipboard":{"shortcut":"Alt+KeyV"}}"#,
        )
        .unwrap();
        assert!(migrate_default_shortcuts(&mut legacy));
        assert_eq!(legacy.wake_shortcut, defaults.wake_shortcut);
        assert_eq!(legacy.clipboard.shortcut, defaults.clipboard.shortcut);
        assert!(!migrate_default_shortcuts(&mut legacy));
        legacy.wake_shortcut = "Super+KeyJ".into();
        legacy.clipboard.shortcut = "Super+Shift+KeyK".into();
        assert!(!migrate_default_shortcuts(&mut legacy));
        assert_eq!(legacy.wake_shortcut, "Super+KeyJ");
        assert_eq!(legacy.clipboard.shortcut, "Super+Shift+KeyK");
    }
    #[test]
    fn migration_does_not_conflict_with_custom_bindings() {
        let mut settings = Settings::default();
        settings.wake_shortcut = "Alt+KeyT".into();
        settings.clipboard.shortcut = "Alt+Space".into();
        assert!(!migrate_default_shortcuts(&mut settings));
        validate(&settings).unwrap();
    }

    use super::*;
    #[test]
    fn tools_default_enabled_and_disabled_choices_roundtrip() {
        let mut value = Settings::default();
        assert!(value.disabled_tools.is_empty());
        value.disabled_tools = vec!["json".into(), "hash".into(), "clipboard".into()];
        assert!(validate(&value).is_ok());
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(restored.disabled_tools, value.disabled_tools);
        value.disabled_tools.push("json".into());
        assert!(validate(&value).is_err());
        value.disabled_tools = vec!["unknown".into()];
        assert!(validate(&value).is_err());
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.disabled_tools.is_empty());
    }
    #[test]
    fn timestamp_defaults_and_legacy_operation_settings_roundtrip() {
        let mut value = Settings::default();
        for zone in ["system", "UTC", "Asia/Shanghai", "America/New_York"] {
            value.plugins.insert("timestamp".into(), serde_json::json!({"timeZone": zone, "unit": "nanoseconds", "operation": "milliseconds-to-date"}));
            assert!(validate(&value).is_ok());
            let restored: Settings =
                serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
            assert_eq!(restored.plugins, value.plugins);
        }
        for invalid in [
            serde_json::json!({"timeZone": ""}),
            serde_json::json!({"timeZone": 123}),
            serde_json::json!({"timeZone": "../../etc"}),
            serde_json::json!({"unit": "microseconds"}),
        ] {
            value.plugins.insert("timestamp".into(), invalid);
            assert!(validate(&value).is_err());
        }
    }
    #[test]
    fn json_wrap_and_translation_options_roundtrip_and_validate() {
        let mut value = Settings::default();
        value
            .plugins
            .insert("json".into(), serde_json::json!({"indent":4,"wrap":true}));
        value.plugins.insert(
            "translate".into(),
            serde_json::json!({"source":"auto","target":"smart","autoTranslate":false}),
        );
        assert!(validate(&value).is_ok());
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(restored.plugins, value.plugins);
        value
            .plugins
            .insert("json".into(), serde_json::json!({"wrap":"yes"}));
        assert!(validate(&value).is_err());
        value.plugins.remove("json");
        for invalid in [
            serde_json::json!({"source":"unknown"}),
            serde_json::json!({"target":"auto"}),
            serde_json::json!({"autoTranslate":"yes"}),
        ] {
            value.plugins.insert("translate".into(), invalid);
            assert!(validate(&value).is_err());
        }
    }
    #[test]
    fn independent_shortcut_migrates_and_is_not_registered_globally() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.detach_shortcut, "CmdOrCtrl+Shift+Enter");
        settings.detach_shortcut = "Super+Shift+KeyN".into();
        assert_eq!(validate(&settings).unwrap().len(), 2);
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(restored.detach_shortcut, "Super+Shift+KeyN");
        settings.detach_shortcut = settings.wake_shortcut.clone();
        assert!(validate(&settings).unwrap_err().contains("不能"));
        settings.detach_shortcut = "KeyN".into();
        assert!(validate(&settings).is_err());
    }
    #[test]
    fn clipboard_capacity_defaults_migrates_and_roundtrips_unlimited() {
        let mut settings: Settings = serde_json::from_str(
            r#"{"clipboard":{"shortcut":"Alt+KeyV","retention":{"text":30,"image":7,"file":7}}}"#,
        )
        .unwrap();
        assert_eq!(settings.clipboard.max_entries, 200);
        for limit in [0, 1, 50, 500, 1_000_000] {
            settings.clipboard.max_entries = limit;
            assert!(validate(&settings).is_ok());
            let restored: Settings =
                serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(restored.clipboard.max_entries, limit);
        }
        settings.clipboard.max_entries = 1_000_001;
        assert!(validate(&settings).unwrap_err().contains("最多条数"));
    }
    #[test]
    fn autostart_reconciles_on_every_save_and_survives_settings_roundtrip() {
        use std::cell::Cell;
        let enabled = Cell::new(false);
        persist_autostart(
            true,
            |next| {
                enabled.set(next);
                Ok(())
            },
            || {
                enabled.set(false);
                Ok(())
            },
            || Ok(()),
        )
        .unwrap();
        assert!(enabled.get());
        persist_autostart(
            true,
            |next| {
                assert!(next);
                Ok(())
            },
            || panic!("successful reconciliation must not restore"),
            || Ok(()),
        )
        .unwrap();
        let mut settings = Settings::default();
        settings.autostart = true;
        let saved: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(saved.autostart);
        let legacy: Settings = serde_json::from_str(r#"{"wakeShortcut":"Alt+KeyT"}"#).unwrap();
        assert!(!legacy.autostart);
    }
    #[test]
    fn autostart_restores_os_state_when_settings_file_fails() {
        use std::cell::Cell;
        let enabled = Cell::new(false);
        assert!(persist_autostart(
            true,
            |next| {
                enabled.set(next);
                Ok(())
            },
            || {
                enabled.set(false);
                Ok(())
            },
            || Err("disk failure".into())
        )
        .is_err());
        assert!(!enabled.get());
    }
    #[test]
    fn failed_autostart_change_does_not_save_and_restores_prior_state() {
        use std::cell::Cell;
        let enabled = Cell::new(false);
        let saved = Cell::new(false);
        assert!(persist_autostart(
            true,
            |next| {
                enabled.set(next);
                if next {
                    Err("permission".into())
                } else {
                    Ok(())
                }
            },
            || {
                enabled.set(false);
                Ok(())
            },
            || {
                saved.set(true);
                Ok(())
            }
        )
        .is_err());
        assert!(!enabled.get());
        assert!(!saved.get());
    }
    #[test]
    fn failed_autostart_rollback_reports_both_failures() {
        let error = persist_autostart(
            true,
            |_| Err("bootstrap failed".into()),
            || Err("restore failed".into()),
            || panic!("must not persist after failure"),
        )
        .unwrap_err();
        assert!(error.contains("bootstrap failed"));
        assert!(error.contains("restore failed"));
    }
    #[test]
    fn disabling_autostart_restores_enabled_state_when_settings_save_fails() {
        use std::cell::Cell;
        let enabled = Cell::new(true);
        let error = persist_autostart(
            false,
            |value| {
                enabled.set(value);
                Ok(())
            },
            || {
                enabled.set(true);
                Ok(())
            },
            || Err("settings disk full".into()),
        )
        .unwrap_err();
        assert!(enabled.get());
        assert_eq!(error, "settings disk full");
    }
    #[test]
    fn occupied_shortcut_keeps_old_bindings_and_cleans_staged() {
        use std::cell::{Cell, RefCell};
        let old = validate(&Settings::default()).unwrap();
        let mut next = Settings::default();
        next.wake_shortcut = "Alt+KeyA".into();
        next.clipboard.shortcut = "Alt+KeyB".into();
        let wanted = validate(&next).unwrap();
        let active = RefCell::new(
            old.iter()
                .map(|shortcut| shortcut.id())
                .collect::<HashSet<_>>(),
        );
        let saved = Cell::new(false);
        let result = rebind_shortcuts(
            &old,
            &wanted,
            |s| active.borrow().contains(&s.id()),
            |s| {
                if s == wanted[1] {
                    Err("occupied".into())
                } else {
                    active.borrow_mut().insert(s.id());
                    Ok(())
                }
            },
            |s| {
                active.borrow_mut().remove(&s.id());
                Ok(())
            },
            |next| {
                saved.set(next);
                Ok(())
            },
        );
        assert!(result.is_err());
        assert!(!saved.get());
        assert_eq!(
            *active.borrow(),
            old.iter().map(|s| s.id()).collect::<HashSet<_>>()
        );
    }
    #[test]
    fn binding_swap_preserves_existing_registrations() {
        use std::cell::Cell;
        let old = validate(&Settings::default()).unwrap();
        let wanted = vec![old[1], old[0]];
        let saved = Cell::new(false);
        rebind_shortcuts(
            &old,
            &wanted,
            |_| true,
            |_| panic!("must not register again"),
            |_| panic!("must not unregister"),
            |next| {
                saved.set(next);
                Ok(())
            },
        )
        .unwrap();
        assert!(saved.get());
    }
    #[test]
    fn failed_persistence_removes_new_bindings() {
        use std::cell::RefCell;
        let old = validate(&Settings::default()).unwrap();
        let mut next = Settings::default();
        next.wake_shortcut = "Alt+KeyA".into();
        let wanted = validate(&next).unwrap();
        let active = RefCell::new(old.iter().map(|s| s.id()).collect::<HashSet<_>>());
        assert!(rebind_shortcuts(
            &old,
            &wanted,
            |s| active.borrow().contains(&s.id()),
            |s| {
                active.borrow_mut().insert(s.id());
                Ok(())
            },
            |s| {
                active.borrow_mut().remove(&s.id());
                Ok(())
            },
            |_| Err("disk failure".into())
        )
        .is_err());
        assert_eq!(
            *active.borrow(),
            old.iter().map(|s| s.id()).collect::<HashSet<_>>()
        );
    }
    #[test]
    fn release_failure_restores_old_bindings_and_persisted_settings() {
        use std::cell::{Cell, RefCell};
        let old = validate(&Settings::default()).unwrap();
        let mut next = Settings::default();
        next.wake_shortcut = "Alt+KeyA".into();
        next.clipboard.shortcut = "Alt+KeyB".into();
        let wanted = validate(&next).unwrap();
        let active = RefCell::new(old.iter().map(|s| s.id()).collect::<HashSet<_>>());
        let saved = Cell::new(false);
        let result = rebind_shortcuts(
            &old,
            &wanted,
            |s| active.borrow().contains(&s.id()),
            |s| {
                active.borrow_mut().insert(s.id());
                Ok(())
            },
            |s| {
                if s == old[1] {
                    Err("cannot release".into())
                } else {
                    active.borrow_mut().remove(&s.id());
                    Ok(())
                }
            },
            |next| {
                saved.set(next);
                Ok(())
            },
        );
        assert!(result.is_err());
        assert!(!saved.get());
        assert_eq!(
            *active.borrow(),
            old.iter().map(|s| s.id()).collect::<HashSet<_>>()
        );
    }
    #[test]
    fn valid_defaults_and_shortcut_swap() {
        let mut value = Settings::default();
        assert!(validate(&value).is_ok());
        std::mem::swap(&mut value.wake_shortcut, &mut value.clipboard.shortcut);
        assert!(validate(&value).is_ok());
    }
    #[test]
    fn rejects_duplicates_bare_keys_and_invalid_retention() {
        let mut value = Settings::default();
        value.clipboard.shortcut = value.wake_shortcut.clone();
        assert!(validate(&value).is_err());
        value.clipboard.shortcut = "KeyV".into();
        assert!(validate(&value).is_err());
        value = Settings::default();
        value.clipboard.retention.image = 2;
        assert!(validate(&value).is_err());
    }
    #[test]
    fn plugin_settings_roundtrip_and_validation() {
        let mut value = Settings::default();
        value
            .plugins
            .insert("json".into(), serde_json::json!({"indent":4}));
        value
            .plugins
            .insert("diff".into(), serde_json::json!({"wrap":true}));
        assert!(validate(&value).is_ok());
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(restored.plugins, value.plugins);
        value
            .plugins
            .insert("json".into(), serde_json::json!({"indent":3}));
        assert!(validate(&value).is_err());
    }
}
