use super::{ClipboardEntry, ClipboardKind, Payload, SourceApp};
use crate::windows_support::{self as win, Handle};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{ffi::c_void, sync::Mutex};
static SOURCE: Mutex<Option<SourceApp>> = Mutex::new(None);
#[link(name = "user32")]
extern "system" {
    fn GetClipboardSequenceNumber() -> u32;
    fn GetClipboardOwner() -> Handle;
    fn OpenClipboard(owner: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn GetDesktopWindow() -> Handle;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn GetClipboardData(format: u32) -> Handle;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: Handle) -> Handle;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalLock(memory: Handle) -> *mut c_void;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalSize(memory: Handle) -> usize;
    fn GlobalAlloc(flags: u32, size: usize) -> Handle;
    fn GlobalFree(memory: Handle) -> Handle;
}
#[link(name = "shell32")]
extern "system" {
    fn DragQueryFileW(drop: Handle, file: u32, path: *mut u16, length: u32) -> u32;
}
struct Board;
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
fn open() -> Result<Board, String> {
    for _ in 0..5 {
        if unsafe { OpenClipboard(GetDesktopWindow()) } != 0 {
            return Ok(Board);
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    Err("系统剪贴板正忙，请稍后重试。".into())
}
fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(win::wide(name).as_ptr()) }
}
fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}
fn bytes(format: u32, limit: usize) -> Option<Vec<u8>> {
    if !available(format) {
        return None;
    }
    unsafe {
        let memory = GetClipboardData(format);
        let size = GlobalSize(memory);
        if size == 0 || size > limit {
            return None;
        }
        let pointer = GlobalLock(memory);
        if pointer.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(pointer as *const u8, size).to_vec();
        GlobalUnlock(memory);
        Some(result)
    }
}
pub fn source_app() -> Option<SourceApp> {
    SOURCE.lock().ok().and_then(|source| source.clone())
}
pub fn read(enabled: bool, previous: Option<&str>) -> Result<(String, Option<Payload>), String> {
    let version = unsafe { GetClipboardSequenceNumber() }.to_string();
    if !enabled || previous == Some(version.as_str()) {
        return Ok((version, None));
    }
    let _board = open()?;
    let source = win::source_from_window(unsafe { GetClipboardOwner() }, false)
        .or_else(|| win::source_from_window(unsafe { win::GetForegroundWindow() }, true));
    if let Ok(mut cached) = SOURCE.lock() {
        *cached = source;
    }
    if available(format("ExcludeClipboardContentFromMonitorProcessing"))
        || available(format("Clipboard Viewer Ignore"))
    {
        return Ok((version, None));
    }
    if available(15) {
        let drop = unsafe { GetClipboardData(15) };
        let count = unsafe { DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) }.min(100);
        let mut paths = Vec::new();
        for index in 0..count {
            let length = unsafe { DragQueryFileW(drop, index, std::ptr::null_mut(), 0) };
            if length > 32767 {
                continue;
            }
            let mut path = vec![0u16; length as usize + 1];
            unsafe {
                DragQueryFileW(drop, index, path.as_mut_ptr(), path.len() as u32);
            }
            paths.push(String::from_utf16_lossy(&path[..length as usize]));
        }
        return Ok((
            version,
            (!paths.is_empty()).then(|| Payload {
                kind: ClipboardKind::File,
                text: paths.join(
                    "
",
                ),
                image: None,
            }),
        ));
    }
    if let Some(png) = bytes(format("PNG"), 8 * 1024 * 1024)
        .filter(|data| data.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]))
    {
        return Ok((
            version,
            Some(Payload {
                kind: ClipboardKind::Image,
                text: "图片".into(),
                image: Some(STANDARD.encode(png)),
            }),
        ));
    }
    if let Some(data) = bytes(17, 64 * 1024 * 1024).or_else(|| bytes(8, 64 * 1024 * 1024)) {
        if let Some(png) = dib_png(&data).filter(|png| png.len() <= 8 * 1024 * 1024) {
            return Ok((
                version,
                Some(Payload {
                    kind: ClipboardKind::Image,
                    text: "图片".into(),
                    image: Some(STANDARD.encode(png)),
                }),
            ));
        }
        return Ok((version, None));
    }
    let text = bytes(13, super::MAX_TEXT_BYTES * 2 + 2)
        .and_then(|data| {
            let words: Vec<_> = data
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .take_while(|word| *word != 0)
                .collect();
            String::from_utf16(&words).ok()
        })
        .filter(|text| text.len() <= super::MAX_TEXT_BYTES);
    Ok((
        version,
        text.map(|text| Payload {
            kind: ClipboardKind::Text,
            text,
            image: None,
        }),
    ))
}
fn dib_png(data: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |offset| {
        data.get(offset..offset + 4)
            .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    let header = u32_at(0)? as usize;
    if header < 40 || header > data.len() {
        return None;
    }
    let width = u32_at(4)? as i32;
    let signed_height = u32_at(8)? as i32;
    let height = signed_height.checked_abs()? as usize;
    let bits = u16::from_le_bytes(data.get(14..16)?.try_into().ok()?);
    let compression = u32_at(16)?;
    if width <= 0
        || width > 8192
        || height == 0
        || height > 8192
        || ![24, 32].contains(&bits)
        || ![0, 3].contains(&compression)
    {
        return None;
    }
    let width = width as usize;
    if width.checked_mul(height)?.checked_mul(4)? > 64 * 1024 * 1024 {
        return None;
    }
    let stride = (width * bits as usize).div_ceil(32) * 4;
    let offset = header
        + if compression == 3 && header == 40 {
            12
        } else {
            0
        };
    let pixels = data.get(offset..offset.checked_add(stride.checked_mul(height)?)?)?;
    let mut rgba = vec![0; width.checked_mul(height)?.checked_mul(4)?];
    let alpha = bits == 32 && pixels.chunks_exact(4).any(|pixel| pixel[3] != 0);
    for y in 0..height {
        let row = if signed_height < 0 { y } else { height - 1 - y };
        for x in 0..width {
            let from = row * stride + x * (bits as usize / 8);
            let to = (y * width + x) * 4;
            rgba[to..to + 4].copy_from_slice(&[
                pixels[from + 2],
                pixels[from + 1],
                pixels[from],
                if alpha { pixels[from + 3] } else { 255 },
            ]);
        }
    }
    win::encode_png(width as u32, height as u32, &rgba)
}
struct Memory(Handle);
impl Drop for Memory {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
fn allocate(data: &[u8]) -> Result<Memory, String> {
    unsafe {
        let memory = Memory(GlobalAlloc(2, data.len()));
        if memory.0 == 0 {
            return Err("剪贴板内存分配失败。".into());
        }
        let pointer = GlobalLock(memory.0);
        if pointer.is_null() {
            return Err("剪贴板写入失败。".into());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), pointer as *mut u8, data.len());
        GlobalUnlock(memory.0);
        Ok(memory)
    }
}
pub fn write_entry(entry: &ClipboardEntry) -> Result<(), String> {
    let formats = match entry.kind {
        ClipboardKind::Text => vec![(
            13,
            entry
                .text
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect(),
        )],
        ClipboardKind::File => {
            let paths: Vec<_> = entry.text.lines().collect();
            if paths.is_empty()
                || paths
                    .iter()
                    .any(|path| !std::path::Path::new(path).exists())
            {
                return Err("文件已移动、删除或无法访问。".into());
            }
            let mut data = vec![0u8; 20];
            data[..4].copy_from_slice(&20u32.to_le_bytes());
            data[16..20].copy_from_slice(&1u32.to_le_bytes());
            for path in paths {
                data.extend(win::wide(path).into_iter().flat_map(u16::to_le_bytes));
            }
            data.extend([0, 0]);
            vec![(15, data)]
        }
        ClipboardKind::Image => {
            let png = STANDARD
                .decode(entry.image_base64.as_deref().ok_or("图片记录已失效。")?)
                .map_err(|_| "图片记录无法解码。")?;
            let mut decoder = png::Decoder::new(std::io::Cursor::new(&png));
            decoder
                .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut reader = decoder.read_info().map_err(|_| "图片记录无法读取。")?;
            if reader.info().width > 8192 || reader.info().height > 8192 {
                return Err("图片尺寸过大。".into());
            }
            if reader.output_buffer_size() > 64 * 1024 * 1024 {
                return Err("图片解码内容过大。".into());
            }
            let mut buffer = vec![0; reader.output_buffer_size()];
            let info = reader
                .next_frame(&mut buffer)
                .map_err(|_| "图片解码失败。")?;
            let mut dib = vec![0u8; 124];
            dib[..4].copy_from_slice(&124u32.to_le_bytes());
            dib[4..8].copy_from_slice(&(info.width as i32).to_le_bytes());
            dib[8..12].copy_from_slice(&(-(info.height as i32)).to_le_bytes());
            dib[12..14].copy_from_slice(&1u16.to_le_bytes());
            dib[14..16].copy_from_slice(&32u16.to_le_bytes());
            dib[16..20].copy_from_slice(&3u32.to_le_bytes());
            for (offset, mask) in [
                (40, 0x00ff0000u32),
                (44, 0x0000ff00),
                (48, 0x000000ff),
                (52, 0xff000000),
                (56, 0x73524742),
            ] {
                dib[offset..offset + 4].copy_from_slice(&mask.to_le_bytes());
            }
            let channels = info.color_type.samples();
            for pixel in buffer[..info.buffer_size()].chunks_exact(channels) {
                let rgba = match info.color_type {
                    png::ColorType::Rgba => [pixel[0], pixel[1], pixel[2], pixel[3]],
                    png::ColorType::Rgb => [pixel[0], pixel[1], pixel[2], 255],
                    png::ColorType::Grayscale => [pixel[0], pixel[0], pixel[0], 255],
                    png::ColorType::GrayscaleAlpha => [pixel[0], pixel[0], pixel[0], pixel[1]],
                    _ => return Err("图片颜色格式不支持。".into()),
                };
                dib.extend([rgba[2], rgba[1], rgba[0], rgba[3]]);
            }
            vec![(17, dib), (format("PNG"), png)]
        }
    };
    let mut memory: Vec<_> = formats
        .into_iter()
        .map(|(format, bytes)| allocate(&bytes).map(|memory| (format, memory)))
        .collect::<Result<_, _>>()?;
    let _board = open()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("剪贴板写入失败。".into());
    }
    for (format, memory) in &mut memory {
        if *format == 0 || unsafe { SetClipboardData(*format, memory.0) } == 0 {
            return Err("剪贴板写入失败。".into());
        }
        memory.0 = 0;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_roundtrip_keeps_orientation_and_colors() {
        let mut data = vec![0; 40];
        data[..4].copy_from_slice(&40u32.to_le_bytes());
        data[4..8].copy_from_slice(&1i32.to_le_bytes());
        data[8..12].copy_from_slice(&2i32.to_le_bytes());
        data[14..16].copy_from_slice(&24u16.to_le_bytes());
        data.extend([255, 0, 0, 0, 0, 0, 255, 0]);
        let png = dib_png(&data).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut buffer = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut buffer).unwrap();
        assert_eq!(buffer, [255, 0, 0, 255, 0, 0, 255, 255]);
    }
    #[test]
    fn malformed_dib_is_rejected_without_allocating_pixels() {
        assert!(dib_png(&[]).is_none());
        let mut data = vec![0; 40];
        data[..4].copy_from_slice(&40u32.to_le_bytes());
        data[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(dib_png(&data).is_none());
    }
}
