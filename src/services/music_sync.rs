//! Wired-only, host-driven Music Sync lighting.
//!
//! Captures the operating system's default output loopback, analyzes it on the
//! host, renders per-key RGB frames and streams them over the G75 Pro's `0x08`
//! real-time music overlay channel at roughly 25 fps. The session owns the
//! wired device transaction for its lifetime: it backs up and verifies the
//! original performance block (including the original lighting mode) before
//! streaming, and always restores and verifies it before exiting.
//!
//! The `0x06` per-key RGB config path must not be used for streaming: on wired
//! G75 Pro firmware every `0x06` RGB write blanks the LEDs for ~0.2-0.3 s.

use std::path::PathBuf;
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
use serde::{Deserialize, Serialize};

use super::audio::{
    EqualizerColor, MusicAnalyzer, MusicStyle, MusicSyncOptions, MusicVisualizer, SAMPLE_RATE,
    decode_f32_le_mono,
};
use super::keyboard::{DEVICE_TRANSACTION, validate_performance_block};
use super::local_library::app_config_dir;
use crate::{
    device::{has_wired_device, invalidate_wired_cache, open_wired_device},
    model,
    protocol::{PERFORMANCE_READ, read_vendor_block, send_music_frame, send_performance_block},
};

pub(crate) const MUSIC_SYNC_WIRED_ONLY_MESSAGE: &str = "Music Sync requires a keyboard connected over USB-C wired mode. Connect the MCHOSE keyboard with a cable (wireless and Bluetooth are not supported for Music Sync) and try again.";
const MUSIC_SYNC_MODEL_MESSAGE: &str = "Music Sync over the 0x08 real-time channel is currently live-verified only on the G75 Pro wired over USB-C. The active keyboard profile is not G75 Pro, so no lighting writes were sent.";

/// G75 Pro performance block values that select the `0x08` music overlay.
/// Confirmed with a guarded live test on wired hardware (see AGENTS.md).
const MUSIC_OVERLAY_LIGHT_TYPE: u8 = 0;
const MUSIC_OVERLAY_LIGHT_MODE: u8 = 11;

const READ_FRAMES: usize = 512;
const READ_TIMEOUT: Duration = Duration::from_millis(15);
const FRAME_INTERVAL: Duration = Duration::from_millis(40);
const SETTLE_DELAY: Duration = Duration::from_millis(350);
const STALLED_SILENCE_AFTER: Duration = Duration::from_millis(120);
const RETRY_REOPEN_DELAY: Duration = Duration::from_millis(50);
const BACKUP_FILE_NAME: &str = "music-sync-backup.json";

/// Crash-recovery copy of the performance block captured before Music Sync
/// enters the music overlay mode, so an abruptly terminated session can still
/// restore the user's original lighting on the next start.
#[derive(Serialize, Deserialize)]
struct MusicSyncBackup {
    model_id: String,
    raw_performance: Vec<u8>,
}

fn music_sync_backup_path() -> Result<PathBuf, String> {
    Ok(app_config_dir()?.join(BACKUP_FILE_NAME))
}

fn load_music_sync_backup(model_id: &str, perf_len: usize) -> Option<Vec<u8>> {
    let path = music_sync_backup_path().ok()?;
    let bytes = std::fs::read(path).ok()?;
    let backup: MusicSyncBackup = serde_json::from_slice(&bytes).ok()?;
    if backup.model_id != model_id
        || backup.raw_performance.len() != perf_len
        || validate_performance_block(&backup.raw_performance).is_err()
    {
        return None;
    }
    Some(backup.raw_performance)
}

fn save_music_sync_backup(model_id: &str, perf: &[u8]) -> Result<(), String> {
    let path = music_sync_backup_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "could not create backup directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let backup = MusicSyncBackup {
        model_id: model_id.to_string(),
        raw_performance: perf.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&backup)
        .map_err(|error| format!("could not encode backup: {error}"))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &bytes)
        .map_err(|error| format!("could not write backup {}: {error}", tmp_path.display()))?;
    #[cfg(target_os = "windows")]
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&tmp_path, &path)
        .map_err(|error| format!("could not save backup {}: {error}", path.display()))
}

fn clear_music_sync_backup() {
    if let Ok(path) = music_sync_backup_path() {
        let _ = std::fs::remove_file(path);
    }
}

fn is_music_overlay_mode(perf: &[u8], light_type: usize, light_mode: usize) -> bool {
    perf.get(light_type) == Some(&MUSIC_OVERLAY_LIGHT_TYPE)
        && perf.get(light_mode) == Some(&MUSIC_OVERLAY_LIGHT_MODE)
}

struct WiredHandle {
    device: hidapi::HidDevice,
    _api: hidapi::HidApi,
    label: String,
}

impl WiredHandle {
    fn open() -> Result<Self, String> {
        // Drop any cached UI handle first so only this Music Sync handle is
        // open to the vendor feature interface while streaming.
        invalidate_wired_cache();
        let (api, device, label) = open_wired_device()
            .map_err(|error| format!("Music Sync could not open the wired keyboard: {error}"))?;
        Ok(Self {
            device,
            _api: api,
            label,
        })
    }

    fn reopen(&mut self) -> Result<(), String> {
        let (api, device, _) = open_wired_device()?;
        self.device = device;
        self._api = api;
        Ok(())
    }
}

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

/// Live options shared with the worker thread so style, equalizer palette,
/// sensitivity and brightness can be adjusted from the UI while streaming.
struct LiveOptions {
    style: AtomicU32,
    equalizer_color: AtomicU32,
    sensitivity: AtomicU32,
    brightness_pct: AtomicU32,
}

impl LiveOptions {
    fn new(options: MusicSyncOptions) -> Self {
        Self {
            style: AtomicU32::new(options.style.index() as u32),
            equalizer_color: AtomicU32::new(options.equalizer_color.index() as u32),
            sensitivity: AtomicU32::new(u32::from(options.sensitivity)),
            brightness_pct: AtomicU32::new(u32::from(options.brightness_pct)),
        }
    }

    fn store(&self, options: MusicSyncOptions) {
        self.style
            .store(options.style.index() as u32, Ordering::Relaxed);
        self.equalizer_color
            .store(options.equalizer_color.index() as u32, Ordering::Relaxed);
        self.sensitivity
            .store(u32::from(options.sensitivity), Ordering::Relaxed);
        self.brightness_pct
            .store(u32::from(options.brightness_pct), Ordering::Relaxed);
    }

    fn load(&self) -> MusicSyncOptions {
        let style = match self.style.load(Ordering::Relaxed) {
            0 => MusicStyle::Equalizer,
            1 => MusicStyle::Pulse,
            _ => MusicStyle::Wave,
        };
        MusicSyncOptions {
            style,
            equalizer_color: EqualizerColor::from_index(
                self.equalizer_color.load(Ordering::Relaxed) as usize,
            ),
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

fn active_music_sync() -> Option<Arc<SharedState>> {
    let weak = {
        let slot = active_music_sync_slot()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        slot.as_ref()?.clone()
    };
    weak.upgrade()
}

/// Request stop on the active Music Sync session without blocking the caller.
/// Returns `true` when lighting writes may have reached the keyboard and the
/// worker has not finished restoring it yet, so callers must wait for
/// [`active_music_sync_restore_pending`] to become `false` before exiting.
/// Returns `false` when no session is active, no lighting write has started
/// (the worker re-checks cancellation before its first write), or the restore
/// has already completed.
pub(crate) fn request_stop_active_music_sync() -> bool {
    let Some(shared) = active_music_sync() else {
        return false;
    };
    shared.cancel.store(true, Ordering::SeqCst);
    if shared.phase.load(Ordering::SeqCst) == 0 {
        return false;
    }
    let outcome = shared
        .outcome
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    outcome.is_none()
}

/// Non-blocking check used by the app quit path: `true` while a Music Sync
/// worker still needs to finish restoring the keyboard after cancellation.
pub(crate) fn active_music_sync_restore_pending() -> bool {
    let Some(shared) = active_music_sync() else {
        return false;
    };
    if shared.phase.load(Ordering::SeqCst) == 0 {
        return false;
    }
    let outcome = shared
        .outcome
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    outcome.is_none()
}

/// Request stop on the active Music Sync session and wait until its worker has
/// restored and verified the keyboard lighting. Does not consume the worker
/// result. Returns `None` when no session is active or the worker has not
/// started lighting writes yet. Used by window-close and app-termination
/// paths that must not exit mid-session.
pub(crate) fn stop_active_music_sync_blocking() -> Option<Result<MusicSyncSummary, String>> {
    let shared = active_music_sync()?;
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
    let mut handle = WiredHandle::open()?;
    let label = handle.label.clone();
    let cancel = &shared.cancel;
    let progress = &shared.progress;
    let options = &shared.live_options;
    let model = model::active();
    if model.id != "G75_Pro" {
        return Err(format!(
            "{MUSIC_SYNC_MODEL_MESSAGE} Active model: {}.",
            model.display_name
        ));
    }
    let perf_len = model.perf_len;
    let led_count = model.led_count;
    let light_type = model.perf_light_type;
    let light_mode = model.perf_light_mode;

    // 1. Back up and validate the original performance block (lighting mode)
    // before any write. If a previous session was killed mid-stream and left
    // the keyboard in the music overlay mode, prefer the persisted pre-session
    // backup as the real original lighting so stopping restores it cleanly.
    // The 0x08 overlay does not modify the per-key RGB block.
    let current_perf = read_vendor_block(&handle.device, PERFORMANCE_READ, perf_len)
        .map_err(|error| format!("Music Sync could not back up the performance block: {error}"))?;
    validate_performance_block(&current_perf).map_err(|error| {
        format!("Music Sync refusing to stream: {error} Original lighting was not changed.")
    })?;
    let original_perf = if is_music_overlay_mode(&current_perf, light_type, light_mode)
        && let Some(saved) = load_music_sync_backup(model.id, perf_len)
        && saved != current_perf
        && !is_music_overlay_mode(&saved, light_type, light_mode)
    {
        saved
    } else {
        current_perf
    };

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

    // 3. Enter the music overlay mode and verify readback before streaming.
    let mut streaming_perf = original_perf.clone();
    streaming_perf[light_type] = MUSIC_OVERLAY_LIGHT_TYPE;
    streaming_perf[light_mode] = MUSIC_OVERLAY_LIGHT_MODE;
    let perf_changed = streaming_perf != original_perf;
    if perf_changed && let Err(error) = save_music_sync_backup(model.id, &original_perf) {
        stop_capture(&mut manager);
        return Err(format!(
            "Music Sync could not save a recovery backup of the original performance block: {error}. No lighting writes were sent."
        ));
    }
    if perf_changed
        && let Err(error) = write_performance_verified(&mut handle, perf_len, &streaming_perf)
    {
        stop_capture(&mut manager);
        let restore = restore_performance(&mut handle, perf_len, &original_perf);
        let restore_note = match restore {
            Ok(()) => {
                clear_music_sync_backup();
                "Original performance restored and verified.".to_string()
            }
            Err(error) => format!("Original performance restore FAILED: {error}"),
        };
        return Err(format!(
            "Music Sync could not enter the 0x08 music overlay mode ({error}); no frames were sent. {restore_note}"
        ));
    }

    progress.capturing.store(true, Ordering::SeqCst);

    // 4. Stream audio-reactive frames at ~25 fps until stop is requested.
    let stream_result = stream_loop(
        &mut handle,
        &mut manager,
        options,
        cancel,
        progress,
        led_count,
    );

    progress.capturing.store(false, Ordering::SeqCst);
    stop_capture(&mut manager);

    // 5. Always restore the original performance block and verify readback,
    // even when the block was already in the overlay mode on entry.
    let restore_perf = restore_performance(&mut handle, perf_len, &original_perf);
    let restore_verified = restore_perf.is_ok();
    if restore_verified {
        clear_music_sync_backup();
    }
    let restore_notes = match &restore_perf {
        Ok(()) if perf_changed => "Original performance block restored and verified.".to_string(),
        Ok(()) => "Performance block confirmed unchanged and verified.".to_string(),
        Err(error) => format!("Original performance restore FAILED: {error}"),
    };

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
            "Music Sync stopped with an error: {error}. {restore_notes}"
        )),
        Err(error) => Err(format!(
            "Music Sync stopped with an error: {error}. Restore also needs attention. {restore_notes}"
        )),
    }
}

struct StreamStats {
    frames_sent: u64,
    elapsed_secs: f64,
    average_fps: f64,
}

/// Convert the visualizer's planar RGB block (`[R plane][G plane][B plane]`)
/// into the interleaved RGB triples expected by the `0x08` overlay frames.
fn planar_to_interleaved(planar: &[u8], led_count: usize) -> Vec<u8> {
    let mut frame = vec![0u8; led_count * 3];
    for led in 0..led_count {
        let (Some(r), Some(g), Some(b)) = (
            planar.get(led),
            planar.get(led_count + led),
            planar.get(2 * led_count + led),
        ) else {
            break;
        };
        frame[led * 3] = *r;
        frame[led * 3 + 1] = *g;
        frame[led * 3 + 2] = *b;
    }
    frame
}

fn stream_loop(
    handle: &mut WiredHandle,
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
    let mut reopen_recoveries = 0u32;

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
        let planar = visualizer.render(&analysis, current_options, led_count, now_ms);
        let frame = planar_to_interleaved(&planar, led_count);
        if let Err(error) = send_music_frame(&handle.device, &frame) {
            // A transient IOKit/USB stall can leave the open handle returning
            // kIOReturnNotResponding (0xE00002ED). Reopen the wired interface
            // once and resend the same frame before aborting the session.
            let mut recovery_error = String::new();
            let mut recovered = false;
            if reopen_recoveries < 3 {
                reopen_recoveries += 1;
                std::thread::sleep(RETRY_REOPEN_DELAY);
                match handle.reopen() {
                    Ok(()) => match send_music_frame(&handle.device, &frame) {
                        Ok(()) => recovered = true,
                        Err(retry_error) => {
                            recovery_error = format!("retry after reopen failed: {retry_error}");
                        }
                    },
                    Err(open_error) => {
                        recovery_error = format!("device reopen failed: {open_error}");
                    }
                }
            }
            if !recovered {
                first_error = Some(if recovery_error.is_empty() {
                    format!("0x08 music frame streaming write failed: {error}")
                } else {
                    format!("0x08 music frame streaming write failed: {error} ({recovery_error})")
                });
                break;
            }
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

/// Write a performance block and verify readback, retrying once after a
/// settle delay and reopening the HID interface if the first attempt fails.
fn write_performance_verified(
    handle: &mut WiredHandle,
    perf_len: usize,
    target: &[u8],
) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..2 {
        let attempt_result = (|| -> Result<(), String> {
            send_performance_block(&handle.device, target)?;
            std::thread::sleep(SETTLE_DELAY);
            let readback = read_vendor_block(&handle.device, PERFORMANCE_READ, perf_len)?;
            if readback == target {
                Ok(())
            } else {
                Err(format!(
                    "performance readback differed from the expected block ({} differing bytes)",
                    readback
                        .iter()
                        .zip(target.iter())
                        .filter(|(a, b)| a != b)
                        .count()
                ))
            }
        })();
        match attempt_result {
            Ok(()) => return Ok(()),
            Err(error) => {
                last_error = error;
                if attempt == 0 {
                    // Let a busy firmware settle, then reopen the interface
                    // before one guarded retry.
                    std::thread::sleep(Duration::from_millis(250));
                    if let Err(reopen_error) = handle.reopen() {
                        last_error = format!("{last_error}; device reopen failed: {reopen_error}");
                        break;
                    }
                }
            }
        }
    }
    Err(last_error)
}

fn restore_performance(
    handle: &mut WiredHandle,
    perf_len: usize,
    original: &[u8],
) -> Result<(), String> {
    write_performance_verified(handle, perf_len, original)
        .map_err(|error| format!("performance restore failed after retry: {error}"))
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
        "Wired Music Sync diagnostic (guarded: backs up and restores the performance/lighting block via the 0x08 real-time overlay)."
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
        "{}\nFrames streamed: {} in {:.2}s ({:.1} fps) · peak input level {:.0}%\nRestore verified: {} · {}",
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

#[cfg(test)]
mod tests {
    use super::{is_music_overlay_mode, planar_to_interleaved};

    #[test]
    fn planar_to_interleaved_reorders_rgb_planes() {
        let planar = [1u8, 2, 3, 10, 20, 30, 100, 110, 120];
        let frame = planar_to_interleaved(&planar, 3);
        assert_eq!(frame, vec![1, 10, 100, 2, 20, 110, 3, 30, 120]);
    }

    #[test]
    fn planar_to_interleaved_pads_short_input() {
        let frame = planar_to_interleaved(&[1, 2], 2);
        assert_eq!(frame.len(), 6);
        assert_eq!(frame, vec![0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn detects_music_overlay_mode_at_g75_light_offsets() {
        let mut perf = vec![0u8; 128];
        perf[9] = 1;
        perf[10] = 21;
        assert!(!is_music_overlay_mode(&perf, 9, 10));
        perf[9] = 0;
        perf[10] = 11;
        assert!(is_music_overlay_mode(&perf, 9, 10));
        perf[9] = 1;
        assert!(!is_music_overlay_mode(&perf, 9, 10));
        assert!(!is_music_overlay_mode(&perf[..10], 9, 10));
    }
}
