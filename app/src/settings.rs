//! App settings, kept as `settings.json` in the data folder. Unknown or
//! missing fields fall back to defaults, so older and newer files both load.

use serde::{Deserialize, Serialize};
use shim_core::Mode;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// "light", "dark" or "auto" (follow the system).
    pub theme: String,
    /// Interface scale, percent (90–150).
    pub ui_scale: u32,
    /// Turns off motion.
    pub reduce_effects: bool,
    /// Mode new documents open in.
    pub default_mode: Mode,
    /// Viewport pixel ratio cap; 0 follows the display.
    pub pixel_ratio: f32,
    pub antialias: bool,
    /// Speed readout over the 3D view.
    pub show_fps: bool,
    /// Download and install new test builds in the background.
    pub auto_update: bool,
    /// Grid step for dragging parts, mm; 0 turns snapping off.
    pub snap_step: f64,
    /// Print fit for holes and lids: "tight", "normal" or "loose".
    pub fit: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            ui_scale: 100,
            reduce_effects: false,
            default_mode: Mode::Simple,
            pixel_ratio: 0.0,
            antialias: true,
            show_fps: false,
            auto_update: true,
            snap_step: 1.0,
            fit: "normal".into(),
        }
    }
}

const FILE: &str = "settings.json";

impl AppSettings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default()
            .clamped()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self).expect("settings serialise"))?;
        std::fs::rename(tmp, dir.join(FILE))
    }

    fn clamped(mut self) -> Self {
        self.ui_scale = self.ui_scale.clamp(90, 150);
        if !self.pixel_ratio.is_finite() || self.pixel_ratio < 0.0 {
            self.pixel_ratio = 0.0;
        }
        self.pixel_ratio = self.pixel_ratio.min(4.0);
        if !self.snap_step.is_finite() || self.snap_step < 0.0 {
            self.snap_step = 1.0;
        }
        self.snap_step = self.snap_step.min(50.0);
        // Builds up to 0.2 had other themes.
        if !matches!(self.theme.as_str(), "light" | "dark") {
            self.theme = "auto".into();
        }
        if !matches!(self.fit.as_str(), "tight" | "normal" | "loose") {
            self.fit = "normal".into();
        }
        self
    }
}

#[tauri::command]
pub fn settings_get() -> AppSettings {
    crate::data_dir().map(|d| AppSettings::load(&d)).unwrap_or_default()
}

#[tauri::command]
pub fn settings_set(settings: AppSettings) -> Result<AppSettings, String> {
    let dir = crate::data_dir().ok_or("no data folder")?;
    let s = settings.clamped();
    s.save(&dir).map_err(|e| format!("couldn't save settings: {e}"))?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_tolerates_old_files() {
        let dir = std::env::temp_dir().join(format!("shim-settings-{}", std::process::id()));
        assert_eq!(AppSettings::load(&dir), AppSettings::default());
        let s = AppSettings { theme: "dark".into(), ui_scale: 120, show_fps: true, ..Default::default() };
        s.save(&dir).unwrap();
        assert_eq!(AppSettings::load(&dir), s);
        std::fs::write(dir.join(FILE), r#"{"uiScale": 400, "theme": "nightgrid", "future": 1}"#).unwrap();
        let l = AppSettings::load(&dir);
        assert_eq!((l.ui_scale, l.theme.as_str()), (150, "auto"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
