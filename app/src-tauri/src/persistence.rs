//! Replace existing settings/history atomically on every desktop platform.
use std::path::Path;
pub fn replace(source: &Path, target: &Path) -> std::io::Result<()> {
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::rename(source, target)
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileExW(source: *const u16, target: *const u16, flags: u32) -> i32;
        }
        let source = crate::windows_support::wide(source);
        let target = crate::windows_support::wide(target);
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 1 | 8) } != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replaces_existing_file_without_losing_content() {
        let folder = std::env::temp_dir().join(format!("jstools-replace-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let target = folder.join("settings.json");
        let source = folder.join("settings.tmp");
        std::fs::write(&target, "old").unwrap();
        std::fs::write(&source, "new").unwrap();
        replace(&source, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        assert!(!source.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
