//! Native fixtures run only on a disposable Windows CI desktop.
use crate::{
    clipboard::{ClipboardEntry, ClipboardKind},
    windows_support as win,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
fn entry(kind: ClipboardKind, text: String, image: Option<String>) -> ClipboardEntry {
    ClipboardEntry {
        id: 1,
        text,
        copied_at: 1,
        favorite: false,
        copy_count: 1,
        kind,
        image_base64: image,
        source_app: None,
    }
}
#[test]
#[ignore = "Uses clipboard and a temporary Win32 receiver; CI desktop only"]
fn windows_native_clipboard_and_paste() {
    use base64::Engine;
    let folder = std::env::temp_dir().join(format!("jstools-native-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let text = "JSTools native 中文 🚀";
    crate::clipboard::platform::write_entry(&entry(ClipboardKind::Text, text.into(), None))
        .unwrap();
    let (_, payload) = crate::clipboard::platform::read(true, None).unwrap();
    assert_eq!(payload.unwrap().text, text);
    let png = win::encode_png(1, 1, &[255, 0, 100, 255]).unwrap();
    crate::clipboard::platform::write_entry(&entry(
        ClipboardKind::Image,
        "图片".into(),
        Some(base64::engine::general_purpose::STANDARD.encode(&png)),
    ))
    .unwrap();
    let (_, payload) = crate::clipboard::platform::read(true, None).unwrap();
    assert!(payload.unwrap().kind == ClipboardKind::Image);
    let file = folder.join("中文 file.txt");
    fs::write(&file, "preview").unwrap();
    crate::clipboard::platform::write_entry(&entry(
        ClipboardKind::File,
        file.display().to_string(),
        None,
    ))
    .unwrap();
    let (_, payload) = crate::clipboard::platform::read(true, None).unwrap();
    assert_eq!(payload.unwrap().text, file.display().to_string());
    assert_eq!(
        crate::file_preview::read(&file).unwrap().text.as_deref(),
        Some("preview")
    );
    assert!(
        win::thumbnail(&std::env::current_exe().unwrap(), true).is_some(),
        "Shell application icon should be available"
    );
    let receiver = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(receiver)
        .args([
            "--exact",
            "windows_native_tests::windows_native_paste_receiver",
            "--ignored",
            "--nocapture",
        ])
        .env("JSTOOLS_NATIVE_RECEIVER", &folder)
        .spawn()
        .unwrap();
    struct Child<'a>(&'a mut std::process::Child);
    impl Drop for Child<'_> {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let guard = Child(&mut child);
    let start = Instant::now();
    while !folder.join("ready").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Receiver did not open"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = guard.0.id() as i32;
    let target = win::target_window(pid).unwrap();
    unsafe {
        win::SetForegroundWindow(target);
    }
    crate::clipboard_paste::platform::prepare(pid).unwrap();
    crate::clipboard_paste::platform::activate_target(pid).unwrap();
    crate::clipboard::platform::write_entry(&entry(ClipboardKind::Text, text.into(), None))
        .unwrap();
    crate::clipboard_paste::platform::send_paste(pid).unwrap();
    let start = Instant::now();
    while !folder.join("result").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Paste did not arrive"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(folder.join("result")).unwrap(), text);
    assert!(win::source_from_window(target, true).is_some());
    drop(guard);
    fs::remove_dir_all(folder).unwrap();
}
#[test]
#[ignore = "Helper process for windows_native_clipboard_and_paste"]
fn windows_native_paste_receiver() {
    let Some(folder) = std::env::var_os("JSTOOLS_NATIVE_RECEIVER").map(PathBuf::from) else {
        return;
    };
    use std::ffi::c_void;
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct Message {
        window: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: Point,
        private: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *const c_void,
        ) -> isize;
        fn PeekMessageW(
            message: *mut Message,
            window: isize,
            first: u32,
            last: u32,
            remove: u32,
        ) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn GetWindowTextW(window: isize, text: *mut u16, count: i32) -> i32;
        fn DestroyWindow(window: isize) -> i32;
        fn SetFocus(window: isize) -> isize;
    }
    let class = win::wide("EDIT");
    let title = win::wide("");
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0x10cf0000 | 4,
            200,
            200,
            500,
            200,
            0,
            0,
            0,
            std::ptr::null(),
        )
    };
    assert_ne!(window, 0);
    unsafe {
        win::ShowWindow(window, 5);
        win::SetForegroundWindow(window);
        SetFocus(window);
    }
    fs::write(folder.join("ready"), std::process::id().to_string()).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        unsafe {
            let mut message: Message = std::mem::zeroed();
            while PeekMessageW(&mut message, 0, 0, 0, 1) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let mut text = vec![0u16; 4096];
            let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
            if length > 0 && !folder.join("result").exists() {
                fs::write(
                    folder.join("result"),
                    String::from_utf16_lossy(&text[..length as usize]),
                )
                .unwrap();
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        DestroyWindow(window);
    }
}
