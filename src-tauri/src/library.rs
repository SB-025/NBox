//! Sound library + settings, persisted as JSON in the app data folder.
//! Imported files are copied into `<app data>/sounds` so moving the originals is safe.

use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundEntry {
    pub id: u64,
    pub name: String,
    /// File name inside the library's sounds folder.
    pub file: String,
    /// 0.0 – 2.0
    pub volume: f32,
    pub hotkey: Option<String>,
    /// Seconds.
    pub duration: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub mic_device: Option<String>,
    pub cable_device: Option<String>,
    pub monitor_device: Option<String>,
    pub mic_volume: f32,
    pub sound_volume: f32,
    pub monitor_volume: f32,
    pub gate_db: f32,
    pub mic_enabled: bool,
    pub monitor_enabled: bool,
    pub stop_hotkey: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mic_device: None,
            cable_device: None,
            monitor_device: None,
            mic_volume: 1.0,
            sound_volume: 0.8,
            monitor_volume: 0.6,
            gate_db: -50.0,
            mic_enabled: true,
            monitor_enabled: true,
            stop_hotkey: Some("Ctrl+Alt+Backspace".into()),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryData {
    pub settings: Settings,
    pub sounds: Vec<SoundEntry>,
    pub next_id: u64,
}

pub struct Library {
    pub data: LibraryData,
    dir: PathBuf,
}

impl Library {
    pub fn load(dir: PathBuf) -> Self {
        let data = std::fs::read_to_string(dir.join("library.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let _ = std::fs::create_dir_all(dir.join("sounds"));
        Self { data, dir }
    }

    pub fn save(&self) -> Result<()> {
        let tmp = self.dir.join("library.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.data)?)?;
        std::fs::rename(tmp, self.dir.join("library.json"))?;
        Ok(())
    }

    pub fn sounds_dir(&self) -> PathBuf {
        self.dir.join("sounds")
    }

    pub fn path_of(&self, e: &SoundEntry) -> PathBuf {
        self.sounds_dir().join(&e.file)
    }

    pub fn alloc_id(&mut self) -> u64 {
        self.data.next_id += 1;
        self.data.next_id
    }
}
