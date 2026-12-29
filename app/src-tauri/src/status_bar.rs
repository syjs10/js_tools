use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    Manager,
};

pub fn show_settings(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    tauri::WebviewWindowBuilder::new(
        app,
        "settings",
        tauri::WebviewUrl::App("index.html?settings=1".into()),
    )
    .title("设置 · JSTools")
    .inner_size(840.0, 680.0)
    .min_inner_size(680.0, 520.0)
    .skip_taskbar(true)
    .center()
    .build()
    .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn open_settings(app: tauri::AppHandle) -> Result<(), String> {
    show_settings(&app)
}

pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "show", "打开面板", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 JSTools", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &settings, &separator, &quit])?;
    let mut rgba = vec![0u8; 20 * 20 * 4];
    for y in 0..20 {
        for x in 0..20 {
            let outline = (3..17).contains(&x)
                && (4..18).contains(&y)
                && (x < 5 || x > 14 || y < 6 || y > 15);
            let clip = (7..13).contains(&x) && (2..6).contains(&y);
            let lines = (7..13).contains(&x) && (y == 9 || y == 12);
            if outline || clip || lines {
                let index = (y * 20 + x) * 4;
                rgba[index] = 112;
                rgba[index + 1] = 89;
                rgba[index + 2] = 220;
                rgba[index + 3] = 255;
            }
        }
    }
    TrayIconBuilder::with_id("jstools-status")
        .icon(tauri::image::Image::new_owned(rgba, 20, 20))
        .icon_as_template(true)
        .tooltip("JSTools")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => crate::show_launcher(app, "open-launcher"),
            "settings" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = show_settings(&handle) {
                        eprintln!("Settings window: {error}");
                    }
                });
            }
            "quit" => app.exit(0),
            _ => (),
        })
        .build(app)?;
    Ok(())
}
