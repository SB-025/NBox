//! Sound library + settings, persisted as JSON in the app data folder.
//! Imported files are copied into `<app data>/sounds` so moving the originals is safe.

use std::path::{Path, PathBuf};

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
    /// Exe whose sound can be sent to the game. Whether it's being sent is never saved, so NBox
    /// can't start broadcasting an app by surprise.
    pub music_app: Option<String>,
    pub music_volume: f32,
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
            music_app: None,
            music_volume: 0.5,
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
    /// Set when `data` changed but isn't on disk yet (slider drags are saved in batches).
    pub dirty: bool,
    /// Tells the user if the library had to be recovered at startup.
    pub warning: Option<String>,
    dir: PathBuf,
}

impl Library {
    pub fn load(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(dir.join("sounds"));
        let file = dir.join("library.json");
        let backup = dir.join("library.backup.json");
        let mut warning = None;
        let mut data = if !file.exists() {
            LibraryData::default()
        } else if let Some(d) = read_data(&file) {
            let _ = std::fs::copy(&file, &backup); // last known good copy
            d
        } else {
            // Keep the unreadable file: the next save would otherwise overwrite it.
            let _ = std::fs::copy(&file, dir.join("library.corrupt.json"));
            let restored = read_data(&backup);
            warning = Some(match restored {
                Some(_) => "Your sound library file was damaged. NBox restored the last backup.".into(),
                None => "Your sound library file was damaged and there was no backup. The old file is kept as library.corrupt.json.".into(),
            });
            restored.unwrap_or_default()
        };
        // Never hand out an id that a file in the sounds folder already uses.
        data.next_id = data.next_id.max(highest_id(&dir.join("sounds")));
        Self { data, dirty: false, warning, dir }
    }

    pub fn save(&mut self) -> Result<()> {
        let tmp = self.dir.join("library.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.data)?)?;
        std::fs::rename(tmp, self.dir.join("library.json"))?;
        self.dirty = false;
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

fn read_data(path: &Path) -> Option<LibraryData> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Sound files are named `<id>-<original name>`.
fn highest_id(sounds: &Path) -> u64 {
    let Ok(files) = std::fs::read_dir(sounds) else { return 0 };
    files
        .flatten()
        .filter_map(|f| f.file_name().to_string_lossy().split('-').next()?.parse().ok())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nbox-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn damaged_library_is_restored_from_backup() {
        let dir = temp_dir("restore");
        let mut lib = Library::load(dir.clone());
        assert!(lib.warning.is_none());
        lib.data.settings.mic_volume = 0.25;
        lib.save().unwrap();
        Library::load(dir.clone()); // writes the backup

        std::fs::write(dir.join("library.json"), "{ broken").unwrap();
        let lib = Library::load(dir.clone());
        assert_eq!(lib.data.settings.mic_volume, 0.25);
        assert!(lib.warning.is_some());
        assert_eq!(std::fs::read_to_string(dir.join("library.corrupt.json")).unwrap(), "{ broken");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_never_collide_with_existing_files() {
        let dir = temp_dir("ids");
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(dir.join("sounds").join("7-old.mp3"), "").unwrap();
        assert_eq!(Library::load(dir.clone()).alloc_id(), 8);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
