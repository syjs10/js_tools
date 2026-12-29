use super::{geometry, Rect, Screen};
use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeRef, TCFType},
    dictionary::CFDictionary,
    number::CFNumber,
    string::{CFString, CFStringRef},
    uuid::{CFUUIDCreateString, CFUUIDRef, CFUUID},
};
use objc2::{rc::autoreleasepool, MainThreadMarker};
use objc2_app_kit::{NSScreen, NSWindow, NSWorkspace};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, NSString};
use tauri::{Manager, WebviewWindow};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative: u32)
        -> core_foundation::array::CFArrayRef;
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> CFUUIDRef;
}
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, output: *mut std::ffi::c_void) -> bool;
}

fn display_key(id: u32) -> String {
    unsafe {
        let raw = CGDisplayCreateUUIDFromDisplayID(id);
        if raw.is_null() {
            return format!("display-{id}");
        }
        let uuid = CFUUID::wrap_under_create_rule(raw);
        let raw = CFUUIDCreateString(std::ptr::null(), uuid.as_concrete_TypeRef());
        if raw.is_null() {
            return format!("display-{id}");
        }
        CFString::wrap_under_create_rule(raw).to_string()
    }
}

pub fn screens(_: &WebviewWindow) -> Result<Vec<Screen>, String> {
    let mtm = MainThreadMarker::new().ok_or("屏幕定位需要在主线程执行。")?;
    autoreleasepool(|_| {
        Ok(NSScreen::screens(mtm)
            .iter()
            .enumerate()
            .map(|(index, screen)| {
                let frame = screen.frame();
                let work = screen.visibleFrame();
                let description = screen.deviceDescription();
                let value = description.objectForKey(&NSString::from_str("NSScreenNumber"));
                let id = value
                    .as_ref()
                    .and_then(|value| value.downcast_ref::<NSNumber>())
                    .map(|value| display_key(value.unsignedIntValue()))
                    .unwrap_or_else(|| format!("{}:{index}", screen.localizedName()));
                Screen {
                    id,
                    bounds: Rect {
                        x: frame.origin.x,
                        y: frame.origin.y,
                        width: frame.size.width,
                        height: frame.size.height,
                    },
                    work: Rect {
                        x: work.origin.x,
                        y: work.origin.y,
                        width: work.size.width,
                        height: work.size.height,
                    },
                    primary: index == 0,
                }
            })
            .collect())
    })
}

fn native_frame(bounds: Rect, work: Rect, height: f64) -> Rect {
    let screen_top = bounds.y + bounds.height;
    let top_bounds = Rect { y: 0.0, ..bounds };
    let top_work = Rect {
        y: screen_top - work.y - work.height,
        ..work
    };
    let (x, top, width, height) = geometry(top_bounds, top_work, height);
    Rect {
        x,
        y: screen_top - top - height,
        width,
        height,
    }
}

fn frame_matches(actual: Rect, expected: Rect) -> bool {
    [
        actual.x - expected.x,
        actual.y + actual.height - expected.y - expected.height,
        actual.width - expected.width,
        actual.height - expected.height,
    ]
    .iter()
    .all(|delta| delta.abs() <= 1.0)
}

pub fn apply(window: &WebviewWindow, screen: &Screen, height: f64) -> Result<f64, String> {
    let _mtm = MainThreadMarker::new().ok_or("面板定位需要在主线程执行。")?;
    let pointer = window.ns_window().map_err(|error| error.to_string())?;
    if pointer.is_null() {
        return Err("面板窗口暂不可用。".into());
    }
    let frame = native_frame(screen.bounds, screen.work, height);
    // Set the native frame once, in AppKit points; avoid scale conversion and queued resize/move races.
    let actual = autoreleasepool(|_| unsafe {
        let native: &NSWindow = &*pointer.cast();
        let content = NSRect::new(
            NSPoint::new(frame.x, frame.y),
            NSSize::new(frame.width, frame.height),
        );
        let desired = native.frameRectForContentRect(content);
        let before = native.frame();
        let before = Rect {
            x: before.origin.x,
            y: before.origin.y,
            width: before.size.width,
            height: before.size.height,
        };
        let expected = Rect {
            x: desired.origin.x,
            y: desired.origin.y,
            width: desired.size.width,
            height: desired.size.height,
        };
        if !frame_matches(before, expected) {
            native.setFrame_display_animate(desired, true, false);
            // Set the actual top-left after the resize, so any system size adjustment does not shift the anchor.
            native.setFrameTopLeftPoint(NSPoint::new(
                desired.origin.x,
                desired.origin.y + desired.size.height,
            ));
        }
        let actual = native.frame();
        Rect {
            x: actual.origin.x,
            y: actual.origin.y,
            width: actual.size.width,
            height: actual.size.height,
        }
    });
    let expected_top = frame.y + frame.height;
    let actual_top = actual.y + actual.height;
    let report = serde_json::json!({
        "screenId": screen.id,
        "screen": {"x": screen.bounds.x, "y": screen.bounds.y, "width": screen.bounds.width, "height": screen.bounds.height},
        "expected": {"x": frame.x, "top": expected_top, "width": frame.width, "height": frame.height},
        "actual": {"x": actual.x, "top": actual_top, "width": actual.width, "height": actual.height},
        "matched": frame_matches(actual, frame)
    });
    if let Ok(directory) = window.app_handle().path().app_data_dir() {
        if let Ok(bytes) = serde_json::to_vec_pretty(&report) {
            let _ = std::fs::write(directory.join("launcher-position-diagnostic.json"), bytes);
        }
    }
    if !frame_matches(actual, frame) {
        return Err(format!("面板实际位置偏离目标位置：{report}"));
    }
    Ok(actual.height)
}

fn resize_frame(current: Rect, bottom: f64, wanted_height: f64) -> Rect {
    let top = current.y + current.height;
    let height = wanted_height.min((top - bottom).max(60.0));
    Rect {
        y: top - height,
        height,
        ..current
    }
}

pub fn resize_at_current(window: &WebviewWindow, height: f64) -> Result<f64, String> {
    let _mtm = MainThreadMarker::new().ok_or("面板尺寸需要在主线程调整。")?;
    let pointer = window.ns_window().map_err(|error| error.to_string())?;
    if pointer.is_null() {
        return Err("面板窗口暂不可用。".into());
    }
    Ok(autoreleasepool(|_| unsafe {
        let native: &NSWindow = &*pointer.cast();
        let current = native.contentRectForFrameRect(native.frame());
        let current = Rect {
            x: current.origin.x,
            y: current.origin.y,
            width: current.size.width,
            height: current.size.height,
        };
        let bottom = native
            .screen()
            .map(|screen| screen.visibleFrame().origin.y)
            .unwrap_or(current.y);
        let frame = resize_frame(current, bottom, height);
        let desired = native.frameRectForContentRect(NSRect::new(
            NSPoint::new(frame.x, frame.y),
            NSSize::new(frame.width, frame.height),
        ));
        native.setFrame_display_animate(desired, true, false);
        native.setFrameTopLeftPoint(NSPoint::new(
            desired.origin.x,
            desired.origin.y + desired.size.height,
        ));
        frame.height
    }))
}

fn ax_attribute(element: CFTypeRef, name: &str) -> Option<CFType> {
    let name = CFString::new(name);
    let mut value = std::ptr::null();
    if unsafe { AXUIElementCopyAttributeValue(element, name.as_concrete_TypeRef(), &mut value) }
        != 0
        || value.is_null()
    {
        return None;
    }
    Some(unsafe { CFType::wrap_under_create_rule(value) })
}
fn focused_rect(pid: i32) -> Option<Rect> {
    if !unsafe { AXIsProcessTrusted() } {
        return None;
    }
    let raw = unsafe { AXUIElementCreateApplication(pid) };
    if raw.is_null() {
        return None;
    }
    let app = unsafe { CFType::wrap_under_create_rule(raw) };
    unsafe {
        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.08);
    }
    let window = ax_attribute(app.as_CFTypeRef(), "AXFocusedWindow")?;
    let position = ax_attribute(window.as_CFTypeRef(), "AXPosition")?;
    let size = ax_attribute(window.as_CFTypeRef(), "AXSize")?;
    let mut point = NSPoint::new(0.0, 0.0);
    let mut dimensions = NSSize::new(0.0, 0.0);
    if !unsafe {
        AXValueGetValue(
            position.as_CFTypeRef(),
            1,
            (&mut point as *mut NSPoint).cast(),
        )
    } || !unsafe {
        AXValueGetValue(
            size.as_CFTypeRef(),
            2,
            (&mut dimensions as *mut NSSize).cast(),
        )
    } {
        return None;
    }
    (dimensions.width > 0.0 && dimensions.height > 0.0).then_some(Rect {
        x: point.x,
        y: point.y,
        width: dimensions.width,
        height: dimensions.height,
    })
}
fn number(dict: &CFDictionary<CFString, CFType>, key: &str) -> Option<f64> {
    dict.find(&CFString::new(key))?
        .downcast::<CFNumber>()?
        .to_f64()
}
fn front_window_rect(pid: i32) -> Option<Rect> {
    let raw = unsafe { CGWindowListCopyWindowInfo(1 | 16, 0) };
    if raw.is_null() {
        return None;
    }
    let windows: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(raw) };
    for window in windows.iter() {
        let Some(dict) = window.downcast::<CFDictionary>() else {
            continue;
        };
        let typed: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(dict.as_concrete_TypeRef()) };
        if number(&typed, "kCGWindowOwnerPID") != Some(pid as f64)
            || number(&typed, "kCGWindowLayer") != Some(0.0)
        {
            continue;
        }
        let Some(bounds) = typed
            .find(&CFString::new("kCGWindowBounds"))
            .and_then(|value| value.downcast::<CFDictionary>())
        else {
            continue;
        };
        let bounds: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(bounds.as_concrete_TypeRef()) };
        if let (Some(x), Some(y), Some(width), Some(height)) = (
            number(&bounds, "X"),
            number(&bounds, "Y"),
            number(&bounds, "Width"),
            number(&bounds, "Height"),
        ) {
            if width >= 120.0 && height >= 80.0 {
                return Some(Rect {
                    x,
                    y,
                    width,
                    height,
                });
            }
        }
    }
    None
}
fn to_native_center(rect: Rect, primary_top: f64) -> (f64, f64) {
    (
        rect.x + rect.width / 2.0,
        primary_top - (rect.y + rect.height / 2.0),
    )
}
pub fn focused_window_center() -> Option<(f64, f64)> {
    let mtm = MainThreadMarker::new()?;
    autoreleasepool(|_| {
        let pid = NSWorkspace::sharedWorkspace()
            .frontmostApplication()?
            .processIdentifier();
        if pid as u32 == std::process::id() {
            return None;
        }
        let rect = focused_rect(pid).or_else(|| front_window_rect(pid))?;
        let screens = NSScreen::screens(mtm);
        let primary = screens.iter().next()?.frame();
        Some(to_native_center(
            rect,
            primary.origin.y + primary.size.height,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_actual_top_edge_and_detects_show_or_resize_adjustments() {
        let expected = Rect {
            x: 320.0,
            y: 50.0,
            width: 800.0,
            height: 550.0,
        };
        assert!(frame_matches(expected, expected));
        assert!(!frame_matches(
            Rect {
                y: 75.0,
                ..expected
            },
            expected
        ));
        assert!(!frame_matches(
            Rect {
                height: 600.0,
                ..expected
            },
            expected
        ));
        assert!(!frame_matches(
            Rect {
                x: 400.0,
                ..expected
            },
            expected
        ));
        assert!(frame_matches(
            Rect {
                x: 320.5,
                ..expected
            },
            expected
        ));
    }
    #[test]
    fn native_conversion_handles_screens_above_and_below_primary() {
        let rect = Rect {
            x: -1600.0,
            y: -800.0,
            width: 800.0,
            height: 600.0,
        };
        assert_eq!(to_native_center(rect, 900.0), (-1200.0, 1400.0));
        assert_eq!(
            to_native_center(Rect { y: 1000.0, ..rect }, 900.0),
            (-1200.0, -400.0)
        );
    }
    #[test]
    fn native_resize_preserves_the_top_edge_and_respects_work_area() {
        let work = Rect {
            x: -1920.0,
            y: -1080.0,
            width: 1920.0,
            height: 1080.0,
        };
        let a = native_frame(work, work, 60.0);
        let b = native_frame(work, work, 640.0);
        assert_eq!(a.x, b.x);
        assert_eq!(a.y + a.height, b.y + b.height);
        assert!(b.y >= work.y && b.y + b.height <= work.y + work.height);
    }
    #[test]
    fn top_anchor_uses_full_screen_height_with_menu_bar_and_dock_insets() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let work = Rect {
            x: 0.0,
            y: 50.0,
            width: 1440.0,
            height: 825.0,
        };
        let a = native_frame(bounds, work, 60.0);
        let b = native_frame(bounds, work, 640.0);
        assert_eq!(a.x, 320.0);
        assert_eq!(a.y + a.height, 720.0);
        assert_eq!(b.y + b.height, 720.0);
        assert_eq!(b.y, 80.0);
        assert_eq!(b.height, 640.0);
    }
    #[test]
    fn resizing_after_manual_drag_preserves_user_top_and_horizontal_position() {
        let dragged = Rect {
            x: 150.0,
            y: 300.0,
            width: 800.0,
            height: 100.0,
        };
        let expanded = resize_frame(dragged, 25.0, 640.0);
        assert_eq!(expanded.x, dragged.x);
        assert_eq!(expanded.y + expanded.height, dragged.y + dragged.height);
        assert_eq!(expanded.height, 375.0);
        let restored = native_frame(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
            Rect {
                x: 0.0,
                y: 25.0,
                width: 1920.0,
                height: 1030.0,
            },
            512.0,
        );
        assert_eq!(restored.x, 560.0);
        assert_eq!(restored.y + restored.height, 864.0);
    }
}
