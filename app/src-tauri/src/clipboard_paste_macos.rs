use core_foundation::{
    base::TCFType,
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
use objc2::{rc::autoreleasepool, sel, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSURL};
use std::{
    ffi::c_void,
    thread,
    time::{Duration, Instant},
};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: CFStringRef,
        value: *mut *const c_void,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: *const c_void,
        attribute: CFStringRef,
        value: *const c_void,
    ) -> i32;
    fn AXUIElementPerformAction(element: *const c_void, action: CFStringRef) -> i32;
}

pub fn accessibility_granted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

fn request_accessibility() -> bool {
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) }
}

pub fn open_accessibility_settings() -> Result<(), String> {
    request_accessibility();
    if !event_posting_granted() {
        unsafe { CGRequestPostEventAccess() };
    }
    autoreleasepool(|_| {
        let url = NSURL::URLWithString(&NSString::from_str(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        ))
        .ok_or("无法创建辅助功能设置链接。")?;
        if NSWorkspace::sharedWorkspace().openURL(&url) {
            Ok(())
        } else {
            Err("无法打开系统设置，请手动打开隐私与安全性 → 辅助功能。".into())
        }
    })
}

pub fn reveal_app(path: &std::path::Path) -> Result<(), String> {
    if !path.exists() {
        return Err("当前应用位置已变化，请重新启动后重试。".into());
    }
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_slice(&[&*url]));
        Ok(())
    })
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGEventSourceCreate(state: i32) -> *mut c_void;
    fn CGEventSourceSetLocalEventsSuppressionInterval(source: *mut c_void, seconds: f64);
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventSetType(event: *mut c_void, kind: u32);
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(value: *const c_void);
    fn CFRetain(value: *const c_void) -> *const c_void;
}
// AX objects are retained across the search session. The mutex serializes access,
// and CoreFoundation references may be retained/released on the paste worker.
struct AxElement(*const c_void);
unsafe impl Send for AxElement {}
impl Clone for AxElement {
    fn clone(&self) -> Self {
        Self(unsafe { CFRetain(self.0) })
    }
}
impl Drop for AxElement {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
#[derive(Clone)]
struct CapturedFocus {
    pid: i32,
    window: Option<AxElement>,
    element: Option<AxElement>,
}
static CAPTURED_FOCUS: std::sync::Mutex<Option<CapturedFocus>> = std::sync::Mutex::new(None);
fn attribute(element: *const c_void, name: CFStringRef) -> Option<AxElement> {
    let mut value = std::ptr::null();
    (unsafe { AXUIElementCopyAttributeValue(element, name, &mut value) } == 0 && !value.is_null())
        .then(|| AxElement(value))
}
pub fn capture_target(pid: i32) {
    if !accessibility_granted() {
        if let Ok(mut captured) = CAPTURED_FOCUS.lock() {
            *captured = None;
        }
        return;
    }
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return;
    }
    let app = AxElement(app);
    let focus = CapturedFocus {
        pid,
        window: attribute(
            app.0,
            CFString::new("AXFocusedWindow").as_concrete_TypeRef(),
        ),
        element: attribute(
            app.0,
            CFString::new("AXFocusedUIElement").as_concrete_TypeRef(),
        ),
    };
    if let Ok(mut captured) = CAPTURED_FOCUS.lock() {
        *captured = Some(focus);
    }
}
fn restore_captured_focus(pid: i32) -> Result<(), String> {
    let focus = CAPTURED_FOCUS
        .lock()
        .map_err(|_| "原输入位置暂不可用。")?
        .clone();
    let Some(focus) = focus.filter(|focus| focus.pid == pid) else {
        return Ok(());
    };
    if let Some(window) = focus.window {
        let action = CFString::new("AXRaise");
        let result = unsafe { AXUIElementPerformAction(window.0, action.as_concrete_TypeRef()) };
        if result != 0 && result != -25206 {
            return Err("原窗口已关闭或无法恢复，请回到目标输入框重新唤起剪贴板。".into());
        }
    }
    if let Some(element) = focus.element {
        let value = CFBoolean::true_value();
        let attribute = CFString::new("AXFocused");
        let result = unsafe {
            AXUIElementSetAttributeValue(
                element.0,
                attribute.as_concrete_TypeRef(),
                value.as_concrete_TypeRef() as *const c_void,
            )
        };
        if result != 0 && result != -25205 && result != -25206 {
            return Err("原输入框已失效，已取消粘贴，请重新在目标位置唤起剪贴板。".into());
        }
    }
    Ok(())
}

pub fn frontmost_external_app() -> Option<i32> {
    autoreleasepool(|_| {
        let pid = NSWorkspace::sharedWorkspace()
            .frontmostApplication()?
            .processIdentifier();
        (pid > 0 && pid as u32 != std::process::id()).then_some(pid)
    })
}

fn valid_target(pid: i32) -> bool {
    pid > 0
        && pid as u32 != std::process::id()
        && NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .is_some_and(|app| !app.isTerminated())
}

fn keys_released() -> bool {
    // Wait for the confirmation key and both sides of all shortcut modifiers.
    // Include arbitrary configured shortcut trigger keys, not only Return/modifiers.
    (0..128)
        // Read hardware state, not the combined table containing our synthetic Cmd key.
        .all(|key| !unsafe { CGEventSourceKeyState(1, key) })
}

pub fn event_posting_granted() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}

fn check_permission() -> Result<(), String> {
    if !accessibility_granted() || !event_posting_granted() {
        return Err("macOS 尚未允许当前运行版本通过辅助功能发送粘贴按键。请在辅助功能设置中重新添加当前 JSTools 并开启权限，然后退出并重新启动。更新安装包后，旧版本的授权可能失效。".into());
    }
    Ok(())
}

pub fn prepare(pid: i32) -> Result<(), String> {
    if let Err(error) = check_permission() {
        static REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !REQUESTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            request_accessibility();
        }
        return Err(error);
    }
    if !autoreleasepool(|_| valid_target(pid)) {
        return Err("原应用已退出，请重新在目标输入框中唤起剪贴板。".into());
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while !keys_released() {
        if Instant::now() >= deadline {
            return Err("请松开快捷键后重试粘贴。".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

pub fn activate(pid: i32, handle: &tauri::AppHandle) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    handle
        .run_on_main_thread(move || {
            let activated = autoreleasepool(|_| {
                if !valid_target(pid) {
                    return false;
                }
                let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                else {
                    return false;
                };
                let Some(mtm) = MainThreadMarker::new() else {
                    return false;
                };
                let current = NSApplication::sharedApplication(mtm);
                if current.respondsToSelector(sel!(yieldActivationToApplication:)) {
                    // macOS 14+ uses cooperative activation; the old IgnoreOtherApps flag is ignored.
                    current.yieldActivationToApplication(&app);
                    app.activateFromApplication_options(
                        &NSRunningApplication::currentApplication(),
                        NSApplicationActivationOptions::empty(),
                    )
                } else {
                    #[allow(deprecated)]
                    app.activateWithOptions(
                        NSApplicationActivationOptions::ActivateIgnoringOtherApps,
                    )
                }
            });
            let _ = sender.send(activated);
        })
        .map_err(|_| "无法安排恢复原应用焦点，请重试。")?;
    let activated = receiver
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "恢复原应用焦点超时，请重试。")?;
    if !activated {
        return Err("无法恢复原应用焦点，请重新唤起剪贴板。".into());
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if frontmost_external_app() == Some(pid) {
            // Frontmost changes before the application's input window has finished activating.
            thread::sleep(Duration::from_millis(150));
            restore_captured_focus(pid)?;
            thread::sleep(Duration::from_millis(30));
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("原应用没有获得焦点，已取消粘贴，请重试。".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

struct Event(*mut c_void);
impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

pub fn send_paste(pid: i32) -> Result<(), String> {
    check_permission()?;
    if frontmost_external_app() != Some(pid) || !keys_released() {
        return Err("目标焦点或权限已变化，已取消粘贴，请重新唤起剪贴板。".into());
    }
    let events = PasteEvents::new()?;
    // Use the normal session input route. PID-only delivery can skip application
    // shortcut handling (notably in browsers and apps with multiple processes).
    events.command_down.post();
    thread::sleep(Duration::from_millis(15));
    if let Err(error) = check_permission() {
        events.command_up.post();
        return Err(error);
    }
    // CGEventPost at the HID tap updates the system key table even for a private
    // event source. After posting Command-down, our own key is expected to be held;
    // checking keys_released here falsely cancels every paste on affected macOS.
    if frontmost_external_app() != Some(pid) {
        events.command_up.post();
        return Err("发送前原应用失去焦点，已取消粘贴，请回到原输入框重试。".into());
    }
    events.key_down.post();
    thread::sleep(Duration::from_millis(20));
    // Always balance both keys, even if focus changes after key-down. Never retry
    // automatically: a successful paste has no general acknowledgement API.
    events.key_up.post();
    thread::sleep(Duration::from_millis(15));
    events.command_up.post();
    Ok(())
}

impl Event {
    fn post(&self) {
        unsafe { CGEventPost(0, self.0) };
    }
}

struct PasteEvents {
    command_down: Event,
    key_down: Event,
    key_up: Event,
    command_up: Event,
    _source: Event,
}
impl PasteEvents {
    fn new() -> Result<Self, String> {
        // Keep synthetic modifier state separate from hardware and previous pastes.
        let source = unsafe { CGEventSourceCreate(-1) };
        if source.is_null() {
            return Err("无法创建粘贴事件源，请重试。".into());
        }
        let source = Event(source);
        unsafe { CGEventSourceSetLocalEventsSuppressionInterval(source.0, 0.0) };
        let key = |code, down, flags| {
            let event = unsafe { CGEventCreateKeyboardEvent(source.0, code, down) };
            if event.is_null() {
                return Err("无法创建粘贴按键，请重试。".to_string());
            }
            let event = Event(event);
            unsafe {
                CGEventSetFlags(event.0, flags);
                if code == 55 {
                    CGEventSetType(event.0, 12);
                }
            }
            Ok(event)
        };
        Ok(Self {
            command_down: key(55, true, 1 << 20)?,
            key_down: key(9, true, 1 << 20)?,
            key_up: key(9, false, 1 << 20)?,
            command_up: key(55, false, 0)?,
            _source: source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventGetType(event: *const c_void) -> u32;
        fn CGEventGetFlags(event: *const c_void) -> u64;
        fn CGEventGetIntegerValueField(event: *const c_void, field: u32) -> i64;
    }

    #[test]
    fn native_paste_events_include_balanced_command_and_v_keys() {
        // Construct and inspect only; this test never posts input or touches the clipboard.
        let events = PasteEvents::new().unwrap();
        for (event, kind, code, flags) in [
            (&events.command_down, 12, 55, 1 << 20),
            (&events.key_down, 10, 9, 1 << 20),
            (&events.key_up, 11, 9, 1 << 20),
            (&events.command_up, 12, 55, 0),
        ] {
            unsafe {
                assert_eq!(CGEventGetType(event.0), kind);
                assert_eq!(CGEventGetIntegerValueField(event.0, 9), code);
                assert_eq!(CGEventGetFlags(event.0), flags);
            }
        }
    }
}
