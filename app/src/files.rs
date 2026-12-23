//! Open, save, export and send-to-slicer. Paths come from the UI's native file dialogs.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use shim_core::{eval::evaluate, io, DocState, Session};
use tauri::State;

use crate::AppState;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Writes next to the target, then renames, so a crash never leaves half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("shim-tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(err)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub state: DocState,
    pub path: String,
}

/// Saves the document as a Shim 3MF (mesh plus feature list) and names it after the file.
#[tauri::command]
pub async fn doc_save(state: State<'_, AppState>, path: String) -> Result<Opened, String> {
    let path = PathBuf::from(path);
    let mut doc = crate::commands::session(&state).doc.clone();
    doc.name = stem(&path);
    let p = path.clone();
    let name = doc.name.clone();
    let saved = doc.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = io::threemf(&evaluate(&saved), &name, Some(&saved)).map_err(err)?;
        write_atomic(&p, &bytes)
    })
    .await
    .map_err(err)??;
    let mut s = crate::commands::session(&state);
    if s.doc.name != doc.name {
        // The name follows the file; not an undoable edit.
        s.doc.name = doc.name;
    }
    s.mark_saved();
    *state.path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
    Ok(Opened { state: s.state(), path: path.display().to_string() })
}

#[tauri::command]
pub fn doc_open(state: State<'_, AppState>, path: String) -> Result<Opened, String> {
    let path = PathBuf::from(path);
    let bytes = std::fs::read(&path).map_err(err)?;
    let mut doc = io::open_3mf(&bytes).map_err(err)?;
    doc.name = stem(&path);
    let mut s = crate::commands::session(&state);
    *s = Session::new(doc);
    *state.path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
    Ok(Opened { state: s.state(), path: path.display().to_string() })
}

/// Adds an STL or 3MF mesh to the document as a feature, mid-plate.
#[tauri::command]
pub async fn doc_import(state: State<'_, AppState>, path: String) -> Result<DocState, String> {
    let path = PathBuf::from(path);
    let name = stem(&path);
    let file = path.file_name().and_then(|s| s.to_str()).unwrap_or("mesh").to_string();
    let p = path.clone();
    let kind = tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&p).map_err(err)?;
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let mesh = match ext.as_str() {
            "stl" => io::read_stl(&bytes),
            "3mf" => io::read_3mf_mesh(&bytes),
            _ => return Err("Shim imports .stl and .3mf files".to_string()),
        }
        .map_err(err)?;
        mesh.into_feature(&file).map_err(err)
    })
    .await
    .map_err(err)??;
    let mut s = crate::commands::session(&state);
    let edit = shim_core::Edit::Add {
        kind,
        name: Some(name.clone()),
        op: shim_core::Op::Join,
        transform: shim_core::Transform { position: [90.0, 90.0, 0.0], ..Default::default() },
        index: None,
    };
    s.apply(&format!("Import {name}"), vec![edit], None).map_err(err)?;
    Ok(s.state())
}

/// App state at launch, with the file from the command line loaded if there is one.
pub fn start_state(open: Option<&str>, perf: Option<crate::perf::PerfConfig>) -> AppState {
    let mut session = Session::default();
    let mut path = None;
    let mut opened = false;
    if let Some(p) = open.map(PathBuf::from) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let loaded = std::fs::read(&p).map_err(err).and_then(|bytes| match ext.as_str() {
            "3mf" => match io::open_3mf(&bytes) {
                Ok(doc) => Ok((doc, true)),
                // A plain 3MF: bring its mesh in.
                Err(_) => io::read_3mf_mesh(&bytes).and_then(|m| mesh_doc(m, &p)).map(|d| (d, false)).map_err(err),
            },
            "stl" => io::read_stl(&bytes).and_then(|m| mesh_doc(m, &p)).map(|d| (d, false)).map_err(err),
            _ => Err("Shim opens .3mf and .stl files".into()),
        });
        match loaded {
            Ok((mut doc, is_shim)) => {
                doc.name = stem(&p);
                session = Session::new(doc);
                if is_shim {
                    path = Some(p);
                }
                opened = true;
            }
            Err(e) => eprintln!("shim: couldn't open {}: {e}", p.display()),
        }
    }
    AppState {
        session: std::sync::Mutex::new(session),
        path: std::sync::Mutex::new(path),
        opened_at_start: opened,
        perf,
    }
}

fn mesh_doc(m: io::Imported, p: &Path) -> shim_core::Result<shim_core::Document> {
    let file = p.file_name().and_then(|s| s.to_str()).unwrap_or("mesh");
    let mut doc = shim_core::Document::default();
    doc.apply(shim_core::Edit::Add {
        kind: m.into_feature(file)?,
        name: Some(stem(p)),
        op: shim_core::Op::Join,
        transform: shim_core::Transform { position: [90.0, 90.0, 0.0], ..Default::default() },
        index: None,
    })?;
    Ok(doc)
}

#[tauri::command]
pub fn opened_at_start(state: State<'_, AppState>) -> bool {
    state.opened_at_start
}

/// The file the document was last opened from or saved to.
#[tauri::command]
pub fn doc_path(state: State<'_, AppState>) -> Option<String> {
    state.path.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.display().to_string())
}

/// Mesh only: "stl" or "3mf" (a 3MF without the feature list).
#[tauri::command]
pub async fn doc_export(state: State<'_, AppState>, path: String, format: String) -> Result<(), String> {
    let doc = crate::commands::session(&state).doc.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ev = evaluate(&doc);
        if ev.bodies.is_empty() {
            return Err("nothing to export: the part is empty".to_string());
        }
        let bytes = match format.as_str() {
            "stl" => io::stl(&ev),
            "3mf" => io::threemf(&ev, &doc.name, None).map_err(err)?,
            other => return Err(format!("unknown format {other}")),
        };
        write_atomic(Path::new(&path), &bytes)
    })
    .await
    .map_err(err)?
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Slicer {
    Bambu,
    Orca,
}

/// How to start a slicer with a file: a program plus the arguments before the file.
fn launchers(slicer: Slicer) -> Vec<(String, Vec<String>)> {
    let v = |p: &str, a: &[&str]| (p.to_string(), a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    if cfg!(target_os = "macos") {
        let app = match slicer {
            Slicer::Bambu => "BambuStudio",
            Slicer::Orca => "OrcaSlicer",
        };
        return vec![v("open", &["-a", app])];
    }
    match slicer {
        Slicer::Bambu => {
            vec![v("bambu-studio", &[]), v("BambuStudio", &[]), v("flatpak", &["run", "com.bambulab.BambuStudio"])]
        }
        Slicer::Orca => {
            vec![v("orca-slicer", &[]), v("OrcaSlicer", &[]), v("flatpak", &["run", "io.github.softfever.OrcaSlicer"])]
        }
    }
}

fn on_path(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(program).is_file()))
}

fn flatpak_has(app: &str) -> bool {
    on_path("flatpak")
        && Command::new("flatpak").args(["info", app]).output().map(|o| o.status.success()).unwrap_or(false)
}

fn macos_has(app: &str) -> bool {
    ["/Applications", &format!("{}/Applications", std::env::var("HOME").unwrap_or_default())]
        .iter()
        .any(|d| Path::new(d).join(format!("{app}.app")).exists())
}

/// Install folder and program of a slicer on Windows, relative to Program Files.
fn windows_program(slicer: Slicer) -> (&'static str, &'static str) {
    match slicer {
        Slicer::Bambu => ("Bambu Studio", "bambu-studio.exe"),
        Slicer::Orca => ("OrcaSlicer", "orca-slicer.exe"),
    }
}

/// The slicer's program in one of `roots` (Program Files and the like).
fn in_roots(slicer: Slicer, roots: &[PathBuf]) -> Option<PathBuf> {
    let (folder, exe) = windows_program(slicer);
    roots.iter().map(|r| r.join(folder).join(exe)).find(|p| p.is_file())
}

/// Program Files first, then the installed-apps list for copies put elsewhere.
#[cfg(windows)]
fn windows_slicer(slicer: Slicer) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|k| std::env::var_os(k).map(PathBuf::from))
        .collect();
    roots.extend(std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs")));
    in_roots(slicer, &roots).or_else(|| registered_slicer(slicer))
}

/// Looks a slicer up in the registry's uninstall entries.
#[cfg(windows)]
fn registered_slicer(slicer: Slicer) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    let (name, exe) = windows_program(slicer);
    for (hive, view) in [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, KEY_WOW64_64KEY),
    ] {
        let Ok(list) = winreg::RegKey::predef(hive)
            .open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | view)
        else {
            continue;
        };
        for app in list.enum_keys().flatten().filter_map(|k| list.open_subkey(k).ok()) {
            let text = |k: &str| app.get_value::<String, _>(k).ok().map(|v| v.trim().trim_matches('"').to_string());
            if !text("DisplayName").is_some_and(|n| n.starts_with(name)) {
                continue;
            }
            let folder = text("InstallLocation").filter(|s| !s.is_empty()).map(PathBuf::from);
            let beside = text("UninstallString").and_then(|u| Path::new(&u).parent().map(Path::to_path_buf));
            if let Some(p) = [folder, beside].into_iter().flatten().map(|d| d.join(exe)).find(|p| p.is_file()) {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn windows_slicer(slicer: Slicer) -> Option<PathBuf> {
    in_roots(slicer, &[])
}

/// The first way to start `slicer` that exists here.
fn find(slicer: Slicer) -> Option<(String, Vec<String>)> {
    if cfg!(windows) {
        return windows_slicer(slicer).map(|p| (p.display().to_string(), Vec::new()));
    }
    launchers(slicer).into_iter().find(|(prog, args)| match prog.as_str() {
        "open" => macos_has(&args[1]),
        "flatpak" => flatpak_has(&args[1]),
        p => on_path(p),
    })
}

/// Which slicers can be started.
#[tauri::command]
pub async fn slicers() -> Vec<Slicer> {
    tauri::async_runtime::spawn_blocking(|| {
        [Slicer::Bambu, Slicer::Orca].into_iter().filter(|s| find(*s).is_some()).collect()
    })
    .await
    .unwrap_or_default()
}

/// Writes the part to the data folder as 3MF and opens it in the slicer.
#[tauri::command]
pub async fn send_to_slicer(state: State<'_, AppState>, slicer: Slicer) -> Result<String, String> {
    let doc = crate::commands::session(&state).doc.clone();
    let dir = crate::data_dir().unwrap_or_else(std::env::temp_dir).join("send");
    tauri::async_runtime::spawn_blocking(move || {
        let ev = evaluate(&doc);
        if ev.bodies.is_empty() {
            return Err("nothing to send: the part is empty".to_string());
        }
        let (prog, mut args) = find(slicer).ok_or_else(|| {
            let (name, looked) = match slicer {
                Slicer::Bambu => ("Bambu Studio", "bambu-studio and the Flatpak"),
                Slicer::Orca => ("OrcaSlicer", "orca-slicer and the Flatpak"),
            };
            let looked = if cfg!(windows) { "it in Program Files and the installed apps" } else { looked };
            format!("{name} isn't installed (looked for {looked})")
        })?;
        std::fs::create_dir_all(&dir).map_err(err)?;
        let safe: String =
            doc.name.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect();
        let file = dir.join(format!("{}.3mf", if safe.trim().is_empty() { "Shim part" } else { safe.trim() }));
        write_atomic(&file, &io::threemf(&ev, &doc.name, Some(&doc)).map_err(err)?)?;
        args.push(file.display().to_string());
        Command::new(&prog).args(&args).spawn().map_err(|e| format!("couldn't start {prog}: {e}"))?;
        Ok(file.display().to_string())
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("shim-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_a_slicer_under_program_files() {
        let root = temp("slicer");
        let exe = root.join("Bambu Studio").join("bambu-studio.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"").unwrap();
        let roots = [root.join("missing"), root.clone()];
        assert_eq!(in_roots(Slicer::Bambu, &roots), Some(exe));
        assert_eq!(in_roots(Slicer::Orca, &roots), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn finds_a_slicer_installed_elsewhere_from_the_registry() {
        let dir = temp("slicer reg");
        let exe = dir.join("orca-slicer.exe");
        std::fs::write(&exe, b"").unwrap();
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ShimTestOrca";
        let (k, _) = hkcu.create_subkey(key).unwrap();
        k.set_value("DisplayName", &"OrcaSlicer").unwrap();
        k.set_value("UninstallString", &format!("\"{}\"", dir.join("Uninstall.exe").display())).unwrap();
        let found = registered_slicer(Slicer::Orca);
        hkcu.delete_subkey_all(key).unwrap();
        assert_eq!(found, Some(exe));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_replaces_an_existing_file() {
        let dir = temp("save");
        let file = dir.join("part one.3mf");
        write_atomic(&file, b"old").unwrap();
        write_atomic(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp file left behind");
        let _ = std::fs::remove_dir_all(dir);
    }
}
