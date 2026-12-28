//! Wired-only, host-driven Music Sync lighting.
//!
//! Captures the operating system's default output loopback, analyzes it on the
//! host, renders per-key RGB frames and streams them over the verified wired
//! `0x06` feature-report path at roughly 30 fps. The session owns the wired
//! device transaction for its lifetime: it backs up and verifies the original
//! performance and per-key RGB blocks before streaming, and always restores and
//! verifies them before exiting.

use std::sync::{
    Arc, Condvar, Mutex, OnceLock, Weak,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

use capture_system_or_process_audio::{
    ByteOrder, CapabilityError, CaptureManager, CaptureRequest, CaptureTarget, Channel,
    DefaultDeviceMode, DitherMode, Format, Layout, OutputConverterConfig, PartialReason,
    PermissionPolicy, SampleType, Stop,
};

use super::audio::{
    MusicAnalyzer, MusicStyle, MusicSyncOptions, MusicVisualizer, SAMPLE_RATE, decode_f32_le_mono,
};
use super::keyboard::{DEVICE_TRANSACTION, validate_performance_block};
use crate::{
    device::{has_wired_device, open_wired_device},
    model,
    protocol::{
        PERFORMANCE_READ, read_vendor_block, send_performance_block, send_rgb_block,
        send_rgb_block_streaming,
    },
};

pub(crate) const MUSIC_SYNC_WIRED_ONLY_MESSAGE: &str = "Music Sync requires a keyboard connected over USB-C wired mode. Connect the MCHOSE keyboard with a cable (wireless and Bluetooth are not supported for Music Sync) and try again.";

const RGB_READ_HEADER: [u8; 7] = [0x86, 0, 0, 1, 0, 0x7a, 1];
const READ_FRAMES: usize = 512;
const READ_TIMEOUT: Duration = Duration::from_millis(15);
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
const SETTLE_DELAY: Duration = Duration::from_millis(350);
const STALLED_SILENCE_AFTER: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MusicSyncProgressSnapshot {
    pub(crate) frames_sent: u64,
    pub(crate) level: f32,
    pub(crate) peak_level: f32,
    pub(crate) capturing: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct MusicSyncSummary {
    pub(crate) label: String,
    pub(crate) frames_sent: u64,
    pub(crate) elapsed_secs: f64,
    pub(crate) average_fps: f64,
    pub(crate) peak_level: f32,
    pub(crate) restore_verified: bool,
    pub(crate) restore_notes: String,
}

struct SharedProgress {
    frames_sent: AtomicU64,
    level_bits: AtomicU32,
    peak_bits: AtomicU32,
    capturing: AtomicBool,
}

impl SharedProgress {
    fn new() -> Self {
        Self {
            frames_sent: AtomicU64::new(0),
            level_bits: AtomicU32::new(0f32.to_bits()),
            peak_bits: AtomicU32::new(0f32.to_bits()),
            capturing: AtomicBool::new(false),
        }
    }

    fn update_level(&self, level: f32) {
        let level = level.clamp(0.0, 1.0);
        self.level_bits.store(level.to_bits(), Ordering::Relaxed);
        let mut peak = f32::from_bits(self.peak_bits.load(Ordering::Relaxed));
        while level > peak {
            match self.peak_bits.compare_exchange_weak(
                peak.to_bits(),
                level.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(observed) => peak = f32::from_bits(observed),
            }
        }
    }

    fn snapshot(&self) -> MusicSyncProgressSnapshot {
        MusicSyncProgressSnapshot {
            frames_sent: self.frames_sent.load(Ordering::Relaxed),
            level: f32::from_bits(self.level_bits.load(Ordering::Relaxed)),
            peak_level: f32::from_bits(self.peak_bits.load(Ordering::Relaxed)),
            capturing: self.capturing.load(Ordering::Relaxed),
        }
    }
}

/// Live options shared with the worker thread so style, sensitivity and
/// brightness can be adjusted from the UI while streaming.
struct LiveOptions {
    style: AtomicU32,
    sensitivity: AtomicU32,
    brightness_pct: AtomicU32,
}

impl LiveOptions {
    fn new(options: MusicSyncOptions) -> Self {
        Self {
            style: AtomicU32::new(options.style.index() as u32),
            sensitivity: AtomicU32::new(u32::from(options.sensitivity)),
            brightness_pct: AtomicU32::new(u32::from(options.brightness_pct)),
        }
    }

    fn store(&self, options: MusicSyncOptions) {
        self.style
            .store(options.style.index() as u32, Ordering::Relaxed);
        self.sensitivity
            .store(u32::from(options.sensitivity), Ordering::Relaxed);
        self.brightness_pct
            .store(u32::from(options.brightness_pct), Ordering::Relaxed);
    }

    fn load(&self) -> MusicSyncOptions {
        let style = match self.style.load(Ordering::Relaxed) {
            0 => MusicStyle::Spectrum,
            1 => MusicStyle::Pulse,
            _ => MusicStyle::Wave,
        };
        MusicSyncOptions {
            style,
            sensitivity: self.sensitivity.load(Ordering::Relaxed).min(2) as u8,
            brightness_pct: self.brightness_pct.load(Ordering::Relaxed).clamp(1, 100) as u8,
        }
    }
}

/// Shared state between the Music Sync worker, the UI session handle and the
/// process-wide quit/close guard.
struct SharedState {
    cancel: AtomicBool,
    /// `0` until the worker is about to send its first lighting write; `1`
    /// once lighting writes may have reached the keyboard. Quit/close paths
    /// can skip blocking on a pending audio-capture permission prompt while
    /// this is still `0` because the worker re-checks `cancel` before writing.
    phase: AtomicU32,
    progress: SharedProgress,
    live_options: LiveOptions,
    outcome: Mutex<Option<Result<MusicSyncSummary, String>>>,
    outcome_ready: Condvar,
}

impl SharedState {
    fn wait_for_outcome(&self, timeout: Duration) -> Option<Result<MusicSyncSummary, String>> {
        let mut outcome = self
            .outcome
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let deadline = Instant::now() + timeout;
        loop {
            if outcome.is_some() {
                return outcome.take();
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let (guard, _) = self
                .outcome_ready
                .wait_timeout(outcome, deadline.saturating_duration_since(now))
                .unwrap_or_else(|error| error.into_inner());
            outcome = guard;
        }
    }
}

static ACTIVE_MUSIC_SYNC: OnceLock<Mutex<Option<Weak<SharedState>>>> = OnceLock::new();

fn active_music_sync_slot() -> &'static Mutex<Option<Weak<SharedState>>> {
    ACTIVE_MUSIC_SYNC.get_or_init(|| Mutex::new(None))
}

fn unregister_active(shared: &Arc<SharedState>) {
    let mut slot = active_music_sync_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let matches = slot
        .as_ref()
        .and_then(|weak| weak.upgrade())
        .is_some_and(|current| Arc::ptr_eq(&current, shared));
    if matches {
        *slot = None;
    }
}

fn early_stop_summary() -> MusicSyncSummary {
    MusicSyncSummary {
        label: "Wired keyboard".into(),
        frames_sent: 0,
        elapsed_secs: 0.0,
        average_fps: 0.0,
        peak_level: 0.0,
        restore_verified: true,
        restore_notes: "Stopped before any lighting writes were sent.".into(),
    }
}

/// Request stop on the active Music Sync session and wait until its worker has
/// restored and verified the keyboard lighting. Does not consume the worker
/// result. Returns `None` when no session is active or the worker has not
/// started lighting writes yet. Used by app quit and window-close paths.
pub(crate) fn stop_active_music_sync_blocking() -> Option<Result<MusicSyncSummary, String>> {
    let weak = {
        let slot = active_music_sync_slot()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        slot.as_ref()?.clone()
    };
    let shared = weak.upgrade()?;
    shared.cancel.store(true, Ordering::SeqCst);
    if shared.phase.load(Ordering::SeqCst) == 0 {
        // No lighting write has started; the worker re-checks `cancel` before
        // its first write, so shutdown does not need to block on a pending
        // audio-capture permission prompt.
        return None;
    }
    let mut outcome = shared
        .outcome
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(result) = outcome.as_ref() {
            return Some(result.clone());
        }
        let now = Instant::now();
        if now >= deadline {
            return Some(Err(
                "Timed out waiting for Music Sync to restore the keyboard lighting.".into(),
            ));
        }
        let (guard, _) = shared
            .outcome_ready
            .wait_timeout(outcome, deadline.saturating_duration_since(now))
            .unwrap_or_else(|error| error.into_inner());
        outcome = guard;
    }
}

pub(crate) struct MusicSyncSession {
    shared: Arc<SharedState>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl MusicSyncSession {
    pub(crate) fn update_options(&self, options: MusicSyncOptions) {
        self.shared.live_options.store(options);
    }

    pub(crate) fn request_stop(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
    }

    pub(crate) fn progress(&self) -> MusicSyncProgressSnapshot {
        self.shared.progress.snapshot()
    }

    /// Returns the worker result once it has fully restored the hardware.
    pub(crate) fn try_take_outcome(&mut self) -> Option<Result<MusicSyncSummary, String>> {
        let taken = self
            .shared
            .outcome
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if taken.is_some() {
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
            unregister_active(&self.shared);
        }
        taken
    }

    /// Request stop and block until the worker has restored and verified the
    /// keyboard. Used by quit/close paths that must not exit mid-session.
    pub(crate) fn stop_and_wait(&mut self) -> Result<MusicSyncSummary, String> {
        self.request_stop();
        if self.shared.phase.load(Ordering::SeqCst) == 0 {
            // The worker has not started lighting writes and will observe the
            // cancel flag before writing; detach instead of blocking on a
            // pending audio-capture permission prompt.
            self.join.take();
            unregister_active(&self.shared);
            return Ok(early_stop_summary());
        }
        match self.shared.wait_for_outcome(Duration::from_secs(15)) {
            Some(result) => {
                if let Some(join) = self.join.take() {
                    let _ = join.join();
                }
                unregister_active(&self.shared);
                result
            }
            None => {
                self.join.take();
                unregister_active(&self.shared);
                Err("Timed out waiting for Music Sync to restore the keyboard lighting.".into())
            }
        }
    }
}

impl Drop for MusicSyncSession {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        if self.join.is_some() {
            let outcome_taken = if self.shared.phase.load(Ordering::SeqCst) == 1 {
                // `try_take_outcome` removes the result before handing it back
                // and clears `join`, so reaching here with a live join handle
                // means the worker has not delivered its result yet.
                self.shared
                    .wait_for_outcome(Duration::from_secs(15))
                    .is_some()
            } else {
                false
            };
            if outcome_taken && let Some(join) = self.join.take() {
                let _ = join.join();
            } else {
                self.join.take();
            }
        }
        unregister_active(&self.shared);
    }
}

pub(crate) fn start_music_sync(options: MusicSyncOptions) -> Result<MusicSyncSession, String> {
    if !has_wired_device() {
        return Err(MUSIC_SYNC_WIRED_ONLY_MESSAGE.into());
    }
    let shared = Arc::new(SharedState {
        cancel: AtomicBool::new(false),
        phase: AtomicU32::new(0),
        progress: SharedProgress::new(),
        live_options: LiveOptions::new(options),
        outcome: Mutex::new(None),
        outcome_ready: Condvar::new(),
    });

    let worker_shared = Arc::clone(&shared);
    let join = std::thread::Builder::new()
        .name("mchose-music-sync".into())
        .spawn(move || {
            let result = run_music_sync(&worker_shared);
            {
                let mut slot = worker_shared
                    .outcome
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                *slot = Some(result);
            }
            worker_shared.outcome_ready.notify_all();
        })
        .map_err(|error| format!("Could not start the Music Sync worker: {error}"))?;

    *active_music_sync_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(Arc::downgrade(&shared));

    Ok(MusicSyncSession {
        shared,
        join: Some(join),
    })
}

fn run_music_sync(shared: &SharedState) -> Result<MusicSyncSummary, String> {
    if !has_wired_device() {
        return Err(MUSIC_SYNC_WIRED_ONLY_MESSAGE.into());
    }
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = open_wired_device()
        .map_err(|error| format!("Music Sync could not open the wired keyboard: {error}"))?;
    let cancel = &shared.cancel;
    let progress = &shared.progress;
    let options = &shared.live_options;
    let model = model::active();
    let perf_len = model.perf_len;
    let rgb_len = model.rgb_len;
    let led_count = model.led_count;
    let light_type = model.perf_light_type;
    let light_mode = model.perf_light_mode;
    let custom_mode = model.custom_light_mode;

    // 1. Back up and validate the original lighting state before any write.
    let original_perf = read_vendor_block(&device, PERFORMANCE_READ, perf_len)
        .map_err(|error| format!("Music Sync could not back up the performance block: {error}"))?;
    validate_performance_block(&original_perf).map_err(|error| {
        format!("Music Sync refusing to stream: {error} Original lighting was not changed.")
    })?;
    let original_rgb = read_vendor_block(&device, RGB_READ_HEADER, rgb_len)
        .map_err(|error| format!("Music Sync could not back up the per-key RGB block: {error}"))?;

    // 2. Open the OS output loopback with a mono F32 48 kHz output stage.
    let target_format = Format::new(
        SampleType::F32,
        ByteOrder::Little,
        SAMPLE_RATE,
        1,
        Layout::Known(Arc::from([Channel::Mono])),
    )
    .map_err(|reason| format!("Music Sync could not request the audio format: {reason:?}"))?;
    let request = CaptureRequest::single(CaptureTarget::default_output(DefaultDeviceMode::Follow))
        .with_output_converter(Some(OutputConverterConfig::new(
            target_format,
            DitherMode::None,
        )))
        .with_permission_policy(PermissionPolicy::AutoRequest);
    let mut manager = CaptureManager::open(request).map_err(map_capture_open_error)?;
    let output_format = manager.output_format().cloned();
    let format_ok = output_format.as_ref().is_some_and(|format| {
        format.sample() == SampleType::F32
            && format.order() == ByteOrder::Little
            && format.channels() == 1
            && format.rate() == SAMPLE_RATE
    });
    if !format_ok {
        stop_capture(&mut manager);
        return Err(format!(
            "Music Sync received an unexpected audio capture format (expected mono F32 48 kHz, got {}). No keyboard writes were sent.",
            describe_format(output_format.as_deref())
        ));
    }

    // From here on lighting writes may touch the keyboard. Set `phase` before
    // re-checking cancellation so quit/close paths that observe `phase == 0`
    // can be certain this check saw their cancel request (SeqCst ordering).
    shared.phase.store(1, Ordering::SeqCst);
    if cancel.load(Ordering::SeqCst) {
        stop_capture(&mut manager);
        return Ok(MusicSyncSummary {
            label,
            frames_sent: 0,
            elapsed_secs: 0.0,
            average_fps: 0.0,
            peak_level: 0.0,
            restore_verified: true,
            restore_notes: "Stopped before any lighting writes were sent.".into(),
        });
    }

    // 3. Force custom per-key mode and verify readback before streaming.
    let mut streaming_perf = original_perf.clone();
    streaming_perf[light_type] = 1;
    streaming_perf[light_mode] = custom_mode;
    let perf_changed = streaming_perf != original_perf;
    if perf_changed {
        let write = send_performance_block(&device, &streaming_perf);
        if write.is_ok() {
            std::thread::sleep(SETTLE_DELAY);
        }
        let readback = write.and_then(|_| read_vendor_block(&device, PERFORMANCE_READ, perf_len));
        let verified = matches!(&readback, Ok(value) if value == &streaming_perf);
        if !verified {
            stop_capture(&mut manager);
            let restore = restore_performance(&device, perf_len, &original_perf);
            let restore_note = match restore {
                Ok(()) => "Original performance restored and verified.".to_string(),
                Err(error) => format!("Original performance restore FAILED: {error}"),
            };
            return Err(format!(
                "Music Sync could not verify the custom per-key lighting mode; no RGB frames were sent. {restore_note}"
            ));
        }
    }

    progress.capturing.store(true, Ordering::SeqCst);

    // 4. Stream audio-reactive frames at ~30 fps until stop is requested.
    let stream_result = stream_loop(&device, &mut manager, options, cancel, progress, led_count);

    progress.capturing.store(false, Ordering::SeqCst);
    stop_capture(&mut manager);

    // 5. Always restore original blocks and verify readback.
    let restore_rgb = restore_rgb_block(&device, rgb_len, &original_rgb);
    let restore_perf = if perf_changed {
        restore_performance(&device, perf_len, &original_perf)
    } else {
        Ok(())
    };
    let restore_verified = restore_rgb.is_ok() && restore_perf.is_ok();
    let mut restore_notes = Vec::new();
    match &restore_rgb {
        Ok(()) => restore_notes.push("Original per-key RGB restored and verified.".to_string()),
        Err(error) => restore_notes.push(format!("Original per-key RGB restore FAILED: {error}")),
    }
    if perf_changed {
        match &restore_perf {
            Ok(()) => {
                restore_notes.push("Original performance block restored and verified.".to_string())
            }
            Err(error) => {
                restore_notes.push(format!("Original performance restore FAILED: {error}"))
            }
        }
    } else {
        restore_notes.push("Performance block already matched the original.".to_string());
    }
    let restore_notes = restore_notes.join(" ");

    match stream_result {
        Ok(stats) if restore_verified => Ok(MusicSyncSummary {
            label,
            frames_sent: stats.frames_sent,
            elapsed_secs: stats.elapsed_secs,
            average_fps: stats.average_fps,
            peak_level: progress.snapshot().peak_level,
            restore_verified,
            restore_notes,
        }),
        Ok(_) => Err(format!(
            "Music Sync stopped, but restoring the keyboard lighting needs attention. {restore_notes}"
        )),
        Err(error) if restore_verified => Err(format!(
            "Music Sync stopped with an error: {error} {restore_notes}"
        )),
        Err(error) => Err(format!(
            "Music Sync stopped with an error: {error} Restore also needs attention. {restore_notes}"
        )),
    }
}

struct StreamStats {
    frames_sent: u64,
    elapsed_secs: f64,
    average_fps: f64,
}

fn stream_loop(
    device: &hidapi::HidDevice,
    manager: &mut CaptureManager,
    options: &LiveOptions,
    cancel: &AtomicBool,
    progress: &SharedProgress,
    led_count: usize,
) -> Result<StreamStats, String> {
    let mut analyzer = MusicAnalyzer::new();
    let mut visualizer = MusicVisualizer::new();
    let mut pcm_buf = vec![0u8; READ_FRAMES * 4];
    let silence_chunk = [0.0f32; READ_FRAMES];
    let started = Instant::now();
    let mut last_audio_at = Instant::now();
    let mut last_frame_at: Option<Instant> = None;
    let mut frames_sent = 0u64;
    let mut first_error: Option<String> = None;

    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        match manager.read_into(&mut pcm_buf, READ_FRAMES, READ_TIMEOUT) {
            Ok(result) => {
                if result.frames > 0 {
                    let byte_len = result.frames * 4;
                    let samples = decode_f32_le_mono(&pcm_buf[..byte_len.min(pcm_buf.len())]);
                    analyzer.push_samples(&samples);
                    last_audio_at = Instant::now();
                } else if last_audio_at.elapsed() > STALLED_SILENCE_AFTER {
                    // No audio is flowing (paused or silent output): feed silence
                    // so the lighting fades to dark instead of freezing.
                    analyzer.push_samples(&silence_chunk);
                }
                match result.reason {
                    PartialReason::Failure(failure) => {
                        first_error = Some(format!("system audio capture failed: {failure:?}"));
                        break;
                    }
                    PartialReason::Eof => {
                        first_error = Some("system audio capture ended unexpectedly".into());
                        break;
                    }
                    PartialReason::Cancelled => break,
                    PartialReason::Boundary => {
                        let current = manager.output_format().cloned();
                        let still_ok = current.as_ref().is_some_and(|format| {
                            format.sample() == SampleType::F32
                                && format.order() == ByteOrder::Little
                                && format.channels() == 1
                                && format.rate() == SAMPLE_RATE
                        });
                        if !still_ok {
                            first_error = Some(format!(
                                "system audio capture format changed to {}",
                                describe_format(current.as_deref())
                            ));
                            break;
                        }
                    }
                    PartialReason::Complete
                    | PartialReason::Timeout
                    | PartialReason::WouldBlock
                    | PartialReason::Ready => {}
                }
            }
            Err(error) => {
                first_error = Some(format!("system audio read failed: {error:?}"));
                break;
            }
        }

        let now = Instant::now();
        let frame_due = last_frame_at.is_none_or(|last| now.duration_since(last) >= FRAME_INTERVAL);
        if !frame_due {
            continue;
        }
        let current_options = options.load();
        let now_ms = started.elapsed().as_secs_f64() * 1000.0;
        let analysis = analyzer.analyze(current_options, now_ms);
        progress.update_level(analysis.level);
        let block = visualizer.render(&analysis, current_options, led_count, now_ms);
        if let Err(error) = send_rgb_block_streaming(device, &block) {
            first_error = Some(format!("per-key RGB streaming write failed: {error}"));
            break;
        }
        frames_sent += 1;
        progress.frames_sent.store(frames_sent, Ordering::Relaxed);
        last_frame_at = Some(now);
    }

    let elapsed_secs = started.elapsed().as_secs_f64();
    if let Some(error) = first_error {
        return Err(error);
    }
    let average_fps = if elapsed_secs > 0.0 && frames_sent > 0 {
        // Account for the initial frame and per-frame cadence.
        frames_sent as f64 / elapsed_secs
    } else {
        0.0
    };
    Ok(StreamStats {
        frames_sent,
        elapsed_secs,
        average_fps,
    })
}

fn stop_capture(manager: &mut CaptureManager) {
    manager.stop(Stop::Drain);
    let _ = manager.wait_cleanup(Duration::from_millis(500));
}

fn restore_rgb_block(
    device: &hidapi::HidDevice,
    rgb_len: usize,
    original: &[u8],
) -> Result<(), String> {
    restore_with_retries("per-key RGB", || {
        send_rgb_block(device, original)?;
        std::thread::sleep(SETTLE_DELAY);
        let readback = read_vendor_block(device, RGB_READ_HEADER, rgb_len)?;
        if readback == original {
            Ok(())
        } else {
            Err(format!(
                "per-key RGB readback differed from the captured block ({} differing bytes)",
                readback
                    .iter()
                    .zip(original.iter())
                    .filter(|(a, b)| a != b)
                    .count()
            ))
        }
    })
}

fn restore_performance(
    device: &hidapi::HidDevice,
    perf_len: usize,
    original: &[u8],
) -> Result<(), String> {
    restore_with_retries("performance", || {
        send_performance_block(device, original)?;
        std::thread::sleep(SETTLE_DELAY);
        let readback = read_vendor_block(device, PERFORMANCE_READ, perf_len)?;
        if readback == original {
            Ok(())
        } else {
            Err(format!(
                "performance readback differed from the captured block ({} differing bytes)",
                readback
                    .iter()
                    .zip(original.iter())
                    .filter(|(a, b)| a != b)
                    .count()
            ))
        }
    })
}

fn restore_with_retries(
    label: &str,
    mut attempt_fn: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..2 {
        match attempt_fn() {
            Ok(()) => return Ok(()),
            Err(error) => {
                last_error = error;
                if attempt == 0 {
                    // Let a busy firmware settle before one guarded retry.
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }
    Err(format!("{label} restore failed after retry: {last_error}"))
}

fn map_capture_open_error(error: CapabilityError) -> String {
    match error {
        CapabilityError::PermissionDenied => format!(
            "Audio capture permission was denied. Allow MCHOSE Control to capture system audio in System Settings → Privacy & Security → Screen & System Audio Recording (or System Audio Recording Only), then try again. Launch the bundled app so macOS can display the permission prompt. ({error})"
        ),
        other => format!(
            "Music Sync could not start system output capture: {other}. Check that an audio output device is active and System Settings → Privacy & Security allows audio capture."
        ),
    }
}

fn describe_format(format: Option<&Format>) -> String {
    match format {
        Some(format) => format!(
            "{} Hz · {} ch · {:?} {:?}",
            format.rate(),
            format.channels(),
            format.sample(),
            format.order()
        ),
        None => "no output format".into(),
    }
}

/// Guarded CLI diagnostic: start a Music Sync session, wait for capture to
/// become ready, listen for a fixed duration while the user plays audio, then
/// stop and report stream/restore results. Writes are guarded by the same
/// backup/restore path as the UI.
pub(crate) fn music_sync_diagnostic_test(listen_seconds: u64) -> String {
    let mut report = vec![
        "Wired Music Sync diagnostic (guarded: backs up and restores RGB + performance)."
            .to_string(),
    ];
    if !has_wired_device() {
        report.push(MUSIC_SYNC_WIRED_ONLY_MESSAGE.to_string());
        return report.join("\n");
    }
    let options = MusicSyncOptions::default();
    let mut session = match start_music_sync(options) {
        Ok(session) => session,
        Err(error) => {
            report.push(error);
            return report.join("\n");
        }
    };
    report.push(format!(
        "Session started with options: style {} · sensitivity {} · brightness {}%. Waiting for audio capture (approve the macOS permission prompt if shown)...",
        options.style.label(),
        options.sensitivity_label(),
        options.brightness_pct
    ));

    let startup_deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if let Some(outcome) = session.try_take_outcome() {
            report.push(match outcome {
                Ok(summary) => format!("Capture did not stay active. {}", format_summary(&summary)),
                Err(error) => format!("Music Sync failed before streaming: {error}"),
            });
            return report.join("\n");
        }
        if session.progress().capturing {
            break;
        }
        if Instant::now() >= startup_deadline {
            session.request_stop();
            let outcome = session.stop_and_wait();
            report.push(format!(
                "Timed out waiting for audio capture to start: {}",
                match outcome {
                    Ok(summary) => format_summary(&summary),
                    Err(error) => error,
                }
            ));
            return report.join("\n");
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    report.push(format!(
        "Audio capture ready. Streaming for {listen_seconds}s — play music on the system output now."
    ));
    let listen_until = Instant::now() + Duration::from_secs(listen_seconds);
    while Instant::now() < listen_until {
        if let Some(outcome) = session.try_take_outcome() {
            report.push(match outcome {
                Ok(summary) => format_summary(&summary),
                Err(error) => format!("Music Sync ended early: {error}"),
            });
            return report.join("\n");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let progress = session.progress();
    report.push(format!(
        "Stopping after {}s: {} frames sent, live input level {:.0}%, peak level {:.0}%. Restoring original lighting...",
        listen_seconds,
        progress.frames_sent,
        progress.level * 100.0,
        progress.peak_level * 100.0
    ));
    match session.stop_and_wait() {
        Ok(summary) => report.push(format_summary(&summary)),
        Err(error) => report.push(format!("Music Sync error: {error}")),
    }
    report.join("\n")
}

fn format_summary(summary: &MusicSyncSummary) -> String {
    format!(
        "Target: {}\nFrames streamed: {} in {:.2}s ({:.1} fps) · peak input level {:.0}%\nRestore verified: {} · {}",
        summary.label,
        summary.frames_sent,
        summary.elapsed_secs,
        summary.average_fps,
        summary.peak_level * 100.0,
        if summary.restore_verified {
            "yes"
        } else {
            "NO"
        },
        summary.restore_notes
    )
}
