//! Current-user startup registration with quoted executable paths and real state.
use crate::windows_support::{wide, Handle};
use std::{ffi::c_void, path::PathBuf};
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const LABEL: &str = "JSTools";
#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        key: Handle,
        path: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        access: u32,
        security: *const c_void,
        result: *mut Handle,
        disposition: *mut u32,
    ) -> i32;
    fn RegOpenKeyExW(
        key: Handle,
        path: *const u16,
        options: u32,
        access: u32,
        result: *mut Handle,
    ) -> i32;
    fn RegQueryValueExW(
        key: Handle,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Handle,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteValueW(key: Handle, name: *const u16) -> i32;
    fn RegCloseKey(key: Handle) -> i32;
}
struct Key(Handle);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
fn open(path: &str, write: bool) -> Result<Option<Key>, String> {
    let mut key = 0;
    let path = wide(path);
    let root = 0x80000001u32 as i32 as isize;
    let code = unsafe {
        if write {
            RegCreateKeyExW(
                root,
                path.as_ptr(),
                0,
                std::ptr::null(),
                0,
                0x20019 | 2,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        } else {
            RegOpenKeyExW(root, path.as_ptr(), 0, 0x20019, &mut key)
        }
    };
    if code == 2 {
        return Ok(None);
    }
    if code != 0 {
        return Err("无法访问 Windows 开机启动设置。".into());
    }
    Ok(Some(Key(key)))
}
fn read(path: &str) -> Result<Option<(u32, Vec<u8>)>, String> {
    let Some(key) = open(path, false)? else {
        return Ok(None);
    };
    let label = wide(LABEL);
    let (mut kind, mut size) = (0, 0);
    let code = unsafe {
        RegQueryValueExW(
            key.0,
            label.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if code == 2 {
        return Ok(None);
    }
    if code != 0 || size > 65536 {
        return Err("无法读取 Windows 启动项。".into());
    }
    let mut data = vec![0; size as usize];
    if unsafe {
        RegQueryValueExW(
            key.0,
            label.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            data.as_mut_ptr(),
            &mut size,
        )
    } != 0
    {
        return Err("无法读取 Windows 启动项。".into());
    }
    data.truncate(size as usize);
    Ok(Some((kind, data)))
}
fn write(path: &str, value: Option<&(u32, Vec<u8>)>) -> Result<(), String> {
    let key = open(path, true)?.ok_or("无法访问启动项。")?;
    let label = wide(LABEL);
    let code = unsafe {
        if let Some((kind, data)) = value {
            RegSetValueExW(
                key.0,
                label.as_ptr(),
                0,
                *kind,
                data.as_ptr(),
                data.len() as u32,
            )
        } else {
            RegDeleteValueW(key.0, label.as_ptr())
        }
    };
    if code == 0 || code == 2 {
        Ok(())
    } else {
        Err("无法保存 Windows 启动项。".into())
    }
}
fn command() -> Result<String, String> {
    let executable = std::env::current_exe().map_err(|_| "无法定位应用。")?;
    Ok(startup_command(&executable))
}
fn startup_command(path: &std::path::Path) -> String {
    format!("\"{}\" --from-autostart", path.display())
}
pub fn is_enabled() -> Result<bool, String> {
    let Some((kind, data)) = read(RUN)? else {
        return Ok(false);
    };
    if kind != 1 {
        return Ok(false);
    }
    let words: Vec<_> = data
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|word| *word != 0)
        .collect();
    let value = String::from_utf16_lossy(&words);
    if value != command()? {
        return Ok(false);
    }
    let approved = read(APPROVED)?
        .map(|(_, data)| data.first().is_some_and(|state| [2, 6].contains(state)))
        .unwrap_or(true);
    Ok(approved)
}
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let snapshot = Snapshot::capture()?;
    let result = (|| {
        if enabled {
            let executable = std::env::current_exe().map_err(|_| "无法定位应用。")?;
            if !PathBuf::from(&executable).is_file() {
                return Err("应用已移动，请从安装目录重新打开。".into());
            }
            let value = (
                1,
                wide(command()?)
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            );
            write(RUN, Some(&value))?;
            write(
                APPROVED,
                Some(&(3, vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
            )?;
        } else {
            write(RUN, None)?;
        }
        if is_enabled()? != enabled {
            return Err("Windows 启动项未生效，请检查系统启动应用设置。".into());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = snapshot.restore();
    }
    result
}
pub struct Snapshot {
    run: Option<(u32, Vec<u8>)>,
    approved: Option<(u32, Vec<u8>)>,
}
impl Snapshot {
    pub fn capture() -> Result<Self, String> {
        Ok(Self {
            run: read(RUN)?,
            approved: read(APPROVED)?,
        })
    }
    pub fn restore(&self) -> Result<(), String> {
        write(RUN, self.run.as_ref())?;
        write(APPROVED, self.approved.as_ref())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quotes_installation_paths_with_spaces() {
        assert_eq!(
            startup_command(std::path::Path::new(r"C:\Program Files\JSTools\app.exe")),
            "\"C:\\Program Files\\JSTools\\app.exe\" --from-autostart"
        );
    }
    #[test]
    #[ignore = "Mutates only the current CI account's JSTools startup entry and restores it"]
    fn windows_native_autostart_registry() {
        struct Restore(Snapshot);
        impl Drop for Restore {
            fn drop(&mut self) {
                self.0.restore().unwrap();
            }
        }
        let _restore = Restore(Snapshot::capture().unwrap());
        set_enabled(true).unwrap();
        assert!(is_enabled().unwrap());
        let (kind, data) = read(RUN).unwrap().unwrap();
        assert_eq!(kind, 1);
        let words: Vec<_> = data
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|word| *word != 0)
            .collect();
        assert_eq!(String::from_utf16_lossy(&words), command().unwrap());
        set_enabled(false).unwrap();
        assert!(!is_enabled().unwrap());
    }
}
