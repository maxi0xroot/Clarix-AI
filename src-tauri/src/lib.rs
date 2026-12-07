use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{MenuBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

const DEFAULT_BACKEND_PORT: u16 = 8000;
const DEFAULT_NETWORK_PORT: u16 = 8080;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendStateSnapshot {
    pub ready: bool,
    pub starting: bool,
    pub api_url: String,
    pub network_url: String,
    pub error: Option<String>,
}

struct ManagedChildren {
    backend: Option<Child>,
    networkops: Option<Child>,
    shutting_down: bool,
}

pub struct BackendManager {
    snapshot: Arc<Mutex<BackendStateSnapshot>>,
    children: Arc<Mutex<ManagedChildren>>,
}

impl BackendManager {
    fn new() -> Self {
        Self {
            snapshot: Arc::new(Mutex::new(BackendStateSnapshot {
                ready: false,
                starting: true,
                api_url: format!("http://127.0.0.1:{}", DEFAULT_BACKEND_PORT),
                network_url: format!("http://127.0.0.1:{}", DEFAULT_NETWORK_PORT),
                error: None,
            })),
            children: Arc::new(Mutex::new(ManagedChildren {
                backend: None,
                networkops: None,
                shutting_down: false,
            })),
        }
    }

    fn shutdown(&self) {
        let mut guard = match self.children.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.shutting_down = true;
        if let Some(mut child) = guard.backend.take() {
            terminate_child(&mut child);
        }
        if let Some(mut child) = guard.networkops.take() {
            terminate_child(&mut child);
        }
    }
}

fn terminate_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id().to_string();
        let _ = Command::new("kill").args(["-TERM", &pid]).status();
        let deadline = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn probe_http(port: u16, path: &str) -> Option<(u16, String)> {
    let addr: SocketAddr = format!("127.0.0.1:{}", port).parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(350)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));

    let req = format!(
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        path, port
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).to_string();
    let first_line = text.lines().next().unwrap_or("");
    let status = first_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())?;
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    Some((status, body))
}

fn is_clarix_backend_healthy(port: u16) -> bool {
    match probe_http(port, "/health") {
        Some((200, body)) => body.contains("airgapGuard") || body.contains("\"status\""),
        _ => false,
    }
}

fn is_networkops_healthy(port: u16) -> bool {
    match probe_http(port, "/") {
        Some((200, body)) => body.contains("Clarix NetworkOps"),
        _ => false,
    }
}

fn is_port_in_use(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

fn find_free_port() -> Option<u16> {
    TcpListener::bind(("127.0.0.1", 0))
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

fn sidecar_binary_path(base_name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    #[cfg(target_os = "windows")]
    let candidate = dir.join(format!("{}.exe", base_name));
    #[cfg(not(target_os = "windows"))]
    let candidate = dir.join(base_name);

    if candidate.is_file() {
        return Some(candidate);
    }
    None
}

fn dev_repo_root() -> Option<PathBuf> {
    // In dev (`src-tauri/target/debug/...`), walk up to find `<repo>/backend/clarix`.
    let mut cur = std::env::current_dir().ok()?;
    for _ in 0..4 {
        if cur.join("backend").join("clarix").is_dir() {
            return Some(cur);
        }
        if !cur.pop() {
            break;
        }
    }
    None
}

fn dev_venv_python(repo: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let p = repo.join("backend").join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let p = repo.join("backend").join(".venv").join("bin").join("python");
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn read_env_file(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') || !s.contains('=') {
            continue;
        }
        if let Some((k, v)) = s.split_once('=') {
            let key = k.trim().to_string();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn spawn_backend_process(
    app: &AppHandle,
    port: u16,
    log_path: &Path,
) -> Result<Child, String> {
    let log_file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)
        .map_err(|e| format!("Failed to open backend log {}: {}", log_path.display(), e))?;
    let err_file = log_file
        .try_clone()
        .map_err(|e| format!("Failed to clone log handle: {}", e))?;

    let repo_root = dev_repo_root();
    let mut cmd = if let Some(bin) = sidecar_binary_path("clarix-backend") {
        Command::new(bin)
    } else if let Some(ref repo) = repo_root {
        let py = dev_venv_python(repo).unwrap_or_else(|| PathBuf::from("python3"));
        let mut c = Command::new(py);
        c.args(["-m", "clarix"]).current_dir(repo.join("backend"));
        c
    } else {
        return Err("Clarix backend sidecar binary not found alongside desktop executable.".into());
    };

    // Data directory: use repo/data in local source dev, app_data_dir/data when packaged
    let data_dir = if cfg!(debug_assertions) {
        if let Some(ref repo) = repo_root {
            repo.join("data")
        } else {
            app.path()
                .app_data_dir()
                .map_err(|e| e.to_string())?
                .join("data")
        }
    } else {
        app.path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("data")
    };
    let _ = fs::create_dir_all(&data_dir);

    let env_file = repo_root
        .as_ref()
        .map(|r| r.join("backend").join(".env"))
        .filter(|p| p.is_file());
    let file_env = env_file
        .as_ref()
        .map(|p| read_env_file(p))
        .unwrap_or_default();

    let has_token = std::env::var("CLARIX_API_TOKEN").is_ok()
        || std::env::var("CLARIX_OPERATOR_TOKENS").is_ok()
        || file_env.contains_key("CLARIX_API_TOKEN")
        || file_env.contains_key("CLARIX_OPERATOR_TOKENS");

    cmd.env("CLARIX_HOST", "127.0.0.1")
        .env("CLARIX_PORT", port.to_string())
        .env("CLARIX_DATA_DIR", &data_dir)
        .env(
            "CLARIX_CORS_ORIGINS",
            "http://localhost:5173,http://127.0.0.1:5173,http://localhost:4173,http://127.0.0.1:4173,tauri://localhost,http://tauri.localhost,https://tauri.localhost",
        )
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(err_file));

    if !has_token && std::env::var("CLARIX_DEMO_MODE").is_err() {
        cmd.env("CLARIX_DEMO_MODE", "1");
    }
    if std::env::var("CLARIX_DEFAULT_MODEL").is_err() && !file_env.contains_key("CLARIX_DEFAULT_MODEL") {
        cmd.env("CLARIX_DEFAULT_MODEL", "qwen3:4b");
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to start Clarix backend process: {}", e))
}

fn spawn_networkops_process(port: u16, log_path: &Path) -> Result<Child, String> {
    let log_file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)
        .map_err(|e| format!("Failed to open networkops log {}: {}", log_path.display(), e))?;
    let err_file = log_file
        .try_clone()
        .map_err(|e| format!("Failed to clone log handle: {}", e))?;

    let repo_root = dev_repo_root();
    let mut cmd = if let Some(bin) = sidecar_binary_path("clarix-networkops") {
        Command::new(bin)
    } else if let Some(ref repo) = repo_root {
        let py = dev_venv_python(repo).unwrap_or_else(|| PathBuf::from("python3"));
        let mut c = Command::new(py);
        c.args([
            "-m",
            "uvicorn",
            "networkops.main:app",
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ])
        .current_dir(repo.join("backend").join("network-service"));
        c
    } else {
        return Err("Clarix NetworkOps sidecar binary not found.".into());
    };

    cmd.env("CLARIX_NETWORK_HOST", "127.0.0.1")
        .env("CLARIX_NETWORK_PORT", port.to_string())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(err_file));

    cmd.spawn()
        .map_err(|e| format!("Failed to start Clarix NetworkOps process: {}", e))
}

fn start_backends_async(app: AppHandle, manager: &BackendManager) {
    let snapshot_arc = Arc::clone(&manager.snapshot);
    let children_arc = Arc::clone(&manager.children);

    std::thread::spawn(move || {
        let log_dir = app
            .path()
            .app_log_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("clarix-ai-logs"));
        let _ = fs::create_dir_all(&log_dir);
        let backend_log = log_dir.join("clarix-backend.log");
        let network_log = log_dir.join("clarix-networkops.log");

        // 1. Resolve ports (reuse running Clarix backend if healthy, else resolve port conflicts)
        let (backend_port, need_spawn_backend) = if is_clarix_backend_healthy(DEFAULT_BACKEND_PORT) {
            (DEFAULT_BACKEND_PORT, false)
        } else if is_port_in_use(DEFAULT_BACKEND_PORT) {
            match find_free_port() {
                Some(p) => (p, true),
                None => (DEFAULT_BACKEND_PORT, true),
            }
        } else {
            (DEFAULT_BACKEND_PORT, true)
        };

        let (network_port, need_spawn_network) = if is_networkops_healthy(DEFAULT_NETWORK_PORT) {
            (DEFAULT_NETWORK_PORT, false)
        } else if is_port_in_use(DEFAULT_NETWORK_PORT) {
            match find_free_port() {
                Some(p) => (p, true),
                None => (DEFAULT_NETWORK_PORT, true),
            }
        } else {
            (DEFAULT_NETWORK_PORT, true)
        };

        let api_url = format!("http://127.0.0.1:{}", backend_port);
        let network_url = format!("http://127.0.0.1:{}", network_port);

        {
            if let Ok(mut snap) = snapshot_arc.lock() {
                snap.ready = !need_spawn_backend;
                snap.starting = need_spawn_backend;
                snap.api_url = api_url.clone();
                snap.network_url = network_url.clone();
                snap.error = None;
            }
        }

        if need_spawn_network {
            if let Ok(child) = spawn_networkops_process(network_port, &network_log) {
                if let Ok(mut ch) = children_arc.lock() {
                    if !ch.shutting_down {
                        ch.networkops = Some(child);
                    }
                }
            }
        }

        if need_spawn_backend {
            match spawn_backend_process(&app, backend_port, &backend_log) {
                Ok(child) => {
                    if let Ok(mut ch) = children_arc.lock() {
                        if ch.shutting_down {
                            let mut c = child;
                            terminate_child(&mut c);
                            return;
                        }
                        ch.backend = Some(child);
                    }
                }
                Err(err_msg) => {
                    if let Ok(mut snap) = snapshot_arc.lock() {
                        snap.ready = false;
                        snap.starting = false;
                        snap.error = Some(err_msg.clone());
                    }
                    let _ = app.emit("clarix://backend-status", &*snapshot_arc.lock().unwrap());
                    return;
                }
            }

            // Wait until backend /health responds HTTP 200
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut startup_err: Option<String> = None;
            while Instant::now() < deadline {
                if is_clarix_backend_healthy(backend_port) {
                    break;
                }
                if let Ok(mut ch) = children_arc.lock() {
                    if ch.shutting_down {
                        return;
                    }
                    if let Some(ref mut child) = ch.backend {
                        if let Ok(Some(status)) = child.try_wait() {
                            let log_tail = fs::read_to_string(&backend_log)
                                .ok()
                                .map(|s| {
                                    s.lines()
                                        .rev()
                                        .take(8)
                                        .collect::<Vec<_>>()
                                        .into_iter()
                                        .rev()
                                        .collect::<Vec<_>>()
                                        .join(" | ")
                                })
                                .unwrap_or_default();
                            startup_err = Some(format!(
                                "Clarix backend exited early ({}). {}",
                                status, log_tail
                            ));
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(150));
            }

            if startup_err.is_none() && !is_clarix_backend_healthy(backend_port) {
                startup_err = Some(format!(
                    "Clarix backend timed out waiting for health check on {}.",
                    api_url
                ));
            }

            if let Ok(mut snap) = snapshot_arc.lock() {
                snap.starting = false;
                if let Some(err) = startup_err {
                    snap.ready = false;
                    snap.error = Some(err);
                } else {
                    snap.ready = true;
                    snap.error = None;
                }
                let _ = app.emit("clarix://backend-status", &*snap);
            }
        } else if let Ok(snap) = snapshot_arc.lock() {
            let _ = app.emit("clarix://backend-status", &*snap);
        }

        // Monitor managed backend process for unexpected shutdown while app stays open
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let mut exited_msg: Option<String> = None;
            if let Ok(mut ch) = children_arc.lock() {
                if ch.shutting_down {
                    break;
                }
                if let Some(ref mut child) = ch.backend {
                    if let Ok(Some(status)) = child.try_wait() {
                        exited_msg = Some(format!(
                            "Clarix backend process stopped unexpectedly ({}).",
                            status
                        ));
                        ch.backend = None;
                    }
                } else {
                    break;
                }
            }
            if let Some(msg) = exited_msg {
                if let Ok(mut snap) = snapshot_arc.lock() {
                    snap.ready = false;
                    snap.starting = false;
                    snap.error = Some(msg);
                    let _ = app.emit("clarix://backend-status", &*snap);
                }
                break;
            }
        }
    });
}

#[tauri::command]
fn get_backend_state(state: State<'_, BackendManager>) -> BackendStateSnapshot {
    state
        .snapshot
        .lock()
        .map(|s| s.clone())
        .unwrap_or(BackendStateSnapshot {
            ready: false,
            starting: false,
            api_url: format!("http://127.0.0.1:{}", DEFAULT_BACKEND_PORT),
            network_url: format!("http://127.0.0.1:{}", DEFAULT_NETWORK_PORT),
            error: Some("Failed to read backend state".into()),
        })
}

#[tauri::command]
fn retry_backend_start(app: AppHandle, state: State<'_, BackendManager>) -> BackendStateSnapshot {
    {
        if let Ok(mut ch) = state.children.lock() {
            ch.shutting_down = false;
        }
    }
    start_backends_async(app, &state);
    get_backend_state(state)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let manager = BackendManager::new();

    let app = tauri::Builder::default()
        .manage(manager)
        .setup(|app| {
            // Native desktop menu (preserves standard Edit shortcuts Cmd+C/V/X/A on macOS + Window controls)
            let app_submenu = SubmenuBuilder::new(app, "Clarix AI")
                .about(None)
                .separator()
                .services()
                .separator()
                .hide()
                .hide_others()
                .show_all()
                .separator()
                .quit()
                .build()?;

            let edit_submenu = SubmenuBuilder::new(app, "Edit")
                .undo()
                .redo()
                .separator()
                .cut()
                .copy()
                .paste()
                .select_all()
                .build()?;

            let window_submenu = SubmenuBuilder::new(app, "Window")
                .minimize()
                .item(&PredefinedMenuItem::maximize(app, Some("Zoom"))?)
                .separator()
                .close_window()
                .build()?;

            let menu = MenuBuilder::new(app)
                .items(&[&app_submenu, &edit_submenu, &window_submenu])
                .build()?;
            app.set_menu(menu)?;

            let handle = app.handle().clone();
            let state: State<'_, BackendManager> = app.state();
            start_backends_async(handle, &state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_backend_state,
            retry_backend_start
        ])
        .build(tauri::generate_context!())
        .expect("error while building Clarix AI desktop application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state: State<'_, BackendManager> = app_handle.state();
            state.shutdown();
        }
    });
}
