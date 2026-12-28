//! Host-side audio analysis and visualization for wired Music Sync lighting.
//!
//! The capture side requests mono `F32` PCM at 48 kHz from the operating
//! system's default output loopback. This module is deliberately independent
//! of OS capture APIs so analysis and frame rendering can be unit-tested
//! deterministically.

use std::sync::LazyLock;

use crate::model::ModelSpec;

pub(crate) const SAMPLE_RATE: u32 = 48_000;
pub(crate) const FFT_SIZE: usize = 2048;
pub(crate) const SPECTRUM_BANDS: usize = 16;

/// The G75 Pro key table is laid out as 16 physical columns of 6 keyboard
/// rows in `keyList`/slot order (slot = column * 6 + row). The equalizer uses
/// those columns as vertical frequency bars aligned to the real keycaps.
const EQUALIZER_COLUMNS: usize = SPECTRUM_BANDS;
const EQUALIZER_ROWS: usize = 6;
/// Per-band AGC window: how far below its recent peak a band can sit before
/// its bar reaches the bottom row.
const EQUALIZER_DB_RANGE: f32 = 8.0;
/// Gentle treble tilt so high bands stay visible next to louder bass bands.
const EQUALIZER_TILT_DB_PER_BAND: f32 = 1.1;
/// How quickly each band's peak reference relaxes, in dB per second.
const EQUALIZER_REF_DECAY_DB_PER_SEC: f32 = 6.0;
/// Bands more than this far below the loudest tilted band stay dark.
const EQUALIZER_DB_GATE: f32 = 30.0;
/// Cross-band smoothing weight for adjacent columns (center weight is 1.0).
const EQUALIZER_NEIGHBOR_BLEND: f32 = 0.22;
/// Remove the bottom `CURVE_START` of the normalized range and apply a
/// contrast curve so bars have distinct peaks and valleys instead of sitting
/// near full height.
const EQUALIZER_CURVE_START: f32 = 0.25;
const EQUALIZER_CURVE_EXPONENT: f32 = 1.4;
/// Mild spectral-shape bias so far-off-peak bands top out slightly lower.
const EQUALIZER_SHAPE_MIX: f32 = 0.35;
const EQUALIZER_SHAPE_RANGE_DB: f32 = 30.0;
const EQUALIZER_MIN_LEVEL: f32 = 0.02;
const EQUALIZER_DB_FLOOR: f32 = -200.0;

const MIN_SPECTRUM_HZ: f32 = 40.0;
const MAX_SPECTRUM_HZ: f32 = 16_000.0;
const NOISE_FLOOR_RMS: f32 = 0.0008;
const LEVEL_REF_FLOOR: f32 = 0.004;
const BAND_REF_FLOOR: f32 = 0.002;
const BEAT_MIN_INTERVAL_MS: f64 = 160.0;

static HANN_WINDOW: LazyLock<[f32; FFT_SIZE]> = LazyLock::new(|| {
    std::array::from_fn(|index| {
        let phase = std::f64::consts::TAU * index as f64 / (FFT_SIZE - 1) as f64;
        (0.5 - 0.5 * phase.cos()) as f32
    })
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum MusicStyle {
    /// Vertical spectrum bars mapped onto the G75 Pro's physical keyboard
    /// columns, red at the bottom row fading to warm white at the top.
    #[default]
    Equalizer,
    Pulse,
    Wave,
}

impl MusicStyle {
    pub(crate) const ALL: [MusicStyle; 3] =
        [MusicStyle::Equalizer, MusicStyle::Pulse, MusicStyle::Wave];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Equalizer => "Equalizer",
            Self::Pulse => "Pulse",
            Self::Wave => "Wave",
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Equalizer => 0,
            Self::Pulse => 1,
            Self::Wave => 2,
        }
    }
}

/// Selectable vertical color palette for the Equalizer style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum EqualizerColor {
    /// Deep red through coral to warm white.
    #[default]
    Inferno,
    /// Navy through cyan to icy white.
    Ocean,
    /// Deep green through mint to pale white.
    Aurora,
    /// Violet through magenta and orange to warm white.
    Sunset,
    /// Frequency-mapped rainbow with white tips.
    Rainbow,
}

impl EqualizerColor {
    pub(crate) const ALL: [EqualizerColor; 5] = [
        EqualizerColor::Inferno,
        EqualizerColor::Ocean,
        EqualizerColor::Aurora,
        EqualizerColor::Sunset,
        EqualizerColor::Rainbow,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Inferno => "Inferno",
            Self::Ocean => "Ocean",
            Self::Aurora => "Aurora",
            Self::Sunset => "Sunset",
            Self::Rainbow => "Rainbow",
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Inferno => 0,
            Self::Ocean => 1,
            Self::Aurora => 2,
            Self::Sunset => 3,
            Self::Rainbow => 4,
        }
    }

    pub(crate) fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Ocean,
            2 => Self::Aurora,
            3 => Self::Sunset,
            4 => Self::Rainbow,
            _ => Self::Inferno,
        }
    }
}

/// User-selectable Music Sync look and feel. Sensitivity is `0..=2` (low,
/// medium, high); brightness is a percentage in `1..=100`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MusicSyncOptions {
    pub(crate) style: MusicStyle,
    pub(crate) equalizer_color: EqualizerColor,
    pub(crate) sensitivity: u8,
    pub(crate) brightness_pct: u8,
}

impl Default for MusicSyncOptions {
    fn default() -> Self {
        Self {
            style: MusicStyle::Equalizer,
            equalizer_color: EqualizerColor::Inferno,
            sensitivity: 1,
            brightness_pct: 100,
        }
    }
}

impl MusicSyncOptions {
    pub(crate) fn sensitivity_label(self) -> &'static str {
        match self.sensitivity {
            0 => "Low",
            1 => "Medium",
            _ => "High",
        }
    }

    pub(crate) fn sensitivity_gain(self) -> f32 {
        match self.sensitivity {
            0 => 1.0,
            1 => 1.45,
            _ => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AudioAnalysis {
    /// Input RMS amplitude before adaptive normalization.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) rms: f32,
    /// Adaptively normalized overall level (`0..=1`).
    pub(crate) level: f32,
    /// Normalized low, mid and high band energy (`0..=1`).
    pub(crate) bass: f32,
    pub(crate) mid: f32,
    pub(crate) treble: f32,
    /// True on a detected bass transient (subject to a short cooldown).
    pub(crate) beat: bool,
    /// Log-spaced spectrum bars from 40 Hz to 16 kHz (`0..=1`).
    pub(crate) spectrum: [f32; SPECTRUM_BANDS],
    /// Unnormalized peak magnitude per log-spaced band (gated to zero on
    /// silence). Used by the equalizer for cross-band relative dynamics.
    pub(crate) raw_spectrum: [f32; SPECTRUM_BANDS],
}

/// Streaming analyzer that keeps the most recent FFT window and adaptive
/// level/band references so both quiet and loud material produce usable light.
pub(crate) struct MusicAnalyzer {
    ring: [f32; FFT_SIZE],
    write_pos: usize,
    filled: usize,
    level_ref: f32,
    band_refs: [f32; SPECTRUM_BANDS],
    bass_avg: f32,
    last_bass_raw: f32,
    last_beat_ms: Option<f64>,
}

impl Default for MusicAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicAnalyzer {
    pub(crate) fn new() -> Self {
        Self {
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            filled: 0,
            level_ref: 0.0,
            band_refs: [0.0; SPECTRUM_BANDS],
            bass_avg: 0.0,
            last_bass_raw: 0.0,
            last_beat_ms: None,
        }
    }

    pub(crate) fn push_samples(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.ring[self.write_pos] = if sample.is_finite() { sample } else { 0.0 };
            self.write_pos = (self.write_pos + 1) % FFT_SIZE;
            self.filled = (self.filled + 1).min(FFT_SIZE);
        }
    }

    fn chronological_samples(&self) -> [f32; FFT_SIZE] {
        let mut output = [0.0f32; FFT_SIZE];
        let start = if self.filled >= FFT_SIZE {
            self.write_pos
        } else {
            0
        };
        for (index, slot) in output.iter_mut().take(self.filled).enumerate() {
            *slot = self.ring[(start + index) % FFT_SIZE];
        }
        output
    }

    pub(crate) fn analyze(&mut self, options: MusicSyncOptions, now_ms: f64) -> AudioAnalysis {
        let samples = self.chronological_samples();
        let sample_count = self.filled.max(1);
        let rms = if self.filled == 0 {
            0.0
        } else {
            (samples[..self.filled]
                .iter()
                .map(|sample| sample * sample)
                .sum::<f32>()
                / sample_count as f32)
                .sqrt()
        };
        let gated_rms = if rms < NOISE_FLOOR_RMS { 0.0 } else { rms };

        let mut re = samples;
        let mut im = [0.0f32; FFT_SIZE];
        for (value, window) in re.iter_mut().zip(HANN_WINDOW.iter()) {
            *value *= *window;
        }
        fft_in_place(&mut re, &mut im);

        let bin_hz = SAMPLE_RATE as f32 / FFT_SIZE as f32;
        let magnitude_scale = 4.0 / FFT_SIZE as f32;
        let magnitude_at = |bin: usize| -> f32 {
            (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * magnitude_scale
        };

        let mut raw_bands = [0.0f32; SPECTRUM_BANDS];
        let ratio = MAX_SPECTRUM_HZ / MIN_SPECTRUM_HZ;
        for (band, raw) in raw_bands.iter_mut().enumerate() {
            let low = MIN_SPECTRUM_HZ * ratio.powf(band as f32 / SPECTRUM_BANDS as f32);
            let high = MIN_SPECTRUM_HZ * ratio.powf((band + 1) as f32 / SPECTRUM_BANDS as f32);
            let first_bin = ((low / bin_hz).round() as usize).max(1);
            let last_bin = ((high / bin_hz).round() as usize)
                .max(first_bin + 1)
                .min(FFT_SIZE / 2);
            let mut peak = 0.0f32;
            for bin in first_bin..last_bin {
                peak = peak.max(magnitude_at(bin));
            }
            *raw = if gated_rms == 0.0 { 0.0 } else { peak };
        }

        let bass_first_bin = ((30.0 / bin_hz).round() as usize).max(1);
        let bass_last_bin = ((180.0 / bin_hz).round() as usize).max(bass_first_bin + 1);
        let bass_raw = if gated_rms == 0.0 {
            0.0
        } else {
            (bass_first_bin..bass_last_bin)
                .map(magnitude_at)
                .fold(0.0f32, f32::max)
        };

        let gain = options.sensitivity_gain();
        self.level_ref = (self.level_ref * 0.995).max(gated_rms).max(LEVEL_REF_FLOOR);
        let level = (gated_rms * gain / self.level_ref).clamp(0.0, 1.0);

        let mut spectrum = [0.0f32; SPECTRUM_BANDS];
        for (band, normalized) in spectrum.iter_mut().enumerate() {
            self.band_refs[band] = (self.band_refs[band] * 0.995)
                .max(raw_bands[band])
                .max(BAND_REF_FLOOR / gain);
            *normalized = (raw_bands[band] * gain / self.band_refs[band]).clamp(0.0, 1.0);
        }

        let bass = spectrum[..4].iter().copied().fold(0.0f32, f32::max);
        let mid = spectrum[4..10].iter().copied().sum::<f32>() / 6.0;
        let treble = spectrum[10..].iter().copied().sum::<f32>() / (SPECTRUM_BANDS - 10) as f32;

        let mut beat = false;
        // Require both a rise over the recent average and over the previous
        // analysis frame so a sustained bass line does not retrigger beats.
        if bass_raw
            > (self.bass_avg * 1.7)
                .max(self.last_bass_raw * 1.25)
                .max(0.0025)
        {
            let cooldown_ok = self
                .last_beat_ms
                .is_none_or(|last| now_ms - last >= BEAT_MIN_INTERVAL_MS);
            if cooldown_ok {
                beat = true;
                self.last_beat_ms = Some(now_ms);
            }
        }
        self.bass_avg = self.bass_avg * 0.94 + bass_raw * 0.06;
        self.last_bass_raw = bass_raw;

        AudioAnalysis {
            rms,
            level,
            bass,
            mid,
            treble,
            beat,
            spectrum,
            raw_spectrum: raw_bands,
        }
    }
}

#[derive(Clone, Copy)]
struct EqualizerKey {
    slot: usize,
    row: usize,
}

struct EqualizerLayout {
    /// Keys in each physical column, ordered bottom row first.
    columns: [Vec<EqualizerKey>; EQUALIZER_COLUMNS],
}

/// G75 Pro equalizer geometry. Slot indices are `keyList`/`0x08` slot
/// positions, which runs column-major: slot / 6 selects one of 16 physical
/// columns and slot % 6 selects the 6 keyboard rows (top to bottom).
static EQUALIZER_LAYOUT: LazyLock<EqualizerLayout> = LazyLock::new(|| {
    let model = ModelSpec::by_id("G75_Pro").expect("G75_Pro registry entry missing");
    let mut columns: [Vec<EqualizerKey>; EQUALIZER_COLUMNS] = std::array::from_fn(|_| Vec::new());
    for key in model.layout {
        if key.slot >= model.key_records || key.slot >= model.led_count {
            continue;
        }
        let column = key.slot / EQUALIZER_ROWS;
        if column < EQUALIZER_COLUMNS {
            columns[column].push(EqualizerKey {
                slot: key.slot,
                row: key.row.min(EQUALIZER_ROWS - 1),
            });
        }
    }
    for column in &mut columns {
        column.sort_by_key(|key| std::cmp::Reverse(key.row));
    }
    debug_assert!(columns.iter().all(|column| !column.is_empty()));
    debug_assert_eq!(
        columns.iter().map(Vec::len).sum::<usize>(),
        model.layout.len()
    );
    EqualizerLayout { columns }
});

/// Stateful audio-reactive frame renderer producing a per-key RGB block
/// (`[R plane][G plane][B plane]`, `led_count` LEDs per plane).
pub(crate) struct MusicVisualizer {
    hue: f32,
    phase: f32,
    last_ms: Option<f64>,
    level_env: f32,
    bass_env: f32,
    mid_env: f32,
    treble_env: f32,
    beat_env: f32,
    bands: [f32; SPECTRUM_BANDS],
    equalizer_levels: [f32; SPECTRUM_BANDS],
    equalizer_band_refs_db: [f32; SPECTRUM_BANDS],
}

impl Default for MusicVisualizer {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicVisualizer {
    pub(crate) fn new() -> Self {
        Self {
            hue: 0.0,
            phase: 0.0,
            last_ms: None,
            level_env: 0.0,
            bass_env: 0.0,
            mid_env: 0.0,
            treble_env: 0.0,
            beat_env: 0.0,
            bands: [0.0; SPECTRUM_BANDS],
            equalizer_levels: [0.0; SPECTRUM_BANDS],
            equalizer_band_refs_db: [EQUALIZER_DB_FLOOR; SPECTRUM_BANDS],
        }
    }

    pub(crate) fn render(
        &mut self,
        analysis: &AudioAnalysis,
        options: MusicSyncOptions,
        led_count: usize,
        now_ms: f64,
    ) -> Vec<u8> {
        if led_count == 0 {
            return Vec::new();
        }
        let dt = match self.last_ms {
            Some(previous) => ((now_ms - previous) / 1000.0).clamp(0.0, 0.25) as f32,
            None => 1.0 / 30.0,
        };
        self.last_ms = Some(now_ms);

        self.level_env = smooth(self.level_env, analysis.level, dt, 0.035, 0.22);
        self.bass_env = smooth(self.bass_env, analysis.bass, dt, 0.03, 0.24);
        self.mid_env = smooth(self.mid_env, analysis.mid, dt, 0.035, 0.20);
        self.treble_env = smooth(self.treble_env, analysis.treble, dt, 0.025, 0.16);
        if analysis.beat {
            self.beat_env = 1.0;
        } else {
            self.beat_env *= (-dt / 0.17).exp();
        }
        for (band, target) in self.bands.iter_mut().zip(analysis.spectrum.iter()) {
            *band = smooth(*band, *target, dt, 0.03, 0.21);
        }
        self.update_equalizer(analysis, dt, options.sensitivity);

        let energy = self.level_env;
        let brightness = (options.brightness_pct as f32 / 100.0).clamp(0.0, 1.0);
        self.hue = (self.hue + dt * (0.04 + 0.24 * energy + 0.22 * self.treble_env)) % 1.0;
        self.phase = (self.phase
            + dt * (1.1 + 3.8 * energy + 3.2 * self.bass_env + 2.0 * self.beat_env))
            % std::f32::consts::TAU;

        let mut block = vec![0u8; led_count * 3];
        if options.style == MusicStyle::Equalizer {
            self.render_equalizer(&mut block, led_count, brightness, options.equalizer_color);
            return block;
        }

        let gate = (energy + self.beat_env * 0.8 + self.bass_env * 0.4).clamp(0.0, 1.0);
        if gate < 0.004 {
            return block;
        }

        for led in 0..led_count {
            let pos = if led_count <= 1 {
                0.0
            } else {
                led as f32 / (led_count - 1) as f32
            };
            let color = match options.style {
                MusicStyle::Pulse => self.pulse_color(pos, energy, brightness),
                MusicStyle::Wave => self.wave_color(pos, energy, brightness),
                MusicStyle::Equalizer => unreachable!(),
            };
            block[led] = (color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            block[led_count + led] = (color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            block[2 * led_count + led] = (color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        block
    }

    /// Convert the cross-band FFT magnitudes into relative equalizer heights.
    /// Each band is normalized against its own slowly decaying peak reference
    /// in tilted dB, gated relative to the loudest band, lightly smoothed into
    /// neighboring columns, then shaped with a contrast curve. This keeps
    /// bars bouncing and hills smooth instead of letting bass bands saturate.
    fn update_equalizer(&mut self, analysis: &AudioAnalysis, dt: f32, sensitivity: u8) {
        let mut tilted_db = [f32::NEG_INFINITY; SPECTRUM_BANDS];
        let mut max_db = f32::NEG_INFINITY;
        for (band, raw) in analysis.raw_spectrum.iter().enumerate() {
            if raw.is_finite() && *raw > 1e-7 {
                let db = 20.0 * raw.log10() + band as f32 * EQUALIZER_TILT_DB_PER_BAND;
                tilted_db[band] = db;
                max_db = max_db.max(db);
            }
        }
        let decay = EQUALIZER_REF_DECAY_DB_PER_SEC * dt;
        let mut normalized = [0.0f32; SPECTRUM_BANDS];
        let mut active = [false; SPECTRUM_BANDS];
        for band in 0..SPECTRUM_BANDS {
            let decayed = (self.equalizer_band_refs_db[band] - decay).max(EQUALIZER_DB_FLOOR);
            let db = tilted_db[band];
            if db.is_finite() {
                let reference = decayed.max(db);
                self.equalizer_band_refs_db[band] = reference;
                if db > max_db - EQUALIZER_DB_GATE {
                    active[band] = true;
                    normalized[band] = ((db - (reference - EQUALIZER_DB_RANGE))
                        / EQUALIZER_DB_RANGE)
                        .clamp(0.0, 1.0);
                }
            } else {
                self.equalizer_band_refs_db[band] = decayed;
            }
        }
        let mut smoothed = [0.0f32; SPECTRUM_BANDS];
        for (band, value) in smoothed.iter_mut().enumerate() {
            let mut total = normalized[band];
            let mut weight = 1.0f32;
            if band > 0 {
                total += normalized[band - 1] * EQUALIZER_NEIGHBOR_BLEND;
                weight += EQUALIZER_NEIGHBOR_BLEND;
            }
            if band + 1 < SPECTRUM_BANDS {
                total += normalized[band + 1] * EQUALIZER_NEIGHBOR_BLEND;
                weight += EQUALIZER_NEIGHBOR_BLEND;
            }
            *value = normalized[band].max(total / weight);
        }
        let sensitivity_scale = equalizer_sensitivity_scale(sensitivity);
        for band in 0..SPECTRUM_BANDS {
            let target = if active[band] {
                let curve = ((smoothed[band] - EQUALIZER_CURVE_START)
                    / (1.0 - EQUALIZER_CURVE_START))
                    .clamp(0.0, 1.0)
                    .powf(EQUALIZER_CURVE_EXPONENT);
                let shape =
                    (1.0 - (max_db - tilted_db[band]) / EQUALIZER_SHAPE_RANGE_DB).clamp(0.0, 1.0);
                let level = curve
                    * (1.0 - EQUALIZER_SHAPE_MIX + EQUALIZER_SHAPE_MIX * shape)
                    * sensitivity_scale;
                if level < EQUALIZER_MIN_LEVEL {
                    0.0
                } else {
                    level.clamp(0.0, 1.0)
                }
            } else {
                0.0
            };
            self.equalizer_levels[band] =
                smooth(self.equalizer_levels[band], target, dt, 0.012, 0.13);
        }
    }

    fn render_equalizer(
        &self,
        block: &mut [u8],
        led_count: usize,
        brightness: f32,
        palette: EqualizerColor,
    ) {
        let layout = &*EQUALIZER_LAYOUT;
        for (column_index, keys) in layout.columns.iter().enumerate() {
            let level = self.equalizer_levels[column_index].clamp(0.0, 1.0);
            if level < EQUALIZER_MIN_LEVEL || keys.is_empty() {
                continue;
            }
            // Bars occupy the same 6-row height grid in every column, so
            // missing physical keys (spacebar/arrow gaps) stay dark instead
            // of compressing the bar in that column.
            let scaled = level * EQUALIZER_ROWS as f32;
            let lit_rows = (scaled.ceil() as usize).clamp(1, EQUALIZER_ROWS);
            let top_row = EQUALIZER_ROWS - lit_rows;
            let tip_fraction = (scaled - (lit_rows as f32 - 1.0)).clamp(0.0, 1.0);
            let mut lit_count = 0usize;
            let mut tip_row: Option<usize> = None;
            for key in keys.iter().filter(|key| key.row >= top_row) {
                lit_count += 1;
                tip_row = Some(tip_row.map_or(key.row, |row| row.min(key.row)));
            }
            let multi_key = lit_count >= 2;
            for key in keys.iter().filter(|key| key.row >= top_row) {
                if key.slot >= led_count {
                    continue;
                }
                let is_tip = Some(key.row) == tip_row;
                let color = equalizer_key_color(
                    column_index,
                    key.row,
                    is_tip,
                    multi_key,
                    tip_fraction,
                    brightness,
                    palette,
                );
                block[key.slot] = color[0];
                block[led_count + key.slot] = color[1];
                block[2 * led_count + key.slot] = color[2];
            }
        }
    }

    fn pulse_color(&self, pos: f32, energy: f32, brightness: f32) -> [f32; 3] {
        let ripple = 0.5 + 0.5 * (pos * std::f32::consts::TAU * 2.0 + self.phase).sin();
        let value = (energy * 0.46 + self.bass_env * 0.20 + self.beat_env * 0.68).clamp(0.0, 1.0)
            * (0.86 + 0.14 * ripple);
        let hue = (0.58 + self.hue + 0.08 * ripple) % 1.0;
        let saturation = (0.82 - self.beat_env * 0.62).clamp(0.0, 1.0);
        let [r, g, b] = hsv_to_rgb(hue, saturation, value * brightness);
        [r, g, b]
    }

    fn wave_color(&self, pos: f32, energy: f32, brightness: f32) -> [f32; 3] {
        let spatial = 0.5 + 0.5 * (pos * std::f32::consts::TAU * 2.0 + self.phase).sin();
        let shimmer = 0.5 + 0.5 * (pos * std::f32::consts::TAU * 5.0 - self.phase * 1.7).sin();
        let base = (energy * 0.72 + self.bass_env * 0.20 + self.beat_env * 0.35).clamp(0.0, 1.0);
        let value =
            (base * (0.24 + 0.76 * spatial) + self.treble_env * 0.14 * shimmer).clamp(0.0, 1.0);
        let hue = (0.55 + pos * 0.56 + self.hue * 0.62 + 0.10 * (self.phase * 0.5).sin()) % 1.0;
        let saturation = (0.86 - self.beat_env * 0.28).clamp(0.0, 1.0);
        let [r, g, b] = hsv_to_rgb(hue, saturation, value * brightness);
        [r, g, b]
    }
}

fn equalizer_sensitivity_scale(sensitivity: u8) -> f32 {
    match sensitivity {
        0 => 0.78,
        1 => 1.0,
        _ => 1.28,
    }
}

fn equalizer_key_color(
    column: usize,
    row: usize,
    is_tip: bool,
    multi_key: bool,
    tip_fraction: f32,
    brightness: f32,
    palette: EqualizerColor,
) -> [u8; 3] {
    let vertical = (EQUALIZER_ROWS.saturating_sub(1).saturating_sub(row) as f32
        / (EQUALIZER_ROWS - 1) as f32)
        .clamp(0.0, 1.0);
    let mut color = equalizer_ramp(palette, column, vertical);
    if is_tip && multi_key {
        let heat = ((0.14 + 0.36 * tip_fraction) * (0.35 + 0.65 * vertical)).clamp(0.0, 0.6);
        color = mix_rgb(color, equalizer_tip_color(palette, column), heat);
    }
    let scale = 255.0 * brightness.clamp(0.0, 1.0);
    [
        (color[0] * scale).round().clamp(0.0, 255.0) as u8,
        (color[1] * scale).round().clamp(0.0, 255.0) as u8,
        (color[2] * scale).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Vertical equalizer gradient for the selected palette, from the bottom row
/// (`t = 0`) to the top row (`t = 1`).
fn equalizer_ramp(palette: EqualizerColor, column: usize, t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    match palette {
        EqualizerColor::Inferno => sample_equalizer_ramp(&INFERNO_RAMP, t),
        EqualizerColor::Ocean => sample_equalizer_ramp(&OCEAN_RAMP, t),
        EqualizerColor::Aurora => sample_equalizer_ramp(&AURORA_RAMP, t),
        EqualizerColor::Sunset => sample_equalizer_ramp(&SUNSET_RAMP, t),
        EqualizerColor::Rainbow => rainbow_equalizer_color(column, t),
    }
}

fn equalizer_tip_color(palette: EqualizerColor, column: usize) -> [f32; 3] {
    match palette {
        EqualizerColor::Inferno => [1.00, 0.90, 0.86],
        EqualizerColor::Ocean => [0.86, 0.99, 1.00],
        EqualizerColor::Aurora => [0.88, 1.00, 0.94],
        EqualizerColor::Sunset => [1.00, 0.95, 0.82],
        EqualizerColor::Rainbow => {
            let hue = rainbow_hue(column);
            hsv_to_rgb(hue, 0.14, 1.0)
        }
    }
}

const INFERNO_RAMP: [(f32, [f32; 3]); 6] = [
    (0.00, [1.00, 0.05, 0.03]),
    (0.22, [1.00, 0.07, 0.035]),
    (0.46, [1.00, 0.12, 0.06]),
    (0.68, [1.00, 0.24, 0.16]),
    (0.86, [1.00, 0.50, 0.42]),
    (1.00, [1.00, 0.86, 0.80]),
];

const OCEAN_RAMP: [(f32, [f32; 3]); 6] = [
    (0.00, [0.02, 0.06, 0.55]),
    (0.28, [0.02, 0.16, 0.95]),
    (0.52, [0.03, 0.42, 1.00]),
    (0.72, [0.05, 0.72, 1.00]),
    (0.90, [0.35, 0.92, 1.00]),
    (1.00, [0.80, 0.98, 1.00]),
];

const AURORA_RAMP: [(f32, [f32; 3]); 6] = [
    (0.00, [0.02, 0.35, 0.22]),
    (0.25, [0.03, 0.62, 0.32]),
    (0.50, [0.05, 0.90, 0.42]),
    (0.70, [0.10, 0.96, 0.68]),
    (0.88, [0.35, 0.95, 0.86]),
    (1.00, [0.80, 1.00, 0.94]),
];

const SUNSET_RAMP: [(f32, [f32; 3]); 6] = [
    (0.00, [0.42, 0.03, 0.45]),
    (0.25, [0.82, 0.05, 0.48]),
    (0.50, [1.00, 0.16, 0.34]),
    (0.72, [1.00, 0.40, 0.16]),
    (0.88, [1.00, 0.68, 0.32]),
    (1.00, [1.00, 0.90, 0.72]),
];

fn sample_equalizer_ramp(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    for pair in stops.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return mix_rgb(c0, c1, k);
        }
    }
    stops.last().map_or([0.0, 0.0, 0.0], |(_, color)| *color)
}

fn rainbow_hue(column: usize) -> f32 {
    if EQUALIZER_COLUMNS <= 1 {
        0.0
    } else {
        (column.min(EQUALIZER_COLUMNS - 1) as f32 / (EQUALIZER_COLUMNS - 1) as f32) * 0.82
    }
}

fn rainbow_equalizer_color(column: usize, t: f32) -> [f32; 3] {
    let hue = rainbow_hue(column);
    let saturation = (1.0 - t.powf(1.35) * 0.84).clamp(0.0, 1.0);
    let value = 0.86 + 0.14 * t;
    hsv_to_rgb(hue, saturation, value)
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], amount: f32) -> [f32; 3] {
    let amount = amount.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * amount,
        a[1] + (b[1] - a[1]) * amount,
        a[2] + (b[2] - a[2]) * amount,
    ]
}

fn smooth(current: f32, target: f32, dt: f32, attack_tau: f32, release_tau: f32) -> f32 {
    let tau = if target > current {
        attack_tau
    } else {
        release_tau
    };
    let alpha = (1.0 - (-dt / tau).exp()).clamp(0.0, 1.0);
    current + (target - current) * alpha
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    let hue = hue.rem_euclid(1.0) * 6.0;
    let sector = hue.floor();
    let fraction = hue - sector;
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - saturation * fraction);
    let t = value * (1.0 - saturation * (1.0 - fraction));
    match sector as u32 % 6 {
        0 => [value, t, p],
        1 => [q, value, p],
        2 => [p, value, t],
        3 => [p, q, value],
        4 => [t, p, value],
        _ => [value, p, q],
    }
}

fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(n.is_power_of_two());

    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        let step_re = angle.cos();
        let step_im = angle.sin();
        let half = len / 2;
        for start in (0..n).step_by(len) {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for offset in 0..half {
                let even = start + offset;
                let odd = even + half;
                let u_re = re[even];
                let u_im = im[even];
                let v_re = re[odd] * w_re - im[odd] * w_im;
                let v_im = re[odd] * w_im + im[odd] * w_re;
                re[even] = u_re + v_re;
                im[even] = u_im + v_im;
                re[odd] = u_re - v_re;
                im[odd] = u_im - v_im;
                let next_re = w_re * step_re - w_im * step_im;
                let next_im = w_re * step_im + w_im * step_re;
                w_re = next_re;
                w_im = next_im;
            }
        }
        len <<= 1;
    }
}

/// Convert little-endian mono `F32` PCM bytes from the capture read buffer.
/// Trailing partial frames are ignored.
pub(crate) fn decode_f32_le_mono(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amplitude: f32, frequency: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|index| {
                let t = index as f32 / SAMPLE_RATE as f32;
                amplitude * (std::f32::consts::TAU * frequency * t).sin()
            })
            .collect()
    }

    #[test]
    fn fft_isolates_a_sine_bin() {
        let frequency = 1000.0f32;
        let mut re: Vec<f32> = (0..FFT_SIZE)
            .map(|index| {
                let t = index as f32 / SAMPLE_RATE as f32;
                (std::f32::consts::TAU * frequency * t).sin()
            })
            .collect();
        let mut im = vec![0.0f32; FFT_SIZE];
        fft_in_place(&mut re, &mut im);
        let bin = (frequency / (SAMPLE_RATE as f32 / FFT_SIZE as f32)).round() as usize;
        let magnitude = |index: usize| (re[index] * re[index] + im[index] * im[index]).sqrt();
        let peak = (1..FFT_SIZE / 2)
            .max_by(|a, b| magnitude(*a).total_cmp(&magnitude(*b)))
            .unwrap();
        assert_eq!(peak, bin);
    }

    #[test]
    fn analyzer_distinguishes_bass_from_treble() {
        let options = MusicSyncOptions::default();
        let mut bass_analyzer = MusicAnalyzer::new();
        bass_analyzer.push_samples(&sine(0.5, 90.0, FFT_SIZE));
        let bass = bass_analyzer.analyze(options, 0.0);
        assert!(bass.rms > 0.2, "rms {}", bass.rms);
        assert!(bass.level > 0.0);
        assert!(
            bass.bass > bass.treble,
            "bass={} treble={}",
            bass.bass,
            bass.treble
        );

        let mut treble_analyzer = MusicAnalyzer::new();
        treble_analyzer.push_samples(&sine(0.5, 6000.0, FFT_SIZE));
        let treble = treble_analyzer.analyze(options, 0.0);
        assert!(
            treble.treble > treble.bass,
            "bass={} treble={}",
            treble.bass,
            treble.treble
        );
    }

    #[test]
    fn silence_analysis_is_zero_and_renders_dark() {
        let options = MusicSyncOptions::default();
        let mut analyzer = MusicAnalyzer::new();
        analyzer.push_samples(&vec![0.0; FFT_SIZE]);
        let analysis = analyzer.analyze(options, 0.0);
        assert_eq!(analysis.rms, 0.0);
        assert_eq!(analysis.level, 0.0);
        assert!(!analysis.beat);
        assert!(analysis.spectrum.iter().all(|value| *value == 0.0));

        for style in MusicStyle::ALL {
            let mut visualizer = MusicVisualizer::new();
            let block =
                visualizer.render(&analysis, MusicSyncOptions { style, ..options }, 126, 33.0);
            assert_eq!(block.len(), 126 * 3);
            assert!(
                block.iter().all(|byte| *byte == 0),
                "{style:?} was not dark"
            );
        }
    }

    #[test]
    fn visualizer_frames_have_valid_shape_and_react_to_audio() {
        let options = MusicSyncOptions {
            brightness_pct: 100,
            ..MusicSyncOptions::default()
        };
        let mut analyzer = MusicAnalyzer::new();
        let mut samples = sine(0.4, 120.0, FFT_SIZE);
        // Add higher components so multiple spectrum bands light up.
        let highs = sine(0.2, 2500.0, FFT_SIZE);
        let air = sine(0.1, 9000.0, FFT_SIZE);
        for (value, (high, air)) in samples.iter_mut().zip(highs.iter().zip(air.iter())) {
            *value += *high + *air;
        }
        analyzer.push_samples(&samples);
        let analysis = analyzer.analyze(options, 0.0);

        let mut frames = Vec::new();
        for style in MusicStyle::ALL {
            let mut visualizer = MusicVisualizer::new();
            let block =
                visualizer.render(&analysis, MusicSyncOptions { style, ..options }, 126, 33.0);
            assert_eq!(block.len(), 126 * 3);
            assert!(block.iter().any(|byte| *byte > 0), "{style:?} stayed dark");
            frames.push(block);
        }
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[0], frames[2]);
        assert_ne!(frames[1], frames[2]);

        let mut dim_visualizer = MusicVisualizer::new();
        let dim = dim_visualizer.render(
            &analysis,
            MusicSyncOptions {
                brightness_pct: 35,
                ..options
            },
            126,
            33.0,
        );
        let bright_max = frames[0].iter().copied().max().unwrap();
        let dim_max = dim.iter().copied().max().unwrap();
        assert!(dim_max < bright_max, "dim={dim_max} bright={bright_max}");
    }

    fn rgb_at(block: &[u8], led_count: usize, led: usize) -> [u8; 3] {
        [
            block[led],
            block[led_count + led],
            block[2 * led_count + led],
        ]
    }

    #[test]
    fn equalizer_layout_uses_all_82_g75_keys_in_16_physical_columns() {
        let model = ModelSpec::by_id("G75_Pro").unwrap();
        let layout = &*EQUALIZER_LAYOUT;
        assert_eq!(layout.columns.len(), 16);
        let total: usize = layout.columns.iter().map(Vec::len).sum();
        assert_eq!(total, model.layout.len());
        assert_eq!(total, 82);
        let mut slots: Vec<usize> = layout
            .columns
            .iter()
            .flat_map(|column| column.iter().map(|key| key.slot))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), 82);
        for (column_index, column) in layout.columns.iter().enumerate() {
            assert!(!column.is_empty(), "column {column_index} empty");
            assert!(
                column
                    .iter()
                    .all(|key| key.slot / EQUALIZER_ROWS == column_index),
                "key placed in wrong physical column"
            );
            assert!(
                column.windows(2).all(|pair| pair[0].row >= pair[1].row),
                "column not ordered bottom-up"
            );
            assert!(
                column
                    .iter()
                    .all(|key| key.row == key.slot % EQUALIZER_ROWS),
                "row does not match slot row"
            );
        }
        // Bottom row is slot 5 (left Ctrl); column 8 starts with Fn (slot 53).
        assert_eq!(layout.columns[0][0].slot, 5);
        assert_eq!(layout.columns[8][0].slot, 53);
        // Column 12 only has F12, = and ] on the top three physical rows.
        assert_eq!(
            layout.columns[12]
                .iter()
                .map(|key| key.row)
                .collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
    }

    #[test]
    fn equalizer_keeps_row_grid_across_columns_with_key_gaps() {
        let mut visualizer = MusicVisualizer::new();
        // Column 2 (slots 12..=17) spans two grid rows; column 12 only has
        // keys on rows 0..=2 (slots 72..=74).
        visualizer.equalizer_levels[2] = 0.30;
        visualizer.equalizer_levels[12] = 1.0;
        let mut block = vec![0u8; 126 * 3];
        visualizer.render_equalizer(&mut block, 126, 1.0, EqualizerColor::Inferno);

        // Column 2 lights its bottom two rows (Alt slot 17, X slot 16) and
        // leaves the next row dark.
        assert!(rgb_at(&block, 126, 17)[0] > 100);
        assert!(rgb_at(&block, 126, 16)[0] > 100);
        assert_eq!(rgb_at(&block, 126, 15), [0, 0, 0]);

        // Column 12's missing lower rows stay dark instead of compressing the
        // bar; its three available keys light warmest at the top.
        for slot in 75..=77 {
            assert_eq!(
                rgb_at(&block, 126, slot),
                [0, 0, 0],
                "gap column compressed bar into slot {slot}"
            );
        }
        let top = rgb_at(&block, 126, 72);
        let bottom = rgb_at(&block, 126, 74);
        assert!(top[1] > 150 && top[2] > 100, "top should be warm: {top:?}");
        assert!(
            bottom[0] > 200 && bottom[1] < 80,
            "bottom row2 should remain red: {bottom:?}"
        );
        assert!(top[1] > bottom[1]);
    }

    #[test]
    fn equalizer_levels_follow_band_peaks_then_release() {
        let options = MusicSyncOptions::default();
        let mut analysis = AudioAnalysis {
            level: 0.8,
            rms: 0.3,
            ..AudioAnalysis::default()
        };
        analysis.raw_spectrum[4] = 0.4;
        let mut visualizer = MusicVisualizer::new();
        for step in 0..8 {
            visualizer.render(&analysis, options, 126, step as f64 * 40.0);
        }
        let peak = visualizer.equalizer_levels[4];
        assert!(peak > 0.9, "peak level too low: {peak}");

        // Drop the band by 12 dB: beyond the 8 dB mapping window, so the bar
        // should fall even though the reference only decays slowly.
        analysis.raw_spectrum[4] = 0.4 * 10f32.powf(-12.0 / 20.0);
        for step in 8..18 {
            visualizer.render(&analysis, options, 126, step as f64 * 40.0);
        }
        let dropped = visualizer.equalizer_levels[4];
        assert!(dropped < 0.25, "band did not fall: {dropped}");

        // Restoring the level recovers the bar quickly.
        analysis.raw_spectrum[4] = 0.4;
        for step in 18..24 {
            visualizer.render(&analysis, options, 126, step as f64 * 40.0);
        }
        let recovered = visualizer.equalizer_levels[4];
        assert!(recovered > 0.8, "band did not recover: {recovered}");
    }

    #[test]
    fn equalizer_sensitivity_changes_bar_height() {
        let mut analysis = AudioAnalysis {
            level: 1.0,
            rms: 0.4,
            ..AudioAnalysis::default()
        };
        analysis.raw_spectrum[0] = 0.5;
        analysis.raw_spectrum[8] = 0.012;
        let lit_in_column = |sensitivity: u8| {
            let options = MusicSyncOptions {
                style: MusicStyle::Equalizer,
                sensitivity,
                brightness_pct: 100,
                ..MusicSyncOptions::default()
            };
            let mut visualizer = MusicVisualizer::new();
            let mut block = Vec::new();
            for step in 0..10 {
                block = visualizer.render(&analysis, options, 126, step as f64 * 40.0);
            }
            // Column 8 occupies slots 48..=53.
            (48..=53)
                .filter(|slot| rgb_at(&block, 126, *slot)[0] > 0)
                .count()
        };
        let low = lit_in_column(0);
        let medium = lit_in_column(1);
        let high = lit_in_column(2);
        assert!(
            low < high,
            "sensitivity had no effect: low={low} medium={medium} high={high}"
        );
        assert!(
            low <= medium && medium <= high,
            "sensitivity not monotonic: low={low} medium={medium} high={high}"
        );
    }

    #[test]
    fn equalizer_bars_rise_from_bottom_row_with_red_to_white_gradient() {
        let mut analysis = AudioAnalysis {
            level: 1.0,
            rms: 0.4,
            ..AudioAnalysis::default()
        };
        // Band 0 strong => full 6-key bar in column 0 (slots 0..=5).
        analysis.raw_spectrum[0] = 0.5;
        // Band 8 far below the gate threshold => column 8 stays dark.
        analysis.raw_spectrum[8] = 1e-4;
        let options = MusicSyncOptions {
            style: MusicStyle::Equalizer,
            brightness_pct: 100,
            ..MusicSyncOptions::default()
        };
        let mut visualizer = MusicVisualizer::new();
        let mut block = Vec::new();
        for step in 0..8 {
            block = visualizer.render(&analysis, options, 126, step as f64 * 40.0);
        }

        let bottom = rgb_at(&block, 126, 5);
        let top = rgb_at(&block, 126, 0);
        assert!(bottom[0] > 200, "bottom not bright: {bottom:?}");
        assert!(
            bottom[1] < 40 && bottom[2] < 40,
            "bottom row should stay red: {bottom:?}"
        );
        assert!(
            top[1] > 150 && top[2] > 100,
            "top row should warm toward white: {top:?}"
        );
        assert!(
            top[1] > bottom[1],
            "gradient did not rise: {top:?} {bottom:?}"
        );

        // Column 8 was gated out and stays dark.
        for slot in 48..=53 {
            assert_eq!(
                rgb_at(&block, 126, slot),
                [0, 0, 0],
                "gated column lit slot {slot}"
            );
        }
        // Unused LED slots stay dark.
        assert_eq!(rgb_at(&block, 126, 11), [0, 0, 0]);
        assert_eq!(rgb_at(&block, 126, 106), [0, 0, 0]);
    }

    #[test]
    fn equalizer_color_palettes_change_key_colors() {
        let mut analysis = AudioAnalysis {
            level: 1.0,
            rms: 0.4,
            ..AudioAnalysis::default()
        };
        // Light columns 0, 7, and 15 so rainbow can vary across columns.
        analysis.raw_spectrum[0] = 0.5;
        analysis.raw_spectrum[7] = 0.5;
        analysis.raw_spectrum[15] = 0.5;
        let render = |color: EqualizerColor| {
            let options = MusicSyncOptions {
                style: MusicStyle::Equalizer,
                equalizer_color: color,
                brightness_pct: 100,
                ..MusicSyncOptions::default()
            };
            let mut visualizer = MusicVisualizer::new();
            let mut block = Vec::new();
            for step in 0..8 {
                block = visualizer.render(&analysis, options, 126, step as f64 * 40.0);
            }
            block
        };

        let inferno = render(EqualizerColor::Inferno);
        let ocean = render(EqualizerColor::Ocean);
        let aurora = render(EqualizerColor::Aurora);
        let sunset = render(EqualizerColor::Sunset);
        let rainbow = render(EqualizerColor::Rainbow);
        for (name, block) in [
            ("ocean", &ocean),
            ("aurora", &aurora),
            ("sunset", &sunset),
            ("rainbow", &rainbow),
        ] {
            assert_ne!(&inferno, block, "{name} matched inferno");
        }
        assert_ne!(ocean, aurora);

        // Ocean bottom row is blue-dominant, Aurora is green-dominant.
        let ocean_bottom = rgb_at(&ocean, 126, 5);
        assert!(
            ocean_bottom[2] > ocean_bottom[0] + 80,
            "ocean bottom not blue: {ocean_bottom:?}"
        );
        let aurora_bottom = rgb_at(&aurora, 126, 5);
        assert!(
            aurora_bottom[1] > aurora_bottom[0] + 60,
            "aurora bottom not green: {aurora_bottom:?}"
        );
        // Rainbow colors differ between separated columns.
        let left = rgb_at(&rainbow, 126, 5);
        let right = rgb_at(&rainbow, 126, 5 + 15 * 6);
        assert_ne!(left, right, "rainbow columns should differ in hue");
    }

    #[test]
    fn equalizer_color_respects_brightness_scaling() {
        let mut analysis = AudioAnalysis {
            level: 1.0,
            rms: 0.4,
            ..AudioAnalysis::default()
        };
        analysis.raw_spectrum[0] = 0.5;
        let render = |brightness_pct: u8| {
            let options = MusicSyncOptions {
                style: MusicStyle::Equalizer,
                equalizer_color: EqualizerColor::Ocean,
                brightness_pct,
                ..MusicSyncOptions::default()
            };
            let mut visualizer = MusicVisualizer::new();
            let mut block = Vec::new();
            for step in 0..8 {
                block = visualizer.render(&analysis, options, 126, step as f64 * 40.0);
            }
            block
        };
        let full = render(100);
        let half = render(50);
        let full_max = full.iter().copied().max().unwrap();
        let half_max = half.iter().copied().max().unwrap();
        assert!(half_max < full_max, "half={half_max} full={full_max}");
        assert_eq!(half_max, (full_max as f32 * 0.5).round() as u8);
    }

    #[test]
    fn analyzer_detects_bass_transient_with_cooldown() {
        let options = MusicSyncOptions::default();
        let mut analyzer = MusicAnalyzer::new();
        analyzer.push_samples(&vec![0.0; FFT_SIZE]);
        let quiet = analyzer.analyze(options, 0.0);
        assert!(!quiet.beat);

        let burst = sine(0.7, 90.0, FFT_SIZE);
        analyzer.push_samples(&burst);
        let first = analyzer.analyze(options, 33.0);
        assert!(first.beat, "strong bass onset should register a beat");

        analyzer.push_samples(&burst);
        let cooldown = analyzer.analyze(options, 80.0);
        assert!(!cooldown.beat, "beat retriggered inside cooldown window");

        analyzer.push_samples(&burst);
        let later = analyzer.analyze(options, 220.0);
        assert!(
            !later.beat,
            "sustained tone should not keep retriggering beats"
        );
    }

    #[test]
    fn decode_f32_le_mono_reads_little_endian_samples() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        bytes.extend_from_slice(&(-0.5f32).to_le_bytes());
        bytes.push(0xaa); // trailing partial frame ignored
        let samples = decode_f32_le_mono(&bytes);
        assert_eq!(samples.len(), 2);
        assert!((samples[0] - 1.0).abs() < f32::EPSILON);
        assert!((samples[1] + 0.5).abs() < f32::EPSILON);
    }
}
