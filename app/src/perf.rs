//! The viewport performance test (the week-1 risk check): a test part with a
//! fixed triangle count goes over IPC as raw bytes and the UI times frames
//! with it on screen. The UI writes the report back through
//! `perf_report_save`; with `--perf-test` the app runs it on start, prints
//! the report and quits, so a script can try each render mode in turn.

use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::State;

use crate::AppState;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfConfig {
    pub triangles: usize,
    pub seconds: u32,
    pub out_dir: Option<String>,
}

impl Default for PerfConfig {
    fn default() -> Self {
        Self { triangles: 200_000, seconds: 8, out_dir: None }
    }
}

#[tauri::command]
pub fn perf_mesh(triangles: usize) -> Response {
    let m = shim_core::mesh::perf_mesh(triangles.clamp(1_000, 5_000_000));
    Response::new(shim_core::mesh::encode(&[shim_core::mesh::Part { id: 0, flags: 0, mesh: &m, features: &[] }]))
}

/// The test to run on start (`--perf-test`), if any.
#[tauri::command]
pub fn perf_autorun(state: State<'_, AppState>) -> Option<PerfConfig> {
    state.perf.clone()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedReport {
    pub paths: Vec<String>,
}

/// Writes `perf-<stamp>.md` and `.json` to `<data>/perf/` (and `--out`),
/// and prints the Markdown when the test was started from the command line.
#[tauri::command]
pub fn perf_report_save(
    state: State<'_, AppState>,
    stamp: String,
    markdown: String,
    json: String,
) -> Result<SavedReport, String> {
    let stamp: String = stamp.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
    let mut dirs = Vec::new();
    if let Some(d) = crate::data_dir() {
        dirs.push(d.join("perf"));
    }
    if let Some(out) = state.perf.as_ref().and_then(|p| p.out_dir.clone()) {
        dirs.push(out.into());
    }
    let mut paths = Vec::new();
    for dir in dirs {
        std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
        let md = dir.join(format!("perf-{stamp}.md"));
        std::fs::write(&md, &markdown).map_err(|e| format!("couldn't write {}: {e}", md.display()))?;
        std::fs::write(dir.join(format!("perf-{stamp}.json")), &json).map_err(|e| e.to_string())?;
        paths.push(md.display().to_string());
    }
    if state.perf.is_some() {
        println!("{markdown}");
        for p in &paths {
            println!("Report written to {p}");
        }
    }
    Ok(SavedReport { paths })
}
