use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
};

use crate::audio::decoder::{decode_file, Sound};
use crate::audio::engine::{Cmd, DeviceChoice, Engine, EngineStatus};
use crate::cable::CableInfo;
use crate::icons::Icons;
use crate::library::{Library, SoundEntry};

/// Decoded audio kept in memory. Above this, the biggest sounds that aren't playing are dropped
/// (they get decoded again when needed).
const CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;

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
    pub icons: Icons,
    /// Held while the cable is being switched on or off, so the two never overlap.
    pub cable_lock: Mutex<()>,
    /// The cable is being switched on right now.
    pub cable_starting: AtomicBool,
    /// NBox is exiting: don't touch the cable or streams again.
    pub closing: AtomicBool,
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
        self.cache_sound(id, s.clone());
        Ok((entry, s))
    }

    pub fn cache_sound(&self, id: u64, sound: Arc<Sound>) {
        let mut cache = self.cache.lock().unwrap();
        cache.insert(id, sound);
        trim_cache(&mut cache, id, CACHE_MAX_BYTES);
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
        sh.music_gain.set(s.music_volume);
        sh.gate_db.set(s.gate_db);
        sh.mic_enabled.store(s.mic_enabled, Relaxed);
        sh.monitor_enabled.store(s.monitor_enabled, Relaxed);
    }

    pub fn save_if_dirty(&self) {
        let mut lib = self.lib.lock().unwrap();
        if lib.dirty {
            if let Err(e) = lib.save() {
                eprintln!("[nbox] couldn't save settings: {e:#}");
            }
        }
    }

    /// True if a stream isn't running, or runs on a fallback instead of the chosen device.
    pub fn device_missing(&self) -> bool {
        let want = self.device_choice();
        let st = self.status.lock().unwrap();
        let bad = |want: &Option<String>, got: &Option<String>| got.is_none() || (want.is_some() && want != got);
        bad(&want.mic, &st.mic) || bad(&want.cable, &st.cable) || bad(&want.monitor, &st.monitor)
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

/// Drops the biggest idle sounds until the cache fits in `max` bytes. Sounds that are playing
/// (or are `keep`) stay, so the audio thread never ends up freeing a large buffer.
fn trim_cache(cache: &mut HashMap<u64, Arc<Sound>>, keep: u64, max: usize) {
    let mut total: usize = cache.values().map(|s| s.bytes()).sum();
    while total > max {
        let idle = cache.iter().filter(|(id, s)| **id != keep && Arc::strong_count(s) == 1);
        let Some((id, bytes)) = idle.map(|(id, s)| (*id, s.bytes())).max_by_key(|x| x.1) else { return };
        cache.remove(&id);
        total -= bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_drops_biggest_idle_sound_only() {
        let sound = |n| Arc::new(Sound { samples: vec![0.0; n], rate: 48000 });
        let mut cache = HashMap::from([(1, sound(10)), (2, sound(50)), (3, sound(100)), (4, sound(20))]);
        let _playing = cache[&3].clone();
        trim_cache(&mut cache, 4, 140 * 4);
        let mut left: Vec<u64> = cache.into_keys().collect();
        left.sort();
        assert_eq!(left, [1, 3, 4]);
    }
}
