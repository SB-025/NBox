#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod cable;
mod icons;
mod library;
mod state;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use audio::decoder::decode_file;
use audio::engine::{has_cable, Cmd, DeviceList, Engine, EngineStatus, Shared};
use audio::music::{self, MusicApp, MusicStatus};
use cable::CableInfo;
use icons::Icons;
use library::{Library, Settings, SoundEntry};
use state::{AppState, HotkeyAction};

type CmdResult<T> = Result<T, String>;

/// Sounds shorter than this are decoded at startup so the first press is instant.
const PRELOAD_MAX_SECS: f64 = 90.0;

// ---------------------------------------------------------------------------
// Global hotkeys
// ---------------------------------------------------------------------------

fn parse_hotkey(s: &str) -> CmdResult<Shortcut> {
    s.parse::<Shortcut>().map_err(|e| format!("Invalid hotkey \"{s}\": {e}"))
}

/// Re-registers every hotkey from the library. Returns (and stores) any problems.
fn register_hotkeys(app: &AppHandle) -> Vec<String> {
    let state = app.state::<AppState>();
    let wanted: Vec<(String, HotkeyAction, String)> = {
        let lib = state.lib.lock().unwrap();
        let mut v = Vec::new();
        if let Some(h) = &lib.data.settings.stop_hotkey {
            v.push((h.clone(), HotkeyAction::StopAll, "Stop all".to_string()));
        }
        for s in &lib.data.sounds {
            if let Some(h) = &s.hotkey {
                v.push((h.clone(), HotkeyAction::Play(s.id), s.name.clone()));
            }
        }
        v
    };

    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut map = HashMap::new();
    let mut errors = Vec::new();
    for (hk, action, label) in wanted {
        let sc = match parse_hotkey(&hk) {
            Ok(sc) => sc,
            Err(e) => {
                errors.push(format!("{label}: {e}"));
                continue;
            }
        };
        let id = sc.id();
        if map.contains_key(&id) {
            errors.push(format!("{label}: {hk} is already used by another sound"));
            continue;
        }
        match gs.register(sc) {
            Ok(()) => {
                map.insert(id, action);
            }
            Err(e) => errors.push(format!("{label}: couldn't register {hk} (another app may be using it): {e}")),
        }
    }
    *state.hotkeys.lock().unwrap() = map;
    *state.hotkey_errors.lock().unwrap() = errors.clone();
    errors
}

fn on_shortcut(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else { return };
    let action = state.hotkeys.lock().unwrap().get(&shortcut.id()).copied();
    match action {
        Some(HotkeyAction::Play(id)) => {
            // Off the main thread: a long sound may need decoding first.
            let app = app.clone();
            std::thread::spawn(move || {
                let st = app.state::<AppState>();
                match st.play(id) {
                    Ok(()) => {
                        let _ = app.emit("sound-played", id);
                    }
                    Err(e) => {
                        let _ = app.emit("nbox-error", e);
                    }
                }
            });
        }
        Some(HotkeyAction::StopAll) => {
            state.engine.send(Cmd::StopAll);
            let _ = app.emit("stopped-all", ());
        }
        None => {}
    }
}

// ---------------------------------------------------------------------------
// VB-Cable lifecycle: on while NBox is open, off when it closes
// ---------------------------------------------------------------------------

/// Turns the cable on (if NBox is allowed to), waits for Windows to expose it,
/// then rebuilds the audio streams and tells the UI.
fn bring_cable_up(app: &AppHandle) {
    let trace = std::env::var_os("NBOX_TRACE").is_some();
    let st = app.state::<AppState>();
    let _guard = st.cable_lock.lock().unwrap();
    if st.closing.load(Relaxed) {
        return;
    }
    let info = cable::info();
    *st.cable.lock().unwrap() = info;
    let visible = has_cable(&st.engine.devices());
    if trace { eprintln!("[trace] cable: installed={} auto={} visible={visible}", info.installed, info.auto_control); }
    if info.auto_control && !visible {
        st.cable_starting.store(true, Relaxed);
        let _ = app.emit("status-changed", ());
        cable::turn_on();
        let up = cable::wait_until(Duration::from_secs(15), || {
            st.closing.load(Relaxed) || has_cable(&st.engine.devices())
        });
        if up && !st.closing.load(Relaxed) {
            // Endpoints show up slightly before they accept streams.
            std::thread::sleep(Duration::from_millis(700));
        }
        if trace { eprintln!("[trace] cable switched on: {up}"); }
    }
    if !st.closing.load(Relaxed) {
        let status = st.reconfigure();
        if trace { eprintln!("[trace] streams: mic={:?} cable={:?} monitor={:?} errors={:?}", status.mic, status.cable, status.monitor, status.errors); }
    }
    st.cable_starting.store(false, Relaxed);
    let _ = app.emit("status-changed", ());
}

fn shut_cable_down(app: &AppHandle) {
    let st = app.state::<AppState>();
    st.closing.store(true, Relaxed);
    st.save_if_dirty();
    let _guard = st.cable_lock.lock().unwrap(); // a switch-on in progress stops early
    st.engine.shutdown(); // release the device before disabling it
    if st.cable.lock().unwrap().auto_control {
        cable::turn_off();
    }
}

/// Background upkeep: writes pending settings, and rebuilds the streams when a device dies or a
/// missing one comes back.
fn watch(app: AppHandle) {
    let st = app.state::<AppState>();
    let mut last_devices: Option<DeviceList> = None;
    let mut tick = 0u32;
    while !st.closing.load(Relaxed) {
        std::thread::sleep(Duration::from_secs(1));
        tick += 1;
        st.save_if_dirty();

        if st.engine.shared.stream_lost.swap(false, Relaxed) {
            std::thread::sleep(Duration::from_millis(500)); // let Windows settle on a new default
            bring_cable_up(&app);
            last_devices = None;
        } else if !st.device_missing() {
            last_devices = None;
        } else if tick % 3 == 0 {
            // Only while something is missing: retry as soon as the device list changes.
            let now = st.engine.devices();
            if last_devices.replace(now.clone()).is_some_and(|old| old != now) {
                bring_cable_up(&app);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    settings: Settings,
    sounds: Vec<SoundEntry>,
    status: EngineStatus,
    devices: DeviceList,
    hotkey_errors: Vec<String>,
    cable: CableInfo,
    cable_starting: bool,
    library_warning: Option<String>,
}

#[tauri::command]
async fn get_snapshot(state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let devices = state.engine.devices();
    let (settings, sounds, library_warning) = {
        let lib = state.lib.lock().unwrap();
        (lib.data.settings.clone(), lib.data.sounds.clone(), lib.warning.clone())
    };
    Ok(Snapshot {
        settings,
        sounds,
        status: state.status.lock().unwrap().clone(),
        devices,
        hotkey_errors: state.hotkey_errors.lock().unwrap().clone(),
        cable: *state.cable.lock().unwrap(),
        cable_starting: state.cable_starting.load(Relaxed),
        library_warning,
    })
}

#[tauri::command]
async fn set_devices(
    state: State<'_, AppState>,
    mic: Option<String>,
    cable: Option<String>,
    monitor: Option<String>,
) -> CmdResult<EngineStatus> {
    {
        let mut lib = state.lib.lock().unwrap();
        let s = &mut lib.data.settings;
        s.mic_device = mic.filter(|x| !x.is_empty());
        s.cable_device = cable.filter(|x| !x.is_empty());
        s.monitor_device = monitor.filter(|x| !x.is_empty());
        lib.save().map_err(|e| e.to_string())?;
    }
    Ok(state.reconfigure())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MixerPatch {
    mic_volume: Option<f32>,
    sound_volume: Option<f32>,
    monitor_volume: Option<f32>,
    music_volume: Option<f32>,
    gate_db: Option<f32>,
    mic_enabled: Option<bool>,
    monitor_enabled: Option<bool>,
}

#[tauri::command]
async fn set_mixer(state: State<'_, AppState>, patch: MixerPatch) -> CmdResult<()> {
    {
        let mut lib = state.lib.lock().unwrap();
        let s = &mut lib.data.settings;
        if let Some(v) = patch.mic_volume { s.mic_volume = v.clamp(0.0, 2.0); }
        if let Some(v) = patch.sound_volume { s.sound_volume = v.clamp(0.0, 2.0); }
        if let Some(v) = patch.monitor_volume { s.monitor_volume = v.clamp(0.0, 2.0); }
        if let Some(v) = patch.music_volume { s.music_volume = v.clamp(0.0, 2.0); }
        if let Some(v) = patch.gate_db { s.gate_db = v.clamp(-100.0, 0.0); }
        if let Some(v) = patch.mic_enabled { s.mic_enabled = v; }
        if let Some(v) = patch.monitor_enabled { s.monitor_enabled = v; }
        lib.dirty = true; // sliders send many updates; `watch` saves them
    }
    state.apply_mixer();
    Ok(())
}

#[derive(Serialize)]
struct ImportResult {
    added: usize,
    errors: Vec<String>,
}

#[tauri::command]
async fn import_sounds(state: State<'_, AppState>, paths: Vec<String>) -> CmdResult<ImportResult> {
    let mut added = 0;
    let mut errors = Vec::new();
    for p in paths {
        let src = PathBuf::from(&p);
        let fname = src.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "sound".into());
        let sound = match decode_file(&src) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("{fname}: {e:#}"));
                continue;
            }
        };
        let (id, dest) = {
            let mut lib = state.lib.lock().unwrap();
            let id = lib.alloc_id();
            (id, lib.sounds_dir().join(format!("{id}-{fname}")))
        };
        if let Err(e) = std::fs::copy(&src, &dest) {
            errors.push(format!("{fname}: couldn't copy file: {e}"));
            continue;
        }
        let entry = SoundEntry {
            id,
            name: src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(fname),
            file: dest.file_name().unwrap().to_string_lossy().to_string(),
            volume: 1.0,
            hotkey: None,
            duration: sound.duration(),
        };
        state.cache_sound(id, Arc::new(sound));
        state.lib.lock().unwrap().data.sounds.push(entry);
        added += 1;
    }
    state.lib.lock().unwrap().save().map_err(|e| e.to_string())?;
    Ok(ImportResult { added, errors })
}

#[tauri::command]
async fn update_sound(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    name: String,
    volume: f32,
    hotkey: Option<String>,
) -> CmdResult<Vec<String>> {
    let hotkey = hotkey.filter(|h| !h.trim().is_empty());
    {
        let mut lib = state.lib.lock().unwrap();
        if let Some(h) = &hotkey {
            let hid = parse_hotkey(h)?.id();
            if let Some(stop) = &lib.data.settings.stop_hotkey {
                if parse_hotkey(stop).map(|s| s.id()).ok() == Some(hid) {
                    return Err(format!("{h} is already the Stop-all hotkey"));
                }
            }
            for s in lib.data.sounds.iter().filter(|s| s.id != id) {
                if let Some(other) = &s.hotkey {
                    if parse_hotkey(other).map(|s| s.id()).ok() == Some(hid) {
                        return Err(format!("{h} is already used by \"{}\"", s.name));
                    }
                }
            }
        }
        let entry = lib.data.sounds.iter_mut().find(|s| s.id == id).ok_or("Sound not found")?;
        if !name.trim().is_empty() {
            entry.name = name.trim().to_string();
        }
        entry.volume = volume.clamp(0.0, 2.0);
        entry.hotkey = hotkey;
        lib.save().map_err(|e| e.to_string())?;
    }
    Ok(register_hotkeys(&app))
}

#[tauri::command]
async fn remove_sound(app: AppHandle, state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    state.engine.send(Cmd::Stop { id });
    {
        let mut lib = state.lib.lock().unwrap();
        if let Some(pos) = lib.data.sounds.iter().position(|s| s.id == id) {
            let e = lib.data.sounds.remove(pos);
            let _ = std::fs::remove_file(lib.path_of(&e));
        }
        lib.save().map_err(|e| e.to_string())?;
    }
    state.cache.lock().unwrap().remove(&id);
    register_hotkeys(&app);
    Ok(())
}

#[tauri::command]
async fn set_stop_hotkey(app: AppHandle, state: State<'_, AppState>, hotkey: Option<String>) -> CmdResult<Vec<String>> {
    let hotkey = hotkey.filter(|h| !h.trim().is_empty());
    {
        let mut lib = state.lib.lock().unwrap();
        if let Some(h) = &hotkey {
            let hid = parse_hotkey(h)?.id();
            if let Some(s) = lib.data.sounds.iter().find(|s| {
                s.hotkey.as_deref().and_then(|x| parse_hotkey(x).ok()).map(|x| x.id()) == Some(hid)
            }) {
                return Err(format!("{h} is already used by \"{}\"", s.name));
            }
        }
        lib.data.settings.stop_hotkey = hotkey;
        lib.save().map_err(|e| e.to_string())?;
    }
    Ok(register_hotkeys(&app))
}

#[tauri::command]
async fn play_sound(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    state.play(id)
}

#[tauri::command]
async fn stop_sound(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    state.engine.send(Cmd::Stop { id });
    Ok(())
}

#[tauri::command]
async fn stop_all(state: State<'_, AppState>) -> CmdResult<()> {
    state.engine.send(Cmd::StopAll);
    Ok(())
}

/// One-time setup (one UAC prompt) so NBox can switch VB-Cable on/off by itself.
#[tauri::command]
async fn setup_cable_control(app: AppHandle, state: State<'_, AppState>) -> CmdResult<CableInfo> {
    let dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        cable::run_setup(&dir)?;
        bring_cable_up(&app);
        Ok::<_, String>(*app.state::<AppState>().cable.lock().unwrap())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Re-checks the cable (e.g. after installing VB-Cable) and rebuilds streams.
#[tauri::command]
async fn refresh_cable(app: AppHandle) -> CmdResult<CableInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        bring_cable_up(&app);
        *app.state::<AppState>().cable.lock().unwrap()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Peak levels since the last call: (mic, output to cable, music app).
#[tauri::command]
async fn get_levels(state: State<'_, AppState>) -> CmdResult<(f32, f32, f32)> {
    let sh = &state.engine.shared;
    Ok((sh.mic_level.take(), sh.out_level.take(), sh.music_level.take()))
}

#[derive(Serialize)]
struct MusicInfo {
    /// Apps that can be shared. The saved app is always included.
    apps: Vec<MusicApp>,
    enabled: bool,
    status: MusicStatus,
}

#[tauri::command]
async fn get_music(app: AppHandle) -> CmdResult<MusicInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let saved = st.lib.lock().unwrap().data.settings.music_app.clone();
        let apps = music::list_apps(saved.as_deref(), &st.icons);
        let tap = &st.engine.shared.music;
        MusicInfo { apps, enabled: tap.target().is_some(), status: tap.status() }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Picks the app and turns sending its sound to the game on or off.
#[tauri::command]
async fn set_music(state: State<'_, AppState>, exe: Option<String>, enabled: bool) -> CmdResult<()> {
    let exe = exe.map(|e| e.to_lowercase()).filter(|e| !e.is_empty());
    {
        let mut lib = state.lib.lock().unwrap();
        lib.data.settings.music_app = exe.clone();
        lib.save().map_err(|e| e.to_string())?;
    }
    state.engine.shared.music.set_target(exe.filter(|_| enabled));
    Ok(())
}

// ---------------------------------------------------------------------------

fn main() {
    tauri::Builder::default()
        // Must be first. A second copy would switch the cable off for this one when it closes.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent| {
                    on_shortcut(app, shortcut, event)
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;

            let state = AppState {
                engine: Engine::start(Arc::new(Shared::new())),
                lib: Mutex::new(Library::load(dir.clone())),
                cache: Mutex::new(HashMap::new()),
                hotkeys: Mutex::new(HashMap::new()),
                status: Mutex::new(EngineStatus::default()),
                hotkey_errors: Mutex::new(Vec::new()),
                cable: Mutex::new(CableInfo::default()),
                icons: Icons::new(dir.join("icons")),
                data_dir: dir,
                cable_lock: Mutex::new(()),
                cable_starting: AtomicBool::new(true),
                closing: AtomicBool::new(false),
            };
            state.apply_mixer();
            state.reconfigure(); // headphones work right away
            app.manage(state);

            let handle = app.handle().clone();
            register_hotkeys(&handle);

            // Switch the cable on in the background; the UI updates when it's ready.
            let h = handle.clone();
            std::thread::spawn(move || {
                bring_cable_up(&h);
                watch(h);
            });

            // Warm the cache in the background.
            std::thread::spawn(move || {
                let st = handle.state::<AppState>();
                let ids: Vec<u64> = st
                    .lib
                    .lock()
                    .unwrap()
                    .data
                    .sounds
                    .iter()
                    .filter(|s| s.duration <= PRELOAD_MAX_SECS)
                    .map(|s| s.id)
                    .collect();
                for id in ids {
                    let _ = st.sound(id);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_devices,
            set_mixer,
            import_sounds,
            update_sound,
            remove_sound,
            set_stop_hotkey,
            play_sound,
            stop_sound,
            stop_all,
            get_levels,
            get_music,
            set_music,
            setup_cable_control,
            refresh_cable,
        ])
        .build(tauri::generate_context!())
        .expect("error while building NBox")
        .run(|app, event| {
            if std::env::var_os("NBOX_TRACE").is_some() && !matches!(event, RunEvent::MainEventsCleared) {
                eprintln!("[trace {:?}] {event:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 100000);
            }
            if let RunEvent::Exit = event {
                shut_cable_down(app);
            }
        });
}
