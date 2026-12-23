//! Commands for the document and the app itself. Geometry goes back as raw
//! bytes (`tauri::ipc::Response`), never JSON.

use serde::{Deserialize, Serialize};
use shim_core::{DocState, Edit, Session};
use tauri::ipc::Response;
use tauri::State;

use crate::platform::{render_info, RenderInfo};
use crate::AppState;

type CmdResult<T> = Result<T, String>;

/// Facts about this machine for Settings and the performance report.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub os: String,
    pub arch: String,
    /// "Arch Linux", "macOS 15.2" … best effort.
    pub os_name: Option<String>,
    pub kernel: Option<String>,
    pub desktop: Option<String>,
    pub session_type: Option<String>,
    /// The system WebKitGTK package and version (Linux) or the WebView2 version (Windows), best effort.
    pub webkit: Option<String>,
    pub nvidia_driver: Option<String>,
    /// GPUs the kernel drives (Linux sysfs): "AMD 0x744c (amdgpu)", or the display
    /// adapters Windows lists. WebKit
    /// masks the WebGL renderer string, so this is how the report names the GPU.
    pub gpus: Vec<String>,
    /// The OpenGL renderer from `glxinfo -B`, when mesa-utils is installed.
    pub gl_renderer: Option<String>,
    /// Running from an AppImage, which bundles its own WebKitGTK.
    pub appimage: bool,
    pub data_dir: Option<String>,
    pub render: RenderInfo,
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn os_release_name() -> Option<String> {
    let s = std::fs::read_to_string("/etc/os-release").ok()?;
    s.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string())
}

fn webkit_version() -> Option<String> {
    if cfg!(windows) {
        return tauri::webview_version().ok();
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    run("pacman", &["-Q", "webkit2gtk-4.1"])
        .or_else(|| {
            run("dpkg-query", &["-W", "-f=${Version}", "libwebkit2gtk-4.1-0"])
                .map(|v| format!("libwebkit2gtk-4.1-0 {v}"))
        })
        .or_else(|| run("rpm", &["-q", "webkit2gtk4.1"]))
}

fn drm_gpus() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let mut out: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            // card0, card1 … (connectors are card0-DP-1 and so on).
            if !name.starts_with("card") || name.contains('-') {
                return None;
            }
            let dev = e.path().join("device");
            let read = |f: &str| std::fs::read_to_string(dev.join(f)).ok().map(|s| s.trim().to_string());
            let vendor = match read("vendor").as_deref() {
                Some("0x1002") => "AMD".to_string(),
                Some("0x10de") => "NVIDIA".to_string(),
                Some("0x8086") => "Intel".to_string(),
                Some(v) => v.to_string(),
                None => "unknown".to_string(),
            };
            let driver = std::fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "no driver".into());
            let primary = read("boot_vga").as_deref() == Some("1");
            Some(format!(
                "{vendor} {} ({driver}){}",
                read("device").unwrap_or_default(),
                if primary { ", primary" } else { "" }
            ))
        })
        .collect();
    out.sort();
    out
}

fn glx_renderer() -> Option<String> {
    let out = run("glxinfo", &["-B"])?;
    out.lines().find_map(|l| l.trim().strip_prefix("OpenGL renderer string:")).map(|s| s.trim().to_string())
}

/// "Windows 11 Pro 24H2" and the build number. The registry still says
/// "Windows 10" on 11, so the build number decides (22000 is the first 11).
#[cfg(windows)]
fn windows_version() -> Option<(String, String)> {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let text = |n: &str| k.get_value::<String, _>(n).ok();
    let build = text("CurrentBuildNumber")?;
    let mut name = text("ProductName")?;
    if build.parse::<u32>().is_ok_and(|b| b >= 22_000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    if let Some(v) = text("DisplayVersion") {
        name = format!("{name} {v}");
    }
    let build = match k.get_value::<u32, _>("UBR") {
        Ok(ubr) => format!("{build}.{ubr}"),
        Err(_) => build,
    };
    Some((name, build))
}

/// Display adapters with their driver versions, from the display device class.
#[cfg(windows)]
fn windows_gpus() -> Vec<String> {
    let Ok(class) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}")
    else {
        return Vec::new();
    };
    let mut out: Vec<String> = class
        .enum_keys()
        .flatten()
        .filter(|k| k.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|k| {
            let k = class.open_subkey(k).ok()?;
            let name: String = k.get_value("DriverDesc").ok()?;
            Some(match k.get_value::<String, _>("DriverVersion") {
                Ok(v) => format!("{name} (driver {v})"),
                Err(_) => name,
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(not(windows))]
fn windows_version() -> Option<(String, String)> {
    None
}

#[cfg(not(windows))]
fn windows_gpus() -> Vec<String> {
    Vec::new()
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let windows = windows_version();
    let os_name = if let Some((name, _)) = &windows {
        Some(name.clone())
    } else if cfg!(target_os = "macos") {
        run("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}"))
    } else {
        os_release_name()
    };
    let desktop = env("XDG_CURRENT_DESKTOP").map(|d| match env("KDE_SESSION_VERSION") {
        Some(v) if d.contains("KDE") => format!("{d} {v}"),
        _ => d,
    });
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        os_name,
        kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string())
            .or(windows.map(|(_, build)| build)),
        desktop,
        session_type: env("XDG_SESSION_TYPE"),
        webkit: webkit_version(),
        nvidia_driver: std::fs::read_to_string("/proc/driver/nvidia/version")
            .ok()
            .and_then(|s| s.lines().next().map(|l| l.trim().to_string())),
        gpus: if cfg!(target_os = "linux") { drm_gpus() } else { windows_gpus() },
        gl_renderer: if cfg!(target_os = "linux") { glx_renderer() } else { None },
        appimage: std::env::var_os("APPIMAGE").is_some(),
        data_dir: crate::data_dir().map(|d| d.display().to_string()),
        render: render_info(),
    }
}

#[tauri::command]
pub fn app_exit(app: tauri::AppHandle, code: i32) {
    app.exit(code);
}

pub(crate) fn session<'a>(state: &'a State<'_, AppState>) -> std::sync::MutexGuard<'a, Session> {
    // A panic while holding the lock can't leave a half-applied edit
    // (Session::apply rolls back), so a poisoned lock is still consistent.
    state.session.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub fn doc_state(state: State<'_, AppState>) -> DocState {
    session(&state).state()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyArgs {
    pub label: String,
    pub edits: Vec<Edit>,
    /// Edits with the same key fold into one undo step until `doc_seal`.
    #[serde(default)]
    pub merge_key: Option<String>,
}

#[tauri::command]
pub fn doc_apply(state: State<'_, AppState>, args: ApplyArgs) -> CmdResult<DocState> {
    let mut s = session(&state);
    s.apply(&args.label, args.edits, args.merge_key.as_deref()).map_err(|e| e.to_string())?;
    Ok(s.state())
}

#[tauri::command]
pub fn doc_seal(state: State<'_, AppState>) {
    session(&state).seal();
}

#[tauri::command]
pub fn doc_undo(state: State<'_, AppState>) -> DocState {
    let mut s = session(&state);
    s.undo();
    s.state()
}

#[tauri::command]
pub fn doc_redo(state: State<'_, AppState>) -> DocState {
    let mut s = session(&state);
    s.redo();
    s.state()
}

#[tauri::command]
pub fn doc_new(state: State<'_, AppState>, mode: Option<shim_core::Mode>) -> DocState {
    let mut s = session(&state);
    let mut doc = shim_core::Document::default();
    if let Some(m) = mode {
        doc.mode = m;
    }
    *s = Session::new(doc);
    *state.path.lock().unwrap_or_else(|e| e.into_inner()) = None;
    s.state()
}

/// The evaluated part, in the `SHM2` layout (see `shim_core::mesh::encode`):
/// bodies first (flags 0, id = body index), then cut/intersect tools
/// (flags 1, id = feature).
#[tauri::command]
pub async fn doc_mesh(state: State<'_, AppState>) -> Result<Response, String> {
    let doc = session(&state).doc.clone();
    // Booleans can take a moment on big parts: keep them off the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        use shim_core::mesh::{encode, Part};
        let ev = shim_core::eval::evaluate(&doc);
        let mut parts: Vec<Part> = ev
            .bodies
            .iter()
            .enumerate()
            .map(|(i, b)| Part { id: i as u32, flags: 0, mesh: &b.mesh, features: &b.features })
            .collect();
        parts.extend(ev.tools.iter().map(|(id, m)| Part { id: *id, flags: 1, mesh: m, features: &[] }));
        Response::new(encode(&parts))
    })
    .await
    .map_err(|e| e.to_string())
}

/// Print checks for the current part.
#[tauri::command]
pub async fn doc_checks(state: State<'_, AppState>) -> Result<Vec<shim_core::checks::Check>, String> {
    let doc = session(&state).doc.clone();
    tauri::async_runtime::spawn_blocking(move || shim_core::checks::run(&doc)).await.map_err(|e| e.to_string())
}

/// The flat face under a clicked triangle of a body, for push/pull.
#[tauri::command]
pub async fn doc_face_at(
    state: State<'_, AppState>,
    body: usize,
    tri: usize,
) -> Result<Option<shim_core::eval::Face>, String> {
    let doc = session(&state).doc.clone();
    tauri::async_runtime::spawn_blocking(move || shim_core::eval::face_at(&doc, body, tri))
        .await
        .map_err(|e| e.to_string())
}

/// Where a feature sits (min, max corners, mm), for place/center on plate.
#[tauri::command]
pub fn doc_feature_bounds(state: State<'_, AppState>, id: u32) -> Option<[[f64; 3]; 2]> {
    let doc = session(&state).doc.clone();
    shim_core::eval::feature_bounds(&doc, id).map(|(lo, hi)| [lo, hi])
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReshapeArgs {
    pub label: String,
    pub id: u32,
    pub op: shim_core::ShapeOp,
    /// Calls with the same key are one drag, each measured from where it began.
    #[serde(default)]
    pub merge_key: Option<String>,
}

/// A direct edit of a feature's faces, edges or corners.
#[tauri::command]
pub fn doc_reshape(state: State<'_, AppState>, args: ReshapeArgs) -> CmdResult<DocState> {
    let mut s = session(&state);
    s.reshape(&args.label, args.id, &args.op, args.merge_key.as_deref()).map_err(|e| e.to_string())?;
    Ok(s.state())
}

/// Bakes the whole part into editable shapes.
#[tauri::command]
pub fn doc_merge(state: State<'_, AppState>) -> CmdResult<DocState> {
    let mut s = session(&state);
    s.merge_all().map_err(|e| e.to_string())?;
    Ok(s.state())
}

/// Corners, edges and faces of every visible feature, for the viewport's edit mode.
#[tauri::command]
pub async fn doc_topology(state: State<'_, AppState>) -> CmdResult<Vec<shim_core::reshape::Topology>> {
    let doc = session(&state).doc.clone();
    tauri::async_runtime::spawn_blocking(move || {
        doc.features.iter().filter(|f| !f.suppressed).filter_map(shim_core::reshape::topology).collect()
    })
    .await
    .map_err(|e| e.to_string())
}
