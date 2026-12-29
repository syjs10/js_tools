use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityStatus {
    supported: bool,
    granted: bool,
    accessibility_granted: bool,
    event_posting_granted: bool,
    app_path: String,
    app_name: String,
}

fn authorization_path(executable: &std::path::Path) -> std::path::PathBuf {
    executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .unwrap_or(executable)
        .to_path_buf()
}

#[tauri::command]
pub fn get_accessibility_status() -> Result<AccessibilityStatus, String> {
    let executable = std::env::current_exe().map_err(|_| "无法定位当前应用。")?;
    let path = authorization_path(&executable);
    let accessibility_granted = platform::accessibility_granted();
    let event_posting_granted = platform::event_posting_granted();
    Ok(AccessibilityStatus {
        supported: cfg!(any(target_os = "macos", target_os = "windows")),
        granted: accessibility_granted && event_posting_granted,
        accessibility_granted,
        event_posting_granted,
        app_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "JSTools".into()),
        app_path: path.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn open_accessibility_settings() -> Result<(), String> {
    platform::open_accessibility_settings()
}

#[tauri::command]
pub fn reveal_accessibility_app() -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|_| "无法定位当前应用。")?;
    platform::reveal_app(&authorization_path(&executable))
}

#[derive(Default)]
pub struct PasteState {
    destination: Mutex<Destination>,
    busy: AtomicBool,
}

#[derive(Default)]
struct Destination {
    recent: Option<i32>,
    captured: Option<i32>,
}
impl Destination {
    fn observe(&mut self, pid: i32) {
        self.recent = Some(pid);
    }
    fn capture(&mut self, foreground: Option<i32>) {
        self.captured = foreground.or(self.captured).or(self.recent);
    }
}

impl PasteState {
    pub fn capture(&self) {
        // Restoring the panel after a failed paste must not replace its original target.
        if self.busy.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut destination) = self.destination.lock() {
            let foreground = platform::frontmost_external_app();
            if let Some(pid) = foreground {
                platform::capture_target(pid);
            }
            destination.capture(foreground);
        }
    }

    pub fn observe(&self) {
        if self.busy.load(Ordering::Acquire) {
            return;
        }
        if let Some(pid) = platform::frontmost_external_app() {
            if let Ok(mut destination) = self.destination.lock() {
                destination.observe(pid);
            }
        }
    }

    pub fn begin(&self) -> Result<PasteGuard<'_>, String> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "正在粘贴，请稍候。")?;
        Ok(PasteGuard(self))
    }

    pub fn paste(
        &self,
        app: &tauri::AppHandle,
        write: impl FnOnce() -> Result<(), String>,
        hide: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let target = self
            .destination
            .lock()
            .map_err(|_| "粘贴目标暂不可用。")?
            .captured
            .ok_or("没有可用的目标应用，请先在目标输入框中唤起剪贴板。")?;
        perform(&NativeTarget { pid: target, app }, write, hide)
    }
}

pub struct PasteGuard<'a>(&'a PasteState);
impl Drop for PasteGuard<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

trait Target {
    fn prepare(&self) -> Result<(), String>;
    fn activate(&self) -> Result<(), String>;
    fn send_paste(&self) -> Result<(), String>;
}
struct NativeTarget<'a> {
    pid: i32,
    app: &'a tauri::AppHandle,
}
impl Target for NativeTarget<'_> {
    fn prepare(&self) -> Result<(), String> {
        platform::prepare(self.pid)
    }
    fn activate(&self) -> Result<(), String> {
        platform::activate(self.pid, self.app)
    }
    fn send_paste(&self) -> Result<(), String> {
        platform::send_paste(self.pid)
    }
}

fn perform(
    target: &impl Target,
    write: impl FnOnce() -> Result<(), String>,
    hide: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    target.prepare()?;
    write()?;
    hide()?;
    target.activate()?;
    target.send_paste()
}

#[cfg(target_os = "macos")]
#[path = "clipboard_paste_macos.rs"]
mod platform;

#[cfg(target_os = "windows")]
#[path = "clipboard_paste_windows.rs"]
pub(crate) mod platform;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn accessibility_granted() -> bool {
        false
    }
    pub fn event_posting_granted() -> bool {
        false
    }
    pub fn open_accessibility_settings() -> Result<(), String> {
        Err("辅助功能授权入口仅支持 macOS。".into())
    }
    pub fn reveal_app(_: &std::path::Path) -> Result<(), String> {
        open_accessibility_settings()
    }
    pub fn frontmost_external_app() -> Option<i32> {
        None
    }
    pub fn capture_target(_: i32) {}
    pub fn prepare(_: i32) -> Result<(), String> {
        Err("当前平台暂不支持直接粘贴。".into())
    }
    pub fn activate(pid: i32, _: &tauri::AppHandle) -> Result<(), String> {
        prepare(pid)
    }
    pub fn send_paste(pid: i32) -> Result<(), String> {
        prepare(pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[test]
    fn authorization_uses_running_bundle_or_exact_development_binary() {
        use std::path::Path;
        assert_eq!(
            authorization_path(Path::new("/Applications/JSTools.app/Contents/MacOS/app")),
            Path::new("/Applications/JSTools.app")
        );
        assert_eq!(
            authorization_path(Path::new("/project/target/debug/app")),
            Path::new("/project/target/debug/app")
        );
    }
    struct FakeTarget<'a> {
        calls: &'a RefCell<Vec<&'static str>>,
        fail: Option<&'static str>,
    }
    impl FakeTarget<'_> {
        fn step(&self, name: &'static str) -> Result<(), String> {
            self.calls.borrow_mut().push(name);
            if self.fail == Some(name) {
                Err(name.into())
            } else {
                Ok(())
            }
        }
    }
    impl Target for FakeTarget<'_> {
        fn prepare(&self) -> Result<(), String> {
            self.step("prepare")
        }
        fn activate(&self) -> Result<(), String> {
            self.step("activate")
        }
        fn send_paste(&self) -> Result<(), String> {
            self.step("paste")
        }
    }
    #[test]
    fn writes_then_hides_then_restores_target_before_pasting() {
        let calls = RefCell::new(Vec::new());
        let target = FakeTarget {
            calls: &calls,
            fail: None,
        };
        perform(
            &target,
            || {
                calls.borrow_mut().push("write");
                Ok(())
            },
            || {
                calls.borrow_mut().push("hide");
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            *calls.borrow(),
            ["prepare", "write", "hide", "activate", "paste"]
        );
    }
    #[test]
    fn permission_and_focus_failures_never_send_paste() {
        for failed in ["prepare", "activate"] {
            let calls = RefCell::new(Vec::new());
            let target = FakeTarget {
                calls: &calls,
                fail: Some(failed),
            };
            assert!(perform(
                &target,
                || {
                    calls.borrow_mut().push("write");
                    Ok(())
                },
                || {
                    calls.borrow_mut().push("hide");
                    Ok(())
                }
            )
            .is_err());
            assert!(!calls.borrow().contains(&"paste"));
            if failed == "prepare" {
                assert_eq!(*calls.borrow(), ["prepare"]);
            }
        }
    }
    #[test]
    fn clipboard_write_failure_keeps_panel_open() {
        let calls = RefCell::new(Vec::new());
        let target = FakeTarget {
            calls: &calls,
            fail: None,
        };
        assert!(perform(
            &target,
            || Err("clipboard busy".into()),
            || {
                calls.borrow_mut().push("hide");
                Ok(())
            }
        )
        .is_err());
        assert_eq!(*calls.borrow(), ["prepare"]);
    }
    #[test]
    fn concurrent_requests_are_rejected_and_guard_releases_on_error() {
        let state = PasteState::default();
        let guard = state.begin().unwrap();
        assert!(state.begin().is_err());
        drop(guard);
        assert!(state.begin().is_ok());
    }
    #[test]
    fn destination_stays_in_original_app_while_permission_settings_are_open() {
        let mut destination = Destination::default();
        destination.observe(101);
        destination.capture(Some(101));
        destination.observe(202); // User goes to System Settings.
        destination.capture(None); // Reopening inside JSTools keeps the original destination.
        assert_eq!(destination.captured, Some(101));
        destination.capture(Some(303)); // Explicit invocation from a different editor.
        assert_eq!(destination.captured, Some(303));
    }
    #[test]
    fn destination_uses_recent_external_app_only_for_initial_invocation() {
        let mut destination = Destination::default();
        destination.capture(None);
        assert_eq!(destination.captured, None);
        destination.observe(101);
        destination.capture(None);
        assert_eq!(destination.captured, Some(101));
        destination.observe(202);
        assert_eq!(destination.captured, Some(101));
    }
}
