use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{Emitter, Manager, WebviewWindow};

const TOP_RATIO: f64 = 0.20;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}
impl Rect {
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}
#[derive(Clone)]
struct Screen {
    id: String,
    bounds: Rect,
    work: Rect,
    primary: bool,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct SavedScreen {
    screen_id: Option<String>,
}
struct Placement {
    saved: SavedScreen,
    height: f64,
    dragged: bool,
}
impl Placement {
    fn begin_show(&mut self) {
        self.dragged = false;
    }
}
pub struct PositionState {
    placement: Mutex<Placement>,
    path: PathBuf,
    generation: AtomicU64,
}

pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let directory = app.path().app_data_dir()?;
    fs::create_dir_all(&directory)?;
    let path = directory.join("launcher-position.json");
    let saved = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    app.manage(PositionState {
        placement: Mutex::new(Placement {
            saved,
            height: 60.0,
            dragged: false,
        }),
        path,
        generation: AtomicU64::new(0),
    });
    Ok(())
}

fn select_screen<'a>(
    screens: &'a [Screen],
    focus: Option<(f64, f64)>,
    last: Option<&str>,
) -> Option<&'a Screen> {
    focus
        .and_then(|point| screens.iter().find(|screen| screen.bounds.contains(point)))
        .or_else(|| last.and_then(|id| screens.iter().find(|screen| screen.id == id)))
        .or_else(|| screens.iter().find(|screen| screen.primary))
        .or_else(|| screens.first())
}

fn geometry(bounds: Rect, work: Rect, wanted_height: f64) -> (f64, f64, f64, f64) {
    let panel_width = 800.0_f64.min(work.width);
    let panel_x = (bounds.x + (bounds.width - panel_width) / 2.0)
        .clamp(work.x, work.x + work.width - panel_width);
    // Match the reference launcher: top at 20% of the full screen, independent of panel height.
    let panel_y = (bounds.y + bounds.height * TOP_RATIO).clamp(work.y, work.y + work.height);
    let panel_height = wanted_height.min((work.y + work.height - panel_y).max(0.0));
    (panel_x, panel_y, panel_width, panel_height)
}

fn position(window: &WebviewWindow, focus: Option<(f64, f64)>) -> Result<(), String> {
    let screens = platform::screens(window)?;
    let state = window.app_handle().state::<PositionState>();
    let mut placement = state.placement.lock().map_err(|_| "面板位置暂不可用。")?;
    if placement.dragged {
        return Ok(());
    }
    let Some(screen) = select_screen(&screens, focus, placement.saved.screen_id.as_deref()) else {
        return Ok(());
    };
    if placement.saved.screen_id.as_deref() != Some(&screen.id) {
        placement.saved.screen_id = Some(screen.id.clone());
        if let Ok(bytes) = serde_json::to_vec(&placement.saved) {
            if let Err(error) = fs::write(&state.path, bytes) {
                eprintln!("Remember launcher screen: {error}");
            }
        }
    }
    // Pin the intended screen before applying the frame, so activation corrections use the same screen even if AppKit adjusts it.
    let height = platform::apply(window, screen, placement.height)?;
    let _ = window.emit("launcher-height-changed", height);
    Ok(())
}

pub fn resize(window: &WebviewWindow, height: f64) -> Result<(), String> {
    window
        .app_handle()
        .state::<PositionState>()
        .placement
        .lock()
        .map_err(|_| "面板位置暂不可用。")?
        .height = height;
    let panel = window.clone();
    window
        .run_on_main_thread(move || {
            let state = panel.app_handle().state::<PositionState>();
            let manual = state
                .placement
                .lock()
                .map(|value| value.dragged)
                .unwrap_or(false);
            if manual {
                match platform::resize_at_current(&panel, height) {
                    Ok(height) => {
                        let _ = panel.emit("launcher-height-changed", height);
                    }
                    Err(error) => eprintln!("Resize dragged launcher: {error}"),
                }
                return;
            }
            if let Err(error) = position(&panel, None) {
                eprintln!("Resize launcher: {error}");
            }
        })
        .map_err(|error| error.to_string())
}

pub fn show(window: &WebviewWindow, event: Option<&str>) {
    let panel = window.clone();
    let event = event.map(str::to_owned);
    if let Err(error) = window.run_on_main_thread(move || {
        if let Ok(mut placement) = panel.app_handle().state::<PositionState>().placement.lock() {
            placement.begin_show();
        }
        let generation = panel
            .app_handle()
            .state::<PositionState>()
            .generation
            .fetch_add(1, Ordering::Relaxed)
            + 1;
        panel
            .app_handle()
            .state::<crate::clipboard_paste::PasteState>()
            .capture();
        // Read the external focus before JSTools takes focus; pin this screen for all resizes.
        if let Err(error) = position(&panel, platform::focused_window_center()) {
            eprintln!("Show launcher: {error}");
        }
        if let Some(event) = event {
            let _ = panel.emit(&event, ());
            if event != "open-clipboard" {
                let _ = panel.emit("launcher-shown", ());
            }
        } else {
            let _ = panel.emit("launcher-shown", ());
        }
        let shown = panel.show();
        #[cfg(target_os = "windows")]
        crate::windows_support::diagnostic(&format!("Show panel: {shown:?}"));
        if let Err(error) = shown {
            eprintln!("Show panel: {error}");
        }
        #[cfg(target_os = "windows")]
        if let Ok(window) = panel.hwnd() {
            crate::windows_support::focus_window(window.0 as isize);
        }
        let _ = panel.set_focus();
        // AppKit can adjust the frame while ordering/activating the window. Correct the visible frame too.
        if let Err(error) = position(&panel, None) {
            eprintln!("Position visible launcher: {error}");
        }
        settle_position(&panel, generation);
    }) {
        eprintln!("Schedule launcher: {error}");
    }
}

fn settle_position(window: &WebviewWindow, generation: u64) {
    let panel = window.clone();
    std::thread::spawn(move || {
        for delay in [150, 250] {
            std::thread::sleep(Duration::from_millis(delay));
            let settled = panel.clone();
            let _ = panel.run_on_main_thread(move || {
                if settled
                    .app_handle()
                    .state::<PositionState>()
                    .generation
                    .load(Ordering::Relaxed)
                    != generation
                    || !settled.is_visible().unwrap_or(false)
                {
                    return;
                }
                if let Err(error) = position(&settled, None) {
                    eprintln!("Settle launcher position: {error}");
                }
            });
        }
    });
}

pub fn on_focused(window: &WebviewWindow) {
    if window
        .app_handle()
        .state::<PositionState>()
        .placement
        .lock()
        .map(|value| value.dragged)
        .unwrap_or(true)
    {
        return;
    }
    let generation = window
        .app_handle()
        .state::<PositionState>()
        .generation
        .load(Ordering::Relaxed);
    if generation != 0 {
        settle_position(window, generation);
    }
}

#[tauri::command]
pub fn launcher_drag_started(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the launcher can change drag state".into());
    }
    let state = window.app_handle().state::<PositionState>();
    state
        .placement
        .lock()
        .map_err(|_| "面板位置暂不可用。")?
        .dragged = true;
    // Invalidate delayed activation corrections so they cannot pull the window back while dragging.
    state.generation.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

#[cfg(target_os = "macos")]
#[path = "launcher_position_macos.rs"]
mod platform;

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::*;
    pub fn screens(window: &WebviewWindow) -> Result<Vec<Screen>, String> {
        let primary = window
            .primary_monitor()
            .map_err(|error| error.to_string())?;
        Ok(window
            .available_monitors()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|monitor| {
                let origin = monitor.position();
                let size = monitor.size();
                let work = monitor.work_area();
                Screen {
                    id: format!("{:?}:{}:{}", monitor.name(), origin.x, origin.y),
                    bounds: Rect {
                        x: origin.x as f64,
                        y: origin.y as f64,
                        width: size.width as f64,
                        height: size.height as f64,
                    },
                    work: Rect {
                        x: work.position.x as f64,
                        y: work.position.y as f64,
                        width: work.size.width as f64,
                        height: work.size.height as f64,
                    },
                    primary: primary
                        .as_ref()
                        .is_some_and(|value| value.position() == origin),
                }
            })
            .collect())
    }
    pub fn apply(window: &WebviewWindow, selected: &Screen, height: f64) -> Result<f64, String> {
        let work = selected.work;
        let screen = window
            .monitor_from_point(work.x + work.width / 2.0, work.y + work.height / 2.0)
            .map_err(|error| error.to_string())?
            .ok_or("屏幕已断开连接。")?;
        let scale = screen.scale_factor();
        let logical = |rect: Rect| Rect {
            x: rect.x / scale,
            y: rect.y / scale,
            width: rect.width / scale,
            height: rect.height / scale,
        };
        let (x, y, width, height) = geometry(logical(selected.bounds), logical(work), height);
        window
            .set_position(tauri::PhysicalPosition::new(
                (x * scale).round() as i32,
                (y * scale).round() as i32,
            ))
            .map_err(|error| error.to_string())?;
        window
            .set_size(tauri::PhysicalSize::new(
                (width * scale).round() as u32,
                (height * scale).round() as u32,
            ))
            .map_err(|error| error.to_string())?;
        Ok(height)
    }
    pub fn resize_at_current(window: &WebviewWindow, height: f64) -> Result<f64, String> {
        let position = window.outer_position().map_err(|error| error.to_string())?;
        let scale = window.scale_factor().map_err(|error| error.to_string())?;
        let width = window
            .inner_size()
            .map_err(|error| error.to_string())?
            .to_logical::<f64>(scale)
            .width;
        window
            .set_size(tauri::LogicalSize::new(width, height))
            .map_err(|error| error.to_string())?;
        window
            .set_position(position)
            .map_err(|error| error.to_string())?;
        Ok(height)
    }
    #[cfg(target_os = "windows")]
    pub fn focused_window_center() -> Option<(f64, f64)> {
        #[repr(C)]
        struct WinRect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> *mut std::ffi::c_void;
            fn GetWindowRect(window: *mut std::ffi::c_void, rect: *mut WinRect) -> i32;
            fn GetWindowThreadProcessId(window: *mut std::ffi::c_void, pid: *mut u32) -> u32;
        }
        let window = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
        }
        if pid == std::process::id() {
            return None;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return None;
        }
        Some((
            (rect.left as f64 + rect.right as f64) / 2.0,
            (rect.top as f64 + rect.bottom as f64) / 2.0,
        ))
    }
    #[cfg(not(target_os = "windows"))]
    pub fn focused_window_center() -> Option<(f64, f64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen(id: &str, x: f64, y: f64, primary: bool) -> Screen {
        Screen {
            id: id.into(),
            bounds: Rect {
                x,
                y,
                width: 1440.0,
                height: 900.0,
            },
            work: Rect {
                x,
                y: y + 25.0,
                width: 1440.0,
                height: 875.0,
            },
            primary,
        }
    }
    #[test]
    fn focus_wins_and_absent_focus_reuses_last_screen() {
        let screens = [
            screen("main", 0.0, 0.0, true),
            screen("left", -1440.0, 0.0, false),
        ];
        assert_eq!(
            select_screen(&screens, Some((-700.0, 200.0)), Some("main"))
                .unwrap()
                .id,
            "left"
        );
        assert_eq!(
            select_screen(&screens, None, Some("left")).unwrap().id,
            "left"
        );
        assert_eq!(
            select_screen(&screens, Some((9999.0, 9999.0)), Some("left"))
                .unwrap()
                .id,
            "left"
        );
    }
    #[test]
    fn first_launch_and_disconnected_screen_fall_back_to_primary() {
        let screens = [
            screen("left", -1440.0, 0.0, false),
            screen("main", 0.0, 0.0, true),
        ];
        assert_eq!(select_screen(&screens, None, None).unwrap().id, "main");
        assert_eq!(
            select_screen(&screens, None, Some("unplugged")).unwrap().id,
            "main"
        );
        assert!(select_screen(&[], None, None).is_none());
    }
    #[test]
    fn resizing_keeps_search_top_even_on_short_or_negative_screens() {
        for (x, y, width, height) in [
            (0.0, 25.0, 1440.0, 900.0),
            (-1920.0, -1080.0, 1920.0, 1080.0),
            (0.0, 25.0, 600.0, 500.0),
        ] {
            let bounds = Rect {
                x,
                y,
                width,
                height,
            };
            let a = geometry(bounds, bounds, 60.0);
            let b = geometry(bounds, bounds, 640.0);
            assert_eq!((a.0, a.1), (b.0, b.1));
            assert!((a.1 - y - height * 0.20).abs() < 0.001);
            assert!(b.0 >= x && b.1 >= y && b.0 + b.2 <= x + width && b.1 + b.3 <= y + height);
        }
    }
    #[test]
    fn panel_centers_on_full_screen_and_shortens_height_without_moving_anchor() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let work = Rect {
            x: 70.0,
            y: 25.0,
            width: 1370.0,
            height: 825.0,
        };
        assert_eq!(geometry(bounds, work, 60.0), (320.0, 180.0, 800.0, 60.0));
        assert_eq!(geometry(bounds, work, 640.0), (320.0, 180.0, 800.0, 640.0));
    }
    #[test]
    fn every_reopen_restores_anchor_after_drag_and_remembers_screen_only() {
        let screens = [
            screen("main", 0.0, 0.0, true),
            screen("left", -1440.0, 0.0, false),
        ];
        let mut placement = Placement {
            saved: SavedScreen {
                screen_id: Some("left".into()),
            },
            height: 512.0,
            dragged: true,
        };
        for dragged_point in [(-1300.0, 50.0), (20.0, 700.0), (1000.0, -200.0)] {
            placement.dragged = true;
            placement.begin_show();
            let screen =
                select_screen(&screens, None, placement.saved.screen_id.as_deref()).unwrap();
            let restored = geometry(screen.bounds, screen.work, placement.height);
            assert!(!placement.dragged);
            assert_eq!((restored.0, restored.1), (-1120.0, 180.0));
            assert_ne!((restored.0, restored.1), dragged_point);
            let saved = serde_json::to_value(&placement.saved).unwrap();
            assert_eq!(saved, serde_json::json!({"screen_id":"left"}));
        }
        let focused = select_screen(
            &screens,
            Some((500.0, 300.0)),
            placement.saved.screen_id.as_deref(),
        )
        .unwrap();
        assert_eq!(focused.id, "main");
    }
    #[test]
    fn remembered_screen_survives_restart_and_resolution_changes() {
        let saved = SavedScreen {
            screen_id: Some("left".into()),
        };
        let restored: SavedScreen =
            serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        let screens = [
            screen("main", 0.0, 0.0, true),
            screen("left", -1920.0, -200.0, false),
        ];
        assert_eq!(
            select_screen(&screens, None, restored.screen_id.as_deref())
                .unwrap()
                .bounds
                .x,
            -1920.0
        );
    }
}
