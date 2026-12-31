use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
use tauri::Manager;
mod app_search;
mod autostart;
mod clipboard;
mod clipboard_paste;
mod file_preview;
mod launcher_position;
mod launcher_search;
mod persistence;
mod settings;
mod status_bar;
mod tool_windows;
mod translation;
mod meme;
mod todo;
mod projects;
mod lan;
mod file_search;
#[cfg(target_os = "windows")]
mod file_index_windows;
#[cfg(all(test, target_os = "windows"))]
mod windows_native_tests;
#[cfg(target_os = "windows")]
mod windows_support;
use tool_windows::ToolDocument;

#[derive(Default)]
struct ToolWindowDocuments {
    next_id: AtomicU64,
    pending: Mutex<HashMap<String, ToolDocument>>,
}

#[tauri::command]
async fn open_tool_window(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    documents: tauri::State<'_, ToolWindowDocuments>,
    document: ToolDocument,
) -> Result<(), String> {
    if window.label() != "main" && !window.label().starts_with("tool-editor-") {
        return Err("Only tool windows can open independent editors".into());
    }
    document.validate()?;
    let label = format!(
        "tool-editor-{}",
        documents.next_id.fetch_add(1, Ordering::Relaxed)
    );
    let (tool, title) = document.tool.metadata();
    documents
        .pending
        .lock()
        .map_err(|error| error.to_string())?
        .insert(label.clone(), document);
    let result = tauri::WebviewWindowBuilder::new(
        &app,
        &label,
        tauri::WebviewUrl::App(format!("index.html?tool={tool}&detached=1").into()),
    )
    .title(title)
    .inner_size(1100.0, 760.0)
    .min_inner_size(560.0, 420.0)
    .resizable(true)
    .skip_taskbar(true)
    .center()
    .build();
    match result {
        Ok(editor) => {
            let _ = editor.set_focus();
            Ok(())
        }
        Err(error) => {
            if let Ok(mut pending) = documents.pending.lock() {
                pending.remove(&label);
            }
            Err(error.to_string())
        }
    }
}

#[tauri::command]
fn take_tool_window_document(
    window: tauri::WebviewWindow,
    documents: tauri::State<'_, ToolWindowDocuments>,
) -> Result<ToolDocument, String> {
    documents
        .pending
        .lock()
        .map_err(|error| error.to_string())?
        .remove(window.label())
        .ok_or_else(|| "Tool window document is unavailable".into())
}

#[tauri::command]
fn set_launcher_height(window: tauri::WebviewWindow, height: u32) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the launcher can change its height".into());
    }
    if !(60..=640).contains(&height) {
        return Err("Unsupported launcher height".into());
    }
    launcher_position::resize(&window, f64::from(height))
}

#[tauri::command]
fn hide_launcher(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the launcher can hide itself".into());
    }
    window.hide().map_err(|error| error.to_string())
}
#[tauri::command]
fn launcher_ready(window: tauri::WebviewWindow) {
    if window.label() == "main" {
        #[cfg(target_os = "windows")]
        crate::windows_support::diagnostic("Launcher frontend ready");
    }
}

pub(crate) fn show_launcher(app: &tauri::AppHandle, event: &str) {
    if let Some(window) = app.get_webview_window("main") {
        launcher_position::show(&window, Some(event));
    }
}

/// 切换主窗口的显示 / 隐藏
fn toggle_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        launcher_position::show(&window, None);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    crate::windows_support::diagnostic(concat!("JSTOOLS_BUILD:", env!("JSTOOLS_BUILD_ID")));
    tauri::Builder::default()
        .manage(ToolWindowDocuments::default())
        .manage(lan::LanState::default())
        .manage(file_search::FileSearchState::default())
        .manage(clipboard_paste::PasteState::default())
        .manage(launcher_search::SearchState::default())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("JSTools")
                .arg("--from-autostart")
                .build(),
        )
        .setup(|app| {
            #[cfg(target_os = "windows")]
            crate::windows_support::diagnostic("Application setup started");
            // Accessory apps keep their windows and tray without a Dock icon.
            // Apply at runtime too so development builds behave like bundled apps.
            #[cfg(target_os = "macos")]
            app.handle()
                .set_activation_policy(tauri::ActivationPolicy::Accessory)?;
            launcher_position::start(app)?;
            settings::start(app)?;
            clipboard::start(app)?;
            todo::start(app)?;
            projects::start(app)?;
            status_bar::start(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(target_os = "windows")]
            if window.label() == "main" {
                if let tauri::WindowEvent::Focused(focused) = event {
                    crate::windows_support::diagnostic(&format!("Panel focused={focused}"));
                }
            }
            if matches!(event, tauri::WindowEvent::Focused(true)) {
                window
                    .app_handle()
                    .state::<clipboard_paste::PasteState>()
                    .observe();
                if window.label() == "main" {
                    if let Some(panel) = window.app_handle().get_webview_window("main") {
                        launcher_position::on_focused(&panel);
                    }
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if matches!(window.label(), "main" | "settings") {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            // 仅悬浮启动器失焦时隐藏，独立编辑器保持打开。
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Focused(false)) {
                #[cfg(not(target_os = "windows"))]
                let _ = window.hide();
                #[cfg(target_os = "windows")]
                if let Some(panel) = window.app_handle().get_webview_window("main") {
                    std::thread::spawn(move || {
                        // WebView2 can briefly transfer focus during activation or resizing.
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        let target = panel.clone();
                        let _ = panel.run_on_main_thread(move || {
                            let foreground = unsafe { crate::windows_support::GetForegroundWindow() };
                            if crate::windows_support::window_pid(foreground) != std::process::id() {
                                let _ = target.hide();
                            }
                        });
                    });
                }
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let documents = window.app_handle().state::<ToolWindowDocuments>();
                if let Ok(mut pending) = documents.pending.lock() {
                    pending.remove(window.label());
                };
            }
        })
        .invoke_handler(tauri::generate_handler![
            set_launcher_height,
            hide_launcher,
            launcher_ready,
            launcher_position::launcher_drag_started,
            open_tool_window,
            take_tool_window_document,
            clipboard::clipboard_history,
            clipboard::recent_clipboard_input,
            translation::translate_text,
            meme::search_memes,
            meme::meme_preview,
            meme::paste_meme,
            projects::project_list,
            projects::project_get,
            projects::project_save,
            projects::project_delete,
            projects::export_tool_file,
            projects::import_project_file,
            file_search::file_index_status,
            file_search::file_index_permission_status,
            file_search::file_index_ensure,
            file_search::file_index_permissions,
            file_search::file_index_start,
            file_search::file_index_scope,
            file_search::file_search_query,
            file_search::file_search_open,
            lan::lan_status,
            lan::lan_start,
            lan::lan_stop,
            lan::lan_add_files,
            lan::lan_remove_file,
            lan::lan_receive_folder,
            lan::lan_open_received,
            todo::todo_list,
            todo::todo_mutate,
            launcher_search::search_launcher_sources,
            launcher_search::search_chrome_sources,
            launcher_search::open_launcher_item,
            clipboard::clipboard_favorite,
            clipboard::clipboard_delete,
            clipboard::clipboard_clear,
            clipboard::clipboard_set_enabled,
            clipboard::clipboard_copy,
            clipboard::clipboard_paste,
            clipboard_paste::get_accessibility_status,
            clipboard_paste::open_accessibility_settings,
            clipboard_paste::reveal_accessibility_app,
            clipboard::clipboard_preview,
            clipboard::clipboard_file_preview,
            settings::get_settings,
            settings::save_settings,
            status_bar::open_settings
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                // 关闭窗口后继续后台记录和监听热键；状态栏“退出”使用显式退出码。
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
