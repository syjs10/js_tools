use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, sync::Mutex};
use tauri::{Emitter, Manager};
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub document: Value,
    pub revision: u64,
    pub updated_at: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub revision: u64,
    pub updated_at: u64,
}
pub struct ProjectState {
    database: Mutex<rusqlite::Connection>,
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}
fn validate(project: &Project) -> Result<(), String> {
    if !valid_id(&project.id)
        || !matches!(project.kind.as_str(), "mindmap" | "whiteboard")
        || project.title.trim().is_empty()
        || project.title.chars().count() > 200
        || !project.document.is_object()
    {
        return Err("工程文档格式无效。".into());
    }
    Ok(())
}
pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let folder = app.path().app_data_dir()?.join("projects");
    fs::create_dir_all(&folder)?;
    let db = rusqlite::Connection::open(folder.join("projects.sqlite"))?;
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS projects (id TEXT PRIMARY KEY, kind TEXT NOT NULL,title TEXT NOT NULL,document TEXT NOT NULL,revision INTEGER NOT NULL,updated_at INTEGER NOT NULL);")?;
    app.manage(ProjectState {
        database: Mutex::new(db),
    });
    Ok(())
}
#[tauri::command]
pub fn project_list(
    state: tauri::State<ProjectState>,
    kind: String,
) -> Result<Vec<ProjectSummary>, String> {
    if !matches!(kind.as_str(), "mindmap" | "whiteboard") {
        return Err("工程类型无效。".into());
    }
    let db = state.database.lock().map_err(|_| "工程库暂不可用。")?;
    let mut stmt=db.prepare("SELECT id,kind,title,revision,updated_at FROM projects WHERE kind=? ORDER BY updated_at DESC").map_err(|e|e.to_string())?;
    let values = stmt
        .query_map([kind], |row| {
            Ok(ProjectSummary {
                id: row.get(0)?,
                kind: row.get(1)?,
                title: row.get(2)?,
                revision: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(values)
}
#[tauri::command]
pub fn project_get(state: tauri::State<ProjectState>, id: String) -> Result<Project, String> {
    let db = state.database.lock().map_err(|_| "工程库暂不可用。")?;
    db.query_row(
        "SELECT id,kind,title,document,revision,updated_at FROM projects WHERE id=?",
        [id],
        |row| {
            let document: String = row.get(3)?;
            Ok(Project {
                id: row.get(0)?,
                kind: row.get(1)?,
                title: row.get(2)?,
                document: serde_json::from_str(&document).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?,
                revision: row.get(4)?,
                updated_at: row.get(5)?,
            })
        },
    )
    .map_err(|_| "工程已删除或无法读取。".into())
}
fn save(db: &mut rusqlite::Connection, mut project: Project) -> Result<Project, String> {
    validate(&project)?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let current = tx.query_row(
        "SELECT revision,kind FROM projects WHERE id=?",
        [&project.id],
        |r| Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?)),
    );
    match current {
        Ok((revision, kind)) if revision == project.revision && kind == project.kind => {}
        Err(rusqlite::Error::QueryReturnedNoRows) if project.revision == 0 => {}
        _ => return Err("工程已在其他窗口修改或删除，请重新打开，或另存为新工程。".into()),
    };
    project.revision += 1;
    project.updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let json = serde_json::to_string(&project.document).map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO projects VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET title=excluded.title,document=excluded.document,revision=excluded.revision,updated_at=excluded.updated_at",rusqlite::params![project.id,project.kind,project.title.trim(),json,project.revision,project.updated_at]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(project)
}
#[tauri::command]
pub async fn project_save(app: tauri::AppHandle, project: Project) -> Result<Project, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ProjectState>();
        let result = save(&mut *state.database.lock().map_err(|_| "工程库暂不可用。")?, project)?;
        let _ = app.emit("projects-changed", &result.id);
        Ok(result)
    }).await.map_err(|error| error.to_string())?
}
#[tauri::command]
pub fn project_delete(
    app: tauri::AppHandle,
    state: tauri::State<ProjectState>,
    id: String,
    revision: u64,
) -> Result<(), String> {
    let db = state.database.lock().map_err(|_| "工程库暂不可用。")?;
    if db
        .execute(
            "DELETE FROM projects WHERE id=? AND revision=?",
            rusqlite::params![id, revision],
        )
        .map_err(|e| e.to_string())?
        != 1
    {
        return Err("工程已发生变化，请刷新后重试。".into());
    }
    let _ = app.emit("projects-changed", id);
    Ok(())
}
fn restore_window(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}
#[tauri::command]
pub async fn export_tool_file(
    window: tauri::WebviewWindow,
    name: String,
    data: String,
) -> Result<Option<String>, String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let path = rfd::FileDialog::new().set_file_name(&name).save_file();
        let Some(path) = path else { return Ok(None) };
        let bytes = if data.starts_with("data:") {
            use base64::Engine;
            let (header, content) = data.split_once(',').ok_or("导出图片无效。")?;
            if !header.ends_with(";base64") {
                return Err("导出图片编码无效。".into());
            }
            base64::engine::general_purpose::STANDARD
                .decode(content)
                .map_err(|_| "导出图片编码无效。")?
        } else {
            data.into_bytes()
        };
        let temp = path.with_file_name(format!(".jstools-export-{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        if let Err(error) = crate::persistence::replace(&temp, &path) {
            let _ = fs::remove_file(temp);
            return Err(error.to_string());
        }
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?;
    restore_window(&window);
    result
}
#[tauri::command]
pub async fn import_project_file(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let result = tauri::async_runtime::spawn_blocking(|| {
        let path = rfd::FileDialog::new()
            .add_filter("工程文档", &["json", "jstools", "excalidraw", "smm"])
            .pick_file();
        path.map(fs::read_to_string)
            .transpose()
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    restore_window(&window);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saves_reopens_and_rejects_conflicting_edits() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY,kind TEXT,title TEXT,document TEXT,revision INTEGER,updated_at INTEGER);").unwrap();
        let p = Project {
            id: "test-1".into(),
            kind: "mindmap".into(),
            title: "测试工程".into(),
            document: serde_json::json!({"root":{"data":{"text":"主题"}}}),
            revision: 0,
            updated_at: 0,
        };
        let saved = save(&mut db, p.clone()).unwrap();
        assert_eq!(saved.revision, 1);
        assert!(save(&mut db, p).is_err());
        assert_eq!(save(&mut db, saved).unwrap().revision, 2);
    }
}
