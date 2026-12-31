//! Microphone capture, 16 kHz resampling, and voice-activity detection.
//!
//! The platform layer (`src-tauri`) owns one [`Capture`] for the app's lifetime
//! and calls it from the dictation pipeline. Everything here must degrade
//! rather than block (PLAN G3): a missing device, a device switch mid-recording,
//! or an unusable sample rate must all return an error, never hang.
//!
//! # Threading model
//!
//! `cpal::Stream` is not `Send`, so [`Capture`] never stores one. Instead it
//! owns a worker thread that creates and holds the stream and communicates
//! with the caller over [`std::sync::mpsc`]. The visible `Capture` handle is
//! `Send`, contains no platform audio types, and dropping it sends `Shutdown`
//! and joins the worker. Audio callbacks only append to a bounded shared
//! buffer; they never resample, block on the caller, or allocate without a cap.
//!
//! # Resampling quality
//!
//! [`resample_linear`] is plain linear interpolation. It preserves speech-band
//! content and is cheap, but it does **not** low-pass filter first. Content
//! above the new Nyquist frequency (8 kHz when producing 16 kHz) folds back as
//! aliasing. That is acceptable for dictation input, where microphones roll
//! off well before 8 kHz, but it is a deliberate compromise: a later release
//! replaces this with `rubato` for a proper anti-aliased resampler.
//!
//! # Failure policy
//!
//! All public entry points return [`AudioError`]. Nothing in this crate panics
//! on a device, stream, format, or buffer problem. If the device disappears
//! mid-recording, [`Capture::stop`] still returns the audio already captured;
//! the stream failure is recorded and exposed through
//! [`Capture::last_stream_error`].

#![deny(clippy::todo)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Upper bound for a post-release capture tail, so a bad caller can never
/// hold the microphone open indefinitely.
const MAX_RELEASE_TAIL: Duration = Duration::from_millis(600);

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

/// Rate every recorded utterance is delivered at.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Longest audio kept per recording, in seconds. Further input is dropped.
const MAX_RECORDING_SECONDS: usize = 60;

/// Lower clamp for the VAD noise floor and for measurement of digital silence.
const MIN_FLOOR_DB: f32 = -90.0;

/// Speech must stand at least this far above the learned noise floor.
const SPEECH_MARGIN_DB: f32 = 12.0;

/// Absolute minimum for the speech threshold. The adaptive floor still raises
/// it in a noisy room; this only stops a digitally quiet room from treating
/// tiny electrical noise as speech.
const MIN_SPEECH_DB: f32 = -60.0;

/// How fast the adaptive floor may rise per 30 ms frame while loud audio sits
/// above it (about 2 dB per second). Quiet frames pull the floor down at once,
/// so a pause after the first word re-anchors it to the room.
const FLOOR_RISE_DB_PER_FRAME: f32 = 0.06;

/// One captured input device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Opaque-enough identifier to pass back to [`Capture::with_device`].
    ///
    /// It is composed from the device's position in the system enumeration and
    /// its name. Positions shift when devices are plugged in or removed, so the
    /// id is only guaranteed to be meaningful until the next device change.
    pub id: String,
    /// Human-readable device name reported by the OS.
    pub name: String,
    /// Whether this is the system's default input device.
    pub is_default: bool,
    /// Preferred sample rate for this device (0 if the OS did not report one).
    pub sample_rate: u32,
    /// Channel count for this device's preferred format (0 if unknown).
    pub channels: u16,
}

/// A finished utterance.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Mono 16 kHz samples in `-1.0..=1.0`, already downmixed and resampled.
    pub samples: Vec<f32>,
    /// The device's native sample rate before resampling, in Hz.
    pub device_rate: u32,
    /// Duration of [`samples`](Self::samples) in milliseconds (16 kHz).
    pub duration_ms: u32,
    /// Number of captured device-rate samples with `|x| >= 0.999`.
    pub clipped_samples: u32,
    /// True when the 60 second cap was reached and later audio was discarded.
    pub dropped: bool,
}

impl Recording {
    /// Whether no useful audio was captured.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// Audio capture failure.
///
/// Messages are user-facing and never include sample data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    /// No input device exists (or the OS exposed none).
    #[error("no microphone is available")]
    NoDevice,
    /// The requested device id is not currently connected.
    #[error("microphone '{0}' is not available")]
    DeviceNotFound(String),
    /// The device exists but could not be opened.
    #[error("microphone could not be opened: {0}")]
    OpenFailed(String),
    /// The stream stopped because the device disconnected.
    #[error("the microphone disconnected while recording")]
    DeviceLost,
    /// The platform audio stream reported an error while running.
    #[error("audio capture failed: {0}")]
    StreamError(String),
    /// The device's sample format is not one this crate converts.
    #[error("the microphone sample format is not supported")]
    UnsupportedFormat,
    /// The capture worker could not be started or has exited.
    #[error("the audio capture thread is not running")]
    WorkerStopped,
    /// Capture failed for a reason not better described by another variant.
    #[error("audio capture failed: {0}")]
    CaptureFailed(String),
    /// `stop` was called before any audio was captured.
    #[error("no audio was captured")]
    Empty,
}

/// Lists input devices.
///
/// Returns an empty vector (not an error) when the machine has no input device
/// or the OS refuses to enumerate them: "no microphone" is a normal condition
/// that the UI reports, not a reason to abort startup (G3).
pub fn list_devices() -> Result<Vec<DeviceInfo>, AudioError> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());

    let devices = match host.input_devices() {
        Ok(devices) => devices,
        Err(_) => return Ok(Vec::new()),
    };

    let mut result = Vec::new();
    for (index, device) in devices.enumerate() {
        let name = device
            .name()
            .unwrap_or_else(|_| format!("Input device {index}"));

        let (sample_rate, channels) = match device.default_input_config() {
            Ok(config) => (config.sample_rate().0, config.channels()),
            Err(_) => match device.supported_input_configs() {
                Ok(mut ranges) => match ranges.next() {
                    Some(range) => (range.max_sample_rate().0, range.channels()),
                    None => (0, 0),
                },
                Err(_) => (0, 0),
            },
        };

        // Duplicate names are possible; only the first match is "default".
        let is_default = default_name.as_deref() == Some(name.as_str())
            && !result.iter().any(|d: &DeviceInfo| d.is_default);

        result.push(DeviceInfo {
            id: device_id(index, &name),
            name,
            is_default,
            sample_rate,
            channels,
        });
    }

    Ok(result)
}

/// Builds the stable-ish id returned by [`list_devices`]. See [`DeviceInfo::id`].
fn device_id(index: usize, name: &str) -> String {
    format!("{index}::{name}")
}

fn device_name_from_id(id: &str) -> &str {
    id.split_once("::").map(|(_, name)| name).unwrap_or(id)
}

/// Resamples `input` from `from` Hz to `to` Hz by linear interpolation.
///
/// The output length is `round(input.len() * to / from)` (0 for empty input).
/// The first and last samples are preserved; interior samples are interpolated
/// between their two nearest neighbours.
///
/// # Caveat
///
/// This is deliberately the cheapest possible resampler. It performs no
/// anti-alias filtering, so frequencies above `to / 2` alias into the output.
/// For 44.1/48 kHz microphones feeding 16 kHz speech recognition this is
/// acceptable; a later release will swap in `rubato` for quality. Do not use
/// this for music or broadband signals.
///
/// A zero rate returns an empty vector rather than panicking.
pub fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 {
        return Vec::new();
    }
    if from == to {
        return input.to_vec();
    }

    let out_len = ((input.len() as f64) * (to as f64) / (from as f64)).round() as usize;
    if out_len == 0 {
        return Vec::new();
    }

    let step = from as f64 / to as f64;
    let last = input.len() - 1;
    let mut output = Vec::with_capacity(out_len);

    for index in 0..out_len {
        let position = index as f64 * step;
        let left = position.floor() as usize;
        if left >= last {
            output.push(input[last]);
            continue;
        }
        let fraction = (position - left as f64) as f32;
        let a = input[left];
        let b = input[left + 1];
        output.push(a + (b - a) * fraction);
    }

    output
}

/// A voice-activity detector.
///
/// Frames are supplied by the caller; implementations may keep state between
/// calls. This crate ships [`EnergyVad`].
pub trait Vad {
    /// Returns whether `frame` contains speech, updating internal state.
    fn is_speech(&mut self, frame: &[f32]) -> bool;
}

/// RMS-energy voice-activity detector with an adaptive noise floor.
///
/// The floor logic is adapted from Hex's pause segmenter (MIT, Copyright (c)
/// 2026 Christopher Langton): each frame is measured
/// in dBFS after removing its DC offset, the floor starts at the first frame,
/// drops immediately to any quieter frame, and rises slowly while audio sits
/// above it. A frame is speech when it clears both `floor + 12 dB` and an
/// absolute minimum (default `-60 dBFS`, adjustable with
/// [`with_threshold_db`](Self::with_threshold_db)).
///
/// This is intentionally simple and cheap; Silero remains the long-term plan.
/// Unlike a fixed calibration window, the floor cannot be pinned at speech
/// level for the rest of a take after the first word.
///
/// # Limitation
///
/// If a clip begins mid-speech and never contains a single quieter frame, the
/// first frame's level becomes the floor and [`is_speech`](Vad::is_speech) does
/// not fire. [`speech_bounds`] avoids that by estimating the floor over the
/// whole clip, and the dictation pipeline falls back to the full clip when no
/// bounds are found, so audio is never dropped because of this.
#[derive(Debug, Clone)]
pub struct EnergyVad {
    /// Frame length in samples (30 ms).
    frame_len: usize,
    /// Absolute minimum for the speech threshold in dBFS.
    threshold_db: f32,
    /// Learned noise floor, or `None` until the first frame.
    noise_floor_db: Option<f32>,
}

impl EnergyVad {
    /// Creates a detector for audio at `sample_rate` Hz.
    ///
    /// The default minimum threshold is `-60 dBFS`; frames are expected to be
    /// around 30 ms (480 samples at 16 kHz), though any non-empty frame works.
    pub fn new(sample_rate: u32) -> Self {
        let frame_len = ((sample_rate as usize).saturating_mul(30) / 1000).max(1);
        Self {
            frame_len,
            threshold_db: MIN_SPEECH_DB,
            noise_floor_db: None,
        }
    }

    /// Sets the absolute minimum speech threshold in dBFS (default `-60.0`).
    ///
    /// This is a builder-style setter. Non-finite values are ignored.
    pub fn with_threshold_db(mut self, db: f32) -> Self {
        if db.is_finite() {
            self.threshold_db = db;
        }
        self
    }

    /// The frame length in samples implied by the sample rate (30 ms).
    pub fn frame_len(&self) -> usize {
        self.frame_len
    }

    /// The most recently learned noise floor in dBFS, if a frame was seen.
    pub fn noise_floor_db(&self) -> Option<f32> {
        self.noise_floor_db
    }
}

impl Vad for EnergyVad {
    fn is_speech(&mut self, frame: &[f32]) -> bool {
        if frame.is_empty() {
            return false;
        }

        let level = frame_db(frame);
        let floor = match self.noise_floor_db {
            Some(floor) if level >= floor => floor + FLOOR_RISE_DB_PER_FRAME,
            _ => level,
        }
        .clamp(MIN_FLOOR_DB, 0.0);
        self.noise_floor_db = Some(floor);

        level > (floor + SPEECH_MARGIN_DB).max(self.threshold_db)
    }
}

/// DC-removed RMS level of `frame` in dBFS, clamped to [`MIN_FLOOR_DB`].
///
/// Some built-in microphones carry a DC offset louder than the speech on them.
/// Removing the frame mean first keeps that offset from pinning the VAD at the
/// floor for the whole take (the same fix Hex made for Ryzen digital mics).
fn frame_db(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return MIN_FLOOR_DB;
    }
    let count = frame.len() as f32;
    let mean = frame.iter().sum::<f32>() / count;
    let mean_square = frame
        .iter()
        .map(|sample| {
            let centered = sample - mean;
            centered * centered
        })
        .sum::<f32>()
        / count;
    if !mean_square.is_finite() || mean_square <= 0.0 {
        return MIN_FLOOR_DB;
    }
    (10.0 * mean_square.log10()).clamp(MIN_FLOOR_DB, 0.0)
}

/// Finds the spoken region of `samples`, trimming only leading and trailing
/// silence.
///
/// Scans every 30 ms frame from start to finish and returns the span from the
/// first speech frame to the **last** one, padded by 120 ms before and 250 ms
/// after and clamped to the buffer. Pauses inside the utterance — however long
/// — are kept: stopping at the first pause was what reduced "hello, my name is
/// …" to just "hello".
///
/// The noise floor is the quietest frame anywhere in the clip, not a fixed
/// opening calibration window, so speech starting at sample zero cannot be
/// learned as room tone. Taking the minimum can only make the trim *less*
/// aggressive when there is a stray dropout; it never cuts speech out.
/// Returns `None` when the buffer is shorter than 200 ms, when no frame clears
/// the threshold (callers should keep the whole clip unless it is effectively
/// silent), or when `sample_rate` is zero.
pub fn speech_bounds(samples: &[f32], sample_rate: u32) -> Option<(usize, usize)> {
    if sample_rate == 0 || samples.is_empty() {
        return None;
    }

    let minimum_len = (sample_rate as usize).saturating_mul(200) / 1000;
    if minimum_len == 0 || samples.len() < minimum_len {
        return None;
    }

    let frame_len = ((sample_rate as usize).saturating_mul(30) / 1000).max(1);
    let frames: Vec<(usize, f32)> = samples
        .chunks(frame_len)
        .enumerate()
        .map(|(index, frame)| (index, frame_db(frame)))
        .collect();

    let floor = frames
        .iter()
        .map(|(_, level)| *level)
        .fold(f32::INFINITY, f32::min)
        .clamp(MIN_FLOOR_DB, 0.0);
    let threshold = (floor + SPEECH_MARGIN_DB).max(MIN_SPEECH_DB);

    let mut first_speech: Option<usize> = None;
    let mut last_speech = 0usize;
    for &(index, level) in &frames {
        if level > threshold {
            if first_speech.is_none() {
                first_speech = Some(index);
            }
            last_speech = index;
        }
    }

    let first_speech = first_speech?;

    let pad_before = (sample_rate as usize).saturating_mul(120) / 1000;
    let pad_after = (sample_rate as usize).saturating_mul(250) / 1000;

    let start = (first_speech * frame_len).saturating_sub(pad_before);
    let end = ((last_speech + 1) * frame_len)
        .saturating_add(pad_after)
        .min(samples.len());

    if end <= start {
        None
    } else {
        Some((start, end))
    }
}

// ---------------------------------------------------------------------------
// Capture: a Send handle over a worker thread that owns the cpal stream.
// ---------------------------------------------------------------------------

/// Commands sent from [`Capture`] to its worker thread.
enum Command {
    Start {
        reply: Sender<Result<(), AudioError>>,
    },
    Stop {
        reply: Sender<Result<Recording, AudioError>>,
        /// Keep capturing this long after the request arrives, so the last
        /// syllable is not lost to the release or the device buffer.
        tail: Duration,
    },
    Shutdown,
}

/// Which input device the worker should open.
enum DeviceSelector {
    Default,
    Id(String),
}

/// Live microphone capture.
///
/// `Capture` is `Send`: the platform layer can move it between threads even
/// though `cpal::Stream` is not. All cpal objects live on a dedicated worker
/// thread; this handle only holds channels, a join handle, and a few shared
/// atomics.
///
/// Typical use is `start()` → wait for the hotkey release → `stop()`. Starting
/// twice is harmless and does not open a second stream. Stopping without a
/// start returns [`AudioError::Empty`].
///
/// Dropping the value shuts the worker down and joins it. Neither drop nor any
/// method panics on a device failure.
pub struct Capture {
    sender: Sender<Command>,
    level: Arc<AtomicU32>,
    worker: Option<JoinHandle<()>>,
    recording: bool,
    stream_error: Arc<Mutex<Option<String>>>,
}

impl Capture {
    /// Opens the system default input device.
    ///
    /// The device is opened eagerly so a missing or unusable microphone fails
    /// here rather than at the first hotkey press. The stream is paused (or
    /// ignored by its callback) until [`start`](Self::start) is called.
    pub fn new() -> Result<Self, AudioError> {
        Self::spawn(DeviceSelector::Default)
    }

    /// Opens the input device identified by `id` from [`list_devices`].
    ///
    /// The exact device name is also accepted for convenience. Unknown ids
    /// return [`AudioError::DeviceNotFound`].
    pub fn with_device(id: &str) -> Result<Self, AudioError> {
        Self::spawn(DeviceSelector::Id(id.to_owned()))
    }

    /// Begins buffering audio. Idempotent while already recording.
    pub fn start(&mut self) -> Result<(), AudioError> {
        let (reply, response) = mpsc::channel();
        if self.sender.send(Command::Start { reply }).is_err() {
            return Err(AudioError::WorkerStopped);
        }
        match response.recv() {
            Ok(Ok(())) => {
                self.recording = true;
                Ok(())
            }
            Ok(Err(error)) => {
                self.recording = false;
                Err(error)
            }
            Err(_) => {
                self.recording = false;
                Err(AudioError::WorkerStopped)
            }
        }
    }

    /// A handle to the live peak level (0..1), updated by the audio callback.
    ///
    /// The UI reads it on a timer to animate from real audio instead of a
    /// decorative waveform. It is the peak of the last callback frame.
    pub fn level_watch(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.level)
    }

    /// Stops capture and returns this utterance.
    ///
    /// Mono 16 kHz samples are returned even when the stream failed part-way
    /// through (for example because the device was unplugged). Only when
    /// nothing at all was captured is an error returned: [`AudioError::Empty`]
    /// or, if the stream had reported a failure, [`AudioError::StreamError`].
    ///
    /// The last stream failure is also available from
    /// [`last_stream_error`](Self::last_stream_error) after this call.
    pub fn stop(&mut self) -> Result<Recording, AudioError> {
        self.stop_with_tail(Duration::ZERO)
    }

    /// Stops capture after letting the stream run for up to `tail`.
    ///
    /// Releasing a push-to-talk key often lands while the last word is still
    /// sounding, and a Bluetooth or shared-mode device buffers tens of
    /// milliseconds more. Keeping the stream open briefly captures that tail
    /// instead of clipping the end of the sentence. `tail` is capped at 600 ms.
    pub fn stop_with_tail(&mut self, tail: Duration) -> Result<Recording, AudioError> {
        let (reply, response) = mpsc::channel();
        let sent = self.sender.send(Command::Stop {
            reply,
            tail: tail.min(MAX_RELEASE_TAIL),
        });
        self.recording = false;
        if sent.is_err() {
            return Err(AudioError::WorkerStopped);
        }
        match response.recv() {
            Ok(result) => result,
            Err(_) => Err(AudioError::WorkerStopped),
        }
    }

    /// Whether `start` has succeeded and `stop` has not completed since.
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// The most recent cpal stream error, if any.
    ///
    /// A stream error can be non-fatal for the current utterance — audio
    /// captured before the failure is still returned by [`stop`](Self::stop).
    /// The slot is cleared on the next successful [`start`](Self::start).
    pub fn last_stream_error(&self) -> Option<String> {
        lock(&self.stream_error).clone()
    }

    /// Spawns the worker and waits for its eager device setup to finish.
    fn spawn(selector: DeviceSelector) -> Result<Self, AudioError> {
        let (sender, receiver) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let stream_error = Arc::new(Mutex::new(None));
        let level = Arc::new(AtomicU32::new(0));

        let error_slot = Arc::clone(&stream_error);
        let level_slot = Arc::clone(&level);
        let worker = thread::Builder::new()
            .name("aethr-audio-capture".to_owned())
            .spawn(move || worker_main(receiver, selector, error_slot, level_slot, ready_tx))
            .map_err(|e| AudioError::CaptureFailed(format!("could not start audio thread: {e}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                sender,
                level,
                worker: Some(worker),
                recording: false,
                stream_error,
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(_) => {
                let _ = worker.join();
                Err(AudioError::WorkerStopped)
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            // Ignore send failure: the worker may already have exited. Joining
            // still reaps the thread, and no failure here is worth a panic.
            let _ = self.sender.send(Command::Shutdown);
            let _ = worker.join();
        }
    }
}

/// Everything the worker thread owns. `cpal::Stream` never leaves this struct.
struct Worker {
    stream: cpal::Stream,
    device_rate: u32,
    buffer: Arc<Mutex<Vec<f32>>>,
    dropped: Arc<AtomicBool>,
    recording: Arc<AtomicBool>,
    stream_error: Arc<Mutex<Option<String>>>,
}

/// Worker entry point: set up the device, report readiness, then serve commands.
fn worker_main(
    receiver: Receiver<Command>,
    selector: DeviceSelector,
    stream_error: Arc<Mutex<Option<String>>>,
    level: Arc<AtomicU32>,
    ready: Sender<Result<(), AudioError>>,
) {
    let worker = match Worker::open(selector, stream_error, level) {
        Ok(worker) => worker,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };

    if ready.send(Ok(())).is_err() {
        // Caller vanished during setup; dropping `worker` releases the stream.
        return;
    }

    worker.run(receiver);
}

impl Worker {
    /// Resolves the device and builds (but does not start) the input stream.
    fn open(
        selector: DeviceSelector,
        stream_error: Arc<Mutex<Option<String>>>,
        level: Arc<AtomicU32>,
    ) -> Result<Self, AudioError> {
        let host = cpal::default_host();

        let device = match selector {
            DeviceSelector::Default => host
                .default_input_device()
                .or_else(|| host.input_devices().ok().and_then(|mut it| it.next()))
                .ok_or(AudioError::NoDevice)?,
            DeviceSelector::Id(id) => find_device(&host, &id)?,
        };

        let supported = device
            .default_input_config()
            .map_err(|e| AudioError::OpenFailed(e.to_string()))?;

        let device_rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;
        if device_rate == 0 || channels == 0 {
            return Err(AudioError::UnsupportedFormat);
        }

        let config: cpal::StreamConfig = supported.config();
        let cap = (device_rate as usize).saturating_mul(MAX_RECORDING_SECONDS);

        let buffer = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let recording = Arc::new(AtomicBool::new(false));

        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(
                &device,
                &config,
                |sample| sample,
                channels,
                cap,
                &level,
                &recording,
                &buffer,
                &dropped,
                &stream_error,
            ),
            SampleFormat::I16 => build_stream::<i16>(
                &device,
                &config,
                |sample| sample as f32 / 32768.0,
                channels,
                cap,
                &level,
                &recording,
                &buffer,
                &dropped,
                &stream_error,
            ),
            SampleFormat::U16 => build_stream::<u16>(
                &device,
                &config,
                |sample| (sample as f32 - 32768.0) / 32768.0,
                channels,
                cap,
                &level,
                &recording,
                &buffer,
                &dropped,
                &stream_error,
            ),
            _ => return Err(AudioError::UnsupportedFormat),
        }
        .map_err(|e| AudioError::OpenFailed(e.to_string()))?;

        Ok(Self {
            stream,
            device_rate,
            buffer,
            dropped,
            recording,
            stream_error,
        })
    }

    /// Serves commands until `Shutdown` or until the caller disconnects.
    fn run(self, receiver: Receiver<Command>) {
        let mut this = self;
        while let Ok(command) = receiver.recv() {
            match command {
                Command::Start { reply } => {
                    let _ = reply.send(this.start());
                }
                Command::Stop { reply, tail } => {
                    let _ = reply.send(this.stop(tail));
                }
                Command::Shutdown => break,
            }
        }
        this.recording.store(false, Ordering::Relaxed);
        let _ = this.stream.pause();
    }

    fn start(&mut self) -> Result<(), AudioError> {
        if self.recording.load(Ordering::Relaxed) {
            return Ok(());
        }

        {
            let mut buffer = lock(&self.buffer);
            buffer.clear();
        }
        self.dropped.store(false, Ordering::Relaxed);
        *lock(&self.stream_error) = None;

        // Set the flag before `play`: some backends deliver the first callback
        // immediately, and that audio belongs to this utterance.
        self.recording.store(true, Ordering::Relaxed);
        match self.stream.play() {
            Ok(()) => Ok(()),
            Err(error) => {
                self.recording.store(false, Ordering::Relaxed);
                self.record_error(&error.to_string());
                Err(AudioError::StreamError(error.to_string()))
            }
        }
    }

    fn stop(&mut self, tail: Duration) -> Result<Recording, AudioError> {
        if !tail.is_zero() && self.recording.load(Ordering::Relaxed) {
            thread::sleep(tail.min(MAX_RELEASE_TAIL));
        }
        // Take the lock, then stop the flag, then drain. The callback also
        // checks the flag while holding the lock, so no sample can slip in
        // after the take.
        let captured = {
            let mut buffer = lock(&self.buffer);
            self.recording.store(false, Ordering::Relaxed);
            std::mem::take(&mut *buffer)
        };

        if let Err(error) = self.stream.pause() {
            self.record_error(&error.to_string());
        }

        if captured.is_empty() {
            return match lock(&self.stream_error).clone() {
                Some(message) => Err(AudioError::StreamError(message)),
                None => Err(AudioError::Empty),
            };
        }

        let clipped_samples = captured
            .iter()
            .filter(|sample| sample.abs() >= 0.999)
            .count()
            .min(u32::MAX as usize) as u32;

        let samples = resample_linear(&captured, self.device_rate, TARGET_SAMPLE_RATE);
        let duration_ms =
            ((samples.len() as u64 * 1000 + 8000) / 16_000).min(u32::MAX as u64) as u32;

        Ok(Recording {
            samples,
            device_rate: self.device_rate,
            duration_ms,
            clipped_samples,
            dropped: self.dropped.load(Ordering::Relaxed),
        })
    }

    fn record_error(&self, message: &str) {
        let mut slot = lock(&self.stream_error);
        if slot.is_none() {
            *slot = Some(message.to_owned());
        }
    }
}

/// Finds an input device by generated id or exact name.
fn find_device(host: &cpal::Host, id: &str) -> Result<cpal::Device, AudioError> {
    let devices = host
        .input_devices()
        .map_err(|e| AudioError::OpenFailed(e.to_string()))?;
    let requested_name = device_name_from_id(id);
    let mut same_name_fallback = None;

    for (index, device) in devices.enumerate() {
        let name = device
            .name()
            .unwrap_or_else(|_| format!("Input device {index}"));
        if device_id(index, &name) == id || name == id {
            return Ok(device);
        }
        // Enumeration indexes can change after another device is plugged in.
        // Prefer an exact ID, but recover the selected name when only its
        // index changed. Duplicate names remain best-effort in that case.
        if name == requested_name && same_name_fallback.is_none() {
            same_name_fallback = Some(device);
        }
    }

    same_name_fallback.ok_or_else(|| AudioError::DeviceNotFound(id.to_owned()))
}

/// Builds a typed input stream whose callback downmixes to mono into `buffer`.
#[allow(clippy::too_many_arguments)]
fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    convert: fn(T) -> f32,
    channels: usize,
    cap: usize,
    level: &Arc<AtomicU32>,
    recording: &Arc<AtomicBool>,
    buffer: &Arc<Mutex<Vec<f32>>>,
    dropped: &Arc<AtomicBool>,
    stream_error: &Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + 'static,
{
    let error_slot = Arc::clone(stream_error);
    let error_callback = move |error: cpal::StreamError| {
        let mut slot = lock(&error_slot);
        if slot.is_none() {
            *slot = Some(error.to_string());
        }
    };

    let active = Arc::clone(recording);
    let sink = Arc::clone(buffer);
    let level_sink = Arc::clone(level);
    let overflowed = Arc::clone(dropped);

    device.build_input_stream(
        config,
        move |data: &[T], _info: &cpal::InputCallbackInfo| {
            // Lock first, then check the flag: `stop` takes the same lock when
            // it flips the flag and drains, so the two cannot interleave.
            let mut output = lock(&sink);
            if !active.load(Ordering::Relaxed) {
                return;
            }
            // Publish the frame's peak so the UI can animate from real audio.
            let mut peak = 0f32;
            for sample in data {
                let value = convert(*sample).abs();
                if value > peak {
                    peak = value;
                }
            }
            level_sink.store(peak.to_bits(), Ordering::Relaxed);

            if append_mono(data, channels, convert, &mut output, cap) {
                overflowed.store(true, Ordering::Relaxed);
            }
        },
        error_callback,
        None,
    )
}

/// Downmixes interleaved frames by averaging their channels and appends them.
///
/// Returns `true` when `cap` was reached and samples were discarded.
fn append_mono<T: Copy>(
    data: &[T],
    channels: usize,
    convert: fn(T) -> f32,
    output: &mut Vec<f32>,
    cap: usize,
) -> bool {
    if channels == 0 {
        return false;
    }

    let mut overflowed = false;
    for frame in data.chunks_exact(channels) {
        if output.len() >= cap {
            overflowed = true;
            break;
        }
        let mut sum = 0.0f32;
        for &sample in frame {
            sum += convert(sample);
        }
        output.push(sum / channels as f32);
    }
    overflowed
}

/// Locks a mutex, recovering the data if another thread panicked while holding
/// it. Audio must never be lost because of a poisoned lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_keeps_name_as_fallback_when_enumeration_index_changes() {
        assert_eq!(
            device_name_from_id("1::Microphone Array"),
            "Microphone Array"
        );
        assert_eq!(device_name_from_id("Microphone Array"), "Microphone Array");
    }

    // -- resampling ---------------------------------------------------------

    #[test]
    fn resample_identity_is_a_copy() {
        let input = vec![0.1, -0.2, 0.3, -0.4];
        let output = resample_linear(&input, 16_000, 16_000);
        assert_eq!(output, input);
    }

    #[test]
    fn resample_empty_is_empty() {
        assert!(resample_linear(&[], 48_000, 16_000).is_empty());
    }

    #[test]
    fn resample_48k_to_16k_has_expected_length() {
        let input = vec![0.0f32; 48_000];
        let output = resample_linear(&input, 48_000, 16_000);
        assert!(
            (output.len() as i64 - 16_000).abs() <= 1,
            "expected ~16000 samples, got {}",
            output.len()
        );

        // Also check a non-integer ratio.
        let output = resample_linear(&vec![0.0f32; 44_100], 44_100, 16_000);
        assert!(
            (output.len() as i64 - 16_000).abs() <= 1,
            "expected ~16000 samples, got {}",
            output.len()
        );
    }

    #[test]
    fn resample_preserves_dc() {
        let input = vec![0.5f32; 48_000];
        let output = resample_linear(&input, 48_000, 16_000);
        assert!(!output.is_empty());
        assert!(output.iter().all(|s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn resample_preserves_sine_frequency() {
        let sample_rate = 48_000u32;
        let seconds = 1.0f32;
        let frequency = 440.0f32;
        let count = (sample_rate as f32 * seconds) as usize;
        let input: Vec<f32> = (0..count)
            .map(|i| {
                (2.0 * std::f32::consts::PI * frequency * i as f32 / sample_rate as f32).sin() * 0.5
            })
            .collect();

        let output = resample_linear(&input, sample_rate, TARGET_SAMPLE_RATE);
        let crossings = output
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count();

        // 440 Hz over one second is ~880 zero crossings.
        let expected = (2.0 * frequency) as i64;
        let tolerance = (expected as f64 * 0.05) as i64;
        assert!(
            (crossings as i64 - expected).abs() <= tolerance,
            "expected ~{expected} zero crossings, got {crossings}"
        );
    }

    // -- VAD ----------------------------------------------------------------

    fn tone(frames: usize, sample_rate: u32, frequency: f32, dbfs: f32) -> Vec<f32> {
        // dBFS is RMS dB, so peak amplitude is sqrt(2) times larger.
        let amplitude = 10f32.powf(dbfs / 20.0) * 2f32.sqrt();
        (0..frames)
            .map(|i| {
                (2.0 * std::f32::consts::PI * frequency * i as f32 / sample_rate as f32).sin()
                    * amplitude
            })
            .collect()
    }

    fn feed(vad: &mut EnergyVad, samples: &[f32], frame_len: usize) -> Vec<bool> {
        samples
            .chunks(frame_len)
            .map(|frame| vad.is_speech(frame))
            .collect()
    }

    #[test]
    fn vad_silence_has_no_speech() {
        let mut vad = EnergyVad::new(16_000);
        let silence = vec![0.0f32; 16_000];
        let flags = feed(&mut vad, &silence, 480);
        assert!(flags.iter().all(|active| !active));
    }

    #[test]
    fn vad_finds_a_tone_surrounded_by_silence() {
        let sample_rate = 16_000u32;
        let frame_len = 480usize;
        let mut samples = vec![0.0f32; 8_000]; // 0.5 s
        let tone_start = samples.len();
        samples.extend(tone(3_200, sample_rate, 440.0, -20.0)); // 0.2 s
        let tone_end = samples.len();
        samples.extend(vec![0.0f32; 8_000]);

        let mut vad = EnergyVad::new(sample_rate);
        let flags = feed(&mut vad, &samples, frame_len);
        let speech_frames: Vec<usize> = flags
            .iter()
            .enumerate()
            .filter_map(|(index, active)| active.then_some(index))
            .collect();

        assert!(!speech_frames.is_empty(), "tone was not detected as speech");

        let first = *speech_frames.first().expect("checked non-empty");
        let last = *speech_frames.last().expect("checked non-empty");
        let frame = frame_len as i64;
        assert!(
            (first * frame_len) as i64 >= tone_start as i64 - frame
                && (first * frame_len) as i64 <= tone_start as i64 + frame,
            "first speech frame {first} is not at the tone start {tone_start}"
        );
        assert!(
            ((last + 1) * frame_len) as i64 >= tone_end as i64 - frame
                && ((last + 1) * frame_len) as i64 <= tone_end as i64 + frame,
            "last speech frame {last} is not at the tone end {tone_end}"
        );
    }

    #[test]
    fn vad_loud_constant_noise_does_not_gate_itself_off() {
        let mut state = 0x1234_5678u32;
        let noise: Vec<f32> = (0..32_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unit = (state >> 8) as f32 / 16_777_216.0;
                (unit * 2.0 - 1.0) * 0.1
            })
            .collect();

        let mut vad = EnergyVad::new(16_000);
        let flags = feed(&mut vad, &noise, 480);
        assert!(
            flags.iter().all(|active| !active),
            "constant noise was misclassified as speech after the floor adapted"
        );
    }

    // -- speech bounds ------------------------------------------------------

    #[test]
    fn speech_bounds_trims_and_pads() {
        let sample_rate = 16_000u32;
        let tone_start = 6_400usize; // 0.4 s
        let tone_len = 3_200usize; // 0.2 s
        let tone_end = tone_start + tone_len;

        let mut samples = vec![0.0f32; tone_start];
        samples.extend(tone(tone_len, sample_rate, 440.0, -20.0));
        samples.extend(vec![0.0f32; sample_rate as usize - tone_end]);

        let (start, end) = speech_bounds(&samples, sample_rate).expect("tone should be detected");

        let pad_before = sample_rate as usize * 120 / 1000;
        let pad_after = sample_rate as usize * 250 / 1000;
        let frame_len = 480usize;

        assert!(
            start <= tone_start,
            "start {start} should be padded before the tone at {tone_start}"
        );
        assert!(
            start + pad_before + frame_len >= tone_start,
            "start {start} is padded too far before the tone"
        );
        assert!(
            end >= tone_end,
            "end {end} should be padded after the tone ending at {tone_end}"
        );
        assert!(
            end <= tone_end + pad_after + frame_len,
            "end {end} is padded too far after the tone"
        );
    }

    #[test]
    fn speech_bounds_padding_clamps_to_buffer() {
        let sample_rate = 16_000u32;
        // 50 ms of lead-in (less than the 120 ms padding), then speech to the
        // very end. Both padded edges must clamp to the buffer.
        let mut samples = vec![0.0f32; 800];
        samples.extend(tone(sample_rate as usize - 800, sample_rate, 440.0, -20.0));

        let (start, end) = speech_bounds(&samples, sample_rate).expect("tone detected");
        assert_eq!(start, 0, "start padding must clamp at zero");
        assert_eq!(
            end,
            samples.len(),
            "end padding must clamp at the buffer end"
        );
    }

    #[test]
    fn speech_bounds_rejects_short_buffers() {
        let sample_rate = 16_000u32;
        let samples = tone(1_000, sample_rate, 440.0, -20.0); // 62.5 ms
        assert_eq!(speech_bounds(&samples, sample_rate), None);
    }

    #[test]
    fn speech_bounds_rejects_all_silence() {
        let sample_rate = 16_000u32;
        let samples = vec![0.0f32; sample_rate as usize];
        assert_eq!(speech_bounds(&samples, sample_rate), None);
    }

    #[test]
    fn speech_bounds_keeps_phrases_after_a_long_pause() {
        // Regression for "Hello. [1 s pause] My name is Aryan Singh." being cut
        // down to "Hello.": a pause inside the take must never end the clip.
        let sample_rate = 16_000u32;
        let mut samples = vec![0.0f32; 6_400]; // 0.4 s lead-in
        samples.extend(tone(4_800, sample_rate, 440.0, -20.0)); // "hello"
        samples.extend(vec![0.0f32; 16_000]); // 1 s pause
        let second_start = samples.len();
        samples.extend(tone(9_600, sample_rate, 520.0, -24.0)); // rest of sentence
        let second_end = samples.len();
        samples.extend(vec![0.0f32; 8_000]);

        let (start, end) = speech_bounds(&samples, sample_rate).expect("speech detected");
        assert!(
            start <= 6_400,
            "first phrase starts at 6400, got start {start}"
        );
        assert!(
            end >= second_end,
            "second phrase ended at {second_end}, got end {end}; bounds {start}..{end} (second starts {second_start})"
        );
    }

    #[test]
    fn speech_bounds_keeps_a_first_word_at_sample_zero() {
        // Speech that starts before any room tone must not be mistaken for the
        // noise floor and trimmed off the front.
        let sample_rate = 16_000u32;
        let mut samples = tone(4_800, sample_rate, 440.0, -20.0);
        samples.extend(vec![0.0f32; 8_000]);
        let second_end = samples.len() + 4_800;
        samples.extend(tone(4_800, sample_rate, 520.0, -20.0));

        let (start, end) = speech_bounds(&samples, sample_rate).expect("speech detected");
        assert_eq!(start, 0, "the first phrase began at sample zero");
        assert!(
            end >= second_end,
            "second phrase ended at {second_end}, got end {end}"
        );
    }

    #[test]
    fn speech_bounds_rejects_steady_noise() {
        let sample_rate = 16_000u32;
        let mut state = 0x9e37_79b9u32;
        let noise: Vec<f32> = (0..sample_rate as usize)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unit = (state >> 8) as f32 / 16_777_216.0;
                (unit * 2.0 - 1.0) * 0.05
            })
            .collect();
        assert_eq!(speech_bounds(&noise, sample_rate), None);
    }

    #[test]
    fn speech_bounds_ignores_a_dc_offset() {
        // Some built-in microphones add a DC offset louder than the speech;
        // removing the per-frame mean (as Hex does) keeps it from pinning the
        // detector at its floor for the whole take.
        let sample_rate = 16_000u32;
        let mut samples = vec![0.5f32; 6_400];
        samples.extend(
            tone(8_000, sample_rate, 440.0, -20.0)
                .into_iter()
                .map(|sample| sample + 0.5),
        );
        samples.extend(vec![0.5f32; 8_000]);

        let (start, end) = speech_bounds(&samples, sample_rate).expect("tone detected");
        assert!(start <= 6_400, "start {start} should include the tone");
        assert!(end >= 14_400, "end {end} should include the tone");
    }

    // -- Capture ------------------------------------------------------------

    #[test]
    fn capture_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Capture>();
    }

    #[test]
    fn capture_construction_is_typed_and_never_panics() {
        // No microphone is normal on CI; skip rather than fail.
        if list_devices()
            .map(|devices| devices.is_empty())
            .unwrap_or(true)
        {
            eprintln!("no input device available; skipping capture construction test");
            return;
        }

        match Capture::new() {
            Ok(capture) => {
                assert!(!capture.is_recording());
                assert!(capture.last_stream_error().is_none());
                drop(capture);
            }
            Err(error) => {
                // A typed error is an acceptable outcome; the point is that it
                // is typed, user-facing, and did not panic or hang.
                let message = error.to_string();
                assert!(!message.is_empty());
            }
        }
    }

    #[test]
    fn capture_with_unknown_device_is_typed() {
        match Capture::with_device("aethr-no-such-microphone-xyz") {
            Ok(_) => panic!("an impossible device id was opened"),
            Err(AudioError::DeviceNotFound(id)) => {
                assert_eq!(id, "aethr-no-such-microphone-xyz");
            }
            Err(AudioError::NoDevice)
            | Err(AudioError::OpenFailed(_))
            | Err(AudioError::CaptureFailed(_))
            | Err(AudioError::StreamError(_))
            | Err(AudioError::UnsupportedFormat)
            | Err(AudioError::WorkerStopped)
            | Err(AudioError::DeviceLost)
            | Err(AudioError::Empty) => {}
        }
    }

    // -- downmix / sample formats -------------------------------------------

    #[test]
    fn append_mono_averages_one_two_and_three_channels() {
        let mut mono = Vec::new();
        let one = [0.1f32, 0.2, -0.3];
        assert!(!append_mono(&one, 1, |s| s, &mut mono, 100));
        assert_eq!(mono, one);

        let mut stereo = Vec::new();
        let two = [0.5f32, -0.5, 0.25, 0.75];
        assert!(!append_mono(&two, 2, |s| s, &mut stereo, 100));
        assert_eq!(stereo.len(), 2);
        assert!(stereo[0].abs() < 1e-6);
        assert!((stereo[1] - 0.5).abs() < 1e-6);

        let mut three = Vec::new();
        let interleaved = [0.3f32, 0.6, 0.9, -0.3, -0.6, -0.9];
        assert!(!append_mono(&interleaved, 3, |s| s, &mut three, 100));
        assert_eq!(three.len(), 2);
        assert!((three[0] - 0.6).abs() < 1e-6);
        assert!((three[1] + 0.6).abs() < 1e-6);
    }

    #[test]
    fn append_mono_converts_i16_and_u16() {
        let mut signed = Vec::new();
        let i16_data = [0i16, 16_384, -16_384, i16::MIN];
        assert!(!append_mono(
            &i16_data,
            1,
            |sample| sample as f32 / 32768.0,
            &mut signed,
            100
        ));
        assert!(signed[0].abs() < 1e-6);
        assert!((signed[1] - 0.5).abs() < 1e-6);
        assert!((signed[2] + 0.5).abs() < 1e-6);
        assert!((signed[3] + 1.0).abs() < 1e-6);

        let mut unsigned = Vec::new();
        let u16_data = [32_768u16, u16::MAX];
        assert!(!append_mono(
            &u16_data,
            1,
            |sample| (sample as f32 - 32768.0) / 32768.0,
            &mut unsigned,
            100
        ));
        assert!(unsigned[0].abs() < 1e-6);
        assert!((unsigned[1] - 1.0).abs() < 0.001);
    }

    #[test]
    fn append_mono_caps_at_the_configured_limit() {
        let mut output = Vec::new();
        let data = [0.1f32, 0.2, 0.3, 0.4];
        let overflowed = append_mono(&data, 1, |s| s, &mut output, 2);
        assert!(overflowed, "overflow past the cap must be reported");
        assert_eq!(output, vec![0.1, 0.2], "only the first `cap` samples fit");

        // A full buffer reports overflow without appending anything.
        let overflowed = append_mono(&data, 1, |s| s, &mut output, 2);
        assert!(overflowed);
        assert_eq!(output, vec![0.1, 0.2]);
    }

    #[test]
    fn list_devices_never_errors_on_a_machine_without_inputs() {
        let devices = list_devices().expect("list_devices must not error");
        for device in &devices {
            assert!(!device.id.is_empty());
            assert!(!device.name.is_empty());
        }
        assert!(
            devices.iter().filter(|device| device.is_default).count() <= 1,
            "at most one device can be the default"
        );
    }
}
