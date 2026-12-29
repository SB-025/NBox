//! Sends the sound of one app (Spotify, a browser playing YT Music, ...) into the virtual cable.
//!
//! Uses Windows' per-process loopback capture: only the chosen app is recorded, no login or API
//! is involved, and the app keeps playing normally in the user's headphones.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, SessionState, StreamMode, WaveFormat};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use super::engine::Shared;
use crate::icons::Icons;

/// Apps worth offering even while they are silent: (exe, display name).
const PLAYERS: &[(&str, &str)] = &[
    ("spotify.exe", "Spotify"),
    ("youtube music.exe", "YouTube Music"),
    ("youtube-music.exe", "YouTube Music"),
    ("chrome.exe", "Chrome"),
    ("msedge.exe", "Edge"),
    ("firefox.exe", "Firefox"),
    ("brave.exe", "Brave"),
    ("opera.exe", "Opera"),
    ("vivaldi.exe", "Vivaldi"),
    ("vlc.exe", "VLC"),
    ("applemusic.exe", "Apple Music"),
    ("itunes.exe", "iTunes"),
    ("foobar2000.exe", "foobar2000"),
];

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MusicState {
    #[default]
    Off,
    /// The virtual cable isn't running.
    NoCable,
    /// The chosen app isn't open.
    Waiting,
    Live,
    Error,
}

#[derive(Clone, Default, Serialize)]
pub struct MusicStatus {
    pub state: MusicState,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct MusicApp {
    /// Lowercase exe name; this is what gets saved.
    pub exe: String,
    pub name: String,
    /// False only for the saved app while it's closed.
    pub open: bool,
    /// Logo as a data URL.
    pub icon: Option<String>,
}

/// What the UI, the engine and the capture thread share. The audio callback never locks this.
#[derive(Default)]
pub struct MusicTap {
    /// Exe to capture; `None` = off.
    target: Mutex<Option<String>>,
    /// Where captured frames go, and the sample rate the cable wants.
    sink: Mutex<Option<(Producer<f32>, u32)>>,
    status: Mutex<MusicStatus>,
}

impl MusicTap {
    pub fn set_target(&self, exe: Option<String>) {
        *self.target.lock().unwrap() = exe;
    }

    pub fn target(&self) -> Option<String> {
        self.target.lock().unwrap().clone()
    }

    pub fn status(&self) -> MusicStatus {
        self.status.lock().unwrap().clone()
    }

    /// Called when the cable stream is (re)built. Returns the mixer's end.
    pub fn connect(&self, rate: u32) -> MusicReader {
        let (tx, rx) = RingBuffer::new(rate as usize); // half a second, stereo
        *self.sink.lock().unwrap() = Some((tx, rate));
        MusicReader::new(rx, rate)
    }

    pub fn disconnect(&self) {
        *self.sink.lock().unwrap() = None;
    }

    fn rate(&self) -> Option<u32> {
        self.sink.lock().unwrap().as_ref().map(|s| s.1)
    }

    fn push(&self, frames: &[f32]) {
        if let Some((tx, _)) = self.sink.lock().unwrap().as_mut() {
            // Whole blocks only, so left and right can't get swapped.
            if tx.slots() >= frames.len() {
                for &s in frames {
                    let _ = tx.push(s);
                }
            }
        }
    }

    fn set_status(&self, state: MusicState, error: Option<String>) {
        *self.status.lock().unwrap() = MusicStatus { state, error };
    }
}

/// The mixer's end of the music buffer. Waits for a small reserve before it starts so uneven
/// delivery doesn't crackle, and drops the excess if the two clocks drift apart.
pub struct MusicReader {
    rx: Consumer<f32>,
    playing: bool,
    /// Samples (both channels counted).
    target: usize,
    max: usize,
}

impl MusicReader {
    fn new(rx: Consumer<f32>, rate: u32) -> Self {
        let ms = |n: usize| rate as usize * n / 1000 * 2;
        Self { rx, playing: false, target: ms(40), max: ms(150) }
    }

    /// Call once per audio block.
    pub fn prepare(&mut self) {
        let avail = self.rx.slots();
        if avail > self.max {
            if let Ok(chunk) = self.rx.read_chunk((avail - self.target) & !1) {
                chunk.commit_all();
            }
        }
        if avail >= self.target {
            self.playing = true;
        }
    }

    #[inline]
    pub fn next(&mut self) -> (f32, f32) {
        if self.playing && self.rx.slots() >= 2 {
            return (self.rx.pop().unwrap_or(0.0), self.rx.pop().unwrap_or(0.0));
        }
        self.playing = false;
        (0.0, 0.0)
    }
}

pub fn start(shared: Arc<Shared>) {
    std::thread::Builder::new()
        .name("nbox-music".into())
        .spawn(move || music_thread(&shared))
        .expect("failed to start music thread");
}

fn music_thread(shared: &Shared) {
    let _ = windows_core::init_mta(); // COM, for the whole process
    let tap = &shared.music;
    loop {
        let Some(exe) = tap.target() else {
            tap.set_status(MusicState::Off, None);
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let Some(rate) = tap.rate() else {
            tap.set_status(MusicState::NoCable, None);
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        let Some(pid) = find_process(&exe) else {
            tap.set_status(MusicState::Waiting, None);
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        tap.set_status(MusicState::Live, None);
        let mut checked = Instant::now();
        let result = capture(pid, rate, |frames| {
            shared.music_level.raise(frames.iter().fold(0f32, |p, s| p.max(s.abs())));
            tap.push(frames);
            if checked.elapsed() > Duration::from_secs(1) {
                checked = Instant::now();
                if !is_running(pid, &exe) {
                    return false;
                }
            }
            tap.target().as_ref() == Some(&exe) && tap.rate() == Some(rate)
        });
        if let Err(e) = result {
            tap.set_status(MusicState::Error, Some(format!("Couldn't capture this app: {e:#}")));
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

/// Records a process and its children as stereo f32 until `on_frames` returns false.
/// `on_frames` is also called (with nothing) while the app is silent.
fn capture(pid: u32, rate: u32, mut on_frames: impl FnMut(&[f32]) -> bool) -> Result<()> {
    let format = WaveFormat::new(32, 32, SampleType::Float, rate as usize, 2, None);
    let mut client = AudioClient::new_application_loopback_client(pid, true).join()?;
    // Windows converts to our format.
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let reader = client.get_audiocaptureclient()?;
    client.start_stream()?;

    let mut bytes = Vec::new();
    let mut frames: Vec<f32> = Vec::new();
    loop {
        frames.clear();
        while let Some(n) = reader.get_next_packet_size()?.filter(|n| *n > 0) {
            bytes.resize(n as usize * 8, 0u8);
            let (got, info) = reader.read_from_device(&mut bytes)?;
            if got == 0 {
                break;
            }
            let data = &bytes[..got as usize * 8];
            if info.flags.silent {
                frames.resize(frames.len() + got as usize * 2, 0.0);
            } else {
                frames.extend(data.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
            }
        }
        if !on_frames(&frames) {
            let _ = client.stop_stream();
            return Ok(());
        }
        if event.wait_for_event(200).is_err() {
            std::thread::sleep(Duration::from_millis(5)); // silent app: no events
        }
    }
}

// ---------------------------------------------------------------------------
// Finding apps
// ---------------------------------------------------------------------------

struct Process {
    parent: u32,
    exe: String,
}

fn processes() -> HashMap<u32, Process> {
    let mut map = HashMap::new();
    // SAFETY: plain Win32 calls; the entry is a local with its size set, the handle is closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return map;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
            map.insert(e.th32ProcessID, Process { parent: e.th32ParentProcessID, exe });
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    map
}

fn is_running(pid: u32, exe: &str) -> bool {
    processes().get(&pid).is_some_and(|p| p.exe == exe)
}

/// The app's main process: browsers and Spotify play sound from a child of it.
fn main_process(procs: &HashMap<u32, Process>, mut pid: u32) -> u32 {
    for _ in 0..32 {
        let Some(p) = procs.get(&pid) else { break };
        match procs.get(&p.parent) {
            Some(parent) if parent.exe == p.exe && p.parent != pid => pid = p.parent,
            _ => break,
        }
    }
    pid
}

fn is_ours(procs: &HashMap<u32, Process>, mut pid: u32) -> bool {
    for _ in 0..32 {
        if pid == std::process::id() {
            return true;
        }
        match procs.get(&pid) {
            Some(p) if p.parent != pid => pid = p.parent,
            _ => break,
        }
    }
    false
}

/// (process id, playing right now) of everything that has opened an audio output.
fn audio_sessions() -> Result<Vec<(u32, bool)>> {
    let mut out = Vec::new();
    let devices = DeviceEnumerator::new()?.get_device_collection(Direction::Render)?;
    for i in 0..devices.get_nbr_devices()? {
        // One broken device or session shouldn't hide the others.
        let Ok(sessions) = devices
            .get_device_at_index(i)
            .and_then(|d| d.get_iaudiosessionmanager())
            .and_then(|m| m.get_audiosessionenumerator())
        else {
            continue;
        };
        for j in 0..sessions.get_count().unwrap_or(0) {
            let Ok(s) = sessions.get_session(j) else { continue };
            if let Ok(pid) = s.get_process_id() {
                out.push((pid, matches!(s.get_state(), Ok(SessionState::Active))));
            }
        }
    }
    Ok(out)
}

/// Prefers the copy of the app that is playing, in case several are open.
fn find_process(exe: &str) -> Option<u32> {
    let procs = processes();
    let is_app = |pid: &u32| procs.get(pid).is_some_and(|p| p.exe == exe);
    let sessions = audio_sessions().unwrap_or_default();
    sessions
        .iter()
        .filter(|s| is_app(&s.0))
        .max_by_key(|s| s.1)
        .map(|s| s.0)
        .or_else(|| procs.keys().copied().find(|pid| is_app(pid)))
        .map(|pid| main_process(&procs, pid))
}

fn display_name(exe: &str) -> String {
    if let Some((_, name)) = PLAYERS.iter().find(|p| p.0 == exe) {
        return name.to_string();
    }
    let base = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut c = base.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Apps the user can pick: known players that are open, plus any normal app using audio.
/// The saved app is always included.
pub fn list_apps(saved: Option<&str>, icons: &Icons) -> Vec<MusicApp> {
    let procs = processes();
    let mut apps: Vec<MusicApp> = Vec::new();
    let playing = audio_sessions().unwrap_or_default().into_iter().map(|s| s.0).filter(|pid| *pid != 0);
    let wanted = |exe: &str| saved == Some(exe) || PLAYERS.iter().any(|k| k.0 == exe);
    let known = procs.iter().filter(|(_, p)| wanted(&p.exe)).map(|(pid, _)| *pid);
    for pid in playing.chain(known) {
        if let Some(p) = procs.get(&pid) {
            if !is_ours(&procs, pid) && !apps.iter().any(|a| a.exe == p.exe) {
                let icon = icons.get(&p.exe, Some(pid));
                // No readable icon: a Windows service or background tool, not a music player.
                if icon.is_none() && !wanted(&p.exe) {
                    continue;
                }
                apps.push(MusicApp { exe: p.exe.clone(), name: display_name(&p.exe), open: true, icon });
            }
        }
    }
    if let Some(exe) = saved.filter(|s| !apps.iter().any(|a| a.exe == *s)) {
        apps.push(MusicApp { exe: exe.into(), name: display_name(exe), open: false, icon: icons.get(exe, None) });
    }
    // Music players and browsers first, then the rest by name.
    apps.sort_by_key(|a| (PLAYERS.iter().position(|p| p.0 == a.exe).unwrap_or(usize::MAX), a.name.clone()));
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_waits_for_reserve_then_keeps_channels_in_order() {
        let tap = MusicTap::default();
        let mut r = tap.connect(1000); // reserve = 40 frames
        let frames = |n: usize| [1.0, -1.0].repeat(n);
        tap.push(&frames(39));
        r.prepare();
        assert_eq!(r.next(), (0.0, 0.0));
        tap.push(&frames(1));
        r.prepare();
        for _ in 0..40 {
            assert_eq!(r.next(), (1.0, -1.0));
        }
        assert_eq!(r.next(), (0.0, 0.0)); // ran dry: silent until refilled
        tap.push(&frames(5));
        r.prepare();
        assert_eq!(r.next(), (0.0, 0.0));
        // Too much buffered: skips ahead, still aligned.
        tap.push(&frames(200));
        r.prepare();
        assert_eq!(r.rx.slots(), 80);
        assert_eq!(r.next(), (1.0, -1.0));
    }

    #[test]
    fn finds_the_top_process_of_an_app() {
        let p = |parent, exe: &str| Process { parent, exe: exe.into() };
        let procs = HashMap::from([
            (1, p(0, "explorer.exe")),
            (2, p(1, "chrome.exe")),
            (3, p(2, "chrome.exe")),
            (4, p(3, "chrome.exe")),
        ]);
        assert_eq!(main_process(&procs, 4), 2);
        assert_eq!(main_process(&procs, 1), 1);
    }

    /// Needs a sound card. Plays a very quiet tone from another process and captures it.
    /// `cargo test -- --ignored captures_another_app`
    #[test]
    #[ignore]
    fn captures_another_app() {
        let _ = windows_core::init_mta();
        let rate = 48000u32;
        let wav = std::env::temp_dir().join(format!("nbox-tone-{}.wav", std::process::id()));
        let mut b = Vec::new();
        let n = rate * 5 * 2;
        b.extend(b"RIFF");
        b.extend((36 + n).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(n.to_le_bytes());
        for i in 0..rate * 5 {
            let x = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.01;
            b.extend(((x * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(&wav, b).unwrap();
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("(New-Object Media.SoundPlayer '{}').PlaySync()", wav.display())])
            .spawn()
            .unwrap();

        let mut heard: Vec<f32> = Vec::new();
        let start = Instant::now();
        capture(child.id(), rate, |f| {
            heard.extend(f.chunks_exact(2).map(|c| c[0]).skip_while(|s| heard_nothing(*s)));
            start.elapsed() < Duration::from_secs(9) && heard.len() < rate as usize * 3
        })
        .unwrap();
        let sessions = audio_sessions().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&wav);

        assert!(heard.len() >= rate as usize * 3, "captured only {} samples", heard.len());
        let body = &heard[rate as usize / 2..rate as usize * 5 / 2];
        let crossings = body.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((875..=885).contains(&crossings), "expected ~880 cycles in 2 s, got {crossings}");
        assert!(sessions.iter().any(|s| s.0 == child.id()));
    }

    fn heard_nothing(s: f32) -> bool {
        s.abs() < 1e-5
    }
}
