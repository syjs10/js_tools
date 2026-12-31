use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
};
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        creation: u32,
        flags: u32,
        template: isize,
    ) -> isize;
    fn DeviceIoControl(
        handle: isize,
        code: u32,
        input: *const c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}
struct Volume(isize);
impl Drop for Volume {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
#[derive(Clone)]
struct Entry {
    parent: u64,
    name: String,
    directory: bool,
}
fn u64_at(bytes: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}
fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}
fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn parse_records(bytes: &[u8], entries: &mut HashMap<u64, Entry>) -> Result<(), String> {
    let mut offset = 8;
    while offset + 60 <= bytes.len() {
        let length = u32_at(bytes, offset).ok_or("MFT 记录不完整")? as usize;
        if length < 60 || offset + length > bytes.len() {
            return Err("MFT 记录长度无效".into());
        }
        let record = &bytes[offset..offset + length];
        if u16_at(record, 4) != Some(2) {
            return Err("此 NTFS 版本的记录格式暂不支持".into());
        }
        let id = u64_at(record, 8).unwrap();
        let parent = u64_at(record, 16).unwrap();
        let name_len = u16_at(record, 56).unwrap() as usize;
        let name_offset = u16_at(record, 58).unwrap() as usize;
        let name_bytes = record
            .get(name_offset..name_offset + name_len)
            .ok_or("MFT 文件名无效")?;
        let words = name_bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        let name = String::from_utf16_lossy(&words);
        entries.insert(
            id,
            Entry {
                parent,
                name,
                directory: u32_at(record, 52).unwrap() & 0x10 != 0,
            },
        );
        offset += length;
    }
    Ok(())
}
fn resolve(
    id: u64,
    entries: &HashMap<u64, Entry>,
    drive: &Path,
    cache: &mut HashMap<u64, PathBuf>,
    depth: usize,
) -> Option<PathBuf> {
    if depth > 128 {
        return None;
    }
    if let Some(path) = cache.get(&id) {
        return Some(path.clone());
    }
    let entry = entries.get(&id)?;
    if id & 0x0000ffffffffffff == 5 || entry.parent == id {
        return Some(drive.to_path_buf());
    }
    let path = resolve(entry.parent, entries, drive, cache, depth + 1)?.join(&entry.name);
    cache.insert(id, path.clone());
    Some(path)
}
pub fn enumerate(
    scope: &Path,
    cancel: impl Fn() -> bool,
) -> Result<Vec<(PathBuf, String, bool)>, String> {
    use std::os::windows::ffi::OsStrExt;
    let drive_text = scope.to_string_lossy();
    let letter = drive_text
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .ok_or("此目录不是本地 NTFS 磁盘")?;
    let volume_name = format!("\\\\.\\{}:", letter);
    let wide = std::ffi::OsStr::new(&volume_name)
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0x80000000,
            7,
            std::ptr::null_mut(),
            3,
            0,
            std::ptr::null_mut::<c_void>() as isize,
        )
    };
    if handle == -1 {
        return Err("NTFS MFT 索引需要管理员权限；已切换普通文件索引。".into());
    }
    let volume = Volume(handle);
    let mut input = [0u8; 24];
    input[16..24].copy_from_slice(&i64::MAX.to_le_bytes());
    let mut output = vec![0u8; 1024 * 1024];
    let mut entries = HashMap::new();
    loop {
        if cancel() {
            return Err("索引已取消".into());
        }
        let mut written = 0;
        let ok = unsafe {
            DeviceIoControl(
                volume.0,
                0x000900b3,
                input.as_ptr().cast(),
                24,
                output.as_mut_ptr().cast(),
                output.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(38) {
                break;
            }
            return Err(format!("无法读取 NTFS MFT，已使用普通索引：{error}"));
        }
        if written < 8 {
            break;
        }
        input[..8].copy_from_slice(&output[..8]);
        parse_records(&output[..written as usize], &mut entries)?;
    }
    let drive = PathBuf::from(format!("{}:\\", letter));
    let mut cache = HashMap::new();
    let mut paths = Vec::new();
    for (id, entry) in &entries {
        if cancel() {
            return Err("索引已取消".into());
        }
        if let Some(path) = resolve(*id, &entries, &drive, &mut cache, 0) {
            if path.starts_with(scope) {
                paths.push((path, entry.name.clone(), entry.directory));
            }
        }
    }
    Ok(paths)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parent_reference_paths_resolve_without_directory_reads() {
        let entries = HashMap::from([
            (
                5,
                Entry {
                    parent: 5,
                    name: ".".into(),
                    directory: true,
                },
            ),
            (
                10,
                Entry {
                    parent: 5,
                    name: "Users".into(),
                    directory: true,
                },
            ),
            (
                11,
                Entry {
                    parent: 10,
                    name: "测试.txt".into(),
                    directory: false,
                },
            ),
        ]);
        let mut cache = HashMap::new();
        assert_eq!(
            resolve(11, &entries, Path::new("C:\\"), &mut cache, 0).unwrap(),
            Path::new("C:\\Users\\测试.txt")
        );
    }
}

#[derive(Clone)]
pub struct Journal {
    pub journal_id: u64,
    pub next_usn: i64,
}
#[derive(Clone)]
pub struct Change {
    pub path: PathBuf,
    pub removed: bool,
}
fn open_volume(scope: &Path) -> Result<Volume, String> {
    use std::os::windows::ffi::OsStrExt;
    let text = scope.to_string_lossy();
    let letter = text
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .ok_or("非本地磁盘")?;
    let name = format!("\\\\.\\{letter}:");
    let wide = std::ffi::OsStr::new(&name)
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let handle =
        unsafe { CreateFileW(wide.as_ptr(), 0x80000000, 7, std::ptr::null_mut(), 3, 0, 0) };
    if handle == -1 {
        Err("无法打开 NTFS 磁盘".into())
    } else {
        Ok(Volume(handle))
    }
}
pub fn query_journal(scope: &Path) -> Result<Journal, String> {
    let volume = open_volume(scope)?;
    let mut data = [0u8; 80];
    let mut size = 0;
    let ok = unsafe {
        DeviceIoControl(
            volume.0,
            0x000900f4,
            std::ptr::null(),
            0,
            data.as_mut_ptr().cast(),
            80,
            &mut size,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || size < 24 {
        return Err("USN Journal 不可用".into());
    }
    Ok(Journal {
        journal_id: u64_at(&data, 0).unwrap(),
        next_usn: u64_at(&data, 16).unwrap() as i64,
    })
}
pub fn read_journal(scope: &Path, journal: &mut Journal) -> Result<Vec<Change>, String> {
    let current = query_journal(scope)?;
    if current.journal_id != journal.journal_id {
        return Err("USN Journal 已重置，请重建索引".into());
    }
    let volume = open_volume(scope)?;
    let mut input = [0u8; 40];
    input[..8].copy_from_slice(&journal.next_usn.to_le_bytes());
    input[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    input[32..40].copy_from_slice(&journal.journal_id.to_le_bytes());
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut changes = Vec::new();
    loop {
        let mut size = 0;
        let ok = unsafe {
            DeviceIoControl(
                volume.0,
                0x000900bb,
                input.as_ptr().cast(),
                40,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut size,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err("USN 变更日志暂不可用".into());
        }
        if size < 8 {
            break;
        }
        let next = u64_at(&buffer, 0).unwrap() as i64;
        let mut offset = 8;
        while offset + 60 <= size as usize {
            let length = u32_at(&buffer, offset).unwrap() as usize;
            if length < 60 || offset + length > size as usize {
                return Err("USN 记录无效".into());
            }
            let record = &buffer[offset..offset + length];
            if u16_at(record, 4) != Some(2) {
                return Err("USN 版本暂不支持".into());
            }
            let reason = u32_at(record, 40).unwrap();
            let parent = u64_at(record, 16).unwrap();
            let name_length = u16_at(record, 56).unwrap() as usize;
            let name_offset = u16_at(record, 58).unwrap() as usize;
            if let Some(raw) = record.get(name_offset..name_offset + name_length) {
                let name = String::from_utf16_lossy(
                    &raw.chunks_exact(2)
                        .map(|s| u16::from_le_bytes([s[0], s[1]]))
                        .collect::<Vec<_>>(),
                );
                if let Some(parent_path) = path_by_id(&volume, parent, scope) {
                    let path = parent_path.join(name);
                    if path.starts_with(scope) {
                        changes.push(Change {
                            path,
                            removed: reason & (0x200 | 0x1000) != 0,
                        });
                    }
                }
            }
            offset += length;
        }
        journal.next_usn = next;
        input[..8].copy_from_slice(&next.to_le_bytes());
        if next >= current.next_usn || size == 8 {
            break;
        }
    }
    Ok(changes)
}
#[repr(C)]
struct FileIdDescriptor {
    size: u32,
    kind: i32,
    id: i64,
    extra: [u8; 8],
}
#[link(name = "kernel32")]
extern "system" {
    fn OpenFileById(
        volume: isize,
        id: *const FileIdDescriptor,
        access: u32,
        share: u32,
        security: *mut c_void,
        flags: u32,
    ) -> isize;
    fn GetFinalPathNameByHandleW(handle: isize, path: *mut u16, size: u32, flags: u32) -> u32;
}
fn path_by_id(volume: &Volume, id: u64, _scope: &Path) -> Option<PathBuf> {
    let descriptor = FileIdDescriptor {
        size: 24,
        kind: 0,
        id: id as i64,
        extra: [0u8; 8],
    };
    let handle = unsafe {
        OpenFileById(
            volume.0,
            &descriptor,
            0,
            7,
            std::ptr::null_mut(),
            0x02000000,
        )
    };
    if handle == -1 {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let size =
        unsafe { GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), buffer.len() as u32, 0) };
    unsafe {
        CloseHandle(handle);
    }
    if size == 0 || size as usize >= buffer.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..size as usize]);
    Some(PathBuf::from(path.strip_prefix("\\\\?\\").unwrap_or(&path)))
}
