use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::{self, Device};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use tracing::{debug, info, warn};

use crate::api::models::{AudioQuality, DeezerError, TrackData};
use crate::player::eq::{EqHandle, Equalizer};
use crate::player::flac::{self, FlacDecoder};
use crate::player::fx::{FadeHandle, FadeSource, FxHandle, NormalizeSource, PlaybackFxSource};
use crate::player::state::{PlaybackStatus, PlayerState};
use crate::player::stream::{StreamHandle, StreamReader};

/// Audio handed to the engine: a fully downloaded file (offline tracks,
/// podcast episodes) or a track still streaming from the CDN.
pub enum AudioInput {
    Bytes(Cursor<Arc<[u8]>>),
    Stream(StreamReader),
}

impl From<Vec<u8>> for AudioInput {
    fn from(data: Vec<u8>) -> Self {
        Self::Bytes(Cursor::new(Arc::from(data)))
    }
}

impl From<StreamReader> for AudioInput {
    fn from(reader: StreamReader) -> Self {
        Self::Stream(reader)
    }
}

/// Radix-2 FFT over a power-of-two window. Returns magnitudes for each bin.
/// Used by the visualizer; no external crate is needed (Cooley-Tukey).
pub struct FftMagnitudes {
    pub bins: Arc<Vec<f32>>,
}

impl AudioInput {
    /// Size for logs: the full length for downloaded audio, `None` while streaming.
    pub fn known_len(&self) -> Option<usize> {
        match self {
            Self::Bytes(c) => Some(c.get_ref().len()),
            Self::Stream(_) => None,
        }
    }

    /// Bytes readable without waiting: everything for a downloaded file, what
    /// has arrived so far for a stream.
    pub fn available_len(&self) -> u64 {
        match self {
            Self::Bytes(c) => c.get_ref().len() as u64,
            Self::Stream(s) => s.available_len(),
        }
    }

    fn stream_handle(&self) -> Option<StreamHandle> {
        match self {
            Self::Bytes(_) => None,
            Self::Stream(s) => Some(s.handle()),
        }
    }
}

impl Read for AudioInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Bytes(c) => c.read(buf),
            Self::Stream(s) => s.read(buf),
        }
    }
}

impl Seek for AudioInput {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Bytes(c) => c.seek(pos),
            Self::Stream(s) => s.seek(pos),
        }
    }
}

type BoxSource = Box<dyn Source<Item = i16> + Send>;

/// Maximum number of PCM samples kept for FFT visualization (a power of two
/// above the FFT window; older samples are dropped once the buffer grows past
/// twice this size).
const PCM_CAPTURE_CAP: usize = 8192;

/// Source that tees each sample into a shared buffer for FFT visualization.
struct TappingSource {
    inner: BoxSource,
    samples: Arc<std::sync::Mutex<Vec<i16>>>,
    enabled: Arc<AtomicBool>,
}

impl rodio::source::Source for TappingSource {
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

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
    }
}

impl Iterator for TappingSource {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        let sample = self.inner.next()?;
        if self.enabled.load(Ordering::Relaxed) {
            if let Ok(mut samples) = self.samples.lock() {
                if samples.len() >= PCM_CAPTURE_CAP * 2 {
                    let excess = samples.len() - PCM_CAPTURE_CAP;
                    samples.drain(..excess);
                }
                samples.push(sample);
            }
        }
        Some(sample)
    }
}

/// Source that ends as soon as its flag is set. Lets a track queued for a
/// gapless transition be dropped without touching the one playing.
struct Cancellable<S> {
    inner: S,
    cancelled: Arc<AtomicBool>,
}

impl<S: Iterator> Iterator for Cancellable<S> {
    type Item = S::Item;

    fn next(&mut self) -> Option<S::Item> {
        if self.cancelled.load(Ordering::Relaxed) {
            return None;
        }
        self.inner.next()
    }
}

impl<S: Source<Item = i16>> Source for Cancellable<S> {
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

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
    }
}

/// Where the current track's audio can be reopened after a hot output-device
/// switch (or during a seek in the new stream).
#[derive(Clone)]
enum AudioBacking {
    Bytes(Arc<[u8]>),
    Stream(StreamHandle),
}

struct QueuedTrack {
    track: TrackData,
    quality: AudioQuality,
    stream: Option<StreamHandle>,
    cancelled: Arc<AtomicBool>,
    fade: FadeHandle,
    sample_rate: u32,
    /// Decoded source kept aside when a crossfade will be needed; `None` once
    /// appended to the current sink (gapless 0 s mode).
    source: Option<BoxSource>,
    /// Queued behind the current sink for sample-exact gapless playback.
    appended: bool,
    /// Crossfade to this track has started (it is now the active sink).
    started: bool,
}

struct FadingSink {
    sink: Sink,
    handle: FadeHandle,
    until: Instant,
    stream: Option<StreamHandle>,
}

/// List the names of the available audio output devices.
pub fn output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    if let Ok(devices) = host.output_devices() {
        for device in devices {
            if let Ok(name) = device.name() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    if let Some(default) = host.default_output_device().and_then(|d| d.name().ok()) {
        if let Some(pos) = names.iter().position(|n| n == &default) {
            if pos != 0 {
                let name = names.remove(pos);
                names.insert(0, name);
            }
        } else {
            names.insert(0, default);
        }
    }
    names
}

fn find_output_device(name: Option<&str>) -> Result<Device, DeezerError> {
    let host = cpal::default_host();
    match name {
        None => host
            .default_output_device()
            .ok_or_else(|| DeezerError::Playback("No default audio output device".into())),
        Some(target) => {
            if let Ok(devices) = host.output_devices() {
                for device in devices {
                    if device.name().ok().as_deref() == Some(target) {
                        return Ok(device);
                    }
                }
            }
            Err(DeezerError::Playback(format!(
                "Audio output device not found: {target}"
            )))
        }
    }
}

/// Select the configured output device, falling back to the system default
/// when the stored device is no longer available.
fn open_output_stream(
    preferred: Option<&str>,
) -> Result<(OutputStream, OutputStreamHandle), DeezerError> {
    if let Some(name) = preferred {
        match find_output_device(Some(name)).and_then(|d| {
            OutputStream::try_from_device(&d).map_err(|e| DeezerError::Playback(e.to_string()))
        }) {
            Ok(pair) => return Ok(pair),
            Err(e) => {
                warn!(device = name, err = %e, "configured output device unavailable, falling back to default");
            }
        }
    }
    OutputStream::try_default().map_err(|e| DeezerError::Playback(e.to_string()))
}

pub struct PlayerEngine {
    state: Arc<Mutex<PlayerState>>,
    _stream: OutputStream,
    stream_handle: OutputStreamHandle,
    sink: Sink,
    eq: EqHandle,
    fx: FxHandle,
    /// Download behind the current track, when it is streamed from the CDN.
    stream: Option<StreamHandle>,
    /// Fade handle of the current active track.
    active_fade: FadeHandle,
    active_sample_rate: u32,
    /// Backing of the current track so it can be reopened after a device switch.
    backing: Option<AudioBacking>,
    /// Tracks still fading out after a crossfade.
    fading: Vec<FadingSink>,
    /// PCM samples captured for FFT visualization.
    pcm_samples: Arc<std::sync::Mutex<Vec<i16>>>,
    /// Whether the audio visualizer is enabled (client requests it).
    visualizer_enabled: Arc<AtomicBool>,
    queued: Option<QueuedTrack>,
    crossfade_secs: f32,
    output_device: Option<String>,
}

impl PlayerEngine {
    /// Builds the engine on top of an existing shared state handle, so callers that
    /// already handed out `Arc` clones (e.g. MPRIS) keep seeing live updates instead
    /// of a snapshot frozen before the engine existed. `eq` and `fx` are shared:
    /// settings applied to them are heard live on the playing track.
    pub fn new(
        _master_key: [u8; 16],
        state: Arc<Mutex<PlayerState>>,
        eq: EqHandle,
        fx: FxHandle,
        output_device: Option<String>,
        crossfade_secs: f32,
    ) -> Result<Self, DeezerError> {
        let (stream, stream_handle) = open_output_stream(output_device.as_deref())?;
        let sink =
            Sink::try_new(&stream_handle).map_err(|e| DeezerError::Playback(e.to_string()))?;

        Ok(Self {
            state,
            _stream: stream,
            stream_handle,
            sink,
            eq,
            fx,
            stream: None,
            active_fade: FadeHandle::new(1.0),
            active_sample_rate: 44_100,
            backing: None,
            fading: Vec::new(),
            pcm_samples: Arc::new(std::sync::Mutex::new(Vec::new())),
            visualizer_enabled: Arc::new(AtomicBool::new(false)),
            queued: None,
            crossfade_secs: crossfade_secs.clamp(0.0, 12.0),
            output_device,
        })
    }

    pub fn state(&self) -> Arc<Mutex<PlayerState>> {
        Arc::clone(&self.state)
    }

    pub fn output_device(&self) -> Option<&str> {
        self.output_device.as_deref()
    }

    /// Enable or disable the audio visualizer (FFT computation).
    ///
    /// Takes effect immediately on the currently playing source: every decoded
    /// source is wrapped with [`TappingSource`], which checks this flag on each
    /// sample. Clearing the buffer on every toggle avoids displaying stale
    /// samples after re-enabling.
    pub fn set_visualizer_enabled(&mut self, enabled: bool) {
        self.visualizer_enabled.store(enabled, Ordering::Relaxed);
        if let Ok(mut samples) = self.pcm_samples.lock() {
            samples.clear();
        }
    }

    /// Decoder chain for `audio`: normalization → equalizer → speed/balance/mono
    /// → fade. Every stage reads lock-free atomics from the shared handles.
    fn decode(
        &self,
        mut audio: AudioInput,
        fade: FadeHandle,
    ) -> Result<(BoxSource, u32), DeezerError> {
        // rodio's own decoder cannot seek in FLAC (see `flac`); MP3 keeps it.
        let source: BoxSource = if flac::is_flac(&mut audio) {
            Box::new(FlacDecoder::new(audio)?)
        } else {
            Box::new(
                Decoder::new(audio)
                    .map_err(|e| DeezerError::Playback(format!("Failed to decode audio: {e}")))?,
            )
        };
        let sample_rate = source.sample_rate().max(1);
        let normalized = NormalizeSource::new(source, self.fx.clone());
        let equalized = Equalizer::new(normalized, self.eq.clone());
        let played = PlaybackFxSource::new(equalized, self.fx.clone());
        let faded = FadeSource::new(played, fade);
        Ok((Box::new(faded), sample_rate))
    }

    fn make_queued_source(
        &self,
        audio: AudioInput,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<(BoxSource, FadeHandle, u32, Option<StreamHandle>), DeezerError> {
        let stream = audio.stream_handle();
        let fade = FadeHandle::new(1.0);
        let (source, rate) = self.decode(audio, fade.clone())?;
        let source: BoxSource = Box::new(Cancellable {
            inner: source,
            cancelled: Arc::clone(cancelled),
        });
        let source: BoxSource = Box::new(TappingSource {
            inner: source,
            samples: Arc::clone(&self.pcm_samples),
            enabled: Arc::clone(&self.visualizer_enabled),
        });
        Ok((source, fade, rate, stream))
    }

    /// Play decrypted audio: fully downloaded, or still streaming in.
    /// Called on the main thread with audio from a background fetch.
    pub fn play_decoded(
        &mut self,
        audio: impl Into<AudioInput>,
        track: &TrackData,
        quality: AudioQuality,
    ) -> Result<(), DeezerError> {
        self.tick_fades();
        let audio = audio.into();
        let stream = audio.stream_handle();
        let backing = match &audio {
            AudioInput::Bytes(c) => AudioBacking::Bytes(Arc::clone(c.get_ref())),
            AudioInput::Stream(s) => AudioBacking::Stream(s.handle()),
        };
        let fade = FadeHandle::new(1.0);
        let (source, sample_rate) = self.decode(audio, fade.clone())?;
        // Always tap decoded samples; `TappingSource` only records while the
        // visualizer flag is enabled, so toggling mid-track works instantly.
        let source: BoxSource = Box::new(TappingSource {
            inner: source,
            samples: Arc::clone(&self.pcm_samples),
            enabled: Arc::clone(&self.visualizer_enabled),
        });
        self.cancel_queued();
        self.clear_fading();

        // Preserve current volume before recreating the sink
        let current_volume = self.state.lock().unwrap().volume;

        // The previous track may be blocked on the network inside the audio
        // thread: cancel its stream so stopping the sink takes effect now.
        if let Some(old) = std::mem::replace(&mut self.stream, stream) {
            old.cancel();
        }

        // Clear the current sink and create a fresh one (Sink can't be reused after stop)
        self.sink.stop();
        self.sink =
            Sink::try_new(&self.stream_handle).map_err(|e| DeezerError::Playback(e.to_string()))?;
        self.sink.set_volume(current_volume);
        self.sink.append(source);
        self.sink.play();
        self.active_fade = fade;
        self.active_sample_rate = sample_rate;
        self.backing = Some(backing);

        info!(
            title = %track.title,
            artist = %track.artist,
            quality = quality.as_api_format(),
            "Now playing"
        );

        {
            let mut state = self.state.lock().unwrap();
            state.status = PlaybackStatus::Playing;
            state.current_track = Some(track.clone());
            state.duration_secs = track.duration_secs();
            state.position_secs = 0;
            state.quality = quality;
        }

        Ok(())
    }

    pub fn pause(&self) {
        self.sink.pause();
        for f in &self.fading {
            f.sink.pause();
        }
        let mut state = self.state.lock().unwrap();
        state.status = PlaybackStatus::Paused;
        debug!("Paused");
    }

    pub fn resume(&self) {
        self.sink.play();
        for f in &self.fading {
            f.sink.play();
        }
        let mut state = self.state.lock().unwrap();
        state.status = PlaybackStatus::Playing;
        debug!("Resumed");
    }

    pub fn toggle_pause(&self) {
        let status = self.state.lock().unwrap().status;
        match status {
            PlaybackStatus::Playing => self.pause(),
            PlaybackStatus::Paused => self.resume(),
            _ => {}
        }
    }

    pub fn stop(&mut self) {
        self.cancel_queued();
        self.clear_fading();
        if let Some(stream) = self.stream.take() {
            stream.cancel();
        }
        self.sink.stop();
        // Recreate sink for future use
        if let Ok(new_sink) = Sink::try_new(&self.stream_handle) {
            self.sink = new_sink;
        }
        self.backing = None;
        self.active_fade = FadeHandle::new(1.0);
        let mut state = self.state.lock().unwrap();
        state.status = PlaybackStatus::Stopped;
        state.current_track = None;
        state.position_secs = 0;
        state.duration_secs = 0;
        debug!("Stopped");
    }

    pub fn set_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.sink.set_volume(volume);
        for f in &self.fading {
            f.sink.set_volume(volume);
        }
        self.state.lock().unwrap().volume = volume;
    }

    pub fn volume(&self) -> f32 {
        self.state.lock().unwrap().volume
    }

    pub fn set_crossfade_secs(&mut self, secs: f32) {
        self.crossfade_secs = if secs.is_finite() {
            secs.clamp(0.0, 12.0)
        } else {
            0.0
        };
        // A pending queued track created for crossfade must still play
        // gaplessly if the user just disabled crossfade.
        if self.crossfade_secs <= 0.0 {
            if let Some(mut queued) = self.queued.take() {
                if !queued.started && !queued.appended {
                    if let Some(source) = queued.source.take() {
                        self.sink.append(source);
                        queued.appended = true;
                    }
                }
                self.queued = Some(queued);
            }
        }
    }

    pub fn try_seek(&self, pos: Duration) -> Result<(), DeezerError> {
        self.sink
            .try_seek(pos)
            .map_err(|e| DeezerError::Playback(format!("Seek failed: {e}")))
    }

    pub fn is_finished(&self) -> bool {
        self.sink.empty()
    }

    /// Position in the track as actually played (follows seeks, and stays
    /// put while the stream waits on the network).
    pub fn position(&self) -> Duration {
        self.sink.get_pos()
    }

    /// Share of the current track downloaded so far, or `None` when it is all
    /// in memory (finished stream, offline file, podcast download).
    pub fn stream_progress(&self) -> Option<f64> {
        self.stream.as_ref()?.progress()
    }

    /// Store PCM samples for FFT visualization (replaces previous window).
    pub fn store_pcm_samples(&mut self, samples: Vec<i16>) {
        *self.pcm_samples.lock().unwrap() = samples;
    }

    /// Compute FFT magnitude spectrum from stored PCM samples.
    /// Returns `None` when no samples are available.
    pub fn fft_magnitudes(&self, window: usize) -> Option<Vec<f32>> {
        let samples = self.pcm_samples.lock().ok()?;
        if samples.len() < window {
            return None;
        }
        let slice = &samples[samples.len() - window..];
        Some(fft_magnitudes_from(slice))
    }

    /// Append the next track behind the current one: playback moves on to it
    /// with no gap when the current one ends. Replaces any track queued before.
    /// When crossfade is enabled the source is kept aside until the fade starts.
    pub fn queue_next(
        &mut self,
        audio: impl Into<AudioInput>,
        track: &TrackData,
        quality: AudioQuality,
    ) -> Result<(), DeezerError> {
        let audio = audio.into();
        self.cancel_queued();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (source, fade, sample_rate, stream) = self.make_queued_source(audio, &cancelled)?;

        let mut appended = false;
        let crossfade = self.crossfade_secs;
        let stored_source = if crossfade <= 0.0 {
            self.sink.append(source);
            appended = true;
            None
        } else {
            Some(source)
        };

        debug!(title = %track.title, crossfade, "Queued for gapless/crossfade playback");
        self.queued = Some(QueuedTrack {
            track: track.clone(),
            quality,
            stream,
            cancelled,
            fade,
            sample_rate,
            source: stored_source,
            appended,
            started: false,
        });
        Ok(())
    }

    /// Id of the track queued behind the current one, if any.
    pub fn queued_track_id(&self) -> Option<&str> {
        self.queued.as_ref().map(|q| q.track.track_id.as_str())
    }

    /// Drop the queued track (the queue changed): it will end on its first
    /// sample, so the sink empties when the current track does.
    pub fn cancel_queued(&mut self) {
        if let Some(queued) = self.queued.take() {
            queued.cancelled.store(true, Ordering::Relaxed);
            if let Some(stream) = queued.stream {
                stream.cancel();
            }
        }
    }

    /// The current track has ended and the queued one is playing (or its
    /// crossfade has started).
    pub fn queued_has_started(&self) -> bool {
        self.queued
            .as_ref()
            .is_some_and(|q| q.started || (q.appended && self.sink.len() == 1))
    }

    /// Make the queued track current: skip to it if the current track is
    /// still playing, otherwise it already took over. Returns it.
    pub fn play_queued(&mut self) -> Option<TrackData> {
        let queued = self.queued.take()?;
        if queued.started {
            // Crossfade already running: the old track keeps fading out in
            // `fading`, the new one is on the active sink.
            self.sink.play();
            self.stream = queued.stream.clone();
        } else {
            if self.sink.len() > 1 {
                self.sink.skip_one();
            }
            self.sink.play();
            // The previous download may still be running (manual skip).
            if let Some(old) = std::mem::replace(&mut self.stream, queued.stream.clone()) {
                old.cancel();
            }
        }
        self.active_fade = queued.fade.clone();
        self.active_sample_rate = queued.sample_rate;

        info!(
            title = %queued.track.title,
            artist = %queued.track.artist,
            quality = queued.quality.as_api_format(),
            crossfade = queued.started,
            "Now playing (gapless/crossfade)"
        );
        {
            let mut state = self.state.lock().unwrap();
            state.status = PlaybackStatus::Playing;
            state.current_track = Some(queued.track.clone());
            state.duration_secs = queued.track.duration_secs();
            state.position_secs = 0;
            state.quality = queued.quality;
        }
        Some(queued.track)
    }

    /// Called from the daemon tick: cleans up finished crossfades and starts
    /// one when the current track is within `crossfade_secs` of its end.
    pub fn on_tick(&mut self) {
        self.tick_fades();
        self.maybe_crossfade();
    }

    fn tick_fades(&mut self) {
        let now = Instant::now();
        let mut i = 0;
        while i < self.fading.len() {
            if self.fading[i].until <= now {
                let f = self.fading.remove(i);
                f.sink.stop();
                if let Some(stream) = f.stream {
                    stream.cancel();
                }
                let _ = f.handle;
            } else {
                i += 1;
            }
        }
    }

    fn clear_fading(&mut self) {
        for f in self.fading.drain(..) {
            f.sink.stop();
            if let Some(stream) = f.stream {
                stream.cancel();
            }
        }
    }

    fn maybe_crossfade(&mut self) {
        let crossfade = self.crossfade_secs;
        if crossfade <= 0.0 {
            return;
        }
        let Some(queued) = self.queued.as_ref() else {
            return;
        };
        if queued.started || queued.appended || queued.source.is_none() {
            return;
        }
        let (status, duration_secs) = {
            let state = self.state.lock().unwrap();
            (state.status, state.duration_secs)
        };
        if status != PlaybackStatus::Playing || duration_secs == 0 {
            return;
        }
        let pos = self.sink.get_pos();
        let duration = Duration::from_secs(duration_secs);
        if pos >= duration {
            return;
        }
        let remaining = duration - pos;
        if remaining > Duration::from_secs_f32(crossfade) {
            return;
        }

        let Some(mut queued) = self.queued.take() else {
            return;
        };
        let Some(source) = queued.source.take() else {
            self.queued = Some(queued);
            return;
        };
        let volume = self.state.lock().unwrap().volume;
        let Ok(new_sink) = Sink::try_new(&self.stream_handle) else {
            self.queued = Some(queued);
            return;
        };
        new_sink.set_volume(volume);

        // Incoming fade-in: starts at 0, ramps to 1 over the crossfade.
        queued.fade.set_instant(0.0);
        queued.fade.ramp_to(1.0, crossfade, queued.sample_rate);
        new_sink.append(source);
        new_sink.play();

        // Outgoing fade-out on the currently active sink.
        self.active_fade
            .ramp_to(0.0, crossfade, self.active_sample_rate);
        let old_fade = self.active_fade.clone();
        let old_stream = self.stream.take();
        let old_sink = std::mem::replace(&mut self.sink, new_sink);
        self.fading.push(FadingSink {
            sink: old_sink,
            handle: old_fade,
            until: Instant::now() + Duration::from_secs_f32(crossfade),
            stream: old_stream,
        });

        self.active_fade = queued.fade.clone();
        self.active_sample_rate = queued.sample_rate;
        queued.started = true;
        self.queued = Some(queued);
        info!(crossfade_secs = crossfade, "Crossfade started");
    }

    /// Reopen the current track on a new output device, preserving position,
    /// volume and play/pause state. Runs on the daemon thread; the audio
    /// callback is never blocked and the old stream keeps playing until the
    /// new sink is ready.
    pub fn switch_output_device(&mut self, name: Option<&str>) -> Result<(), DeezerError> {
        let device = find_output_device(name)?;
        let (new_stream, new_handle) = OutputStream::try_from_device(&device)
            .map_err(|e| DeezerError::Playback(e.to_string()))?;
        let new_sink =
            Sink::try_new(&new_handle).map_err(|e| DeezerError::Playback(e.to_string()))?;

        let (status, duration_secs, volume) = {
            let state = self.state.lock().unwrap();
            (state.status, state.duration_secs, state.volume)
        };
        new_sink.set_volume(volume);

        let mut restored = false;
        if let Some(backing) = self.backing.clone() {
            if status == PlaybackStatus::Playing || status == PlaybackStatus::Paused {
                let mut pos = self.sink.get_pos();
                if matches!(backing, AudioBacking::Stream(_)) {
                    if let Some(progress) = self.stream_progress() {
                        let safe_secs = (duration_secs as f64 * progress - 5.0).max(0.0) as u64;
                        if pos > Duration::from_secs(safe_secs) {
                            pos = Duration::from_secs(safe_secs);
                        }
                    }
                }
                let fade = FadeHandle::new(1.0);
                let audio = match &backing {
                    AudioBacking::Bytes(data) => AudioInput::Bytes(Cursor::new(Arc::clone(data))),
                    AudioBacking::Stream(handle) => AudioInput::Stream(handle.reopen_at(0)),
                };
                if let Ok((mut source, rate)) = self.decode(audio, fade.clone()) {
                    if !pos.is_zero() {
                        let _ = source.try_seek(pos);
                    }
                    new_sink.append(source);
                    if status == PlaybackStatus::Playing {
                        new_sink.play();
                    } else {
                        new_sink.pause();
                    }
                    self.active_fade = fade;
                    self.active_sample_rate = rate;
                    restored = true;
                }
            }
        }
        if !restored {
            // Nothing playing (or decode failed): just an empty sink on the
            // new device; state stays as it was.
            if status == PlaybackStatus::Paused {
                new_sink.pause();
            }
        }

        // Tear down the old device only once the new sink is ready.
        self.clear_fading();
        let old_sink = std::mem::replace(&mut self.sink, new_sink);
        self._stream = new_stream;
        self.stream_handle = new_handle;
        old_sink.stop();
        self.output_device = name.map(str::to_string);
        info!(device = ?name, restored, "Switched audio output device");
        Ok(())
    }

    /// Ramp the currently playing track's gain to zero over `secs` seconds,
    /// for a sleep-timer fade-out. Uses the same sample-accurate ramp as
    /// crossfades, so it stays click-free and works while paused.
    pub fn start_sleep_fade(&mut self, secs: f32) {
        let ramp = secs.clamp(0.1, 10.0);
        self.active_fade.ramp_to(0.0, ramp, self.active_sample_rate);
    }

    /// Why the current track's download gave up (network lost beyond the
    /// resume attempts), so the track ended early. Returned once.
    pub fn take_stream_error(&mut self) -> Option<String> {
        let err = self.stream.as_ref()?.error()?;
        self.stream = None;
        Some(err)
    }
}

/// In-place radix-2 Cooley-Tukey FFT over complex numbers.
/// `re` and `im` must have the same power-of-two length.
fn fft_complex(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n <= 1 || n & (n - 1) != 0 {
        return;
    }
    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    // Butterflies.
    let mut length = 2usize;
    while length <= n {
        let half = length / 2;
        for start in (0..n).step_by(length) {
            for i in 0..half {
                let even = start + i;
                let odd = even + half;
                let angle = -std::f32::consts::PI / half as f32 * i as f32;
                let w_re = angle.cos();
                let w_im = angle.sin();
                let a_re = re[even];
                let a_im = im[even];
                let b_re = re[odd] * w_re - im[odd] * w_im;
                let b_im = re[odd] * w_im + im[odd] * w_re;
                re[even] = a_re + b_re;
                im[even] = a_im + b_im;
                re[odd] = a_re - b_re;
                im[odd] = a_im - b_im;
            }
        }
        length *= 2;
    }
}

/// Magnitude spectrum of `samples` (real input, power-of-two window).
/// Returns one magnitude per bin (0..=N/2), scaled to 0..1 for display.
fn fft_magnitudes_from(samples: &[i16]) -> Vec<f32> {
    let n = samples.len();
    if n <= 1 || n & (n - 1) != 0 {
        return vec![0.0];
    }
    let mut re = vec![0f32; n];
    let mut im = vec![0f32; n];
    for (i, &s) in samples.iter().enumerate() {
        re[i] = s as f32 / 32768.0;
    }
    fft_complex(&mut re, &mut im);
    // After the FFT, re[k]/im[k] are the DFT coefficients.
    let mut mags = Vec::with_capacity(n / 2 + 1);
    for k in 0..=n / 2 {
        let mag = (re[k] * re[k] + im[k] * im[k]).sqrt();
        // Normalize so the loudest bin is ~1.0.
        mags.push(mag / n.max(1) as f32);
    }
    mags
}
