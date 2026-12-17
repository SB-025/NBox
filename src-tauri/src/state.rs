use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use crate::audio::decoder::{decode_file, Sound};
use crate::audio::engine::{Cmd, DeviceChoice, Engine, EngineStatus};
use crate::cable::CableInfo;
use crate::library::{Library, SoundEntry};

#[derive(Clone, Copy)]
pub enum HotkeyAction {
    Play(u64),
    StopAll,
}

pub struct AppState {
    pub engine: Engine,
    pub lib: Mutex<Library>,
    /// Decoded audio, keyed by sound id.
    pub cache: Mutex<HashMap<u64, Arc<Sound>>>,
    /// Registered global shortcut id -> action.
    pub hotkeys: Mutex<HashMap<u32, HotkeyAction>>,
    pub status: Mutex<EngineStatus>,
    pub hotkey_errors: Mutex<Vec<String>>,
    pub cable: Mutex<CableInfo>,
    pub data_dir: PathBuf,
}

impl AppState {
    /// Returns the entry and its decoded audio, decoding on first use.
    /// Never holds two locks at once.
    pub fn sound(&self, id: u64) -> Result<(SoundEntry, Arc<Sound>), String> {
        let (entry, path) = {
            let lib = self.lib.lock().unwrap();
            let e = lib.data.sounds.iter().find(|s| s.id == id).cloned().ok_or("Sound not found")?;
            let p = lib.path_of(&e);
            (e, p)
        };
        if let Some(s) = self.cache.lock().unwrap().get(&id).cloned() {
            return Ok((entry, s));
        }
        let decoded = decode_file(&path).map_err(|e| format!("{}: {e:#}", entry.name))?;
        let s = Arc::new(decoded);
        self.cache.lock().unwrap().insert(id, s.clone());
        Ok((entry, s))
    }

    pub fn play(&self, id: u64) -> Result<(), String> {
        let (entry, sound) = self.sound(id)?;
        self.engine.send(Cmd::Play { id, sound, gain: entry.volume });
        Ok(())
    }

    /// Pushes the saved mixer settings to the audio thread.
    pub fn apply_mixer(&self) {
        let lib = self.lib.lock().unwrap();
        let s = &lib.data.settings;
        let sh = &self.engine.shared;
        sh.mic_gain.set(s.mic_volume);
        sh.sound_gain.set(s.sound_volume);
        sh.monitor_gain.set(s.monitor_volume);
        sh.gate_db.set(s.gate_db);
        sh.mic_enabled.store(s.mic_enabled, std::sync::atomic::Ordering::Relaxed);
        sh.monitor_enabled.store(s.monitor_enabled, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn device_choice(&self) -> DeviceChoice {
        let lib = self.lib.lock().unwrap();
        let s = &lib.data.settings;
        DeviceChoice { mic: s.mic_device.clone(), cable: s.cable_device.clone(), monitor: s.monitor_device.clone() }
    }

    pub fn reconfigure(&self) -> EngineStatus {
        let st = self.engine.configure(self.device_choice());
        *self.status.lock().unwrap() = st.clone();
        st
    }
}
