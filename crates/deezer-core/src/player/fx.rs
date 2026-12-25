//! Real-time audio effects applied as rodio `Source` wrappers.
//!
//! All parameters live in atomics shared between the daemon and the audio
//! thread, so changes are heard immediately without recreating the sink and
//! without ever locking the audio callback.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::Source;
use serde::{Deserialize, Serialize};

/// Minimum playback speed ratio.
pub const MIN_SPEED: f32 = 0.5;
/// Maximum playback speed ratio.
pub const MAX_SPEED: f32 = 2.0;
/// Balance range (symmetric, -1 = full left, +1 = full right).
pub const MAX_BALANCE: f32 = 1.0;

/// Target RMS used by the automatic loudness estimator, in linear full scale
/// (about -18 dBFS RMS — a reasonable average music level).
const TARGET_RMS: f32 = 0.125;
/// Maximum automatic normalization gain, in dB.
const MAX_AUTO_GAIN_DB: f32 = 12.0;
/// Frames per loudness estimation window.
const ESTIMATE_WINDOW_FRAMES: u32 = 1024;

/// User-facing audio effect parameters, persisted in the config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioFxSettings {
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub balance: f32,
    #[serde(default)]
    pub mono: bool,
    #[serde(default)]
    pub normalize: bool,
}

fn default_speed() -> f32 {
    1.0
}

impl Default for AudioFxSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            balance: 0.0,
            mono: false,
            normalize: false,
        }
    }
}

impl AudioFxSettings {
    pub fn sanitize(&mut self) {
        self.speed = clamp_speed(self.speed);
        self.balance = clamp_balance(self.balance);
    }
}

pub fn clamp_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

pub fn clamp_balance(balance: f32) -> f32 {
    if balance.is_finite() {
        balance.clamp(-MAX_BALANCE, MAX_BALANCE)
    } else {
        0.0
    }
}

#[inline]
fn load_f32(atom: &AtomicU32) -> f32 {
    f32::from_bits(atom.load(Ordering::Relaxed))
}

#[inline]
fn store_f32(atom: &AtomicU32, value: f32) {
    atom.store(value.to_bits(), Ordering::Relaxed);
}

#[derive(Debug)]
struct FxShared {
    speed: AtomicU32,
    balance: AtomicU32,
    mono: AtomicBool,
    normalize: AtomicBool,
    /// Optional ReplayGain metadata gain in dB (used instead of the estimator).
    metadata_gain_db: AtomicU32,
    has_metadata_gain: AtomicBool,
}

/// Cheap-to-clone handle to the live audio effect parameters.
#[derive(Debug, Clone)]
pub struct FxHandle(Arc<FxShared>);

impl Default for FxHandle {
    fn default() -> Self {
        Self::new(&AudioFxSettings::default())
    }
}

impl FxHandle {
    pub fn new(settings: &AudioFxSettings) -> Self {
        let handle = Self(Arc::new(FxShared {
            speed: AtomicU32::new(1.0f32.to_bits()),
            balance: AtomicU32::new(0.0f32.to_bits()),
            mono: AtomicBool::new(false),
            normalize: AtomicBool::new(false),
            metadata_gain_db: AtomicU32::new(0.0f32.to_bits()),
            has_metadata_gain: AtomicBool::new(false),
        }));
        handle.apply(settings);
        handle
    }

    pub fn apply(&self, settings: &AudioFxSettings) {
        store_f32(&self.0.speed, clamp_speed(settings.speed));
        store_f32(&self.0.balance, clamp_balance(settings.balance));
        self.0.mono.store(settings.mono, Ordering::Relaxed);
        self.0
            .normalize
            .store(settings.normalize, Ordering::Relaxed);
    }

    pub fn set_speed(&self, speed: f32) {
        store_f32(&self.0.speed, clamp_speed(speed));
    }

    pub fn set_balance(&self, balance: f32) {
        store_f32(&self.0.balance, clamp_balance(balance));
    }

    pub fn set_mono(&self, mono: bool) {
        self.0.mono.store(mono, Ordering::Relaxed);
    }

    pub fn set_normalize(&self, normalize: bool) {
        self.0.normalize.store(normalize, Ordering::Relaxed);
    }

    /// Supply a gain read from metadata (ReplayGain tag). `None` falls back to
    /// the automatic loudness estimator.
    pub fn set_metadata_gain_db(&self, gain_db: Option<f32>) {
        match gain_db {
            Some(db) if db.is_finite() => {
                store_f32(&self.0.metadata_gain_db, db.clamp(-24.0, 24.0));
                self.0.has_metadata_gain.store(true, Ordering::Relaxed);
            }
            _ => {
                self.0.has_metadata_gain.store(false, Ordering::Relaxed);
            }
        }
    }

    fn speed(&self) -> f32 {
        load_f32(&self.0.speed)
    }

    fn balance(&self) -> f32 {
        load_f32(&self.0.balance)
    }

    fn mono(&self) -> bool {
        self.0.mono.load(Ordering::Relaxed)
    }

    fn normalize(&self) -> bool {
        self.0.normalize.load(Ordering::Relaxed)
    }

    fn metadata_gain(&self) -> Option<f32> {
        self.0
            .has_metadata_gain
            .load(Ordering::Relaxed)
            .then(|| load_f32(&self.0.metadata_gain_db))
    }
}

/// Gain/limiting wrapper providing normalization before the equalizer.
///
/// When normalization is enabled, uses the metadata gain if one was supplied;
/// otherwise runs a lightweight block-RMS estimator with a smoothed gain, all
/// in plain audio-thread arithmetic (no locks, no allocations per sample).
pub struct NormalizeSource<S> {
    inner: S,
    handle: FxHandle,
    channels: usize,
    channel: usize,
    window_frames: u32,
    sum_sq: f32,
    rms_sq: f32,
    current_gain: f32,
}

impl<S> NormalizeSource<S>
where
    S: Source<Item = i16>,
{
    pub fn new(inner: S, handle: FxHandle) -> Self {
        let channels = usize::from(inner.channels().max(1));
        Self {
            inner,
            handle,
            channels,
            channel: 0,
            window_frames: 0,
            sum_sq: 0.0,
            rms_sq: TARGET_RMS * TARGET_RMS,
            current_gain: 1.0,
        }
    }

    #[inline]
    fn next_gain(&mut self, sample: i16) -> f32 {
        if let Some(db) = self.handle.metadata_gain() {
            return 10f32.powf(db / 20.0);
        }
        let x = f32::from(sample) / 32768.0;
        self.sum_sq += x * x;
        self.channel += 1;
        if self.channel >= self.channels {
            self.channel = 0;
            self.window_frames += 1;
            if self.window_frames >= ESTIMATE_WINDOW_FRAMES {
                let block_sq =
                    self.sum_sq / (ESTIMATE_WINDOW_FRAMES as usize * self.channels) as f32;
                // Smooth the block estimate so abrupt transient passages don't
                // swing the gain wildly.
                self.rms_sq += (block_sq - self.rms_sq) * 0.25;
                let rms = self.rms_sq.max(1e-9).sqrt();
                let desired_db =
                    (20.0 * (TARGET_RMS / rms).log10()).clamp(-MAX_AUTO_GAIN_DB, MAX_AUTO_GAIN_DB);
                let desired = 10f32.powf(desired_db / 20.0);
                // Slow per-window approach keeps changes click-free.
                self.current_gain += (desired - self.current_gain) * 0.15;
                self.sum_sq = 0.0;
                self.window_frames = 0;
            }
        }
        self.current_gain
    }
}

impl<S> Iterator for NormalizeSource<S>
where
    S: Source<Item = i16>,
{
    type Item = i16;

    #[inline]
    fn next(&mut self) -> Option<i16> {
        let sample = self.inner.next()?;
        if !self.handle.normalize() {
            return Some(sample);
        }
        let gain = self.next_gain(sample);
        if (gain - 1.0).abs() < 1e-4 {
            return Some(sample);
        }
        let value = f32::from(sample) * gain;
        Some(value.clamp(-32768.0, 32767.0).round() as i16)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S> Source for NormalizeSource<S>
where
    S: Source<Item = i16>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        self.channel = 0;
        self.window_frames = 0;
        self.sum_sq = 0.0;
        self.rms_sq = TARGET_RMS * TARGET_RMS;
        self.current_gain = 1.0;
        Ok(())
    }
}

/// Playback speed (variable-rate linear interpolation, output sample rate kept
/// constant so live changes work), balance and mono mixing.
pub struct PlaybackFxSource<S> {
    inner: S,
    handle: FxHandle,
    channels: usize,
    sample_rate: u32,
    /// Interpolation frames around the read position.
    frame_a: Vec<f32>,
    frame_b: Vec<f32>,
    have_a: bool,
    have_b: bool,
    frac: f32,
    inner_ended: bool,
    /// Samples of the current output frame waiting to be yielded.
    out_frame: Vec<i16>,
    out_pos: usize,
}

impl<S> PlaybackFxSource<S>
where
    S: Source<Item = i16>,
{
    pub fn new(inner: S, handle: FxHandle) -> Self {
        let channels = usize::from(inner.channels().max(1));
        let sample_rate = inner.sample_rate();
        Self {
            inner,
            handle,
            channels,
            sample_rate,
            frame_a: vec![0.0; channels],
            frame_b: vec![0.0; channels],
            have_a: false,
            have_b: false,
            frac: 0.0,
            inner_ended: false,
            out_frame: Vec::with_capacity(channels),
            out_pos: 0,
        }
    }

    fn read_frame_into(&mut self, target: &mut [f32]) -> bool {
        if self.inner_ended {
            return false;
        }
        for (i, slot) in target.iter_mut().enumerate() {
            let _ = i;
            match self.inner.next() {
                Some(sample) => *slot = f32::from(sample) / 32768.0,
                None => {
                    self.inner_ended = true;
                    return false;
                }
            }
        }
        true
    }

    fn reset_interpolation(&mut self) {
        self.have_a = false;
        self.have_b = false;
        self.frac = 0.0;
        self.inner_ended = false;
        self.out_frame.clear();
        self.out_pos = 0;
    }

    /// Produce the next output frame (with balance/mono applied), or `false`
    /// when the inner source has ended.
    fn fill_next_frame(&mut self) -> bool {
        if !self.have_a {
            let mut frame = std::mem::take(&mut self.frame_a);
            self.have_a = self.read_frame_into(&mut frame);
            self.frame_a = frame;
            if !self.have_a {
                return false;
            }
            self.have_b = false;
            self.frac = 0.0;
        }
        if !self.have_b {
            let mut frame = std::mem::take(&mut self.frame_b);
            self.have_b = self.read_frame_into(&mut frame);
            self.frame_b = frame;
        }
        let frac = self.frac;
        self.out_frame.clear();
        for ch in 0..self.channels {
            let a = self.frame_a[ch];
            let b = if self.have_b { self.frame_b[ch] } else { 0.0 };
            let x = a + (b - a) * frac;
            self.out_frame.push(x_to_i16(x));
        }
        // Apply mono/balance on the collected output frame.
        self.apply_channel_fx();
        self.out_pos = 0;

        // Advance read position by the current speed ratio.
        let speed = self.handle.speed();
        self.frac += speed;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            if self.have_b {
                std::mem::swap(&mut self.frame_a, &mut self.frame_b);
                self.have_a = true;
                self.have_b = false;
            } else {
                // End of input during interpolation.
                self.have_a = false;
                break;
            }
        }
        true
    }

    fn apply_channel_fx(&mut self) {
        if self.channels < 2 {
            return;
        }
        let mono = self.handle.mono();
        let balance = self.handle.balance();
        if !mono && balance == 0.0 {
            return;
        }
        if mono {
            // Mix the first two channels; for >2 channels just fold L/R.
            let mid = (i32::from(self.out_frame[0]) + i32::from(self.out_frame[1])) / 2;
            let mid = mid.clamp(-32768, 32767) as i16;
            self.out_frame[0] = mid;
            self.out_frame[1] = mid;
        }
        if balance != 0.0 {
            let (left_gain, right_gain) = if balance > 0.0 {
                (1.0 - balance, 1.0)
            } else {
                (1.0, 1.0 + balance)
            };
            self.out_frame[0] = scale_i16(self.out_frame[0], left_gain);
            self.out_frame[1] = scale_i16(self.out_frame[1], right_gain);
        }
    }
}

#[inline]
fn x_to_i16(x: f32) -> i16 {
    (x * 32768.0).clamp(-32768.0, 32767.0).round() as i16
}

#[inline]
fn scale_i16(sample: i16, gain: f32) -> i16 {
    if (gain - 1.0).abs() < 1e-5 {
        sample
    } else {
        (f32::from(sample) * gain).clamp(-32768.0, 32767.0).round() as i16
    }
}

impl<S> Iterator for PlaybackFxSource<S>
where
    S: Source<Item = i16>,
{
    type Item = i16;

    #[inline]
    fn next(&mut self) -> Option<i16> {
        if self.out_pos >= self.out_frame.len() {
            if !self.fill_next_frame() {
                return None;
            }
        }
        let sample = self.out_frame[self.out_pos];
        self.out_pos += 1;
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S> Source for PlaybackFxSource<S>
where
    S: Source<Item = i16>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        self.reset_interpolation();
        Ok(())
    }
}

#[derive(Debug)]
struct FadeShared {
    current: AtomicU32,
    target: AtomicU32,
    step: AtomicU32,
}

/// Sample-accurate gain ramp shared with a [`FadeSource`].
#[derive(Debug, Clone)]
pub struct FadeHandle(Arc<FadeShared>);

impl FadeHandle {
    pub fn new(initial_gain: f32) -> Self {
        let g = initial_gain.clamp(0.0, 1.0);
        Self(Arc::new(FadeShared {
            current: AtomicU32::new(g.to_bits()),
            target: AtomicU32::new(g.to_bits()),
            step: AtomicU32::new(1.0f32.to_bits()),
        }))
    }

    pub fn set_instant(&self, gain: f32) {
        let g = gain.clamp(0.0, 1.0);
        store_f32(&self.0.current, g);
        store_f32(&self.0.target, g);
    }

    /// Ramp linearly to `target` over `secs` seconds at `sample_rate`.
    pub fn ramp_to(&self, target: f32, secs: f32, sample_rate: u32) {
        let target = target.clamp(0.0, 1.0);
        let secs = secs.max(0.001);
        let step = 1.0 / (secs * sample_rate.max(1) as f32);
        store_f32(&self.0.target, target);
        store_f32(&self.0.step, step);
    }

    fn target(&self) -> f32 {
        load_f32(&self.0.target)
    }

    fn step(&self) -> f32 {
        load_f32(&self.0.step)
    }

    fn current(&self) -> f32 {
        load_f32(&self.0.current)
    }

    fn update(&self, value: f32) {
        store_f32(&self.0.current, value);
    }
}

/// Applies a sample-accurate gain/ramp to the wrapped source (used for
/// gapless/crossfade transitions and fade-out cleanup).
pub struct FadeSource<S> {
    inner: S,
    handle: FadeHandle,
    channels: usize,
    channel: usize,
    gain: f32,
}

impl<S> FadeSource<S>
where
    S: Source<Item = i16>,
{
    pub fn new(inner: S, handle: FadeHandle) -> Self {
        let channels = usize::from(inner.channels().max(1));
        let gain = handle.current();
        Self {
            inner,
            handle,
            channels,
            channel: 0,
            gain,
        }
    }

    pub fn handle(&self) -> FadeHandle {
        self.handle.clone()
    }
}

impl<S> Iterator for FadeSource<S>
where
    S: Source<Item = i16>,
{
    type Item = i16;

    #[inline]
    fn next(&mut self) -> Option<i16> {
        let sample = self.inner.next()?;
        if self.channel == 0 {
            // Pick up instant gain changes (e.g. a crossfade source reset to
            // 0 before its first sample, or a preamp/fade reset).
            let current = self.handle.current();
            if (current - self.gain).abs() > 1e-6 {
                self.gain = current;
            }
            let target = self.handle.target();
            if self.gain != target {
                let step = self.handle.step();
                if self.gain < target {
                    self.gain = (self.gain + step).min(target);
                } else {
                    self.gain = (self.gain - step).max(target);
                }
            }
            self.handle.update(self.gain);
        }
        self.channel = (self.channel + 1) % self.channels;
        if (self.gain - 1.0).abs() < 1e-5 {
            Some(sample)
        } else if self.gain <= 0.0 {
            Some(0)
        } else {
            Some(scale_i16(sample, self.gain))
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S> Source for FadeSource<S>
where
    S: Source<Item = i16>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn sine(freq: f32, fs: u32, secs: f32, amp: f32) -> Vec<i16> {
        let n = (fs as f32 * secs) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / fs as f32;
                ((2.0 * std::f32::consts::PI * freq * t).sin() * amp) as i16
            })
            .collect()
    }

    fn stereo_sine(freq: f32, fs: u32, secs: f32, amp_l: f32, amp_r: f32) -> Vec<i16> {
        let n = (fs as f32 * secs) as usize;
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / fs as f32;
            let s = (2.0 * std::f32::consts::PI * freq * t).sin();
            out.push((s * amp_l) as i16);
            out.push((s * amp_r) as i16);
        }
        out
    }

    fn rms(samples: &[i16]) -> f32 {
        let sum: f32 = samples.iter().map(|&s| f32::from(s).powi(2)).sum();
        (sum / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn speed_one_is_passthrough() {
        let input = sine(1000.0, 44_100, 0.1, 10_000.0);
        let src = SamplesBuffer::new(1, 44_100, input.clone());
        let handle = FxHandle::default();
        let out: Vec<i16> = PlaybackFxSource::new(src, handle).collect();
        assert_eq!(out, input);
    }

    #[test]
    fn double_speed_halves_sample_count() {
        let input = sine(1000.0, 44_100, 0.2, 10_000.0);
        let src = SamplesBuffer::new(1, 44_100, input);
        let mut settings = AudioFxSettings {
            speed: 2.0,
            ..Default::default()
        };
        settings.sanitize();
        let handle = FxHandle::new(&settings);
        let out: Vec<i16> = PlaybackFxSource::new(src, handle).collect();
        let expected = 44_100usize * 2 / 10 / 2; // 0.2 s at 44.1 kHz played at 2x
        assert!(
            (out.len() as i64 - expected as i64).abs() <= 4,
            "len = {}, expected ~{expected}",
            out.len()
        );
    }

    #[test]
    fn mono_mixes_channels() {
        let input = stereo_sine(440.0, 44_100, 0.1, 20_000.0, 0.0);
        let src = SamplesBuffer::new(2, 44_100, input);
        let handle = FxHandle::default();
        handle.set_mono(true);
        let out: Vec<i16> = PlaybackFxSource::new(src, handle).collect();
        // Both channels should now be equal in the second half (after initial frame).
        let start = (out.len() / 2) & !1;
        for pair in out[start..].as_chunks::<2>().0 {
            assert_eq!(pair[0], pair[1]);
        }
    }

    #[test]
    fn balance_mutes_right_at_full_right() {
        let input = stereo_sine(440.0, 44_100, 0.1, 10_000.0, 10_000.0);
        let src = SamplesBuffer::new(2, 44_100, input);
        let handle = FxHandle::default();
        handle.set_balance(1.0);
        let out: Vec<i16> = PlaybackFxSource::new(src, handle).collect();
        let left: Vec<i16> = out.as_chunks::<2>().0.iter().map(|c| c[0]).collect();
        let right: Vec<i16> = out.as_chunks::<2>().0.iter().map(|c| c[1]).collect();
        assert_eq!(rms(&left), 0.0);
        assert!(rms(&right) > 1000.0);
    }

    #[test]
    fn normalize_boosts_quiet_signal() {
        let input = sine(1000.0, 44_100, 2.0, 1000.0);
        let src = SamplesBuffer::new(1, 44_100, input.clone());
        let handle = FxHandle::default();
        handle.set_normalize(true);
        let out: Vec<i16> = NormalizeSource::new(src, handle).collect();
        let before = rms(&input);
        let after = rms(&out[out.len() / 2..]);
        assert!(after > before * 1.5, "after={after} before={before}");
    }

    #[test]
    fn normalize_disabled_is_bit_exact() {
        let input = sine(1000.0, 44_100, 0.1, 1000.0);
        let src = SamplesBuffer::new(1, 44_100, input.clone());
        let out: Vec<i16> = NormalizeSource::new(src, FxHandle::default()).collect();
        assert_eq!(out, input);
    }

    #[test]
    fn fade_ramp_reaches_target() {
        let input = sine(1000.0, 44_100, 0.2, 10_000.0);
        let src = SamplesBuffer::new(1, 44_100, input);
        let handle = FadeHandle::new(1.0);
        handle.ramp_to(0.0, 0.05, 44_100);
        let mut fade = FadeSource::new(src, handle.clone());
        let first: Vec<i16> = fade.by_ref().take(4410).collect();
        let early_rms = rms(&first[..200]);
        let tail_rms = rms(&first[3000..]);
        assert!(tail_rms < early_rms * 0.25, "fade should reduce amplitude");
        assert_eq!(handle.current(), 0.0);
        // Mid-point of a 0.05s ramp at 44.1 kHz is ~2205 samples.
        let mut mid = FadeSource::new(SamplesBuffer::new(1, 44_100, vec![1000i16; 4410]), {
            let h = FadeHandle::new(1.0);
            h.ramp_to(0.0, 0.05, 44_100);
            h
        });
        let _ = mid.by_ref().take(2205).count();
        assert!(mid.handle().current() < 0.5);
    }
}
