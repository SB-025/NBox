//! Decodes an audio file fully into memory as interleaved stereo f32.

use std::{fs::File, path::Path};

use anyhow::{anyhow, Result};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    errors::Error as SymError,
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
};

pub struct Sound {
    /// Interleaved stereo samples (L, R, L, R, ...) at `rate`.
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Sound {
    #[inline]
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    /// Size in memory.
    pub fn bytes(&self) -> usize {
        self.samples.len() * std::mem::size_of::<f32>()
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate.max(1) as f64
    }
}

pub fn decode_file(path: &Path) -> Result<Sound> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| anyhow!("unsupported or corrupt audio file ({e})"))?;
    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("no audio track"))?;
    let track_id = track.id;
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| anyhow!("unsupported codec ({e})"))?;

    let mut samples: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // Skip a damaged frame rather than failing the whole file.
            Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => continue,
            Err(e) => return Err(e.into()),
        };

        let spec = *decoded.spec();
        rate = spec.rate;
        let channels = spec.channels.count();
        if channels == 0 {
            continue;
        }

        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        let data = buf.samples();

        if channels == 1 {
            samples.reserve(data.len() * 2);
            for &x in data {
                samples.push(x);
                samples.push(x);
            }
        } else {
            samples.reserve(data.len() / channels * 2);
            for f in data.chunks_exact(channels) {
                samples.push(f[0]);
                samples.push(f[1]);
            }
        }
    }

    if samples.is_empty() || rate == 0 {
        return Err(anyhow!("file contains no playable audio"));
    }
    samples.shrink_to_fit();
    Ok(Sound { samples, rate })
}
