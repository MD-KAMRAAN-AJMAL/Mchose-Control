//! Host-side audio analysis and visualization for wired Music Sync lighting.
//!
//! The capture side requests mono `F32` PCM at 48 kHz from the operating
//! system's default output loopback. This module is deliberately independent
//! of OS capture APIs so analysis and frame rendering can be unit-tested
//! deterministically.

use std::sync::LazyLock;

pub(crate) const SAMPLE_RATE: u32 = 48_000;
pub(crate) const FFT_SIZE: usize = 2048;
pub(crate) const SPECTRUM_BANDS: usize = 16;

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
    #[default]
    Spectrum,
    Pulse,
    Wave,
}

impl MusicStyle {
    pub(crate) const ALL: [MusicStyle; 3] =
        [MusicStyle::Spectrum, MusicStyle::Pulse, MusicStyle::Wave];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Spectrum => "Spectrum",
            Self::Pulse => "Pulse",
            Self::Wave => "Wave",
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Spectrum => 0,
            Self::Pulse => 1,
            Self::Wave => 2,
        }
    }
}

/// User-selectable Music Sync look and feel. Sensitivity is `0..=2` (low,
/// medium, high); brightness is a percentage in `1..=100`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MusicSyncOptions {
    pub(crate) style: MusicStyle,
    pub(crate) sensitivity: u8,
    pub(crate) brightness_pct: u8,
}

impl Default for MusicSyncOptions {
    fn default() -> Self {
        Self {
            style: MusicStyle::Spectrum,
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
        }
    }
}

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

        let energy = self.level_env;
        let brightness = (options.brightness_pct as f32 / 100.0).clamp(0.0, 1.0);
        self.hue = (self.hue + dt * (0.04 + 0.24 * energy + 0.22 * self.treble_env)) % 1.0;
        self.phase = (self.phase
            + dt * (1.1 + 3.8 * energy + 3.2 * self.bass_env + 2.0 * self.beat_env))
            % std::f32::consts::TAU;

        let gate = (energy + self.beat_env * 0.8 + self.bass_env * 0.4).clamp(0.0, 1.0);
        let mut block = vec![0u8; led_count * 3];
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
                MusicStyle::Spectrum => self.spectrum_color(pos, energy, brightness),
                MusicStyle::Pulse => self.pulse_color(pos, energy, brightness),
                MusicStyle::Wave => self.wave_color(pos, energy, brightness),
            };
            block[led] = (color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            block[led_count + led] = (color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            block[2 * led_count + led] = (color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        block
    }

    fn spectrum_color(&self, pos: f32, energy: f32, brightness: f32) -> [f32; 3] {
        let band_pos = pos * (SPECTRUM_BANDS - 1) as f32;
        let lower = band_pos.floor() as usize;
        let upper = (lower + 1).min(SPECTRUM_BANDS - 1);
        let mix = band_pos - lower as f32;
        let band_value = self.bands[lower] * (1.0 - mix) + self.bands[upper] * mix;
        let neighbor_boost = self.bands[lower.max(1) - 1].max(self.bands[upper]);
        let bar = (band_value * 0.85 + neighbor_boost * 0.15).clamp(0.0, 1.0);
        let value =
            (bar * (0.72 + 0.28 * energy) + energy * 0.10 + self.beat_env * 0.14).clamp(0.0, 1.0);
        let hue = (0.58 + pos * 0.72 + self.hue * 0.35) % 1.0;
        let saturation = (0.9 - self.beat_env * 0.25).clamp(0.0, 1.0);
        let [r, g, b] = hsv_to_rgb(hue, saturation, value * brightness);
        [r, g, b]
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
