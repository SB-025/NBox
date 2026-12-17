//! Small real-time-safe DSP helpers: no allocation, no locks.

use std::sync::atomic::{AtomicU32, Ordering};

/// f32 stored in an AtomicU32 so UI threads can change values the audio thread reads.
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    #[inline]
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    #[inline]
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
    /// Keeps the largest value seen until `take` is called (peak meters).
    #[inline]
    pub fn raise(&self, v: f32) {
        if v > self.get() {
            self.set(v);
        }
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0f32.to_bits(), Ordering::Relaxed))
    }
}

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Transparent below 0.8, then a smooth knee that never exceeds 1.0.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh())
    }
}

/// Noise gate with fast attack, hold, and slow release so words don't get chopped.
pub struct Gate {
    env: f32,
    gain: f32,
    hold: u32,
    hold_len: u32,
    env_decay: f32,
    att: f32,
    rel: f32,
}

impl Gate {
    pub fn new(rate: u32) -> Self {
        let r = rate.max(1) as f32;
        Self {
            env: 0.0,
            gain: 0.0,
            hold: 0,
            hold_len: (0.25 * r) as u32,
            env_decay: (-1.0 / (0.01 * r)).exp(),
            att: 1.0 - (-1.0 / (0.002 * r)).exp(),
            rel: 1.0 - (-1.0 / (0.08 * r)).exp(),
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32, threshold: f32) -> f32 {
        self.env = x.abs().max(self.env * self.env_decay);
        if self.env >= threshold {
            self.hold = self.hold_len;
        } else if self.hold > 0 {
            self.hold -= 1;
        }
        let target = if self.hold > 0 { 1.0 } else { 0.0 };
        let coef = if target > self.gain { self.att } else { self.rel };
        self.gain += (target - self.gain) * coef;
        x * self.gain
    }
}

/// Streaming linear-interpolation resampler (mono).
pub struct LinResampler {
    step: f64,
    pos: f64,
    prev: f32,
}

impl LinResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            step: in_rate as f64 / out_rate.max(1) as f64,
            pos: 1.0,
            prev: 0.0,
        }
    }

    /// Feed one input sample; calls `out` for every output sample produced.
    #[inline]
    pub fn process<F: FnMut(f32)>(&mut self, x: f32, mut out: F) {
        while self.pos <= 1.0 {
            out(self.prev + (x - self.prev) * self.pos as f32);
            self.pos += self.step;
        }
        self.pos -= 1.0;
        self.prev = x;
    }
}
