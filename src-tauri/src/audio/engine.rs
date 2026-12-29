//! The audio engine.
//!
//! ```text
//!  Mic ──(gate, resample)──ring──┐
//!                                ├─► mixer ─► virtual cable ("CABLE Input")  → teammates
//!  Music app (music.rs) ───ring──┤
//!  Sounds (in RAM) ──────────────┤
//!                                └─► mixer ─► headphones (monitor)           → you
//! ```
//!
//! cpal streams are not `Send`, so they all live on one dedicated thread. The UI talks
//! to that thread with a control channel (rebuild streams, list devices) and to the
//! running audio callbacks through lock-free ring buffers and atomics.

use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc, Arc, Mutex,
};
use std::thread;

use anyhow::{bail, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;

use super::decoder::Sound;
use super::music::{self, MusicTap};
use super::dsp::{db_to_lin, soft_clip, AtomicF32, Gate, LinResampler};

/// Values the UI changes and the audio callbacks read.
pub struct Shared {
    pub mic_gain: AtomicF32,
    pub sound_gain: AtomicF32,
    pub monitor_gain: AtomicF32,
    pub gate_db: AtomicF32,
    pub mic_enabled: AtomicBool,
    pub monitor_enabled: AtomicBool,
    pub mic_level: AtomicF32,
    pub out_level: AtomicF32,
    /// A running stream died (device unplugged, disabled, format changed).
    pub stream_lost: AtomicBool,
    pub music_gain: AtomicF32,
    pub music_level: AtomicF32,
    pub music: MusicTap,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            mic_gain: AtomicF32::new(1.0),
            sound_gain: AtomicF32::new(0.8),
            monitor_gain: AtomicF32::new(0.6),
            gate_db: AtomicF32::new(-50.0),
            mic_enabled: AtomicBool::new(true),
            monitor_enabled: AtomicBool::new(true),
            mic_level: AtomicF32::new(0.0),
            out_level: AtomicF32::new(0.0),
            stream_lost: AtomicBool::new(false),
            music_gain: AtomicF32::new(0.5),
            music_level: AtomicF32::new(0.0),
            music: MusicTap::default(),
        }
    }
}

#[derive(Clone)]
pub enum Cmd {
    Play { id: u64, sound: Arc<Sound>, gain: f32 },
    Stop { id: u64 },
    StopAll,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub mic: Option<String>,
    pub cable: Option<String>,
    pub monitor: Option<String>,
    pub cable_rate: u32,
    pub errors: Vec<String>,
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct DeviceList {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// Device names; `None` = pick automatically.
#[derive(Clone, Default)]
pub struct DeviceChoice {
    pub mic: Option<String>,
    pub cable: Option<String>,
    pub monitor: Option<String>,
}

enum Ctl {
    Configure(DeviceChoice, mpsc::Sender<EngineStatus>),
    List(mpsc::Sender<DeviceList>),
    Shutdown(mpsc::Sender<()>),
}

pub struct Engine {
    ctl: Mutex<mpsc::Sender<Ctl>>,
    producers: Arc<Mutex<Vec<Producer<Cmd>>>>,
    pub shared: Arc<Shared>,
}

impl Engine {
    pub fn start(shared: Arc<Shared>) -> Self {
        let (tx, rx) = mpsc::channel();
        let producers = Arc::new(Mutex::new(Vec::new()));
        let (p, s) = (producers.clone(), shared.clone());
        thread::Builder::new()
            .name("nbox-audio".into())
            .spawn(move || engine_thread(rx, p, s))
            .expect("failed to start audio thread");
        music::start(shared.clone());
        Self { ctl: Mutex::new(tx), producers, shared }
    }

    /// (Re)builds all streams. Blocks until done.
    pub fn configure(&self, choice: DeviceChoice) -> EngineStatus {
        let (tx, rx) = mpsc::channel();
        if self.ctl.lock().unwrap().send(Ctl::Configure(choice, tx)).is_err() {
            return EngineStatus { errors: vec!["Audio thread stopped".into()], ..Default::default() };
        }
        rx.recv().unwrap_or_default()
    }

    pub fn devices(&self) -> DeviceList {
        let (tx, rx) = mpsc::channel();
        if self.ctl.lock().unwrap().send(Ctl::List(tx)).is_err() {
            return DeviceList::default();
        }
        rx.recv().unwrap_or_default()
    }

    /// Stops and releases every stream (before the cable device is disabled).
    pub fn shutdown(&self) {
        let (tx, rx) = mpsc::channel();
        if self.ctl.lock().unwrap().send(Ctl::Shutdown(tx)).is_ok() {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
        }
    }

    /// Sends a command to every running mixer (cable + monitor).
    pub fn send(&self, cmd: Cmd) {
        for p in self.producers.lock().unwrap().iter_mut() {
            let _ = p.push(cmd.clone());
        }
    }
}

fn engine_thread(rx: mpsc::Receiver<Ctl>, producers: Arc<Mutex<Vec<Producer<Cmd>>>>, shared: Arc<Shared>) {
    let host = cpal::default_host();
    let mut streams: Vec<cpal::Stream> = Vec::new();
    while let Ok(msg) = rx.recv() {
        match msg {
            Ctl::List(reply) => {
                let _ = reply.send(list_devices(&host));
            }
            Ctl::Configure(choice, reply) => {
                streams.clear(); // dropping a cpal::Stream stops it
                producers.lock().unwrap().clear();
                shared.music.disconnect();
                shared.stream_lost.store(false, Relaxed); // the old streams are gone
                let mut status = EngineStatus::default();
                build_graph(&host, &choice, &shared, &producers, &mut streams, &mut status);
                let _ = reply.send(status);
            }
            Ctl::Shutdown(reply) => {
                streams.clear();
                producers.lock().unwrap().clear();
                shared.music.disconnect();
                let _ = reply.send(());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Device selection
// ---------------------------------------------------------------------------

fn dev_name(d: &cpal::Device) -> String {
    d.name().unwrap_or_else(|_| "Unknown device".into())
}

fn is_virtual_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("cable in") || n.contains("cable output") || n.contains("vb-audio")
}

/// True if the virtual cable's playback side is visible to Windows audio.
pub fn has_cable(list: &DeviceList) -> bool {
    list.outputs.iter().any(|n| {
        let n = n.to_lowercase();
        n.contains("cable input") || n.contains("vb-audio virtual cable")
    })
}

fn list_devices(host: &cpal::Host) -> DeviceList {
    DeviceList {
        inputs: host.input_devices().map(|it| it.map(|d| dev_name(&d)).collect()).unwrap_or_default(),
        outputs: host.output_devices().map(|it| it.map(|d| dev_name(&d)).collect()).unwrap_or_default(),
    }
}

fn find_output(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    host.output_devices().ok()?.find(|d| dev_name(d) == name)
}

fn find_input(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    host.input_devices().ok()?.find(|d| dev_name(d) == name)
}

fn pick_cable(host: &cpal::Host, wanted: Option<&str>, status: &mut EngineStatus) -> Option<cpal::Device> {
    if let Some(w) = wanted {
        if let Some(d) = find_output(host, w) {
            return Some(d);
        }
        status.errors.push(format!("Saved cable device \"{w}\" not found, using auto-detect."));
    }
    // Newer VB-Cable packs name the playback side "Speakers (VB-Audio Virtual Cable)",
    // older ones "CABLE Input (...)". Prefer the 2-channel device over "CABLE In 16 Ch".
    let candidates: Vec<cpal::Device> = host
        .output_devices()
        .ok()?
        .filter(|d| {
            let n = dev_name(d).to_lowercase();
            n.contains("cable input") || n.contains("vb-audio virtual cable") || n.contains("cable in ")
        })
        .collect();
    let idx = candidates
        .iter()
        .position(|d| !dev_name(d).to_lowercase().contains("16 ch"))
        .unwrap_or(0);
    candidates.into_iter().nth(idx)
}

fn pick_mic(host: &cpal::Host, wanted: Option<&str>, status: &mut EngineStatus) -> Option<cpal::Device> {
    if let Some(w) = wanted {
        if let Some(d) = find_input(host, w) {
            return Some(d);
        }
        status.errors.push(format!("Saved microphone \"{w}\" not found, using default."));
    }
    // Never pick the cable's own output as mic: that would loop the audio back.
    if let Some(d) = host.default_input_device() {
        if !is_virtual_cable(&dev_name(&d)) {
            return Some(d);
        }
    }
    host.input_devices().ok()?.find(|d| !is_virtual_cable(&dev_name(d)))
}

fn pick_monitor(host: &cpal::Host, wanted: Option<&str>, status: &mut EngineStatus) -> Option<cpal::Device> {
    if let Some(w) = wanted {
        if let Some(d) = find_output(host, w) {
            return Some(d);
        }
        status.errors.push(format!("Saved headphone device \"{w}\" not found, using default."));
    }
    if let Some(d) = host.default_output_device() {
        if !is_virtual_cable(&dev_name(&d)) {
            return Some(d);
        }
    }
    host.output_devices().ok()?.find(|d| !is_virtual_cable(&dev_name(d)))
}

// ---------------------------------------------------------------------------
// Graph construction
// ---------------------------------------------------------------------------

fn build_graph(
    host: &cpal::Host,
    choice: &DeviceChoice,
    shared: &Arc<Shared>,
    producers: &Arc<Mutex<Vec<Producer<Cmd>>>>,
    streams: &mut Vec<cpal::Stream>,
    status: &mut EngineStatus,
) {
    match pick_cable(host, choice.cable.as_deref(), status) {
        None => status.errors.push(
            "Virtual cable not found. Install VB-Audio Virtual Cable, then click Retry.".into(),
        ),
        Some(cable) => {
            if let Err(e) = build_cable_and_mic(host, &cable, choice, shared, producers, streams, status) {
                status.errors.push(format!("Virtual cable: {e:#}"));
            }
        }
    }

    if let Some(mon) = pick_monitor(host, choice.monitor.as_deref(), status) {
        let name = dev_name(&mon);
        if status.cable.as_deref() == Some(name.as_str()) {
            status.errors.push("Headphones can't be the same device as the virtual cable.".into());
        } else {
            match build_monitor(&mon, shared, producers) {
                Ok(s) => {
                    streams.push(s);
                    status.monitor = Some(name);
                }
                Err(e) => status.errors.push(format!("Headphones: {e:#}")),
            }
        }
    }
}

fn build_cable_and_mic(
    host: &cpal::Host,
    cable: &cpal::Device,
    choice: &DeviceChoice,
    shared: &Arc<Shared>,
    producers: &Arc<Mutex<Vec<Producer<Cmd>>>>,
    streams: &mut Vec<cpal::Stream>,
    status: &mut EngineStatus,
) -> Result<()> {
    let (cfg, fmt) = output_config(cable)?;
    let rate = cfg.sample_rate.0;
    let ch = cfg.channels as usize;

    // Mic samples arrive already resampled to the cable's rate.
    let (mic_tx, mut mic_rx) = RingBuffer::<f32>::new(rate as usize);
    let (cmd_tx, cmd_rx) = RingBuffer::<Cmd>::new(256);
    let mut mixer = Mixer::new(cmd_rx, rate);
    let mut music = shared.music.connect(rate);

    // Keep mic latency between ~20 and ~80 ms; drop the excess if clocks drift apart.
    let target = (rate as f64 * 0.02) as usize;
    let max = (rate as f64 * 0.08) as usize;

    let sh = shared.clone();
    let render = move |buf: &mut [f32]| {
        mixer.poll();
        let avail = mic_rx.slots();
        if avail > max {
            if let Ok(chunk) = mic_rx.read_chunk(avail - target) {
                chunk.commit_all();
            }
        }
        music.prepare();
        let music_gain = sh.music_gain.get();
        let sound_gain = sh.sound_gain.get();
        let mic_gain = if sh.mic_enabled.load(Relaxed) { sh.mic_gain.get() } else { 0.0 };
        let mut peak = 0f32;
        for frame in buf.chunks_mut(ch) {
            let (l, r) = mixer.next();
            let m = mic_rx.pop().unwrap_or(0.0) * mic_gain;
            let (ml, mr) = music.next();
            let l = soft_clip(l * sound_gain + ml * music_gain + m);
            let r = soft_clip(r * sound_gain + mr * music_gain + m);
            peak = peak.max(l.abs()).max(r.abs());
            write_frame(frame, l, r);
        }
        mixer.gc();
        sh.out_level.raise(peak);
    };

    let stream = build_output(cable, &cfg, fmt, shared, render).inspect_err(|_| shared.music.disconnect())?;
    producers.lock().unwrap().push(cmd_tx);
    streams.push(stream);
    status.cable = Some(dev_name(cable));
    status.cable_rate = rate;

    match pick_mic(host, choice.mic.as_deref(), status) {
        None => status.errors.push("No microphone found.".into()),
        Some(mic) => match build_mic(&mic, rate, mic_tx, shared) {
            Ok(s) => {
                streams.push(s);
                status.mic = Some(dev_name(&mic));
            }
            Err(e) => status.errors.push(format!("Microphone: {e:#}")),
        },
    }
    Ok(())
}

fn build_mic(dev: &cpal::Device, out_rate: u32, mut tx: Producer<f32>, shared: &Arc<Shared>) -> Result<cpal::Stream> {
    let sc = dev.default_input_config()?;
    let fmt = sc.sample_format();
    let cfg: StreamConfig = sc.into();
    let ch = (cfg.channels as usize).max(1);
    let mut gate = Gate::new(cfg.sample_rate.0);
    let mut rs = LinResampler::new(cfg.sample_rate.0, out_rate);
    let sh = shared.clone();

    let render = move |data: &[f32]| {
        let gate_db = sh.gate_db.get();
        let thr = if gate_db <= -90.0 { 0.0 } else { db_to_lin(gate_db) };
        let mut peak = 0f32;
        for frame in data.chunks(ch) {
            let x = frame.iter().sum::<f32>() / ch as f32;
            peak = peak.max(x.abs());
            let y = gate.process(x, thr);
            rs.process(y, |s| {
                let _ = tx.push(s);
            });
        }
        sh.mic_level.raise(peak);
    };
    build_input(dev, &cfg, fmt, shared, render)
}

fn build_monitor(
    dev: &cpal::Device,
    shared: &Arc<Shared>,
    producers: &Arc<Mutex<Vec<Producer<Cmd>>>>,
) -> Result<cpal::Stream> {
    let (cfg, fmt) = output_config(dev)?;
    let ch = cfg.channels as usize;
    let (cmd_tx, cmd_rx) = RingBuffer::<Cmd>::new(256);
    let mut mixer = Mixer::new(cmd_rx, cfg.sample_rate.0);
    let sh = shared.clone();

    let render = move |buf: &mut [f32]| {
        mixer.poll();
        let g = if sh.monitor_enabled.load(Relaxed) { sh.monitor_gain.get() } else { 0.0 };
        for frame in buf.chunks_mut(ch) {
            let (l, r) = mixer.next();
            write_frame(frame, soft_clip(l * g), soft_clip(r * g));
        }
        mixer.gc();
    };
    let stream = build_output(dev, &cfg, fmt, shared, render)?;
    producers.lock().unwrap().push(cmd_tx);
    Ok(stream)
}

#[inline]
fn write_frame(frame: &mut [f32], l: f32, r: f32) {
    match frame.len() {
        0 => {}
        1 => frame[0] = (l + r) * 0.5,
        _ => {
            frame[0] = l;
            frame[1] = r;
            for x in &mut frame[2..] {
                *x = 0.0;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Mixer: one per output stream, each runs at its own device's sample rate
// ---------------------------------------------------------------------------

struct Voice {
    id: u64,
    sound: Arc<Sound>,
    pos: f64,
    step: f64,
    gain: f32,
    done: bool,
}

struct Mixer {
    voices: Vec<Voice>,
    cmds: Consumer<Cmd>,
    rate: f64,
}

impl Mixer {
    fn new(cmds: Consumer<Cmd>, rate: u32) -> Self {
        Self { voices: Vec::with_capacity(64), cmds, rate: rate as f64 }
    }

    fn poll(&mut self) {
        while let Ok(cmd) = self.cmds.pop() {
            match cmd {
                Cmd::Play { id, sound, gain } => {
                    // Re-triggering a sound restarts it instead of stacking copies.
                    self.voices.retain(|v| v.id != id);
                    let step = sound.rate as f64 / self.rate;
                    if self.voices.len() < self.voices.capacity() {
                        self.voices.push(Voice { id, sound, pos: 0.0, step, gain, done: false });
                    }
                }
                Cmd::Stop { id } => self.voices.retain(|v| v.id != id),
                Cmd::StopAll => self.voices.clear(),
            }
        }
    }

    /// Next stereo frame of all playing sounds (linear-interpolated resampling).
    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let (mut l, mut r) = (0f32, 0f32);
        for v in self.voices.iter_mut() {
            let i = v.pos as usize;
            if i + 1 >= v.sound.frames() {
                v.done = true;
                continue;
            }
            let f = (v.pos - i as f64) as f32;
            let s = &v.sound.samples;
            let a = i * 2;
            l += (s[a] + (s[a + 2] - s[a]) * f) * v.gain;
            r += (s[a + 1] + (s[a + 3] - s[a + 1]) * f) * v.gain;
            v.pos += v.step;
        }
        (l, r)
    }

    fn gc(&mut self) {
        self.voices.retain(|v| !v.done);
    }
}

// ---------------------------------------------------------------------------
// cpal stream builders (convert any device sample format <-> f32)
// ---------------------------------------------------------------------------

/// cpal stops a stream after an error; the flag makes NBox rebuild the streams.
fn on_stream_error(shared: &Arc<Shared>, kind: &'static str) -> impl FnMut(cpal::StreamError) + Send + 'static {
    let sh = shared.clone();
    move |e| {
        eprintln!("[nbox] {kind} stream error: {e}");
        sh.stream_lost.store(true, Relaxed);
    }
}

fn output_config(dev: &cpal::Device) -> Result<(StreamConfig, SampleFormat)> {
    let c = dev.default_output_config()?;
    Ok((c.config(), c.sample_format()))
}

fn build_output<F>(dev: &cpal::Device, cfg: &StreamConfig, fmt: SampleFormat, shared: &Arc<Shared>, render: F) -> Result<cpal::Stream>
where
    F: FnMut(&mut [f32]) + Send + 'static,
{
    let stream = match fmt {
        SampleFormat::F32 => output_typed::<f32, F>(dev, cfg, shared, render)?,
        SampleFormat::I16 => output_typed::<i16, F>(dev, cfg, shared, render)?,
        SampleFormat::U16 => output_typed::<u16, F>(dev, cfg, shared, render)?,
        SampleFormat::I32 => output_typed::<i32, F>(dev, cfg, shared, render)?,
        f => bail!("unsupported output sample format {f:?}"),
    };
    stream.play()?;
    Ok(stream)
}

fn output_typed<T, F>(dev: &cpal::Device, cfg: &StreamConfig, shared: &Arc<Shared>, mut render: F) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
    F: FnMut(&mut [f32]) + Send + 'static,
{
    let mut scratch = vec![0f32; 16384];
    let stream = dev.build_output_stream(
        cfg,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            if scratch.len() < data.len() {
                scratch.resize(data.len(), 0.0);
            }
            let buf = &mut scratch[..data.len()];
            render(buf);
            for (o, s) in data.iter_mut().zip(buf.iter()) {
                *o = T::from_sample(*s);
            }
        },
        on_stream_error(shared, "output"),
        None,
    )?;
    Ok(stream)
}

fn build_input<F>(dev: &cpal::Device, cfg: &StreamConfig, fmt: SampleFormat, shared: &Arc<Shared>, render: F) -> Result<cpal::Stream>
where
    F: FnMut(&[f32]) + Send + 'static,
{
    let stream = match fmt {
        SampleFormat::F32 => input_typed::<f32, F>(dev, cfg, shared, render)?,
        SampleFormat::I16 => input_typed::<i16, F>(dev, cfg, shared, render)?,
        SampleFormat::U16 => input_typed::<u16, F>(dev, cfg, shared, render)?,
        SampleFormat::I32 => input_typed::<i32, F>(dev, cfg, shared, render)?,
        f => bail!("unsupported input sample format {f:?}"),
    };
    stream.play()?;
    Ok(stream)
}

fn input_typed<T, F>(dev: &cpal::Device, cfg: &StreamConfig, shared: &Arc<Shared>, mut render: F) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
    F: FnMut(&[f32]) + Send + 'static,
{
    let mut scratch = vec![0f32; 16384];
    let stream = dev.build_input_stream(
        cfg,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            if scratch.len() < data.len() {
                scratch.resize(data.len(), 0.0);
            }
            let buf = &mut scratch[..data.len()];
            for (o, s) in buf.iter_mut().zip(data.iter()) {
                *o = f32::from_sample(*s);
            }
            render(buf);
        },
        on_stream_error(shared, "input"),
        None,
    )?;
    Ok(stream)
}
