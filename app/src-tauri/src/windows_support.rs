//! Windows desktop integration shared by clipboard, launcher and previews.
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
pub type Handle = isize;
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[link(name = "user32")]
extern "system" {
    pub fn GetForegroundWindow() -> Handle;
    pub fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    pub fn GetWindowRect(window: Handle, rect: *mut WinRect) -> i32;
    pub fn IsWindow(window: Handle) -> i32;
    pub fn IsWindowVisible(window: Handle) -> i32;
    pub fn GetWindow(window: Handle, command: u32) -> Handle;
    pub fn EnumWindows(
        callback: unsafe extern "system" fn(Handle, isize) -> i32,
        data: isize,
    ) -> i32;
    pub fn SetForegroundWindow(window: Handle) -> i32;
    pub fn BringWindowToTop(window: Handle) -> i32;
    pub fn ShowWindow(window: Handle, command: i32) -> i32;
    pub fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
    pub fn GetAsyncKeyState(key: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        path: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    pub fn GetCurrentThreadId() -> u32;
}
pub fn wide(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn process_path(pid: u32) -> Option<PathBuf> {
    let handle = unsafe { OpenProcess(0x1000, 0, pid) };
    if handle == 0 {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    let success =
        unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) };
    unsafe {
        CloseHandle(handle);
    }
    (success != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
}
pub fn window_pid(window: Handle) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
    }
    pid
}
fn targets() -> &'static Mutex<std::collections::HashMap<u32, Handle>> {
    static TARGETS: OnceLock<Mutex<std::collections::HashMap<u32, Handle>>> = OnceLock::new();
    TARGETS.get_or_init(Mutex::default)
}
pub fn frontmost_external_app() -> Option<i32> {
    let window = unsafe { GetForegroundWindow() };
    let pid = window_pid(window);
    if window == 0 || pid == 0 || pid == std::process::id() {
        return None;
    }
    if let Ok(mut targets) = targets().lock() {
        targets.insert(pid, window);
    }
    Some(pid as i32)
}
pub fn focus_window(target: Handle) {
    unsafe {
        let current = GetCurrentThreadId();
        let foreground = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let attached = foreground != 0
            && foreground != current
            && AttachThreadInput(current, foreground, 1) != 0;
        BringWindowToTop(target);
        SetForegroundWindow(target);
        if attached {
            AttachThreadInput(current, foreground, 0);
        }
    }
}
pub fn diagnostic(message: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("JSTOOLS_DIAGNOSTIC_FILE") {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{message}");
        }
    }
}
pub fn target_window(pid: i32) -> Option<Handle> {
    let pid = pid as u32;
    if let Some(window) = targets()
        .lock()
        .ok()
        .and_then(|targets| targets.get(&pid).copied())
    {
        if unsafe { IsWindow(window) } != 0 && window_pid(window) == pid {
            return Some(window);
        }
    }
    struct Search {
        pid: u32,
        window: Handle,
    }
    unsafe extern "system" fn find(window: Handle, data: isize) -> i32 {
        let search = &mut *(data as *mut Search);
        if window_pid(window) == search.pid
            && IsWindowVisible(window) != 0
            && GetWindow(window, 4) == 0
        {
            search.window = window;
            return 0;
        }
        1
    }
    let mut search = Search { pid, window: 0 };
    unsafe {
        EnumWindows(find, &mut search as *mut Search as isize);
    }
    (search.window != 0).then_some(search.window)
}
pub fn source_from_window(window: Handle, inferred: bool) -> Option<crate::clipboard::SourceApp> {
    let pid = window_pid(window);
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let path = process_path(pid)?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(crate::clipboard::SourceApp {
        name,
        bundle_id: Some(path.to_string_lossy().into_owned()),
        icon: thumbnail(&path, true),
        inferred,
    })
}
pub fn no_console(command: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x08000000)
}
pub fn shell_open(path: &Path) -> Result<(), String> {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            window: Handle,
            verb: *const u16,
            file: *const u16,
            args: *const u16,
            directory: *const u16,
            show: i32,
        ) -> Handle;
    }
    let path = wide(path);
    let verb = wide("open");
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result > 32 {
        Ok(())
    } else {
        Err("无法打开应用，请确认应用仍已安装。".into())
    }
}
pub fn thumbnail(path: &Path, icon: bool) -> Option<String> {
    use base64::Engine;
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP,
                BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
            },
            System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
            },
        },
    };
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        struct Com(bool);
        impl Drop for Com {
            fn drop(&mut self) {
                if self.0 {
                    unsafe {
                        CoUninitialize();
                    }
                }
            }
        }
        let _com = Com(initialized);
        let path = wide(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        let side = if icon { 48 } else { 1000 };
        let bitmap = factory
            .GetImage(
                SIZE { cx: side, cy: side },
                if icon {
                    SIIGBF_ICONONLY
                } else {
                    SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK
                },
            )
            .ok()?;
        struct Bitmap(windows::Win32::Graphics::Gdi::HBITMAP);
        impl Drop for Bitmap {
            fn drop(&mut self) {
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
        let _bitmap = Bitmap(bitmap);
        let mut object = BITMAP::default();
        if GetObjectW(
            bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut object as *mut BITMAP as *mut c_void),
        ) == 0
        {
            return None;
        }
        let (width, height) = (object.bmWidth, object.bmHeight.abs());
        if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if rows == 0 {
            return None;
        }
        let transparent = pixels.chunks_exact(4).all(|pixel| pixel[3] == 0);
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            if transparent {
                pixel[3] = 255;
            }
        }
        let bytes = encode_png(width as u32, height as u32, &pixels)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return None;
        }
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
}
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if pixels.len() != expected || expected > 64 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(pixels).ok()?;
    }
    Some(bytes)
}
