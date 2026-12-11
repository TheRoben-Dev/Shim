//! Self-update from GitHub Releases.
//!
//! Every push to main publishes a release `v0.1.N` with:
//!   - `shim-<v>-linux-x86_64.tar.gz`: the plain binary (uses the system WebKitGTK)
//!   - `Shim_<v>_amd64.AppImage`
//!   - `Shim-<v>-macos-<arch>.app.tar.gz`
//!
//! The app asks the GitHub API for the latest release, downloads the asset
//! for how it was installed, and swaps it in place: the AppImage file, the
//! plain binary, or the macOS .app bundle. Downloads are HTTPS from GitHub
//! and checked against the size and SHA-256 the API reports. There is no
//! signing key (Tauri's own updater requires one); that can come later.
//!
//! Installs the updater can't own (a package manager's /usr, a source build
//! under target/) report `NotSupported` and are left alone.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

pub const REPO: &str = "TheRoben-Dev/Shim";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    AppImage,
    Binary,
    MacApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub kind: InstallKind,
    /// The file or bundle that gets replaced.
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateStatus {
    NotSupported { reason: String },
    UpToDate { current: String },
    Available { current: String, version: String, notes: Option<String>, size: u64 },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InstallResult {
    /// Swapped in place; the new version runs after a restart.
    Installed {
        version: String,
    },
    UpToDate,
}

#[derive(Debug, Clone)]
struct Asset {
    url: String,
    size: u64,
    sha256: Option<String>,
}

#[derive(Debug, Clone)]
struct Release {
    version: String,
    notes: Option<String>,
    asset: Asset,
}

/// The newest release found by the last check, and the version already
/// installed in this session (so it isn't downloaded twice).
#[derive(Default)]
pub struct Updater {
    found: Mutex<Option<Release>>,
    installed: Mutex<Option<String>>,
}

/// "v0.1.12" / "0.1.12" → (0, 1, 12). Pre-release suffixes are ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// Which asset name fits this install.
pub fn asset_matches(kind: InstallKind, arch: &str, name: &str) -> bool {
    match kind {
        InstallKind::AppImage => name.ends_with(".AppImage") && (arch != "x86_64" || name.contains("amd64")),
        InstallKind::Binary => name.ends_with(&format!("-linux-{arch}.tar.gz")),
        InstallKind::MacApp => name.ends_with(&format!("-macos-{arch}.app.tar.gz")),
    }
}

/// How this copy of Shim was installed, from where it runs.
pub fn detect(exe: &Path, appimage: Option<&Path>) -> Result<Install, String> {
    if let Some(p) = appimage {
        return Ok(Install { kind: InstallKind::AppImage, path: p.to_path_buf() });
    }
    let s = exe.to_string_lossy();
    if cfg!(target_os = "macos") {
        // …/Shim.app/Contents/MacOS/shim
        let app = exe.parent().and_then(Path::parent).and_then(Path::parent);
        return match app {
            Some(a) if a.extension().is_some_and(|e| e == "app") => {
                if a.starts_with("/Volumes") {
                    Err("Shim is running from the disk image. Drag it to Applications first.".into())
                } else {
                    Ok(Install { kind: InstallKind::MacApp, path: a.to_path_buf() })
                }
            }
            _ => Err("This build isn't an app bundle.".into()),
        };
    }
    if s.contains("/target/debug/") || s.contains("/target/release/") {
        return Err("Source builds update with git pull and a rebuild.".into());
    }
    if s.starts_with("/usr/") || s.starts_with("/opt/") {
        return Err("Installed by the system's package manager, which updates it.".into());
    }
    Ok(Install { kind: InstallKind::Binary, path: exe.to_path_buf() })
}

fn current_install() -> Result<Install, String> {
    if cfg!(target_os = "windows") {
        return Err("Windows builds don't update themselves yet.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    detect(&exe, appimage.as_deref())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(concat!("Shim/", env!("CARGO_PKG_VERSION"), " (self-update)"))
        // The system's trust store, so networks with their own CA (and proxies) work.
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn latest_release(kind: InstallKind) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut resp = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("couldn't reach GitHub: {e}"))?;
    let v: serde_json::Value =
        resp.body_mut().read_json().map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let version = v["tag_name"].as_str().ok_or("the latest release has no tag")?.trim_start_matches('v').to_string();
    let arch = std::env::consts::ARCH;
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str().is_some_and(|n| asset_matches(kind, arch, n)))
        .ok_or_else(|| format!("release {version} has no build for this system yet"))?;
    Ok(Release {
        version,
        notes: v["body"].as_str().map(String::from).filter(|s| !s.trim().is_empty()),
        asset: Asset {
            url: asset["browser_download_url"].as_str().ok_or("asset without a URL")?.to_string(),
            size: asset["size"].as_u64().unwrap_or(0),
            // GitHub reports "sha256:<hex>" for release assets.
            sha256: asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
        },
    })
}

fn download(asset: &Asset, to: &Path) -> Result<(), String> {
    let mut resp = agent().get(&asset.url).call().map_err(|e| format!("download failed: {e}"))?;
    let mut reader = resp.body_mut().with_config().limit(2_000_000_000).reader();
    let mut file = std::fs::File::create(to).map_err(|e| format!("couldn't write {}: {e}", to.display()))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        total += n as u64;
    }
    file.sync_all().map_err(|e| e.to_string())?;
    if asset.size != 0 && total != asset.size {
        return Err(format!("download incomplete ({total} of {} bytes)", asset.size));
    }
    if let Some(want) = &asset.sha256 {
        let got = hex(&hash.finalize());
        if &got != want {
            return Err("download doesn't match its checksum".into());
        }
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}
#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Unpacks a .tar.gz into `dir`.
fn untar(archive: &Path, dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
    t.set_preserve_permissions(true);
    t.unpack(dir).map_err(|e| format!("couldn't unpack the update: {e}"))
}

/// Finds a file or directory by name anywhere under `dir` (first match).
fn find(dir: &Path, pred: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if pred(&p) {
            return Some(p);
        }
        if p.is_dir() && !p.extension().is_some_and(|x| x == "app") {
            if let Some(found) = find(&p, pred) {
                return Some(found);
            }
        }
    }
    None
}

/// Downloads and swaps in the release. Staging happens next to the target so
/// the final rename stays on one filesystem (atomic on Linux).
fn install(inst: &Install, rel: &Release) -> Result<(), String> {
    let parent = inst.path.parent().ok_or("no folder to update in")?;
    let stage = parent.join(format!(".shim-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage)
        .map_err(|e| format!("can't write to {} ({e}); move Shim somewhere you own", parent.display()))?;
    let result = (|| {
        let file = stage.join("download");
        download(&rel.asset, &file)?;
        match inst.kind {
            InstallKind::AppImage => {
                make_executable(&file)?;
                std::fs::rename(&file, &inst.path).map_err(|e| e.to_string())
            }
            InstallKind::Binary => {
                untar(&file, &stage)?;
                let bin = find(&stage, &|p| p.file_name().is_some_and(|n| n == "shim") && p.is_file())
                    .ok_or("the update has no shim binary")?;
                make_executable(&bin)?;
                // Keep the helper script next to the binary current too.
                if let Some(script) = find(&stage, &|p| p.file_name().is_some_and(|n| n == "perf-test.sh")) {
                    let _ = std::fs::copy(script, parent.join("perf-test.sh"));
                }
                std::fs::rename(&bin, &inst.path).map_err(|e| e.to_string())
            }
            InstallKind::MacApp => {
                untar(&file, &stage)?;
                let app = find(&stage, &|p| p.extension().is_some_and(|x| x == "app") && p.is_dir())
                    .ok_or("the update has no app bundle")?;
                let old = stage.join("previous.app");
                std::fs::rename(&inst.path, &old).map_err(|e| e.to_string())?;
                if let Err(e) = std::fs::rename(&app, &inst.path) {
                    let _ = std::fs::rename(&old, &inst.path);
                    return Err(e.to_string());
                }
                Ok(())
            }
        }
    })();
    let _ = std::fs::remove_dir_all(&stage);
    result
}

fn current_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateStatus, String> {
    let current = current_version(&app);
    let inst = match current_install() {
        Ok(i) => i,
        Err(reason) => return Ok(UpdateStatus::NotSupported { reason }),
    };
    let rel =
        tauri::async_runtime::spawn_blocking(move || latest_release(inst.kind)).await.map_err(|e| e.to_string())??;
    let state = app.state::<Updater>();
    let already = state.installed.lock().unwrap().clone();
    let current_or_installed = already.unwrap_or(current.clone());
    if !newer(&rel.version, &current_or_installed) {
        return Ok(UpdateStatus::UpToDate { current: current_or_installed });
    }
    let status = UpdateStatus::Available {
        current,
        version: rel.version.clone(),
        notes: rel.notes.clone(),
        size: rel.asset.size,
    };
    *state.found.lock().unwrap() = Some(rel);
    Ok(status)
}

#[tauri::command]
pub async fn update_install(app: AppHandle, state: State<'_, Updater>) -> Result<InstallResult, String> {
    let Some(rel) = state.found.lock().unwrap().clone() else { return Ok(InstallResult::UpToDate) };
    let inst = current_install()?;
    let version = rel.version.clone();
    tauri::async_runtime::spawn_blocking(move || install(&inst, &rel)).await.map_err(|e| e.to_string())??;
    *app.state::<Updater>().installed.lock().unwrap() = Some(version.clone());
    Ok(InstallResult::Installed { version })
}

/// Starts the (now replaced) install and quits this process. Done by hand
/// rather than `AppHandle::restart`, which would re-run the old file
/// (a deleted inode, or the old AppImage's mount).
#[tauri::command]
pub fn update_restart(app: AppHandle) -> Result<(), String> {
    let inst = current_install()?;
    let spawned = match inst.kind {
        InstallKind::MacApp => std::process::Command::new("open").arg("-n").arg(&inst.path).spawn(),
        _ => std::process::Command::new(&inst.path).spawn(),
    };
    spawned.map_err(|e| format!("couldn't start the new version: {e}"))?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(newer("v0.1.10", "0.1.9"));
        assert!(!newer("0.1.9", "0.1.9"));
        assert!(!newer("0.1.2", "0.2.0"));
        assert!(newer("1.0.0", "0.99.99"));
        assert_eq!(parse_version("v0.1.7-dev"), Some((0, 1, 7)));
        assert_eq!(parse_version("nope"), None);
        assert!(!newer("garbage", "0.1.0"));
    }

    #[test]
    fn picks_the_asset_for_the_install() {
        let names = [
            "shim-0.1.5-linux-x86_64.tar.gz",
            "Shim_0.1.5_amd64.AppImage",
            "Shim-0.1.5-macos-aarch64.app.tar.gz",
            "Shim_0.1.5_aarch64.dmg",
        ];
        let pick = |k, arch| names.iter().find(|n| asset_matches(k, arch, n)).copied();
        assert_eq!(pick(InstallKind::Binary, "x86_64"), Some(names[0]));
        assert_eq!(pick(InstallKind::AppImage, "x86_64"), Some(names[1]));
        assert_eq!(pick(InstallKind::MacApp, "aarch64"), Some(names[2]));
        assert_eq!(pick(InstallKind::MacApp, "x86_64"), None);
    }

    #[test]
    fn knows_what_it_may_replace() {
        let d = |p: &str, a: Option<&str>| detect(Path::new(p), a.map(Path::new));
        if cfg!(target_os = "macos") {
            return;
        }
        assert_eq!(d("/home/r/.local/share/shim/shim", None).unwrap().kind, InstallKind::Binary);
        assert_eq!(d("/tmp/.mount_x/usr/bin/shim", Some("/home/r/Shim.AppImage")).unwrap().kind, InstallKind::AppImage);
        assert!(d("/usr/bin/shim", None).is_err());
        assert!(d("/home/r/Shim/target/release/shim", None).is_err());
    }

    #[test]
    fn unpacks_and_finds_the_binary() {
        let dir = std::env::temp_dir().join(format!("shim-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/shim-0.1.5-linux-x86_64")).unwrap();
        std::fs::write(dir.join("src/shim-0.1.5-linux-x86_64/shim"), b"#!/bin/sh\n").unwrap();
        let archive = dir.join("a.tar.gz");
        let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        b.append_dir_all("shim-0.1.5-linux-x86_64", dir.join("src/shim-0.1.5-linux-x86_64")).unwrap();
        b.into_inner().unwrap().finish().unwrap();
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        untar(&archive, &out).unwrap();
        let found = find(&out, &|p| p.file_name().is_some_and(|n| n == "shim") && p.is_file()).unwrap();
        assert!(found.ends_with("shim-0.1.5-linux-x86_64/shim"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
