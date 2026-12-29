//! Login launch is deliberately one-shot: quitting JSTools must not restart it.
//! Mutations require a settings save or an upgrade of an owned, requested legacy
//! registration. Status reads never modify files or launchd.

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use tauri_plugin_autostart::ManagerExt;
#[cfg(target_os = "windows")]
#[path = "autostart_windows.rs"]
mod windows;

pub fn is_enabled(app: &tauri::AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        macos::Manager::system()?.is_enabled()
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        windows::is_enabled()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

pub fn set_enabled(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        macos::Manager::system()?.set_enabled(enabled)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        windows::set_enabled(enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if is_enabled(app)? == enabled {
            return Ok(());
        }
        if enabled {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        }
        .map_err(|e| e.to_string())
    }
}

/// Upgrade only a previously requested, owned legacy registration. Ordinary
/// status reads remain read-only, and explicit OS disable overrides are honored.
pub fn reconcile_startup(app: &tauri::AppHandle, requested: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        if requested {
            macos::Manager::system()?.reconcile_startup()?;
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, requested);
    Ok(())
}

/// Save rollback restores the actual files and loaded/disabled state, including
/// a legacy entry, rather than reducing a stale configuration to a boolean.
pub struct Snapshot {
    #[cfg(target_os = "macos")]
    value: macos::Snapshot,
    #[cfg(target_os = "windows")]
    value: windows::Snapshot,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    enabled: bool,
}
impl Snapshot {
    pub fn capture(app: &tauri::AppHandle) -> Result<Self, String> {
        #[cfg(target_os = "macos")]
        {
            let _ = app;
            Ok(Self {
                value: macos::Manager::system()?.snapshot()?,
            })
        }
        #[cfg(target_os = "windows")]
        {
            let _ = app;
            Ok(Self {
                value: windows::Snapshot::capture()?,
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        Ok(Self {
            enabled: is_enabled(app)?,
        })
    }
    pub fn restore(&self, app: &tauri::AppHandle) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            let _ = app;
            macos::Manager::system()?.restore(&self.value)
        }
        #[cfg(target_os = "windows")]
        {
            let _ = app;
            self.value.restore()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        set_enabled(app, self.enabled)
    }
}

#[cfg(any(target_os = "macos", all(test, unix)))]
mod macos {
    use serde_json::{json, Value};
    use std::os::unix::fs::PermissionsExt;
    use std::{
        fs,
        path::{Component, Path, PathBuf},
        process::Command,
    };

    const LABEL: &str = "com.syjs10.jstools.autostart";
    const LEGACY: &str = "JSTools";
    const INSTALL_MESSAGE: &str = "请先将 JSTools 安装到 /Applications/JSTools.app，并从应用程序文件夹打开，再启用开机启动。磁盘映像、临时目录和开发版本不支持开机启动。";

    #[derive(Clone, Debug)]
    pub(super) struct Output {
        success: bool,
        stdout: String,
        stderr: String,
    }
    pub(super) trait Commands {
        fn run(&self, program: &str, args: &[String]) -> Result<Output, String>;
    }
    pub(super) struct SystemCommands;
    impl Commands for SystemCommands {
        fn run(&self, program: &str, args: &[String]) -> Result<Output, String> {
            let output = Command::new(program)
                .args(args)
                .output()
                .map_err(|e| format!("无法执行 {program}：{e}"))?;
            Ok(Output {
                success: output.status.success(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        }
    }
    pub(super) struct Manager<C = SystemCommands> {
        commands: C,
        bundle: PathBuf,
        agents: PathBuf,
        current_exe: PathBuf,
        domain: String,
    }
    impl Manager<SystemCommands> {
        pub(super) fn system() -> Result<Self, String> {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .ok_or("无法定位当前用户的启动项目录。")?;
            let uid = SystemCommands.run("/usr/bin/id", &["-u".into()])?;
            if !uid.success || uid.stdout.trim().parse::<u32>().is_err() {
                return Err("无法读取当前登录用户。".into());
            }
            Ok(Self {
                commands: SystemCommands,
                bundle: PathBuf::from("/Applications/JSTools.app"),
                agents: home.join("Library/LaunchAgents"),
                current_exe: std::env::current_exe().map_err(|e| e.to_string())?,
                domain: format!("gui/{}", uid.stdout.trim()),
            })
        }
    }

    #[derive(Clone)]
    struct Entry {
        label: &'static str,
        bytes: Option<Vec<u8>>,
        job: Option<String>,
        disabled: bool,
    }
    pub(super) struct Snapshot {
        entries: Vec<Entry>,
    }

    fn path_text(path: &Path) -> Result<String, String> {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| INSTALL_MESSAGE.into())
    }
    fn xml_escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
    fn arguments(bundle: &Path) -> Result<Vec<String>, String> {
        Ok(vec![
            "/usr/bin/open".into(),
            "-g".into(),
            path_text(bundle)?,
            "--args".into(),
            "--from-autostart".into(),
        ])
    }
    fn configuration(bundle: &Path) -> Result<Value, String> {
        Ok(
            json!({"Label": LABEL, "ProgramArguments": arguments(bundle)?,
            "RunAtLoad": true, "KeepAlive": false, "LimitLoadToSessionType": "Aqua"}),
        )
    }
    fn plist(bundle: &Path) -> Result<Vec<u8>, String> {
        let args = arguments(bundle)?
            .iter()
            .map(|s| format!("    <string>{}</string>\n", xml_escape(s)))
            .collect::<String>();
        Ok(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
            <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
            <plist version=\"1.0\"><dict>\n\
            <key>Label</key><string>{LABEL}</string>\n\
            <key>ProgramArguments</key><array>\n{args}</array>\n\
            <key>RunAtLoad</key><true/>\n\
            <key>KeepAlive</key><false/>\n\
            <key>LimitLoadToSessionType</key><string>Aqua</string>\n\
            </dict></plist>\n").into_bytes())
    }
    fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("无法读取启动项 {}：{e}", path.display())),
        }
    }
    fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
        let parent = path.parent().ok_or("启动项路径无效。")?;
        fs::create_dir_all(parent).map_err(|e| format!("无法创建启动项目录：{e}"))?;
        // NamedTemporaryFile would require another dependency. create_new prevents
        // following a pre-existing temporary symlink; saves are serialized.
        let temporary = path.with_extension(format!("plist.{}.tmp", std::process::id()));
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|e| format!("无法写入启动项：{e}"))?;
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&temporary, path)
        })()
        .map_err(|e| format!("无法保存启动项：{e}"));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
    fn remove_file(path: &Path) -> Result<(), String> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("无法移除启动项 {}：{e}", path.display())),
        }
    }
    fn legacy_owned(value: &Value) -> bool {
        if value.get("Label").and_then(Value::as_str) != Some(LEGACY) {
            return false;
        }
        let Some(args) = value.get("ProgramArguments").and_then(Value::as_array) else {
            return false;
        };
        let Some(program) = args.first().and_then(Value::as_str) else {
            return false;
        };
        if program == "/usr/bin/open" {
            return args.iter().filter_map(Value::as_str).any(|s| {
                let p = Path::new(s);
                p.is_absolute() && p.file_name().is_some_and(|n| n == "JSTools.app")
            });
        }
        let path = Path::new(program);
        path.is_absolute()
            && path
                .parent()
                .is_some_and(|p| p.ends_with("JSTools.app/Contents/MacOS"))
    }
    fn job_matches(job: &str, path: &Path, bundle: &Path) -> Result<bool, String> {
        let lines: Vec<_> = job.lines().map(str::trim).collect();
        let expected_path = format!("path = {}", path_text(path)?);
        if !lines.contains(&expected_path.as_str()) || !lines.contains(&"program = /usr/bin/open") {
            return Ok(false);
        }
        let Some(start) = lines.iter().position(|s| *s == "arguments = {") else {
            return Ok(false);
        };
        let actual: Vec<_> = lines[start + 1..]
            .iter()
            .take_while(|s| **s != "}")
            .copied()
            .collect();
        Ok(actual
            == arguments(bundle)?
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>())
    }

    impl<C: Commands> Manager<C> {
        fn path(&self, label: &str) -> PathBuf {
            self.agents.join(format!("{label}.plist"))
        }
        fn service(&self, label: &str) -> String {
            format!("{}/{label}", self.domain)
        }
        fn read_plist(&self, path: &Path) -> Result<Value, String> {
            // plutil is supplied by macOS. JSON is only its read-only interchange
            // format; launchd always receives a real XML property list.
            let result = self.commands.run(
                "/usr/bin/plutil",
                &[
                    "-convert".into(),
                    "json".into(),
                    "-o".into(),
                    "-".into(),
                    "--".into(),
                    path_text(path)?,
                ],
            )?;
            if !result.success {
                return Err(format!("启动项 plist 无效：{}", result.stderr.trim()));
            }
            serde_json::from_str(&result.stdout).map_err(|e| format!("无法读取 plist：{e}"))
        }
        fn installed_exe(&self) -> Result<PathBuf, String> {
            if !self.bundle.is_absolute()
                || fs::canonicalize(&self.bundle).ok().as_ref() != Some(&self.bundle)
            {
                return Err(INSTALL_MESSAGE.into());
            }
            let info = self
                .read_plist(&self.bundle.join("Contents/Info.plist"))
                .map_err(|_| INSTALL_MESSAGE.to_string())?;
            if info.get("CFBundleIdentifier").and_then(Value::as_str) != Some("com.syjs10.jstools")
            {
                return Err(INSTALL_MESSAGE.into());
            }
            let name = info
                .get("CFBundleExecutable")
                .and_then(Value::as_str)
                .ok_or(INSTALL_MESSAGE)?;
            let mut components = Path::new(name).components();
            if !matches!(components.next(), Some(Component::Normal(_)))
                || components.next().is_some()
            {
                return Err(INSTALL_MESSAGE.into());
            }
            let exe = self.bundle.join("Contents/MacOS").join(name);
            let valid = fs::metadata(&exe)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
            if !valid || fs::canonicalize(&exe).ok().as_ref() != Some(&exe) {
                return Err(INSTALL_MESSAGE.into());
            }
            Ok(exe)
        }
        fn job(&self, label: &str) -> Result<Option<String>, String> {
            let result = self
                .commands
                .run("/bin/launchctl", &["print".into(), self.service(label)])?;
            if result.success {
                return Ok(Some(result.stdout));
            }
            // An unloaded job or absent GUI domain is normal during startup.
            if result.stderr.contains("Could not find service")
                || result.stderr.contains("Could not find specified service")
                || result.stderr.contains("Could not find domain")
            {
                return Ok(None);
            }
            Err(format!("无法读取开机启动作业：{}", result.stderr.trim()))
        }
        fn disabled(&self, label: &str) -> Result<bool, String> {
            let result = self.commands.run(
                "/bin/launchctl",
                &["print-disabled".into(), self.domain.clone()],
            )?;
            if !result.success {
                return Err(format!("无法读取登录启动权限：{}", result.stderr.trim()));
            }
            if !result.stdout.contains('{') || !result.stdout.trim_end().ends_with('}') {
                return Err("无法解析登录启动权限。".into());
            }
            let key = format!("\"{label}\"");
            for line in result.stdout.lines() {
                if let Some((left, right)) = line.split_once("=>") {
                    if left.trim() == key {
                        return match right.trim().trim_end_matches([',', ';']) {
                            "true" | "disabled" => Ok(true),
                            "false" | "enabled" => Ok(false),
                            _ => Err("无法解析登录启动权限。".into()),
                        };
                    }
                }
            }
            Ok(false)
        }
        fn mutate(&self, args: &[String]) -> Result<(), String> {
            let result = self.commands.run("/bin/launchctl", args)?;
            if result.success {
                Ok(())
            } else {
                Err(format!(
                    "开机启动设置失败（launchctl {}）：{}",
                    args[0],
                    result.stderr.trim()
                ))
            }
        }
        fn unload(&self, label: &str) -> Result<(), String> {
            if self.job(label)?.is_some() {
                self.mutate(&["bootout".into(), self.service(label)])?;
                if self.job(label)?.is_some() {
                    return Err("启动作业未能卸载。".into());
                }
            }
            Ok(())
        }
        pub(super) fn is_enabled(&self) -> Result<bool, String> {
            if self.installed_exe().is_err() || read_bytes(&self.path(LABEL))?.is_none() {
                return Ok(false);
            }
            if self.read_plist(&self.path(LABEL)).ok().as_ref()
                != Some(&configuration(&self.bundle)?)
            {
                return Ok(false);
            }
            let Some(job) = self.job(LABEL)? else {
                return Ok(false);
            };
            Ok(!self.disabled(LABEL)? && job_matches(&job, &self.path(LABEL), &self.bundle)?)
        }
        pub(super) fn snapshot(&self) -> Result<Snapshot, String> {
            let mut entries = Vec::new();
            for label in [LABEL, LEGACY] {
                let bytes = read_bytes(&self.path(label))?;
                if bytes.is_some() {
                    let value = self.read_plist(&self.path(label));
                    if label == LEGACY {
                        if !value.as_ref().is_ok_and(legacy_owned) {
                            continue;
                        }
                    } else if value?.get("Label").and_then(Value::as_str) != Some(LABEL) {
                        return Err("启动项文件被其他作业使用，原文件已保留。".into());
                    }
                } else if label == LEGACY {
                    // Without an owned legacy file there is no proof this job is ours.
                    continue;
                }
                entries.push(Entry {
                    label,
                    bytes,
                    job: self.job(label)?,
                    disabled: self.disabled(label)?,
                });
            }
            Ok(Snapshot { entries })
        }
        pub(super) fn set_enabled(&self, enabled: bool) -> Result<(), String> {
            if enabled && self.current_exe != self.installed_exe()? {
                return Err(INSTALL_MESSAGE.into());
            }
            // Ownership is checked before either file is replaced or removed.
            let before = self.snapshot()?;
            if enabled {
                if !self.is_enabled()? {
                    self.unload(LABEL)?;
                    write_bytes(&self.path(LABEL), &plist(&self.bundle)?)?;
                    self.mutate(&["enable".into(), self.service(LABEL)])?;
                    // RunAtLoad invokes open, which reuses the running GUI app.
                    // No -n, kickstart, executable spawn, or KeepAlive restart.
                    self.mutate(&[
                        "bootstrap".into(),
                        self.domain.clone(),
                        path_text(&self.path(LABEL))?,
                    ])?;
                }
                if !self.is_enabled()? {
                    return Err(
                        "启动项已写入，但登录作业未加载或已被系统禁用，请检查系统登录项权限。"
                            .into(),
                    );
                }
            } else {
                self.unload(LABEL)?;
                if !self.disabled(LABEL)? {
                    self.mutate(&["disable".into(), self.service(LABEL)])?;
                }
                remove_file(&self.path(LABEL))?;
                if self.job(LABEL)?.is_some() || !self.disabled(LABEL)? || self.path(LABEL).exists()
                {
                    return Err("开机启动未能关闭，请检查系统登录项权限。".into());
                }
            }
            for _entry in before.entries.iter().filter(|e| e.label == LEGACY) {
                // The legacy agent may own this very JSTools process. bootout
                // would terminate it mid-save. Disable and unlink for future
                // logins; a currently loaded legacy job expires at logout.
                self.mutate(&["disable".into(), self.service(LEGACY)])?;
                remove_file(&self.path(LEGACY))?;
                if !self.disabled(LEGACY)? || self.path(LEGACY).exists() {
                    return Err("旧启动项未能停用，请检查系统登录项权限。".into());
                }
            }
            Ok(())
        }
        pub(super) fn reconcile_startup(&self) -> Result<(), String> {
            // A development, translocated, DMG, or temporary process cannot
            // modify login items, even if an installed copy also exists.
            if self.installed_exe().ok().as_ref() != Some(&self.current_exe) {
                return Ok(());
            }
            if read_bytes(&self.path(LEGACY))?.is_none()
                || !self
                    .read_plist(&self.path(LEGACY))
                    .as_ref()
                    .is_ok_and(legacy_owned)
            {
                return Ok(());
            }
            if self.disabled(LEGACY)? || self.disabled(LABEL)? {
                return Ok(());
            }
            let before = self.snapshot()?;
            if let Err(error) = self.set_enabled(true) {
                return Err(match self.restore(&before) {
                    Ok(()) => error,
                    Err(rollback) => format!("{error} 原启动项恢复失败：{rollback}"),
                });
            }
            Ok(())
        }
        pub(super) fn restore(&self, before: &Snapshot) -> Result<(), String> {
            let mut errors: Vec<String> = Vec::new();
            for entry in &before.entries {
                let result = (|| {
                    let path = self.path(entry.label);
                    let same_file = read_bytes(&path)? == entry.bytes;
                    let job = self.job(entry.label)?;
                    // launchctl print includes counters/PIDs that change without a
                    // configuration change. Compare only presence if file unchanged.
                    if same_file
                        && job.is_some() == entry.job.is_some()
                        && self.disabled(entry.label)? == entry.disabled
                    {
                        return Ok(());
                    }
                    if entry.label == LEGACY && job.is_some() && entry.job.is_some() {
                        if !same_file {
                            match &entry.bytes {
                                Some(bytes) => write_bytes(&path, bytes)?,
                                None => remove_file(&path)?,
                            }
                        }
                        self.mutate(&[
                            if entry.disabled { "disable" } else { "enable" }.into(),
                            self.service(entry.label),
                        ])?;
                        if self.disabled(entry.label)? != entry.disabled {
                            return Err("旧启动项权限恢复失败。".into());
                        }
                        return Ok(());
                    }
                    self.unload(entry.label)?;
                    match &entry.bytes {
                        Some(bytes) => write_bytes(&path, bytes)?,
                        None => remove_file(&path)?,
                    }
                    self.mutate(&["enable".into(), self.service(entry.label)])?;
                    if entry.job.is_some() {
                        if entry.bytes.is_none() {
                            return Err("原启动作业缺少 plist，无法重新加载。".into());
                        }
                        self.mutate(&["bootstrap".into(), self.domain.clone(), path_text(&path)?])?;
                    }
                    if entry.disabled {
                        self.mutate(&["disable".into(), self.service(entry.label)])?;
                    }
                    if self.job(entry.label)?.is_some() != entry.job.is_some()
                        || self.disabled(entry.label)? != entry.disabled
                    {
                        return Err("原启动作业状态恢复失败。".into());
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    errors.push(error);
                }
            }
            if errors.is_empty() {
                Ok(())
            } else {
                Err(errors.join(" "))
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{
            cell::RefCell,
            collections::BTreeMap,
            sync::atomic::{AtomicU64, Ordering},
        };

        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        struct Temp(PathBuf);
        impl Temp {
            fn new() -> Self {
                let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
                    "jstools-autostart-test-{}-{}",
                    std::process::id(),
                    SEQUENCE.fetch_add(1, Ordering::Relaxed)
                ));
                fs::create_dir(&root).unwrap();
                Self(root)
            }
        }
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        fn output(success: bool, stdout: String, stderr: &str) -> Output {
            Output {
                success,
                stdout,
                stderr: stderr.into(),
            }
        }
        fn printed(path: &Path, args: &[String]) -> String {
            format!("gui/501/{LABEL} = {{\n path = {}\n program = {}\n arguments = {{\n{}\n }}\n state = not running\n}}\n",
                path.display(), args[0], args.iter().map(|s| format!("  {s}")).collect::<Vec<_>>().join("\n"))
        }
        #[derive(Default)]
        struct FakeCommands {
            calls: RefCell<Vec<(String, Vec<String>)>>,
            jobs: RefCell<BTreeMap<String, String>>,
            disabled: RefCell<BTreeMap<String, bool>>,
            fail_once: RefCell<Option<String>>,
            boolean_disabled_output: std::cell::Cell<bool>,
        }
        impl FakeCommands {
            fn mutations(&self) -> Vec<Vec<String>> {
                self.calls
                    .borrow()
                    .iter()
                    .filter(|(p, a)| {
                        p == "/bin/launchctl"
                            && !["print", "print-disabled"].contains(&a[0].as_str())
                    })
                    .map(|(_, a)| a.clone())
                    .collect()
            }
        }
        impl Commands for FakeCommands {
            fn run(&self, program: &str, args: &[String]) -> Result<Output, String> {
                self.calls
                    .borrow_mut()
                    .push((program.into(), args.to_vec()));
                if program == "/usr/bin/plutil" {
                    assert_eq!(&args[..5], &["-convert", "json", "-o", "-", "--"]);
                    let path = Path::new(&args[5]);
                    let bytes = fs::read(path).map_err(|e| e.to_string())?;
                    // Fixtures are JSON except XML written by the manager itself.
                    let value = if bytes.starts_with(b"<?xml") {
                        let bundle = path
                            .parent()
                            .unwrap()
                            .parent()
                            .unwrap()
                            .join("Applications/JSTools.app");
                        assert_eq!(bytes, plist(&bundle)?);
                        configuration(&bundle)?
                    } else {
                        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
                    };
                    return Ok(output(true, value.to_string(), ""));
                }
                assert_eq!(program, "/bin/launchctl", "no real commands in fake tests");
                if self.fail_once.borrow().as_deref() == Some(&args[0]) {
                    self.fail_once.borrow_mut().take();
                    return Ok(output(false, String::new(), "injected failure"));
                }
                let label = args[1].rsplit('/').next().unwrap().to_string();
                match args[0].as_str() {
                    "print" => Ok(match self.jobs.borrow().get(&label) {
                        Some(job) => output(true, job.clone(), ""),
                        None => output(false, String::new(), "Could not find service"),
                    }),
                    "print-disabled" => Ok(output(
                        true,
                        format!(
                            "disabled services = {{\n{}\n}}\n",
                            self.disabled
                                .borrow()
                                .iter()
                                .map(|(l, d)| format!(
                                    "  \"{l}\" => {}",
                                    if self.boolean_disabled_output.get() {
                                        d.to_string()
                                    } else if *d {
                                        "disabled".into()
                                    } else {
                                        "enabled".into()
                                    }
                                ))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ),
                        "",
                    )),
                    "enable" | "disable" => {
                        self.disabled
                            .borrow_mut()
                            .insert(label, args[0] == "disable");
                        Ok(output(true, String::new(), ""))
                    }
                    "bootout" => {
                        self.jobs.borrow_mut().remove(&label);
                        Ok(output(true, String::new(), ""))
                    }
                    "bootstrap" => {
                        let path = Path::new(&args[2]);
                        let result = self.run(
                            "/usr/bin/plutil",
                            &[
                                "-convert".into(),
                                "json".into(),
                                "-o".into(),
                                "-".into(),
                                "--".into(),
                                args[2].clone(),
                            ],
                        )?;
                        let value: Value = serde_json::from_str(&result.stdout).unwrap();
                        let label = value["Label"].as_str().unwrap();
                        assert!(!self.disabled.borrow().get(label).copied().unwrap_or(false));
                        let args = value["ProgramArguments"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|s| s.as_str().unwrap().into())
                            .collect::<Vec<_>>();
                        self.jobs
                            .borrow_mut()
                            .insert(label.into(), printed(path, &args));
                        Ok(output(true, String::new(), ""))
                    }
                    other => panic!("unexpected launchctl action {other}"),
                }
            }
        }
        struct Fixture {
            manager: Manager<FakeCommands>,
            _temp: Temp,
        }
        impl Fixture {
            fn new() -> Self {
                let temp = Temp::new();
                let bundle = temp.0.join("Applications/JSTools.app");
                fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
                fs::write(
                    bundle.join("Contents/Info.plist"),
                    json!({"CFBundleExecutable":"app", "CFBundleIdentifier":"com.syjs10.jstools"})
                        .to_string(),
                )
                .unwrap();
                let exe = bundle.join("Contents/MacOS/app");
                fs::write(&exe, "fixture executable").unwrap();
                fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
                let agents = temp.0.join("LaunchAgents");
                fs::create_dir(&agents).unwrap();
                Self {
                    manager: Manager {
                        commands: FakeCommands::default(),
                        bundle,
                        agents,
                        current_exe: exe,
                        domain: "gui/501".into(),
                    },
                    _temp: temp,
                }
            }
            fn entry(&self, label: &str, value: &Value, loaded: bool) {
                let path = self.manager.path(label);
                fs::write(&path, value.to_string()).unwrap();
                if loaded {
                    let args = value["ProgramArguments"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| s.as_str().unwrap().into())
                        .collect::<Vec<_>>();
                    self.manager
                        .commands
                        .jobs
                        .borrow_mut()
                        .insert(label.into(), printed(&path, &args));
                }
            }
            fn stable(&self, loaded: bool) {
                self.entry(LABEL, &configuration(&self.manager.bundle).unwrap(), loaded);
            }
            fn legacy(&self, loaded: bool) {
                self.entry(LEGACY, &json!({"Label":LEGACY,"ProgramArguments":[self.manager.current_exe, "--from-autostart"],"RunAtLoad":true}), loaded);
            }
        }

        #[test]
        fn status_requires_valid_target_loaded_matching_job_and_no_disable_override() {
            let f = Fixture::new();
            let m = &f.manager;
            f.legacy(false);
            assert!(!m.is_enabled().unwrap());
            f.stable(false);
            assert!(!m.is_enabled().unwrap());
            f.stable(true);
            assert!(m.is_enabled().unwrap()); // idle open remains loaded, no PID required
            m.commands.disabled.borrow_mut().insert(LABEL.into(), true);
            assert!(!m.is_enabled().unwrap());
            m.commands.disabled.borrow_mut().insert(LABEL.into(), false);
            m.commands.jobs.borrow_mut().insert(
                LABEL.into(),
                "path = /stale\nprogram = /usr/bin/open".into(),
            );
            assert!(!m.is_enabled().unwrap());
            f.stable(true);
            fs::remove_file(&m.current_exe).unwrap();
            assert!(!m.is_enabled().unwrap());
            assert!(m.commands.mutations().is_empty());
        }
        #[test]
        fn empty_status_read_does_not_create_agents_directory() {
            let f = Fixture::new();
            fs::remove_dir(&f.manager.agents).unwrap();
            assert!(!f.manager.is_enabled().unwrap());
            assert!(!f.manager.agents.exists());
            assert!(f.manager.commands.mutations().is_empty());
        }
        #[test]
        fn enable_repairs_stale_file_and_loaded_job_then_is_idempotent() {
            let f = Fixture::new();
            let m = &f.manager;
            f.entry(LABEL, &json!({"Label":LABEL,"ProgramArguments":["/Volumes/Old/JSTools.app/Contents/MacOS/app"],"RunAtLoad":true}), true);
            m.set_enabled(true).unwrap();
            assert!(m.is_enabled().unwrap());
            let actions = m.commands.mutations();
            assert_eq!(
                actions.iter().map(|a| a[0].as_str()).collect::<Vec<_>>(),
                ["bootout", "enable", "bootstrap"]
            );
            assert_eq!(actions[2][1], "gui/501");
            assert_eq!(actions[2][2], path_text(&m.path(LABEL)).unwrap());
            m.set_enabled(true).unwrap();
            assert_eq!(m.commands.mutations(), actions);
            let value = m.read_plist(&m.path(LABEL)).unwrap();
            assert_eq!(
                value["ProgramArguments"],
                json!([
                    "/usr/bin/open",
                    "-g",
                    m.bundle,
                    "--args",
                    "--from-autostart"
                ])
            );
            assert_eq!(value["KeepAlive"], false);
            assert!(value.get("LaunchOnlyOnce").is_none());
        }
        #[test]
        fn loaded_but_os_disabled_job_is_refreshed_on_explicit_enable() {
            let f = Fixture::new();
            f.stable(true);
            f.manager
                .commands
                .disabled
                .borrow_mut()
                .insert(LABEL.into(), true);
            f.manager.set_enabled(true).unwrap();
            assert!(f.manager.is_enabled().unwrap());
        }
        #[test]
        fn disabled_state_accepts_native_words_and_older_boolean_output() {
            let f = Fixture::new();
            let m = &f.manager;
            for boolean in [false, true] {
                m.commands.boolean_disabled_output.set(boolean);
                for value in [false, true] {
                    m.commands.disabled.borrow_mut().insert(LABEL.into(), value);
                    assert_eq!(m.disabled(LABEL).unwrap(), value);
                }
            }
        }
        #[test]
        fn migration_never_boots_out_legacy_job_and_rollback_keeps_it_alive() {
            let f = Fixture::new();
            let m = &f.manager;
            f.legacy(true);
            let snapshot = m.snapshot().unwrap();
            let legacy_job = m.job(LEGACY).unwrap();
            m.set_enabled(true).unwrap();
            assert!(!m.path(LEGACY).exists());
            assert!(m.disabled(LEGACY).unwrap());
            assert_eq!(m.job(LEGACY).unwrap(), legacy_job);
            assert!(!m
                .commands
                .mutations()
                .iter()
                .any(|a| a[0] == "bootout" && a[1].ends_with("/JSTools")));
            m.restore(&snapshot).unwrap();
            assert_eq!(
                read_bytes(&m.path(LEGACY)).unwrap(),
                snapshot.entries[1].bytes
            );
            assert_eq!(m.job(LEGACY).unwrap(), legacy_job);
            assert!(!m.disabled(LEGACY).unwrap());
            assert!(!m.path(LABEL).exists());
            assert!(m.job(LABEL).unwrap().is_none());
            assert!(!m
                .commands
                .mutations()
                .iter()
                .any(|a| a[0] == "bootout" && a[1].ends_with("/JSTools")));
        }
        #[test]
        fn unrelated_legacy_file_and_job_are_untouched() {
            let f = Fixture::new();
            let m = &f.manager;
            f.entry(
                LEGACY,
                &json!({"Label":LEGACY,"ProgramArguments":["/usr/bin/true"]}),
                true,
            );
            let bytes = read_bytes(&m.path(LEGACY)).unwrap();
            let job = m.job(LEGACY).unwrap();
            m.set_enabled(true).unwrap();
            m.set_enabled(false).unwrap();
            assert_eq!(read_bytes(&m.path(LEGACY)).unwrap(), bytes);
            assert_eq!(m.job(LEGACY).unwrap(), job);
            assert!(!m
                .commands
                .mutations()
                .iter()
                .any(|a| a.get(1).is_some_and(|s| s.ends_with("/JSTools"))));
        }
        #[test]
        fn foreign_stable_label_is_not_overwritten() {
            let f = Fixture::new();
            let m = &f.manager;
            f.entry(
                LABEL,
                &json!({"Label":"unrelated","ProgramArguments":["/usr/bin/true"]}),
                false,
            );
            let bytes = read_bytes(&m.path(LABEL)).unwrap();
            assert!(m.set_enabled(true).is_err());
            assert_eq!(read_bytes(&m.path(LABEL)).unwrap(), bytes);
            assert!(m.commands.mutations().is_empty());
        }
        #[test]
        fn disable_unloads_only_stable_open_job_and_preserves_running_legacy() {
            let f = Fixture::new();
            let m = &f.manager;
            f.stable(true);
            f.legacy(true);
            m.set_enabled(false).unwrap();
            assert!(!m.is_enabled().unwrap());
            assert!(m.disabled(LABEL).unwrap());
            assert!(!m.path(LABEL).exists());
            assert!(m.job(LEGACY).unwrap().is_some());
            assert!(m.disabled(LEGACY).unwrap());
            assert!(!m.path(LEGACY).exists());
        }
        #[test]
        fn rejected_noninstalled_process_has_no_mutations() {
            for path in [
                "/Volumes/JSTools/JSTools.app/Contents/MacOS/app",
                "/private/var/folders/AppTranslocation/JSTools.app/Contents/MacOS/app",
                "/tmp/JSTools.app/Contents/MacOS/app",
                "/repo/target/debug/app",
            ] {
                let mut f = Fixture::new();
                f.manager.current_exe = path.into();
                assert!(f
                    .manager
                    .set_enabled(true)
                    .unwrap_err()
                    .contains("/Applications/JSTools.app"));
                assert!(f.manager.commands.mutations().is_empty());
            }
        }
        #[test]
        fn rejects_missing_nonexecutable_or_escaping_bundle_executable() {
            let f = Fixture::new();
            let m = &f.manager;
            fs::set_permissions(&m.current_exe, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(m.set_enabled(true).is_err());
            fs::write(
                m.bundle.join("Contents/Info.plist"),
                json!({"CFBundleIdentifier":"com.syjs10.jstools","CFBundleExecutable":"../app"})
                    .to_string(),
            )
            .unwrap();
            assert!(m.set_enabled(true).is_err());
            assert!(m.commands.mutations().is_empty());
        }
        #[test]
        fn bootstrap_failure_restores_previous_files_loaded_and_disabled_state() {
            let f = Fixture::new();
            let m = &f.manager;
            f.legacy(false);
            let snapshot = m.snapshot().unwrap();
            m.commands.fail_once.replace(Some("bootstrap".into()));
            assert!(m.set_enabled(true).is_err());
            m.restore(&snapshot).unwrap();
            assert!(!m.path(LABEL).exists());
            assert!(m.job(LABEL).unwrap().is_none());
            assert_eq!(
                read_bytes(&m.path(LEGACY)).unwrap(),
                snapshot.entries[1].bytes
            );
            assert!(!m.disabled(LABEL).unwrap());
            assert!(!m.disabled(LEGACY).unwrap());
        }
        #[test]
        fn rollback_restores_stale_disabled_registration_exactly() {
            let f = Fixture::new();
            let m = &f.manager;
            f.entry(LABEL, &json!({"Label":LABEL,"ProgramArguments":["/old/JSTools.app/Contents/MacOS/app"],"RunAtLoad":true}), true);
            m.commands.disabled.borrow_mut().insert(LABEL.into(), true);
            let snapshot = m.snapshot().unwrap();
            m.set_enabled(true).unwrap();
            m.restore(&snapshot).unwrap();
            assert_eq!(
                read_bytes(&m.path(LABEL)).unwrap(),
                snapshot.entries[0].bytes
            );
            assert!(m.job(LABEL).unwrap().is_some());
            assert!(m.disabled(LABEL).unwrap());
            assert!(!m.is_enabled().unwrap());
        }
        #[test]
        fn startup_migrates_owned_unloaded_legacy_without_changing_preferences() {
            let f = Fixture::new();
            f.legacy(false);
            f.manager.reconcile_startup().unwrap();
            assert!(f.manager.is_enabled().unwrap());
            assert!(!f.manager.path(LEGACY).exists());
        }
        #[test]
        fn startup_respects_external_disable_and_requires_owned_installed_legacy() {
            for label in [LABEL, LEGACY] {
                let f = Fixture::new();
                f.legacy(false);
                f.manager
                    .commands
                    .disabled
                    .borrow_mut()
                    .insert(label.into(), true);
                f.manager.reconcile_startup().unwrap();
                assert!(f.manager.commands.mutations().is_empty());
                assert!(f.manager.path(LEGACY).exists());
            }
            let f = Fixture::new();
            f.manager.reconcile_startup().unwrap();
            assert!(f.manager.commands.mutations().is_empty());
            let mut f = Fixture::new();
            f.legacy(false);
            f.manager.current_exe = "/tmp/app".into();
            f.manager.reconcile_startup().unwrap();
            assert!(f.manager.commands.mutations().is_empty());
        }

        // Invokes only read-only plutil on a temporary XML file, never launchctl.
        #[cfg(target_os = "macos")]
        #[test]
        fn xml_roundtrip_preserves_spaces_ampersands_and_all_xml_metacharacters() {
            let temp = Temp::new();
            let bundle = temp
                .0
                .join("Apps & Tools <test> \"quoted\" 'apostrophe'/JSTools.app");
            let path = temp.0.join("agent & test.plist");
            fs::write(&path, plist(&bundle).unwrap()).unwrap();
            let manager = Manager {
                commands: SystemCommands,
                bundle: bundle.clone(),
                agents: temp.0.clone(),
                current_exe: PathBuf::new(),
                domain: String::new(),
            };
            assert_eq!(
                manager.read_plist(&path).unwrap(),
                configuration(&bundle).unwrap()
            );
            let text = fs::read_to_string(&path).unwrap();
            for entity in ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"] {
                assert!(text.contains(entity));
            }
        }

        /// Run explicitly, with authorization, on a logged-in macOS desktop:
        /// cargo test --lib autostart::macos::tests::native_launchctl_fixture -- --ignored --exact
        /// Uses only a unique temporary job and /usr/bin/true, never JSTools.
        #[cfg(target_os = "macos")]
        #[test]
        #[ignore = "mutates a unique launchd fixture; requires explicit native verification"]
        fn native_launchctl_fixture() {
            let temp = Temp::new();
            let uid = SystemCommands.run("/usr/bin/id", &["-u".into()]).unwrap();
            assert!(uid.success);
            let uid: u32 = uid.stdout.trim().parse().unwrap();
            let domain = format!("gui/{uid}");
            let label = format!(
                "com.syjs10.jstools.autostart.fixture.{}.{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            );
            let service = format!("{domain}/{label}");
            let path = temp.0.join(format!("{label}.plist"));
            fs::write(&path, format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array><string>/usr/bin/true</string></array><key>RunAtLoad</key><true/><key>KeepAlive</key><false/></dict></plist>")).unwrap();
            struct Cleanup {
                service: String,
                path: PathBuf,
                active: bool,
            }
            impl Drop for Cleanup {
                fn drop(&mut self) {
                    if self.active {
                        let _ = SystemCommands
                            .run("/bin/launchctl", &["bootout".into(), self.service.clone()]);
                    }
                    let _ = fs::remove_file(&self.path);
                }
            }
            let mut cleanup = Cleanup {
                service: service.clone(),
                path: path.clone(),
                active: true,
            };
            let bootstrap = SystemCommands
                .run(
                    "/bin/launchctl",
                    &[
                        "bootstrap".into(),
                        domain.clone(),
                        path_text(&path).unwrap(),
                    ],
                )
                .unwrap();
            assert!(
                bootstrap.success,
                "unique fixture bootstrap failed: {}",
                bootstrap.stderr.trim()
            );
            let mut exited = false;
            for _ in 0..40 {
                let printed = SystemCommands
                    .run("/bin/launchctl", &["print".into(), service.clone()])
                    .unwrap();
                assert!(
                    printed.success,
                    "RunAtLoad job disappeared after /usr/bin/true exited: {}",
                    printed.stderr.trim()
                );
                if printed
                    .stdout
                    .lines()
                    .any(|s| s.trim() == "state = not running")
                    && printed
                        .stdout
                        .lines()
                        .any(|s| s.trim() == "last exit code = 0")
                {
                    exited = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(
                exited,
                "fixture did not reach successful, loaded idle state"
            );
            // Inspect disabled state without leaving a persistent override for
            // this unique fixture. Override parsing is tested with fake commands.
            let disabled = SystemCommands
                .run("/bin/launchctl", &["print-disabled".into(), domain])
                .unwrap();
            assert!(disabled.success);
            assert!(!disabled
                .stdout
                .lines()
                .any(|s| s.split_once("=>").is_some_and(|(key, value)| key.trim()
                    == format!("\"{label}\"")
                    && ["true", "disabled"].contains(&value.trim().trim_end_matches([',', ';'])))));
            let bootout = SystemCommands
                .run("/bin/launchctl", &["bootout".into(), service.clone()])
                .unwrap();
            assert!(
                bootout.success,
                "unique fixture cleanup failed: {}",
                bootout.stderr.trim()
            );
            cleanup.active = false;
            drop(cleanup);
            let removed = SystemCommands
                .run("/bin/launchctl", &["print".into(), service])
                .unwrap();
            assert!(!removed.success);
            assert!(!path.exists());
        }
    }
}
