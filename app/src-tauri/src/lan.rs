use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{Emitter, Manager};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    path: PathBuf,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: String,
    pub name: String,
    pub direction: String,
    pub bytes: u64,
    pub total: u64,
    pub status: String,
    pub message: Option<String>,
    #[serde(skip)]
    path: Option<PathBuf>,
}
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub running: bool,
    pub links: Vec<String>,
    pub files: Vec<SharedFile>,
    pub transfers: Vec<Transfer>,
    pub receive_folder: Option<String>,
}
struct Session {
    token: String,
    stop: Arc<AtomicBool>,
    receive: Option<PathBuf>,
}
pub struct LanState {
    value: Mutex<Snapshot>,
    session: Mutex<Option<Session>>,
    names: Mutex<()>,
}
impl Default for LanState {
    fn default() -> Self {
        Self {
            value: Mutex::new(Snapshot::default()),
            session: Mutex::new(None),
            names: Mutex::new(()),
        }
    }
}
fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || (ip.segments()[0] & 0xfe00 == 0xfc00)
                || (ip.segments()[0] & 0xffc0 == 0xfe80)
        }
    }
}
fn valid_filename(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 200
        && value != "."
        && value != ".."
        && !value
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        && !value.ends_with(['.', ' '])
}
fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).unwrap()
}
fn reply(request: Request, code: u16, text: &str, mime: &str) {
    let _ = request.respond(
        Response::from_string(text)
            .with_status_code(StatusCode(code))
            .with_header(header("Content-Type", mime))
            .with_header(header("Cache-Control", "no-store"))
            .with_header(header("X-Content-Type-Options", "nosniff")),
    );
}
fn notify<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit("lan-changed", ());
}
fn transfer_update<R: tauri::Runtime>(app: &tauri::AppHandle<R>, transfer: &Transfer) {
    if let Ok(mut state) = app.state::<LanState>().value.lock() {
        if let Some(item) = state
            .transfers
            .iter_mut()
            .find(|item| item.id == transfer.id)
        {
            *item = transfer.clone()
        } else {
            state.transfers.insert(0, transfer.clone());
            state.transfers.truncate(100);
        }
    }
    notify(app);
}
struct ProgressRead<R: tauri::Runtime> {
    file: File,
    app: tauri::AppHandle<R>,
    transfer: Transfer,
    stop: Arc<AtomicBool>,
    last: std::time::Instant,
}
impl<R: tauri::Runtime> Read for ProgressRead<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "分享已停止",
            ));
        }
        let size = self.file.read(buffer)?;
        self.transfer.bytes += size as u64;
        if size == 0 {
            self.transfer.status = "completed".into();
        }
        if size == 0 || self.last.elapsed() > Duration::from_millis(200) {
            transfer_update(&self.app, &self.transfer);
            self.last = std::time::Instant::now();
        }
        Ok(size)
    }
}
fn handle_request<R: tauri::Runtime>(
    mut request: Request,
    app: &tauri::AppHandle<R>,
    token: &str,
    stop: Arc<AtomicBool>,
) {
    if stop.load(Ordering::Relaxed) {
        reply(request, 410, "分享已停止", "text/plain");
        return;
    }
    if request.remote_addr().is_none_or(|addr| !private(addr.ip())) {
        reply(request, 403, "仅支持局域网", "text/plain");
        return;
    }
    let prefix = format!("/s/{token}");
    let url = request.url().split('?').next().unwrap_or("").to_string();
    if !url.starts_with(&(prefix.clone() + "/")) && url != prefix {
        reply(request, 404, "分享链接无效", "text/plain");
        return;
    }
    let endpoint = url.strip_prefix(&prefix).unwrap_or("");
    if request.method() == &Method::Get && matches!(endpoint, "" | "/") {
        reply(
            request,
            200,
            include_str!("lan-page.html"),
            "text/html; charset=utf-8",
        );
        return;
    }
    if request.method() == &Method::Get && endpoint == "/files" {
        let snapshot = app.state::<LanState>().value.lock().unwrap().clone();
        reply(request,200,&serde_json::to_string(&serde_json::json!({"files":snapshot.files,"receiveEnabled":snapshot.receive_folder.is_some()})).unwrap(),"application/json");
        return;
    }
    if request.method() == &Method::Get && endpoint.starts_with("/download/") {
        let id = endpoint.trim_start_matches("/download/");
        let item = app
            .state::<LanState>()
            .value
            .lock()
            .unwrap()
            .files
            .iter()
            .find(|f| f.id == id)
            .cloned();
        let Some(item) = item else {
            reply(request, 404, "文件已取消分享", "text/plain");
            return;
        };
        let Ok(file) = File::open(&item.path) else {
            reply(request, 404, "文件无法读取", "text/plain");
            return;
        };
        let total = file.metadata().map(|m| m.len()).unwrap_or(item.size);
        let mut transfer = Transfer {
            id: uuid::Uuid::new_v4().to_string(),
            name: item.name.clone(),
            direction: "send".into(),
            bytes: 0,
            total,
            status: "transferring".into(),
            message: None,
            path: None,
        };
        transfer_update(app, &transfer);
        let reader = ProgressRead {
            file,
            app: app.clone(),
            transfer: transfer.clone(),
            stop,
            last: std::time::Instant::now(),
        };
        let encoded =
            url::form_urlencoded::byte_serialize(item.name.as_bytes()).collect::<String>();
        let response = Response::new(
            StatusCode(200),
            vec![
                header("Content-Type", "application/octet-stream"),
                header(
                    "Content-Disposition",
                    &format!("attachment; filename*=UTF-8''{encoded}"),
                ),
                header("Cache-Control", "no-store"),
            ],
            reader,
            usize::try_from(total).ok(),
            None,
        );
        let result = request.respond(response);
        if result.is_ok() {
            transfer.bytes = total;
            transfer.status = "completed".into()
        } else {
            transfer.status = "failed".into();
            transfer.message = Some("连接中断，接收方可重新下载。".into())
        }
        transfer_update(app, &transfer);
        return;
    }
    if request.method() == &Method::Post && endpoint == "/upload" {
        if !request
            .headers()
            .iter()
            .any(|h| h.field.equiv("X-JSTools-Upload") && h.value.as_str() == "1")
        {
            reply(request, 403, "上传请求无效", "text/plain");
            return;
        }
        let folder = app
            .state::<LanState>()
            .session
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|s| {
                if s.token == token {
                    s.receive.clone()
                } else {
                    None
                }
            });
        let Some(folder) = folder else {
            reply(request, 403, "此设备尚未开启接收", "text/plain");
            return;
        };
        let encoded = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("X-Filename"))
            .map(|h| h.value.as_str())
            .unwrap_or("");
        let name = url::form_urlencoded::parse(format!("name={encoded}").as_bytes())
            .next()
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        if !valid_filename(&name) {
            reply(request, 400, "文件名无效", "text/plain");
            return;
        }
        let total = request.body_length().unwrap_or(0) as u64;
        let id = uuid::Uuid::new_v4().to_string();
        let part = folder.join(format!(".jstools-{id}.part"));
        let mut transfer = Transfer {
            id,
            name: name.clone(),
            direction: "receive".into(),
            bytes: 0,
            total,
            status: "transferring".into(),
            message: None,
            path: None,
        };
        transfer_update(app, &transfer);
        let result = (|| -> Result<PathBuf, String> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|e| e.to_string())?;
            let mut buffer = [0u8; 65536];
            let mut last = std::time::Instant::now();
            loop {
                if stop.load(Ordering::Relaxed) {
                    return Err("分享已停止。".into());
                }
                let size = request
                    .as_reader()
                    .read(&mut buffer)
                    .map_err(|_| "连接中断。")?;
                if size == 0 {
                    break;
                }
                file.write_all(&buffer[..size])
                    .map_err(|_| "文件写入失败，请检查磁盘空间。")?;
                transfer.bytes += size as u64;
                if last.elapsed() > Duration::from_millis(200) {
                    transfer_update(app, &transfer);
                    last = std::time::Instant::now();
                }
            }
            if total > 0 && transfer.bytes != total {
                return Err("文件未接收完整。".into());
            }
            file.sync_all().map_err(|e| e.to_string())?;
            drop(file);
            let state = app.state::<LanState>();
            let _guard = state.names.lock().unwrap();
            let mut target = folder.join(&name);
            let stem = Path::new(&name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            let extension = Path::new(&name)
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            let mut index = 1;
            while target.exists() {
                target = folder.join(format!("{stem} ({index}){extension}"));
                index += 1;
            }
            fs::hard_link(&part, &target).map_err(|e| e.to_string())?;
            fs::remove_file(&part).map_err(|e| e.to_string())?;
            Ok(target)
        })();
        match result {
            Ok(path) => {
                transfer.status = "completed".into();
                transfer.path = Some(path);
                transfer_update(app, &transfer);
                reply(request, 200, "已接收", "text/plain");
            }
            Err(message) => {
                let _ = fs::remove_file(part);
                transfer.status = "failed".into();
                transfer.message = Some(message.clone());
                transfer_update(app, &transfer);
                reply(request, 500, &message, "text/plain");
            }
        }
        return;
    }
    reply(request, 404, "页面不存在", "text/plain");
}
#[tauri::command]
pub fn lan_status(state: tauri::State<LanState>) -> Snapshot {
    state.value.lock().unwrap().clone()
}
#[tauri::command]
pub fn lan_start(app: tauri::AppHandle, state: tauri::State<LanState>) -> Result<Snapshot, String> {
    let mut session = state.session.lock().unwrap();
    if session.is_some() {
        return Ok(state.value.lock().unwrap().clone());
    }
    let server = Arc::new(Server::http("0.0.0.0:0").map_err(|e| e.to_string())?);
    let port = server
        .server_addr()
        .to_ip()
        .ok_or("无法绑定传输端口。")?
        .port();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let mut addresses = if_addrs::get_if_addrs()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && private(IpAddr::V4(ip)) => Some(ip),
            _ => None,
        })
        .collect::<Vec<_>>();
    addresses.sort();
    addresses.dedup();
    if addresses.is_empty() {
        return Err("未找到局域网地址，请先连接 Wi-Fi 或有线网络。".into());
    }
    let mut snapshot = state.value.lock().unwrap();
    snapshot.running = true;
    snapshot.links = addresses
        .iter()
        .map(|ip| format!("http://{ip}:{port}/s/{token}/"))
        .collect();
    snapshot.receive_folder = None;
    let value = snapshot.clone();
    drop(snapshot);
    *session = Some(Session {
        token: token.clone(),
        stop: stop.clone(),
        receive: None,
    });
    for _ in 0..4 {
        let (server, stop, token, app) = (server.clone(), stop.clone(), token.clone(), app.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(request)) => handle_request(request, &app, &token, stop.clone()),
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        });
    }
    notify(&app);
    Ok(value)
}
#[tauri::command]
pub fn lan_stop(app: tauri::AppHandle, state: tauri::State<LanState>) -> Snapshot {
    if let Some(session) = state.session.lock().unwrap().take() {
        session.stop.store(true, Ordering::Relaxed);
    }
    let mut value = state.value.lock().unwrap();
    value.running = false;
    value.links.clear();
    value.receive_folder = None;
    let result = value.clone();
    drop(value);
    notify(&app);
    result
}
#[tauri::command]
pub async fn lan_add_files(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Snapshot, String> {
    let files = tauri::async_runtime::spawn_blocking(|| rfd::FileDialog::new().pick_files())
        .await
        .map_err(|e| e.to_string())?;
    let _ = window.show();
    let _ = window.set_focus();
    let state = app.state::<LanState>();
    let mut value = state.value.lock().unwrap();
    if let Some(files) = files {
        for path in files {
            let path = path.canonicalize().map_err(|e| e.to_string())?;
            let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
            if meta.is_file() && !value.files.iter().any(|f| f.path == path) {
                value.files.push(SharedFile {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: path.file_name().unwrap().to_string_lossy().into_owned(),
                    size: meta.len(),
                    path,
                });
            }
        }
    }
    let result = value.clone();
    drop(value);
    notify(&app);
    Ok(result)
}
#[tauri::command]
pub fn lan_remove_file(
    app: tauri::AppHandle,
    state: tauri::State<LanState>,
    id: String,
) -> Snapshot {
    let mut value = state.value.lock().unwrap();
    value.files.retain(|f| f.id != id);
    let result = value.clone();
    drop(value);
    notify(&app);
    result
}
#[tauri::command]
pub async fn lan_receive_folder(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Snapshot, String> {
    let folder = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择接收文件保存位置")
            .pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = window.show();
    let _ = window.set_focus();
    let state = app.state::<LanState>();
    let mut session = state.session.lock().unwrap();
    if let Some(folder) = folder {
        let session = session.as_mut().ok_or("请先开启内网互传。")?;
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        session.receive = Some(folder.clone());
        state.value.lock().unwrap().receive_folder = Some(
            folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        );
    }
    let result = state.value.lock().unwrap().clone();
    notify(&app);
    Ok(result)
}
#[tauri::command]
pub fn lan_open_received(
    app: tauri::AppHandle,
    state: tauri::State<LanState>,
    id: String,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = state
        .value
        .lock()
        .unwrap()
        .transfers
        .iter()
        .find(|t| t.id == id && t.status == "completed")
        .and_then(|t| t.path.clone())
        .ok_or("文件尚未接收完成。")?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    #[test]
    fn filenames_and_addresses() {
        for name in ["report.pdf", "图片.png", "文档 (1).txt"] {
            assert!(valid_filename(name));
        }
        for name in ["../x", "a/b", "a\\b", "..", "x\n", "a:", "hidden."] {
            assert!(!valid_filename(name));
        }
        assert!(private(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2))));
        assert!(!private(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))));
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::net::TcpStream;
    fn http(
        address: std::net::SocketAddr,
        path: &str,
        body: Option<&[u8]>,
        filename: &str,
    ) -> Vec<u8> {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let request = if let Some(body) = body {
            format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nX-JSTools-Upload: 1\r\nX-Filename: {filename}\r\nContent-Length: {}\r\n\r\n",body.len())
        } else {
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        };
        stream.write_all(request.as_bytes()).unwrap();
        if let Some(body) = body {
            stream.write_all(body).unwrap();
        }
        let mut output = Vec::new();
        stream.read_to_end(&mut output).unwrap();
        output
    }
    #[test]
    fn actual_http_server_streams_downloads_uploads_and_preserves_existing_files() {
        let folder =
            std::env::temp_dir().join(format!("jstools-lan-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        let sent = folder.join("source.bin");
        let bytes = (0..2 * 1024 * 1024)
            .map(|n| (n % 251) as u8)
            .collect::<Vec<_>>();
        fs::write(&sent, &bytes).unwrap();
        let app = tauri::test::mock_app();
        let state = LanState::default();
        state.value.lock().unwrap().files.push(SharedFile {
            id: "file-1".into(),
            name: "source.bin".into(),
            size: bytes.len() as u64,
            path: sent,
        });
        let stop = Arc::new(AtomicBool::new(false));
        *state.session.lock().unwrap() = Some(Session {
            token: "abc".into(),
            stop: stop.clone(),
            receive: Some(folder.clone()),
        });
        app.manage(state);
        let server = Server::http("127.0.0.1:0").unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let handle = app.handle().clone();
        let worker = std::thread::spawn(move || {
            for _ in 0..5 {
                let request = server
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap()
                    .unwrap();
                handle_request(request, &handle, "abc", stop.clone());
            }
        });
        let wrong = http(address, "/s/wrong/files", None, "");
        assert!(wrong.starts_with(b"HTTP/1.1 404"));
        let downloaded = http(address, "/s/abc/download/file-1", None, "");
        let delimiter = downloaded
            .windows(4)
            .position(|s| s == b"\r\n\r\n")
            .unwrap()
            + 4;
        let mut decoded = Vec::new();
        let mut remainder = &downloaded[delimiter..];
        if String::from_utf8_lossy(&downloaded[..delimiter])
            .to_lowercase()
            .contains("transfer-encoding: chunked")
        {
            loop {
                let end = remainder.windows(2).position(|b| b == b"\r\n").unwrap();
                let length =
                    usize::from_str_radix(std::str::from_utf8(&remainder[..end]).unwrap(), 16)
                        .unwrap();
                remainder = &remainder[end + 2..];
                if length == 0 {
                    break;
                }
                decoded.extend_from_slice(&remainder[..length]);
                remainder = &remainder[length + 2..];
            }
        } else {
            decoded.extend_from_slice(remainder)
        }
        assert!(decoded == bytes, "streamed download differs from source");
        let invalid = http(address, "/s/abc/upload", Some(b"bad"), "..%2Fx.txt");
        assert!(invalid.starts_with(b"HTTP/1.1 400"));
        let first = http(address, "/s/abc/upload", Some(&bytes), "received.bin");
        assert!(first.starts_with(b"HTTP/1.1 200"));
        let second = http(address, "/s/abc/upload", Some(b"other"), "received.bin");
        assert!(second.starts_with(b"HTTP/1.1 200"));
        worker.join().unwrap();
        assert_eq!(fs::read(folder.join("received.bin")).unwrap(), bytes);
        assert_eq!(fs::read(folder.join("received (1).bin")).unwrap(), b"other");
        assert!(fs::read_dir(&folder).unwrap().all(|f| f
            .unwrap()
            .path()
            .extension()
            .is_none_or(|e| e != "part")));
        fs::remove_dir_all(folder).unwrap();
    }
}
