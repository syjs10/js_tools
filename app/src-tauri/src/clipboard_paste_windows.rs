use crate::windows_support::{self as win, Handle};
use std::time::{Duration, Instant};
static CAPTURED_WINDOW: std::sync::Mutex<Option<(i32, Handle)>> = std::sync::Mutex::new(None);
pub fn capture_target(pid: i32) {
    let window = unsafe { win::GetForegroundWindow() };
    if win::window_pid(window) == pid as u32 {
        if let Ok(mut captured) = CAPTURED_WINDOW.lock() {
            *captured = Some((pid, window));
        }
    }
}
fn paste_window(pid: i32) -> Option<Handle> {
    if let Some((captured_pid, window)) = CAPTURED_WINDOW.lock().ok().and_then(|value| *value) {
        if captured_pid == pid {
            return (unsafe { win::IsWindow(window) } != 0
                && win::window_pid(window) == pid as u32)
                .then_some(window);
        }
    }
    win::target_window(pid)
}
pub fn accessibility_granted() -> bool {
    true
}
pub fn event_posting_granted() -> bool {
    true
}
pub fn open_accessibility_settings() -> Result<(), String> {
    win::shell_open(std::path::Path::new("ms-settings:easeofaccess"))
}
pub fn reveal_app(path: &std::path::Path) -> Result<(), String> {
    win::no_console(
        std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.display())),
    )
    .spawn()
    .map(|_| ())
    .map_err(|_| "无法在资源管理器中显示应用。".into())
}
pub fn frontmost_external_app() -> Option<i32> {
    win::frontmost_external_app()
}
fn released() -> bool {
    [0x10, 0x11, 0x12, 0x5b, 0x5c]
        .iter()
        .all(|key| unsafe { win::GetAsyncKeyState(*key) } >= 0)
}
pub fn prepare(pid: i32) -> Result<(), String> {
    if paste_window(pid).is_none() {
        return Err("原应用窗口已关闭，请先回到目标输入框再唤起剪贴板。".into());
    }
    let start = Instant::now();
    while !released() {
        if start.elapsed() > Duration::from_millis(1000) {
            return Err("请松开快捷键后再次选择粘贴内容。".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}
pub fn activate(pid: i32, _: &tauri::AppHandle) -> Result<(), String> {
    activate_target(pid)
}
pub fn activate_target(pid: i32) -> Result<(), String> {
    let target = paste_window(pid).ok_or("原应用窗口已关闭。")?;
    #[link(name = "user32")]
    extern "system" {
        fn IsIconic(window: Handle) -> i32;
    }
    unsafe {
        let current = win::GetCurrentThreadId();
        let foreground =
            win::GetWindowThreadProcessId(win::GetForegroundWindow(), std::ptr::null_mut());
        let destination = win::GetWindowThreadProcessId(target, std::ptr::null_mut());
        let from = foreground != 0
            && foreground != current
            && win::AttachThreadInput(current, foreground, 1) != 0;
        let to = destination != 0
            && destination != current
            && destination != foreground
            && win::AttachThreadInput(current, destination, 1) != 0;
        if IsIconic(target) != 0 {
            win::ShowWindow(target, 9);
        }
        win::BringWindowToTop(target);
        win::SetForegroundWindow(target);
        if to {
            win::AttachThreadInput(current, destination, 0);
        }
        if from {
            win::AttachThreadInput(current, foreground, 0);
        }
    }
    for _ in 0..15 {
        if unsafe { win::GetForegroundWindow() } == target {
            std::thread::sleep(Duration::from_millis(50));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("Windows 未能恢复原应用焦点，请回到目标输入框后再唤起。".into())
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Key {
    virtual_key: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
}
#[repr(C)]
union Data {
    key: Key,
    padding: [u64; 4],
}
#[repr(C)]
struct Input {
    kind: u32,
    data: Data,
}
fn key(virtual_key: u16, up: bool) -> Input {
    Input {
        kind: 1,
        data: Data {
            key: Key {
                virtual_key,
                scan: 0,
                flags: if up { 2 } else { 0 },
                time: 0,
                extra: 0,
            },
        },
    }
}
pub fn send_paste(pid: i32) -> Result<(), String> {
    let target = paste_window(pid).ok_or("原应用窗口已关闭。")?;
    if unsafe { win::GetForegroundWindow() } != target || !released() {
        return Err("粘贴前焦点或按键状态发生变化，请重试。".into());
    }
    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, input: *const Input, size: i32) -> u32;
    }
    let inputs = [
        key(0x11, false),
        key(0x56, false),
        key(0x56, true),
        key(0x11, true),
    ];
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        )
    };
    if sent != inputs.len() as u32 {
        let release = [key(0x56, true), key(0x11, true)];
        unsafe {
            SendInput(2, release.as_ptr(), std::mem::size_of::<Input>() as i32);
        }
        return Err(
            "Windows 阻止了粘贴按键。目标应用以管理员身份运行时，JSTools 也需要相同权限等级。"
                .into(),
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_input_layout_matches_x64_windows() {
        assert_eq!(std::mem::size_of::<Input>(), 40);
        assert_eq!(std::mem::size_of::<Key>(), 24);
    }
}
