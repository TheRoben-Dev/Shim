//! The Tauri app: window, settings, and the commands the UI calls. Geometry
//! and the document live in `shim-core`; this crate only wires them up.

mod commands;
mod files;
mod perf;
mod platform;
mod settings;
mod update;

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

use platform::RenderMode;

pub const IDENTIFIER: &str = "dev.shim.Shim";

pub const HELP: &str = "Shim: CAD for the small things you print

Usage: shim [options] [part.3mf | mesh.stl]

  --perf-test           Run the viewport performance test, write a report and quit
  --tris <n>            Triangles in the test part (default 200000)
  --seconds <n>         Seconds per test scene (default 8)
  --out <dir>           Also write the report into this folder
  --render <mode>       Linux: auto, gpu, compat or software for this run only
  -h, --help            Show this help";

/// Where settings and reports live: `~/.local/share/dev.shim.Shim` on Linux,
/// `~/Library/Application Support/dev.shim.Shim` on macOS (Tauri's
/// app data folder for this identifier), `%APPDATA%\\dev.shim.Shim` on Windows.
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(IDENTIFIER))
}

/// Release builds on Windows have no console of their own. Borrow the one Shim
/// was started from, so `--help` and `--perf-test` print there like elsewhere.
pub fn attach_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // SAFETY: plain Win32 call without pointers. Fails harmlessly when there
        // is no parent console (started from Explorer) or one is already attached.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args {
    pub help: bool,
    pub perf: Option<perf::PerfConfig>,
    pub render: Option<RenderMode>,
    /// A .3mf (Shim document) or .stl to open at start.
    pub open: Option<String>,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut out = Args::default();
        let mut perf = perf::PerfConfig::default();
        let mut want_perf = false;
        let mut it = args.into_iter();
        while let Some(a) = it.next() {
            let (key, inline) = match a.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.to_string())),
                None => (a.clone(), None),
            };
            let mut value = || inline.clone().or_else(|| it.next());
            match key.as_str() {
                "-h" | "--help" => out.help = true,
                "--perf-test" => want_perf = true,
                "--tris" => {
                    perf.triangles = value().and_then(|v| v.replace('_', "").parse().ok()).unwrap_or(perf.triangles)
                }
                "--seconds" => perf.seconds = value().and_then(|v| v.parse().ok()).unwrap_or(perf.seconds),
                "--out" => perf.out_dir = value(),
                "--render" => out.render = value().and_then(|v| RenderMode::parse(&v)),
                k if !k.starts_with('-') && out.open.is_none() => out.open = Some(a.clone()),
                _ => {}
            }
        }
        perf.triangles = perf.triangles.clamp(1_000, 5_000_000);
        perf.seconds = perf.seconds.clamp(2, 60);
        if want_perf {
            out.perf = Some(perf);
        }
        out
    }
}

pub struct AppState {
    pub session: Mutex<shim_core::Session>,
    /// The file the document came from or was last saved to.
    pub path: Mutex<Option<std::path::PathBuf>>,
    /// A file named on the command line was loaded: the UI keeps it instead of starting fresh.
    pub opened_at_start: bool,
    pub perf: Option<perf::PerfConfig>,
}

pub fn run(args: Args) {
    platform::apply_webview_workarounds(args.render);

    tauri::Builder::default()
        .manage(update::Updater::default())
        .manage(files::start_state(args.open.as_deref(), args.perf))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // The window's own colour shows until the interface has drawn; the config has the light one.
            if let Some(w) = app.get_webview_window("main") {
                let theme = settings::settings_get().theme;
                if theme == "dark" || (theme != "light" && matches!(w.theme(), Ok(tauri::Theme::Dark))) {
                    let _ = w.set_background_color(Some(tauri::window::Color(0x14, 0x23, 0x1F, 0xFF)));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::app_exit,
            settings::settings_get,
            settings::settings_set,
            platform::render_mode_set,
            commands::doc_state,
            commands::doc_apply,
            commands::doc_seal,
            commands::doc_undo,
            commands::doc_redo,
            commands::doc_new,
            commands::doc_mesh,
            commands::doc_feature_bounds,
            commands::doc_face_at,
            commands::doc_checks,
            commands::doc_reshape,
            commands::doc_merge,
            commands::doc_topology,
            files::doc_save,
            files::doc_open,
            files::doc_import,
            files::doc_path,
            files::opened_at_start,
            files::doc_export,
            files::slicers,
            files::send_to_slicer,
            perf::perf_mesh,
            perf::perf_autorun,
            perf::perf_report_save,
            update::update_check,
            update::update_install,
            update::update_restart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Shim");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Args {
        Args::parse(s.split_whitespace().map(String::from))
    }

    #[test]
    fn parses_the_perf_flags() {
        assert_eq!(parse(""), Args::default());
        let a = parse("--perf-test --tris 1_000_000 --seconds=5 --out /tmp/r --render compat");
        let p = a.perf.unwrap();
        assert_eq!((p.triangles, p.seconds, p.out_dir.as_deref()), (1_000_000, 5, Some("/tmp/r")));
        assert_eq!(a.render, Some(RenderMode::Compat));
        assert!(parse("--tris 5").perf.is_none(), "options alone don't start the test");
        assert_eq!(parse("--render gpu part.3mf").open.as_deref(), Some("part.3mf"));
        assert_eq!(parse("--perf-test --tris 5").perf.unwrap().triangles, 1_000, "clamped");
    }
}
