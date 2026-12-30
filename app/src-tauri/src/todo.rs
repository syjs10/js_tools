use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager};
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TodoItem {
    id: String,
    title: String,
    done: bool,
    priority: String,
    due_date: Option<String>,
    created_at: u64,
    updated_at: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoSnapshot {
    items: Vec<TodoItem>,
    revision: u64,
    #[serde(default)]
    error: Option<String>,
}
pub struct TodoState {
    value: Mutex<TodoSnapshot>,
    path: PathBuf,
}
#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TodoAction {
    Create {
        title: String,
        priority: String,
        due_date: Option<String>,
    },
    Update {
        id: String,
        title: String,
        priority: String,
        due_date: Option<String>,
        expected_updated_at: u64,
    },
    Toggle {
        id: String,
        done: bool,
    },
    Delete {
        id: String,
    },
    ClearCompleted,
}
fn valid_date(date: &str) -> bool {
    let parts: Vec<_> = date.split('-').collect();
    if parts.len() != 3
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !parts.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let year = parts[0].parse::<u32>().unwrap_or(0);
    let month = parts[1].parse::<usize>().unwrap_or(0);
    let day = parts[2].parse::<u32>().unwrap_or(0);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && day > 0
        && day <= days[month.saturating_sub(1).min(11)]
}
fn validate(title: &str, priority: &str, date: &Option<String>) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("请输入待办内容。".into());
    }
    if !["normal", "high", "low"].contains(&priority)
        || date.as_ref().is_some_and(|s| !valid_date(s))
    {
        return Err("待办优先级或日期无效。".into());
    }
    Ok(())
}
fn mutate(current: &TodoSnapshot, action: TodoAction, now: u64) -> Result<TodoSnapshot, String> {
    if current.error.is_some() {
        return Err("待办文件读取失败，已保护原文件；请检查应用数据目录中的 todos.json。".into());
    }
    let mut next = current.clone();
    next.revision = next.revision.checked_add(1).ok_or("待办版本超出范围。")?;
    match action {
        TodoAction::Create {
            title,
            priority,
            due_date,
        } => {
            validate(&title, &priority, &due_date)?;
            next.items.insert(
                0,
                TodoItem {
                    id: format!("{now}-{}", next.revision),
                    title: title.trim().into(),
                    done: false,
                    priority,
                    due_date,
                    created_at: now,
                    updated_at: now,
                },
            );
        }
        TodoAction::ClearCompleted => next.items.retain(|item| !item.done),
        other => {
            let id = match &other {
                TodoAction::Update { id, .. }
                | TodoAction::Toggle { id, .. }
                | TodoAction::Delete { id } => id,
                _ => unreachable!(),
            };
            let index = next
                .items
                .iter()
                .position(|item| &item.id == id)
                .ok_or("这条待办已被删除，请刷新后重试。")?;
            let item = &mut next.items[index];
            match other {
                TodoAction::Update {
                    title,
                    priority,
                    due_date,
                    expected_updated_at,
                    ..
                } => {
                    if item.updated_at != expected_updated_at {
                        return Err("待办已在其他窗口修改，请重新编辑。".into());
                    }
                    validate(&title, &priority, &due_date)?;
                    item.title = title.trim().into();
                    item.priority = priority;
                    item.due_date = due_date;
                    item.updated_at = now.max(item.updated_at.saturating_add(1));
                }
                TodoAction::Toggle { done, .. } => {
                    item.done = done;
                    item.updated_at = now.max(item.updated_at.saturating_add(1));
                }
                TodoAction::Delete { .. } => {
                    next.items.remove(index);
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(next)
}
fn read(path: &std::path::Path) -> Result<TodoSnapshot, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(TodoSnapshot::default()),
        Err(_) => return Err("无法读取待办文件。".into()),
    };
    let mut snapshot: TodoSnapshot =
        serde_json::from_slice(&bytes).map_err(|_| "待办文件格式无效。")?;
    let mut ids = std::collections::HashSet::new();
    for item in &snapshot.items {
        validate(&item.title, &item.priority, &item.due_date)?;
        if item.id.is_empty() || !ids.insert(&item.id) {
            return Err("待办记录标识无效。".into());
        }
    }
    snapshot.error = None;
    Ok(snapshot)
}
pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let folder = app.path().app_data_dir()?;
    fs::create_dir_all(&folder)?;
    let path = folder.join("todos.json");
    let value = read(&path).unwrap_or_else(|error| TodoSnapshot {
        error: Some(error),
        ..Default::default()
    });
    app.manage(TodoState {
        value: Mutex::new(value),
        path,
    });
    Ok(())
}
#[tauri::command]
pub fn todo_list(state: tauri::State<'_, TodoState>) -> Result<TodoSnapshot, String> {
    Ok(state
        .value
        .lock()
        .map_err(|_| "待办状态暂不可用。")?
        .clone())
}
#[tauri::command]
pub async fn todo_mutate(
    app: tauri::AppHandle,
    action: TodoAction,
) -> Result<TodoSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<TodoState>();
        let mut current = state.value.lock().map_err(|_| "待办状态暂不可用。")?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let next = mutate(&current, action, now)?;
        let bytes = serde_json::to_vec(&next).map_err(|_| "无法保存待办。")?;
        let temp = state.path.with_extension("tmp");
        fs::write(&temp, bytes).map_err(|_| "无法保存待办文件，内容尚未更改。")?;
        crate::persistence::replace(&temp, &state.path)
            .map_err(|_| "无法保存待办文件，内容尚未更改。")?;
        *current = next.clone();
        drop(current);
        let _ = app.emit("todos-changed", next.revision);
        Ok(next)
    })
    .await
    .map_err(|_| "待办任务失败。".to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persisted_file_roundtrip_and_corrupt_file_error() {
        let folder=std::env::temp_dir().join(format!("jstools-todo-test-{}",std::process::id()));fs::create_dir_all(&folder).unwrap();
        let path=folder.join("todos.json");assert!(read(&path).unwrap().items.is_empty());
        let action:TodoAction=serde_json::from_value(serde_json::json!({"type":"create","title":"task","priority":"normal","dueDate":"2026-12-30"})).unwrap();
        let snapshot=mutate(&Default::default(),action,100).unwrap();let temp=folder.join("todos.tmp");fs::write(&temp,serde_json::to_vec(&snapshot).unwrap()).unwrap();crate::persistence::replace(&temp,&path).unwrap();assert_eq!(read(&path).unwrap().items[0].title,"task");
        fs::write(&path,b"corrupt").unwrap();assert!(read(&path).is_err());fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn dates_validate_real_calendar() {
        for s in ["2028-02-29", "2026-12-30"] {
            assert!(valid_date(s));
        }
        for s in [
            "2026-02-29",
            "2026-13-01",
            "2026-01-00",
            "../../file",
            "0000-01-01",
        ] {
            assert!(!valid_date(s));
        }
    }
    #[test]
    fn actions_preserve_concurrent_changes_and_detect_stale_edit() {
        let initial = mutate(
            &Default::default(),
            TodoAction::Create {
                title: " task ".into(),
                priority: "high".into(),
                due_date: None,
            },
            1,
        )
        .unwrap();
        let id = initial.items[0].id.clone();
        assert_eq!(initial.items[0].title, "task");
        let done = mutate(
            &initial,
            TodoAction::Toggle {
                id: id.clone(),
                done: true,
            },
            2,
        )
        .unwrap();
        assert!(done.items[0].done);
        assert!(mutate(
            &done,
            TodoAction::Update {
                id: id.clone(),
                title: "stale".into(),
                priority: "normal".into(),
                due_date: None,
                expected_updated_at: 1
            },
            3
        )
        .is_err());
        let cleared = mutate(&done, TodoAction::ClearCompleted, 4).unwrap();
        assert!(cleared.items.is_empty());
        assert!(mutate(&cleared, TodoAction::Delete { id }, 5).is_err());
    }
    #[test]
    fn corrupt_files_cannot_be_overwritten_by_mutation() {
        let bad = TodoSnapshot {
            error: Some("invalid".into()),
            ..Default::default()
        };
        assert!(mutate(&bad, TodoAction::ClearCompleted, 0).is_err());
    }
    #[test]
    fn json_roundtrip_preserves_tasks() {
        let value = mutate(
            &Default::default(),
            TodoAction::Create {
                title: "中文\nTodo".into(),
                priority: "normal".into(),
                due_date: Some("2026-12-30".into()),
            },
            10,
        )
        .unwrap();
        let encoded = serde_json::to_vec(&value).unwrap();
        let decoded: TodoSnapshot = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded.items[0].title, "中文\nTodo");
        assert_eq!(decoded.revision, 1);
    }
}
