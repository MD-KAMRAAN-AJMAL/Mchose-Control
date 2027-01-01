use crate::{
    device::{has_wired_device, open_wired_device, with_wired_device},
    model::{self, ModelSpec},
    protocol::{
        LIGHTING_READ, PERFORMANCE_READ, decode_macro_table, encode_macro_table,
        read_vendor_block_with_header, read_vendor_macro_table, receiver_macro_key_record,
        send_key_layer_block, send_lighting_block, send_macro_block, send_performance_block,
        send_rgb_block,
    },
    services::local_library::{LocalMacro, LocalProfile},
};

fn active_model() -> &'static ModelSpec {
    model::active()
}

static DEVICE_TRANSACTION: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) struct KeyboardService;

#[derive(Clone)]
pub(crate) struct KeyboardSnapshot {
    pub(crate) is_wireless: bool,
    pub(crate) is_bluetooth: bool,
    pub(crate) battery_raw: u8,
    pub(crate) battery_status_raw: u8,
    pub(crate) effect_name: &'static str,
    pub(crate) effect_mode: u8,
    pub(crate) brightness: u8,
    pub(crate) lighting_speed: u8,
    pub(crate) lighting_multicolor: bool,
    pub(crate) polling_rate: &'static str,
    pub(crate) latency: &'static str,
    /// Semantic latency selection: 0 speed, 1 low latency (Z75 only), 2 standard.
    pub(crate) latency_mode: u8,
    pub(crate) win_key_locked: Option<bool>,
    pub(crate) sleep_raw: u8,
    pub(crate) mac_mode: u8,
    /// True when `macSwitch` equals the active model's Mac-mode value.
    pub(crate) mac_mode_active: bool,
    pub(crate) colors: Vec<(u8, u32)>,
    pub(crate) led_colors: Vec<u32>,
    pub(crate) device_macro_names: Vec<String>,
    pub(crate) raw_performance: Vec<u8>,
    pub(crate) raw_lighting: Vec<u8>,
    pub(crate) raw_layers: Vec<Vec<u8>>,
    pub(crate) raw_rgb: Vec<u8>,
    /// True once key layers, per-key RGB, and macro names have finished syncing.
    pub(crate) secondary_loaded: bool,
}

#[derive(Clone)]
pub(crate) struct SecondarySnapshot {
    pub(crate) raw_layers: Vec<Vec<u8>>,
    pub(crate) raw_rgb: Vec<u8>,
    pub(crate) device_macro_names: Vec<String>,
}

/// Coalesceable single-field mutations targeting the 128-byte performance block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PerfOp {
    PollingRate(u8),
    LatencyMode(u8),
    WinKeyLock(bool),
    MacMode(bool),
    SleepMinutes(u8),
    LightingMode(u8),
    LightingBrightness(u8),
    LightingSpeed(u8),
    LightingMulticolor(bool),
}

impl PerfOp {
    fn is_mode_dependent(self) -> bool {
        matches!(
            self,
            Self::LightingBrightness(_) | Self::LightingSpeed(_) | Self::LightingMulticolor(_)
        )
    }

    fn same_variant(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// Append `op` to `queue`, collapsing redundant updates while preserving
/// ordering between `LightingMode` switches and mode-dependent settings
/// (`LightingBrightness`, `LightingSpeed`, `LightingMulticolor`).
pub(crate) fn coalesce_perf_ops(queue: &mut Vec<PerfOp>, op: PerfOp) {
    if matches!(op, PerfOp::LightingMode(_)) {
        if let Some(last_mode_related) = queue.iter().rposition(|existing| {
            matches!(existing, PerfOp::LightingMode(_)) || existing.is_mode_dependent()
        }) && matches!(queue[last_mode_related], PerfOp::LightingMode(_))
        {
            queue[last_mode_related] = op;
            return;
        }
        queue.push(op);
        return;
    }
    if op.is_mode_dependent() {
        let search_start = queue
            .iter()
            .rposition(|existing| matches!(existing, PerfOp::LightingMode(_)))
            .map(|idx| idx + 1)
            .unwrap_or(0);
        if let Some(pos) = queue[search_start..]
            .iter()
            .position(|existing| existing.same_variant(op))
        {
            queue[search_start + pos] = op;
            return;
        }
        queue.push(op);
        return;
    }
    if let Some(pos) = queue.iter().position(|existing| existing.same_variant(op)) {
        queue[pos] = op;
    } else {
        queue.push(op);
    }
}

/// Layer 0 custom bindings and macros only execute while the keyboard is out
/// of Mac mode (`macSwitch = 0`) on the verified G75 Pro firmware. Fn/Fn2
/// layers are independent of that gate, so assigning them preserves Mac mode.
pub(super) fn layer_requires_windows_custom_mode(layer: u8) -> bool {
    layer == 0
}

pub(crate) fn validate_perf_op(op: PerfOp) -> Result<(), String> {
    let model = active_model();
    match op {
        PerfOp::PollingRate(index) => {
            if model.perf_polling.is_none() {
                return Err(format!(
                    "{} has no polling-rate selector.",
                    model.display_name
                ));
            }
            if !(1..=3).contains(&index) {
                return Err("Polling rate must be 250, 500, or 1000 Hz.".into());
            }
        }
        PerfOp::LatencyMode(mode) => {
            if model.supports_latency_one {
                if !(0..=2).contains(&mode) {
                    return Err("Latency mode must be 0 (speed), 1 (low), or 2 (standard).".into());
                }
            } else if !matches!(mode, 0 | 2) {
                return Err("Latency mode must be speed (0) or standard (2).".into());
            }
        }
        PerfOp::WinKeyLock(_) | PerfOp::MacMode(_) => {}
        PerfOp::SleepMinutes(minutes) => {
            if minutes > 30 {
                return Err("Sleep timeout must be between 0 (Never) and 30 minutes.".into());
            }
        }
        PerfOp::LightingMode(mode) => {
            if !model.supports_mode(mode) {
                return Err(format!(
                    "Lighting mode {mode} is not supported by {}.",
                    model.display_name
                ));
            }
        }
        PerfOp::LightingBrightness(value) => {
            let valid = if model.uses_discrete_brightness() {
                (1..=9).contains(&value)
            } else {
                value <= 100
            };
            if !valid {
                return Err(if model.uses_discrete_brightness() {
                    format!(
                        "Lighting brightness must be between 1 and 9 on {}.",
                        model.display_name
                    )
                } else {
                    "Lighting brightness must be between 0 and 100 percent.".into()
                });
            }
        }
        PerfOp::LightingSpeed(value) => {
            if value > 4 {
                return Err("Lighting speed must be between 0 and 4.".into());
            }
        }
        PerfOp::LightingMulticolor(_) => {}
    }
    Ok(())
}

pub(crate) fn apply_perf_op_to_block(block: &mut [u8], op: PerfOp) -> Result<(), String> {
    validate_perf_op(op)?;
    let model = active_model();
    match op {
        PerfOp::PollingRate(index) => {
            let offset = model
                .perf_polling
                .ok_or_else(|| format!("{} has no polling-rate selector.", model.display_name))?;
            block[offset] = index;
        }
        PerfOp::LatencyMode(mode) => {
            if model.supports_latency_one {
                block[model.perf_latency] = [0u8, 1, 3][usize::from(mode)];
                if let Some(offset) = model.perf_mode {
                    block[offset] = [0u8, 3, 10][usize::from(mode)];
                }
            } else {
                block[model.perf_latency] = if mode == 0 {
                    0
                } else if block[model.perf_latency] == 3 {
                    3
                } else {
                    2
                };
            }
        }
        PerfOp::WinKeyLock(locked) => {
            block[model.perf_win_lock] = u8::from(locked);
        }
        PerfOp::MacMode(enabled) => {
            block[model.perf_mac_switch] = if enabled { model.mac_switch_on } else { 0 };
            if enabled {
                block[model.perf_win_lock] = 0;
            }
        }
        PerfOp::SleepMinutes(minutes) => {
            block[model.perf_sleep] = minutes * 2;
        }
        PerfOp::LightingMode(mode) => {
            block[model.perf_light_type] = u8::from(mode == model.custom_light_mode);
            block[model.perf_light_mode] = mode;
        }
        PerfOp::LightingBrightness(value) => {
            let mode = block[model.perf_light_mode];
            if !lighting_capabilities(mode).brightness {
                return Err("Current lighting mode does not support brightness adjustment.".into());
            }
            let offset = model
                .light_slot(mode)
                .ok_or_else(|| "Current lighting mode has no brightness slot.".to_string())?;
            block[offset] = value;
        }
        PerfOp::LightingSpeed(value) => {
            let mode = block[model.perf_light_mode];
            if !lighting_capabilities(mode).speed {
                return Err("Current lighting mode does not support animation speed.".into());
            }
            let offset = model
                .light_slot(mode)
                .ok_or_else(|| "Current lighting mode has no speed slot.".to_string())?;
            let packed = block[offset + 1];
            let hi = packed >> 4;
            let lo = packed & 0x0f;
            let multi = if hi <= 4 { lo } else { hi };
            block[offset + 1] = (value << 4) | multi;
        }
        PerfOp::LightingMulticolor(multi) => {
            let mode = block[model.perf_light_mode];
            if !lighting_capabilities(mode).multicolor {
                return Err(
                    "Current lighting mode does not support single/multi-color switching.".into(),
                );
            }
            let offset = model
                .light_slot(mode)
                .ok_or_else(|| "Current lighting mode has no multi-color setting.".to_string())?;
            let packed = block[offset + 1];
            let hi = packed >> 4;
            let speed = if hi <= 4 { hi } else { packed & 0x0f };
            block[offset + 1] = (speed << 4) | if multi { 7 } else { 0 };
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
pub(crate) struct SnapshotPatch {
    pub(crate) performance: Option<Vec<u8>>,
    pub(crate) lighting_colors: Option<Vec<u8>>,
    pub(crate) rgb: Option<Vec<u8>>,
    pub(crate) layer: Option<(u8, Vec<u8>)>,
}

impl SnapshotPatch {
    pub(super) fn performance(perf: Vec<u8>) -> Self {
        Self {
            performance: Some(perf),
            ..Self::default()
        }
    }
}

struct PerfFields {
    effect_name: &'static str,
    effect_mode: u8,
    brightness: u8,
    lighting_speed: u8,
    lighting_multicolor: bool,
    polling_rate: &'static str,
    latency: &'static str,
    latency_mode: u8,
    win_key_locked: Option<bool>,
    sleep_raw: u8,
    mac_mode: u8,
    mac_mode_active: bool,
}

fn decode_perf_fields(perf: &[u8], model: &ModelSpec) -> PerfFields {
    let mode = perf[model.perf_light_mode];
    let active_slot = model.light_slot(mode);
    let fallback_slot = model.light_slot(1);
    let brightness = active_slot
        .or(fallback_slot)
        .map(|slot| perf[slot])
        .unwrap_or(0);
    let packed_mode = active_slot.map(|slot| perf[slot + 1]).unwrap_or(0);
    let hi = packed_mode >> 4;
    let lo = packed_mode & 0x0f;
    let lighting_speed = (if hi <= 4 { hi } else { lo }).min(4);
    let lighting_multicolor = (if hi <= 4 { lo } else { hi }) == 7;
    let polling_rate = model
        .perf_polling
        .map(|offset| match perf[offset] {
            1 => "250 Hz",
            2 => "500 Hz",
            3 => "1000 Hz",
            _ => "Unknown",
        })
        .unwrap_or("Auto");
    let raw_latency = perf[model.perf_latency];
    let (latency, latency_mode) = match raw_latency {
        0 => ("Speed", 0),
        1 if model.supports_latency_one => ("Low latency", 1),
        _ => ("Standard", 2),
    };
    let mac_mode = perf[model.perf_mac_switch];
    PerfFields {
        effect_name: effect_name(mode, model),
        effect_mode: mode,
        brightness,
        lighting_speed,
        lighting_multicolor,
        polling_rate,
        latency,
        latency_mode,
        win_key_locked: match perf[model.perf_win_lock] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        sleep_raw: perf[model.perf_sleep],
        mac_mode,
        mac_mode_active: mac_mode == model.mac_switch_on,
    }
}

fn decode_effect_colors(colors_raw: &[u8], model: &ModelSpec) -> Vec<(u8, u32)> {
    model
        .color_slots
        .iter()
        .map(|slot| {
            let offset = slot.offset;
            (
                slot.mode,
                (u32::from(colors_raw[offset]) << 16)
                    | (u32::from(colors_raw[offset + 1]) << 8)
                    | u32::from(colors_raw[offset + 2]),
            )
        })
        .collect()
}

fn decode_led_colors(rgb: &[u8], model: &ModelSpec) -> Vec<u32> {
    (0..model.led_count)
        .map(|index| {
            (u32::from(rgb[index]) << 16)
                | (u32::from(rgb[model.led_count + index]) << 8)
                | u32::from(rgb[2 * model.led_count + index])
        })
        .collect()
}

impl KeyboardSnapshot {
    /// Decodes `battery_status_raw` nibble layout evidenced in M HUB (`bit4 fullStatus`, `bit4 chargeStatus`).
    pub(crate) fn battery_charging(&self) -> bool {
        (self.battery_status_raw >> 4) == 1
    }

    pub(crate) fn battery_full(&self) -> bool {
        (self.battery_status_raw & 0x0f) != 0
    }

    /// Apply verified readback blocks in place so single-block actions do not
    /// have to re-read every untouched table from the keyboard.
    pub(crate) fn apply_patch(&mut self, patch: SnapshotPatch) {
        let model = active_model();
        if let Some(perf) = patch.performance
            && validate_performance_block(&perf).is_ok()
        {
            let fields = decode_perf_fields(&perf, model);
            self.effect_name = fields.effect_name;
            self.effect_mode = fields.effect_mode;
            self.brightness = fields.brightness;
            self.lighting_speed = fields.lighting_speed;
            self.lighting_multicolor = fields.lighting_multicolor;
            self.polling_rate = fields.polling_rate;
            self.latency = fields.latency;
            self.latency_mode = fields.latency_mode;
            self.win_key_locked = fields.win_key_locked;
            self.sleep_raw = fields.sleep_raw;
            self.mac_mode = fields.mac_mode;
            self.mac_mode_active = fields.mac_mode_active;
            self.raw_performance = perf;
        }
        if let Some(colors_raw) = patch.lighting_colors
            && colors_raw.len() >= model.light_len
        {
            self.colors = decode_effect_colors(&colors_raw, model);
            self.raw_lighting = colors_raw;
        }
        if let Some(rgb) = patch.rgb
            && rgb.len() >= model.rgb_len
        {
            self.led_colors = decode_led_colors(&rgb, model);
            self.raw_rgb = rgb;
        }
        if let Some((layer, table)) = patch.layer
            && usize::from(layer) < self.raw_layers.len()
            && table.len() >= model.key_table_len
        {
            self.raw_layers[usize::from(layer)] = table;
        }
    }

    /// Merge Stage-2 key layers, per-key RGB, and macro names without
    /// overwriting newer performance or lighting-color state.
    pub(crate) fn apply_secondary(&mut self, secondary: SecondarySnapshot) {
        let model = active_model();
        if secondary.raw_layers.len() == 3
            && secondary
                .raw_layers
                .iter()
                .all(|layer| layer.len() >= model.key_table_len)
        {
            self.raw_layers = secondary.raw_layers;
        }
        if secondary.raw_rgb.len() >= model.rgb_len {
            self.led_colors = decode_led_colors(&secondary.raw_rgb, model);
            self.raw_rgb = secondary.raw_rgb;
        }
        self.device_macro_names = secondary.device_macro_names;
        self.secondary_loaded = true;
    }

    /// Preview a performance-block change immediately in memory before the
    /// coalesced background write completes.
    pub(crate) fn apply_optimistic_perf_op(&mut self, op: PerfOp) -> Result<(), String> {
        let mut next = self.raw_performance.clone();
        apply_perf_op_to_block(&mut next, op)?;
        validate_performance_block(&next)?;
        self.apply_patch(SnapshotPatch::performance(next));
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LightingCapabilities {
    pub(crate) brightness: bool,
    pub(crate) speed: bool,
    pub(crate) color: bool,
    pub(crate) multicolor: bool,
}

/// Reference `KeyboardEffect` capability matrix for the active model's modes.
pub(crate) fn lighting_capabilities(mode: u8) -> LightingCapabilities {
    let model = active_model();
    if !model.supports_mode(mode) {
        return LightingCapabilities {
            brightness: false,
            speed: false,
            color: false,
            multicolor: false,
        };
    }
    let brightness = !matches!(mode, 0 | 15 | 17 | 19 | 21);
    let speed = !matches!(mode, 0 | 1 | 15 | 17 | 19 | 21);
    let color = !matches!(mode, 0 | 3 | 6 | 15 | 16 | 17);
    LightingCapabilities {
        brightness,
        speed,
        color,
        multicolor: color,
    }
}

pub(super) fn validate_performance_block(block: &[u8]) -> Result<(), String> {
    active_model().validate_performance_block(block)
}

/// Validate a saved local profile against the active model before any write.
/// Legacy profiles without `model_id` are checked by block lengths; new
/// profiles are tagged and must match the active model id.
pub(super) fn validate_profile_blocks(profile: &LocalProfile) -> Result<(), String> {
    let model = active_model();
    if let Some(saved_model) = profile.model_id.as_deref()
        && !saved_model.eq_ignore_ascii_case(model.id)
    {
        return Err(format!(
            "Saved profile belongs to model {saved_model}; the active keyboard is {}.",
            model.display_name
        ));
    }
    validate_performance_block(&profile.raw_performance)?;
    if profile.raw_lighting.len() != model.light_len
        || profile.raw_layers.len() != 3
        || profile
            .raw_layers
            .iter()
            .any(|layer| layer.len() != model.key_table_len)
        || profile.raw_rgb.len() != model.rgb_len
    {
        return Err(format!(
            "Saved profile does not contain complete {} data blocks.",
            model.display_name
        ));
    }
    Ok(())
}

impl KeyboardService {
    pub(crate) fn probe() -> Result<String, String> {
        probe()
    }
    pub(crate) fn probe_mhub_commands() -> Result<String, String> {
        probe_mhub_commands()
    }
    pub(crate) fn brightness_write_test() -> Result<String, String> {
        brightness_write_test()
    }
    pub(crate) fn rgb_write_test() -> Result<String, String> {
        rgb_write_test()
    }
    pub(crate) fn read_control_state() -> Result<KeyboardSnapshot, String> {
        if has_wired_device() {
            read_control_state()
        } else {
            super::receiver::read_control_state()
        }
    }
    /// Fast Stage-1 sync: battery, signature, performance, and lighting colors.
    pub(crate) fn read_core_state() -> Result<KeyboardSnapshot, String> {
        if has_wired_device() {
            read_core_state()
        } else {
            super::receiver::read_core_state()
        }
    }
    /// Background Stage-2 sync: 3 key layers, per-key RGB, and macro names.
    pub(crate) fn read_secondary_state() -> Result<SecondarySnapshot, String> {
        if has_wired_device() {
            read_secondary_state()
        } else {
            super::receiver::read_secondary_state()
        }
    }
    /// Apply a batch of coalesced performance-block mutations in a single
    /// read → modify → write → settle → readback transaction.
    pub(crate) fn apply_perf_ops(ops: &[PerfOp]) -> Result<SnapshotPatch, String> {
        for &op in ops {
            validate_perf_op(op)?;
        }
        modify_performance_active(|block| {
            for &op in ops {
                apply_perf_op_to_block(block, op)?;
            }
            Ok(())
        })
    }
    pub(crate) fn set_effect_color(mode: u8, rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
        if !has_wired_device() {
            return super::receiver::set_effect_color(mode, rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        with_wired_device(|device, _| {
            let model = active_model();
            let offset = model
                .color_offset(mode)
                .ok_or_else(|| format!("Effect {mode} has no single-color slot."))?;
            let original_light =
                read_vendor_block_with_header(device, &LIGHTING_READ, model.light_len)?;
            let light_changed = original_light[offset..offset + 3] != rgb;
            let verified_light = modify_verified_block_from(
                device,
                LIGHTING_READ,
                model.light_len,
                &original_light,
                |_| Ok(()),
                |block| {
                    block[offset..offset + 3].copy_from_slice(&rgb);
                    Ok(())
                },
                send_lighting_block,
                "lighting color",
            )?;
            // Effects ignore their custom color while multiColor == 7 is enabled.
            let mut verified_perf = None;
            if let Some(perf_slot) = model.light_slot(mode) {
                match modify_verified_block(
                    device,
                    PERFORMANCE_READ,
                    model.perf_len,
                    validate_performance_block,
                    |block| {
                        let packed = block[perf_slot + 1];
                        let speed = if (packed >> 4) <= 4 {
                            packed >> 4
                        } else {
                            packed & 0x0f
                        };
                        block[perf_slot + 1] = speed << 4;
                        Ok(())
                    },
                    send_performance_block,
                    "single-color mode",
                ) {
                    Ok(perf) => verified_perf = Some(perf),
                    Err(error) => {
                        if !light_changed {
                            return Err(error);
                        }
                        return match write_vendor_block_verified(
                            device,
                            LIGHTING_READ,
                            model.light_len,
                            &original_light,
                            send_lighting_block,
                            "lighting color rollback",
                        ) {
                            Ok(()) => Err(format!(
                                "Single-color mode failed ({error}); original lighting color restored and verified."
                            )),
                            Err(rb_error) => Err(format!(
                                "Single-color mode failed ({error}); restoring original lighting color failed: {rb_error}"
                            )),
                        };
                    }
                }
            }
            Ok(SnapshotPatch {
                performance: verified_perf,
                lighting_colors: Some(verified_light),
                ..SnapshotPatch::default()
            })
        })
    }
    pub(crate) fn set_key_mapping(
        layer: u8,
        index: usize,
        code: [u8; 4],
    ) -> Result<SnapshotPatch, String> {
        if !has_wired_device() {
            return super::receiver::set_key_mapping(layer, index, code);
        }
        if layer > 2 {
            return Err("Key layer or key index is out of range.".into());
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        with_wired_device(|device, _| {
            let model = active_model();
            if index >= model.key_records {
                return Err("Key layer or key index is out of range.".into());
            }
            let key_len = model.key_table_len;
            let perf_len = model.perf_len;
            let mac_switch = model.perf_mac_switch;
            let header = [0x83, layer, 0, 1, 0, 0xf8, 1];

            // For Layer 0, ensure macSwitch = 0 after successful key write
            // (firmware ignores Layer 0 custom bindings while macSwitch != 0)
            let original_keys = read_vendor_block_with_header(device, &header, key_len)?;
            let key_changed = original_keys[index * 4..index * 4 + 4] != code;
            let verified_keys = modify_verified_block_from(
                device,
                header,
                key_len,
                &original_keys,
                |_| Ok(()),
                |block| {
                    block[index * 4..index * 4 + 4].copy_from_slice(&code);
                    Ok(())
                },
                |device, block| send_key_layer_block(device, layer, block),
                "key mapping",
            )?;

            let mut verified_perf = None;
            if layer_requires_windows_custom_mode(layer) && key_changed {
                match modify_verified_block(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    validate_performance_block,
                    |block| {
                        block[mac_switch] = 0;
                        Ok(())
                    },
                    send_performance_block,
                    "Windows/Custom mode (for Layer 0 remap)",
                ) {
                    Ok(perf) => verified_perf = Some(perf),
                    Err(error) => {
                        if !key_changed {
                            return Err(error);
                        }
                        return match write_vendor_block_verified(
                            device,
                            header,
                            key_len,
                            &original_keys,
                            |device, block| send_key_layer_block(device, layer, block),
                            "original key layer rollback",
                        ) {
                            Ok(()) => Err(format!(
                                "Windows/Custom mode switch failed ({error}); original key layer restored and verified."
                            )),
                            Err(rb_error) => Err(format!(
                                "Windows/Custom mode switch failed ({error}); restoring original key layer failed: {rb_error}"
                            )),
                        };
                    }
                }
            }
            Ok(SnapshotPatch {
                performance: verified_perf,
                layer: Some((layer, verified_keys)),
                ..SnapshotPatch::default()
            })
        })
    }

    /// Switch to Windows/Custom mode (`macSwitch = 0`) so Layer 0 remaps and
    /// macros execute physically, while placing Option on slot 11 and Command on
    /// slot 17 to match Mac keycaps. Atomic: all changes or none.
    pub(crate) fn apply_mac_custom_layout() -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::apply_mac_custom_layout();
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        Self::apply_mac_custom_layout_with(&device)
    }

    fn apply_mac_custom_layout_with<D: WiredDeviceIo + ?Sized>(device: &D) -> Result<(), String> {
        let model = active_model();
        let perf_len = model.perf_len;
        let key_len = model.key_table_len;
        let mac_switch = model.perf_mac_switch;
        let win_lock = model.perf_win_lock;

        // Capture originals for rollback
        let original_perf = device.read_block(&PERFORMANCE_READ, perf_len)?;
        validate_performance_block(&original_perf)?;
        let key_header = [0x83, 0, 0, 1, 0, 0xf8, 1];
        let original_keys = device.read_block(&key_header, key_len)?;

        run_transaction(
            device,
            |transaction| {
                // 1. Switch to Windows/Custom mode (macSwitch = 0)
                transaction.arm_block(
                    "performance",
                    "performance rollback",
                    BlockTarget::Performance.backup(
                        PERFORMANCE_READ,
                        perf_len,
                        original_perf.clone(),
                        true,
                    ),
                );
                modify_verified_block(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    validate_performance_block,
                    |block| {
                        block[mac_switch] = 0;
                        block[win_lock] = 0; // Also unlock Win key
                        Ok(())
                    },
                    |device, block| device.write_performance(block),
                    "Windows/Custom mode",
                )?;

                // 2. Set Option on slot 11, Command on slot 17
                transaction.arm_block(
                    "key map",
                    "key map rollback",
                    BlockTarget::KeyLayer(0).backup(key_header, key_len, original_keys, false),
                );
                modify_verified_block(
                    device,
                    key_header,
                    key_len,
                    |_| Ok(()),
                    |block| {
                        block[11 * 4..11 * 4 + 4].copy_from_slice(&[0, 4, 0, 0]); // Option
                        block[17 * 4..17 * 4 + 4].copy_from_slice(&[0, 8, 0, 0]); // Command
                        Ok(())
                    },
                    |device, block| device.write_key_layer(0, block),
                    "Mac custom layout key mapping",
                )?;
                Ok(())
            },
            |operation_error, rollback_errors| {
                if rollback_errors.is_empty() {
                    format!(
                        "Apply Mac custom layout failed ({operation_error}); previous device data was restored and verified."
                    )
                } else {
                    format!(
                        "Apply Mac custom layout failed ({operation_error}); restore needs attention: {}.",
                        rollback_errors.join("; ")
                    )
                }
            },
        )
    }

    /// Restore standard Layer 0 bottom-left Win (slot 11) and Alt (slot 17)
    /// modifier bindings. Atomic: both keys or none. Leaves keyboard in Windows/Custom mode.
    pub(crate) fn restore_win_modifiers() -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::restore_win_modifiers();
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        Self::restore_win_modifiers_with(&device)
    }

    fn restore_win_modifiers_with<D: WiredDeviceIo + ?Sized>(device: &D) -> Result<(), String> {
        let model = active_model();
        let perf_len = model.perf_len;
        let key_len = model.key_table_len;
        let mac_switch = model.perf_mac_switch;

        // Capture originals for rollback
        let original_perf = device.read_block(&PERFORMANCE_READ, perf_len)?;
        validate_performance_block(&original_perf)?;
        let key_header = [0x83, 0, 0, 1, 0, 0xf8, 1];
        let original_keys = device.read_block(&key_header, key_len)?;

        run_transaction(
            device,
            |transaction| {
                // Ensure Windows/Custom mode so restored bindings execute
                transaction.arm_block(
                    "performance",
                    "performance rollback",
                    BlockTarget::Performance.backup(
                        PERFORMANCE_READ,
                        perf_len,
                        original_perf.clone(),
                        true,
                    ),
                );
                modify_verified_block(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    validate_performance_block,
                    |block| {
                        block[mac_switch] = 0;
                        Ok(())
                    },
                    |device, block| device.write_performance(block),
                    "Windows/Custom mode",
                )?;

                // Restore Win on slot 11, Alt on slot 17
                transaction.arm_block(
                    "key map",
                    "key map rollback",
                    BlockTarget::KeyLayer(0).backup(key_header, key_len, original_keys, false),
                );
                modify_verified_block(
                    device,
                    key_header,
                    key_len,
                    |_| Ok(()),
                    |block| {
                        block[11 * 4..11 * 4 + 4].copy_from_slice(&[0, 8, 0, 0]); // Win
                        block[17 * 4..17 * 4 + 4].copy_from_slice(&[0, 4, 0, 0]); // Alt
                        Ok(())
                    },
                    |device, block| device.write_key_layer(0, block),
                    "Windows modifiers restore",
                )?;
                Ok(())
            },
            |operation_error, rollback_errors| {
                if rollback_errors.is_empty() {
                    format!(
                        "Restore Windows modifiers failed ({operation_error}); previous device data was restored and verified."
                    )
                } else {
                    format!(
                        "Restore Windows modifiers failed ({operation_error}); restore needs attention: {}.",
                        rollback_errors.join("; ")
                    )
                }
            },
        )
    }

    pub(crate) fn apply_profile(profile: &LocalProfile) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::apply_profile_blocks(profile);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        Self::apply_profile_with(&device, profile)
    }

    fn apply_profile_with<D: WiredDeviceIo + ?Sized>(
        device: &D,
        profile: &LocalProfile,
    ) -> Result<(), String> {
        // Product-string model resolution happens on open, so validate the
        // saved profile against the model that actually answered.
        let model = active_model();
        validate_profile_blocks(profile)?;
        let perf_len = model.perf_len;
        let light_len = model.light_len;
        let key_len = model.key_table_len;
        let rgb_len = model.rgb_len;

        // Snapshot all 6 blocks upfront so partial failures can restore atomically.
        let orig_perf = device.read_block(&PERFORMANCE_READ, perf_len)?;
        validate_performance_block(&orig_perf)?;
        let orig_light = device.read_block(&LIGHTING_READ, light_len)?;
        let mut orig_layers = Vec::with_capacity(3);
        for layer in 0..3u8 {
            orig_layers.push(device.read_block(&[0x83, layer, 0, 1, 0, 0xf8, 1], key_len)?);
        }
        let rgb_header = [0x86, 0, 0, 1, 0, 0x7a, 1];
        let orig_rgb = device.read_block(&rgb_header, rgb_len)?;

        run_transaction(
            device,
            |transaction| {
                transaction.arm_block(
                    "performance",
                    "profile performance rollback",
                    BlockTarget::Performance.backup(PERFORMANCE_READ, perf_len, orig_perf, true),
                );
                modify_verified_block(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    validate_performance_block,
                    |block| {
                        *block = profile.raw_performance.clone();
                        Ok(())
                    },
                    |device, block| device.write_performance(block),
                    "profile performance",
                )?;

                transaction.arm_block(
                    "lighting",
                    "profile lighting rollback",
                    BlockTarget::Lighting.backup(LIGHTING_READ, light_len, orig_light, false),
                );
                modify_verified_block(
                    device,
                    LIGHTING_READ,
                    light_len,
                    |_| Ok(()),
                    |block| {
                        *block = profile.raw_lighting.clone();
                        Ok(())
                    },
                    |device, block| device.write_lighting(block),
                    "profile lighting colors",
                )?;

                for (layer_idx, layer_data) in profile.raw_layers.iter().enumerate() {
                    let layer = layer_idx as u8;
                    let header = [0x83, layer, 0, 1, 0, 0xf8, 1];
                    transaction.arm_block(
                        format!("layer {layer}"),
                        "profile key layer rollback",
                        BlockTarget::KeyLayer(layer).backup(
                            header,
                            key_len,
                            orig_layers[layer_idx].clone(),
                            false,
                        ),
                    );
                    modify_verified_block(
                        device,
                        header,
                        key_len,
                        |_| Ok(()),
                        |block| {
                            *block = layer_data.clone();
                            Ok(())
                        },
                        |device, block| device.write_key_layer(layer, block),
                        "profile key layer",
                    )?;
                }

                transaction.arm_block(
                    "rgb",
                    "profile RGB rollback",
                    BlockTarget::Rgb.backup(rgb_header, rgb_len, orig_rgb, false),
                );
                modify_verified_block(
                    device,
                    rgb_header,
                    rgb_len,
                    |_| Ok(()),
                    |block| {
                        *block = profile.raw_rgb.clone();
                        Ok(())
                    },
                    |device, block| device.write_rgb(block),
                    "profile per-key RGB",
                )?;
                Ok(())
            },
            |operation_error, rollback_errors| {
                if rollback_errors.is_empty() {
                    format!(
                        "Profile apply failed ({operation_error}); previous configuration restored and verified."
                    )
                } else {
                    format!(
                        "Profile apply failed ({operation_error}); rollback incomplete: {}",
                        rollback_errors.join("; ")
                    )
                }
            },
        )
    }

    pub(crate) fn write_macros_and_assign(
        drafts: &[LocalMacro],
        selected_name: &str,
        layer: u8,
        key_slot: usize,
        mode: u8,
    ) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::write_macros_and_assign(
                drafts,
                selected_name,
                layer,
                key_slot,
                mode,
            );
        }
        if layer > 2 || !matches!(mode, 1 | 2 | 4) {
            return Err("Invalid layer, key slot, or macro playback mode.".into());
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        Self::write_macros_and_assign_with(&device, drafts, selected_name, layer, key_slot, mode)
    }

    #[allow(clippy::too_many_arguments)]
    fn write_macros_and_assign_with<D: WiredDeviceIo + ?Sized>(
        device: &D,
        drafts: &[LocalMacro],
        selected_name: &str,
        layer: u8,
        key_slot: usize,
        mode: u8,
    ) -> Result<(), String> {
        // Product-string model resolution happens on open.
        let model = active_model();
        if key_slot >= model.key_records {
            return Err("Invalid layer, key slot, or macro playback mode.".into());
        }
        let key_len = model.key_table_len;
        let perf_len = model.perf_len;
        let mac_switch = model.perf_mac_switch;
        let mut sequences = Vec::with_capacity(drafts.len());
        for draft in drafts {
            sequences.push(super::receiver::local_macro_to_sequence(draft)?);
        }

        // Read the existing macro table through M HUB's getMacro header
        // (0x82) to retain a restorable baseline. Without this read we cannot
        // preserve or verify the existing macro table, so refuse to write.
        let original_macros = device.read_macro_table(512).map_err(|error| {
            format!(
                "Could not read the existing wired macro table ({error}); refusing to overwrite it without a restorable backup."
            )
        })?;
        let mut existing_macros = decode_macro_table(&original_macros).unwrap_or_default();

        // Merge local drafts by name
        for sequence in sequences {
            if let Some(existing) = existing_macros
                .iter_mut()
                .find(|item| item.name == sequence.name)
            {
                *existing = sequence;
            } else {
                existing_macros.push(sequence);
            }
        }

        let macro_index = existing_macros
            .iter()
            .position(|item| item.name == selected_name)
            .ok_or_else(|| format!("Macro '{selected_name}' is not in the local library."))?;
        let macro_index = u8::try_from(macro_index)
            .map_err(|_| "Macro index exceeds the one-byte key record limit.")?;

        let encoded = encode_macro_table(&existing_macros)?;
        let assignment = receiver_macro_key_record(macro_index, mode)?;

        // Capture original key layer for rollback
        let key_header = [0x83, layer, 0, 1, 0, 0xf8, 1];
        let original_keys = device.read_block(&key_header, key_len)?;

        // Capture original performance block if layer 0 (for macSwitch)
        let original_perf = if layer_requires_windows_custom_mode(layer) {
            let perf = device.read_block(&PERFORMANCE_READ, perf_len)?;
            validate_performance_block(&perf)?;
            Some(perf)
        } else {
            None
        };

        // Transactional write: macro table, key assignment, macSwitch (if layer 0)
        run_transaction(
            device,
            |transaction| {
                transaction.arm_macro_table(original_macros.clone());
                device.write_macro(&encoded)?;
                // Verify macro table readback through the same 0x82 getMacro read.
                let mut expected_macros = vec![0u8; 512];
                expected_macros[..encoded.len().min(512)]
                    .copy_from_slice(&encoded[..encoded.len().min(512)]);
                let macro_readback = read_until_matches(&expected_macros, || {
                    device
                        .read_macro_table(512)
                        .map_err(|error| format!("Could not verify macro table readback: {error}"))
                })?;
                if macro_readback != expected_macros {
                    let first_diff = macro_readback
                        .iter()
                        .zip(expected_macros.iter())
                        .position(|(actual, expected)| actual != expected);
                    if let Some(offset) = first_diff {
                        return Err(format!(
                            "Macro table readback differed at offset {offset}: expected 0x{:02X}, received 0x{:02X}.",
                            expected_macros.get(offset).copied().unwrap_or(0),
                            macro_readback.get(offset).copied().unwrap_or(0)
                        ));
                    }
                    return Err("Macro table readback did not match written data.".into());
                }

                transaction.arm_block(
                    "key map",
                    "key map rollback",
                    BlockTarget::KeyLayer(layer).backup(key_header, key_len, original_keys, false),
                );
                modify_verified_block(
                    device,
                    key_header,
                    key_len,
                    |_| Ok(()),
                    |block| {
                        block[key_slot * 4..key_slot * 4 + 4].copy_from_slice(&assignment);
                        Ok(())
                    },
                    |device, block| device.write_key_layer(layer, block),
                    "macro key assignment",
                )?;

                // If layer 0, ensure macSwitch = 0 for Layer 0 macros to execute
                if layer_requires_windows_custom_mode(layer)
                    && let Some(perf) = &original_perf
                    && perf[mac_switch] != 0
                {
                    transaction.arm_block(
                        "performance",
                        "performance rollback",
                        BlockTarget::Performance.backup(
                            PERFORMANCE_READ,
                            perf_len,
                            perf.clone(),
                            true,
                        ),
                    );
                    modify_verified_block(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        validate_performance_block,
                        |block| {
                            block[mac_switch] = 0;
                            Ok(())
                        },
                        |device, block| device.write_performance(block),
                        "Windows/Custom mode",
                    )?;
                }
                Ok(())
            },
            |operation_error, rollback_errors| {
                if rollback_errors.is_empty() {
                    format!(
                        "Macro save/assignment failed ({operation_error}); previous device data was restored and verified."
                    )
                } else {
                    format!(
                        "Macro save/assignment failed ({operation_error}); restore needs attention: {}.",
                        rollback_errors.join("; ")
                    )
                }
            },
        )
    }

    pub(crate) fn set_all_per_key_colors(rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
        if !has_wired_device() {
            return super::receiver::set_all_per_key_colors(rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        with_wired_device(|device, _| Self::set_all_per_key_colors_with(device, rgb))
    }

    fn set_all_per_key_colors_with<D: WiredDeviceIo + ?Sized>(
        device: &D,
        rgb: [u8; 3],
    ) -> Result<SnapshotPatch, String> {
        let model = active_model();
        let perf_len = model.perf_len;
        let rgb_len = model.rgb_len;
        let led_count = model.led_count;
        let light_type = model.perf_light_type;
        let light_mode = model.perf_light_mode;
        let custom_mode = model.custom_light_mode;
        let original_perf = device.read_block(&PERFORMANCE_READ, perf_len)?;
        validate_performance_block(&original_perf)?;
        let mut verified_perf = original_perf.clone();
        let verified_rgb = run_transaction(
            device,
            |transaction| {
                if original_perf[light_type] != 1 || original_perf[light_mode] != custom_mode {
                    transaction.arm_block(
                        "performance",
                        "performance rollback",
                        BlockTarget::Performance.backup(
                            PERFORMANCE_READ,
                            perf_len,
                            original_perf.clone(),
                            true,
                        ),
                    );
                    verified_perf = modify_verified_block_from(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        &original_perf,
                        validate_performance_block,
                        |block| {
                            block[light_type] = 1;
                            block[light_mode] = custom_mode;
                            Ok(())
                        },
                        |device, block| device.write_performance(block),
                        "custom lighting mode",
                    )?;
                }
                modify_verified_block(
                    device,
                    [0x86, 0, 0, 1, 0, 0x7a, 1],
                    rgb_len,
                    |_| Ok(()),
                    |block| {
                        for (channel, value) in rgb.into_iter().enumerate() {
                            block[channel * led_count..(channel + 1) * led_count].fill(value);
                        }
                        Ok(())
                    },
                    |device, block| device.write_rgb(block),
                    "all per-key RGB",
                )
            },
            |operation_error, rollback_errors| {
                if rollback_errors.is_empty() {
                    format!(
                        "All per-key RGB failed ({operation_error}); original performance block restored and verified."
                    )
                } else {
                    format!(
                        "All per-key RGB failed ({operation_error}); rollback needs attention: {}",
                        rollback_errors.join("; ")
                    )
                }
            },
        )?;
        Ok(SnapshotPatch {
            performance: Some(verified_perf),
            rgb: Some(verified_rgb),
            ..SnapshotPatch::default()
        })
    }

    pub(crate) fn restore_layer_defaults(
        layer: u8,
        entries: &[(usize, [u8; 4])],
    ) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::restore_layer_defaults(layer, entries);
        }
        if layer > 2 {
            return Err("Key layer must be 0, 1, or 2.".into());
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        with_wired_device(|device, _| {
            let model = active_model();
            let key_len = model.key_table_len;
            let key_records = model.key_records;
            let header = [0x83, layer, 0, 1, 0, 0xf8, 1];
            modify_verified_block(
                device,
                header,
                key_len,
                |_| Ok(()),
                |block| {
                    block.fill(0);
                    for (slot, code) in entries {
                        if *slot < key_records {
                            block[*slot * 4..*slot * 4 + 4].copy_from_slice(code);
                        }
                    }
                    Ok(())
                },
                |device, block| send_key_layer_block(device, layer, block),
                "layer factory defaults",
            )?;
            Ok(())
        })
    }

    pub(crate) fn set_per_key_color(index: usize, rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
        if !has_wired_device() {
            return super::receiver::set_per_key_color(index, rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        with_wired_device(|device, _| {
            // Product-string model resolution happens on open.
            let model = active_model();
            let led_count = model.led_count;
            if index >= led_count {
                return Err(format!(
                    "LED index must be from 0 through {}.",
                    led_count - 1
                ));
            }
            let perf_len = model.perf_len;
            let rgb_len = model.rgb_len;
            let light_type = model.perf_light_type;
            let light_mode = model.perf_light_mode;
            let custom_mode = model.custom_light_mode;
            let original_perf = read_vendor_block_with_header(device, &PERFORMANCE_READ, perf_len)?;
            validate_performance_block(&original_perf)?;
            let rgb_header = [0x86, 0, 0, 1, 0, 0x7a, 1];
            let original_rgb = read_vendor_block_with_header(device, &rgb_header, rgb_len)?;
            let mut updated_perf = original_perf.clone();
            updated_perf[light_type] = 1;
            updated_perf[light_mode] = custom_mode;
            let mut updated_rgb = original_rgb.clone();
            for (channel, value) in rgb.into_iter().enumerate() {
                updated_rgb[channel * led_count + index] = value;
            }

            let verified_perf = if updated_perf != original_perf {
                modify_verified_block_from(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    &original_perf,
                    validate_performance_block,
                    |block| {
                        block[light_type] = 1;
                        block[light_mode] = custom_mode;
                        Ok(())
                    },
                    send_performance_block,
                    "custom lighting mode",
                )?
            } else {
                original_perf.clone()
            };
            let write = send_rgb_block(device, &updated_rgb);
            let verify = write.and_then(|_| {
                read_until_matches(&updated_rgb, || {
                    read_vendor_block_with_header(device, &rgb_header, rgb_len)
                })
            });
            if matches!(verify, Ok(ref value) if value == &updated_rgb) {
                return Ok(SnapshotPatch {
                    performance: Some(verified_perf),
                    rgb: Some(updated_rgb),
                    ..SnapshotPatch::default()
                });
            }

            let restore_rgb = send_rgb_block(device, &original_rgb);
            let rgb_restored = restore_rgb.and_then(|_| {
                read_until_matches(&original_rgb, || {
                    read_vendor_block_with_header(device, &rgb_header, rgb_len)
                })
            });
            let perf_restored = if updated_perf != original_perf {
                let restore = send_performance_block(device, &original_perf);
                restore.and_then(|_| {
                    read_until_matches(&original_perf, || {
                        read_vendor_block_with_header(device, &PERFORMANCE_READ, perf_len)
                    })
                })
            } else {
                Ok(original_perf.clone())
            };
            if matches!(rgb_restored, Ok(ref value) if value == &original_rgb)
                && matches!(perf_restored, Ok(ref value) if value == &original_perf)
            {
                Err(format!(
                    "Per-key RGB readback failed ({verify:?}); original RGB and performance blocks restored and verified."
                ))
            } else {
                Err(format!(
                    "Per-key RGB readback failed ({verify:?}); restore needs verification (RGB: {rgb_restored:?}, performance: {perf_restored:?})."
                ))
            }
        })
    }

    /// Estimates the encoded keyboard macro table size in bytes (512-byte hardware limit).
    pub(crate) fn macro_drafts_byte_size(
        drafts: &[crate::services::local_library::LocalMacro],
    ) -> usize {
        let non_empty: Vec<&crate::services::local_library::LocalMacro> =
            drafts.iter().filter(|m| !m.steps.is_empty()).collect();
        if non_empty.is_empty() {
            return 0;
        }
        non_empty
            .into_iter()
            .map(|draft| {
                let event_count = super::receiver::local_macro_to_sequence(draft)
                    .map(|seq| seq.events.len())
                    .unwrap_or_else(|_| {
                        draft
                            .steps
                            .iter()
                            .filter(|step| {
                                matches!(step, crate::services::local_library::MacroStep::Key(_))
                            })
                            .count()
                            * 2
                    });
                4 + 1 + draft.name.len() + event_count * 4
            })
            .sum()
    }
}

fn modify_performance_active(
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
) -> Result<SnapshotPatch, String> {
    if has_wired_device() {
        modify_performance(mutate).map(SnapshotPatch::performance)
    } else {
        super::receiver::modify_performance(mutate).map(SnapshotPatch::performance)
    }
}

fn modify_performance(
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
    with_wired_device(|device, _| {
        let perf_len = active_model().perf_len;
        modify_verified_block(
            device,
            PERFORMANCE_READ,
            perf_len,
            validate_performance_block,
            mutate,
            send_performance_block,
            "performance",
        )
    })
}

/// Minimal wired transport surface used by the verified-write helpers. The
/// production implementation forwards to the HID protocol functions; unit
/// tests implement it with an in-memory fake for rollback failure injection.
trait WiredDeviceIo {
    fn read_block(&self, header: &[u8], length: usize) -> Result<Vec<u8>, String>;
    fn read_macro_table(&self, length: usize) -> Result<Vec<u8>, String>;
    fn write_performance(&self, block: &[u8]) -> Result<(), String>;
    fn write_lighting(&self, block: &[u8]) -> Result<(), String>;
    fn write_key_layer(&self, layer: u8, block: &[u8]) -> Result<(), String>;
    fn write_rgb(&self, block: &[u8]) -> Result<(), String>;
    fn write_macro(&self, payload: &[u8]) -> Result<(), String>;
}

impl WiredDeviceIo for hidapi::HidDevice {
    fn read_block(&self, header: &[u8], length: usize) -> Result<Vec<u8>, String> {
        read_vendor_block_with_header(self, header, length)
    }

    fn read_macro_table(&self, length: usize) -> Result<Vec<u8>, String> {
        read_vendor_macro_table(self, length)
    }

    fn write_performance(&self, block: &[u8]) -> Result<(), String> {
        send_performance_block(self, block)
    }

    fn write_lighting(&self, block: &[u8]) -> Result<(), String> {
        send_lighting_block(self, block)
    }

    fn write_key_layer(&self, layer: u8, block: &[u8]) -> Result<(), String> {
        send_key_layer_block(self, layer, block)
    }

    fn write_rgb(&self, block: &[u8]) -> Result<(), String> {
        send_rgb_block(self, block)
    }

    fn write_macro(&self, payload: &[u8]) -> Result<(), String> {
        send_macro_block(self, payload)
    }
}

#[derive(Clone, Copy)]
enum BlockTarget {
    Performance,
    Lighting,
    KeyLayer(u8),
    Rgb,
}

impl BlockTarget {
    fn write<D: WiredDeviceIo + ?Sized>(self, device: &D, block: &[u8]) -> Result<(), String> {
        match self {
            Self::Performance => device.write_performance(block),
            Self::Lighting => device.write_lighting(block),
            Self::KeyLayer(layer) => device.write_key_layer(layer, block),
            Self::Rgb => device.write_rgb(block),
        }
    }
}

struct BlockBackup {
    header: [u8; 7],
    length: usize,
    original: Vec<u8>,
    validate_performance: bool,
    target: BlockTarget,
}

impl BlockTarget {
    fn backup(
        self,
        header: [u8; 7],
        length: usize,
        original: Vec<u8>,
        validate_performance: bool,
    ) -> BlockBackup {
        BlockBackup {
            header,
            length,
            original,
            validate_performance,
            target: self,
        }
    }
}

enum RollbackStep {
    Block {
        prefix: String,
        label: &'static str,
        backup: BlockBackup,
    },
    MacroTable {
        original: Vec<u8>,
    },
}

impl RollbackStep {
    fn prefix(&self) -> &str {
        match self {
            Self::Block { prefix, .. } => prefix,
            Self::MacroTable { .. } => "macro table",
        }
    }

    fn run<D: WiredDeviceIo + ?Sized>(self, device: &D) -> Result<(), String> {
        match self {
            Self::Block { label, backup, .. } => {
                modify_verified_block(
                    device,
                    backup.header,
                    backup.length,
                    |block| {
                        if backup.validate_performance {
                            validate_performance_block(block)
                        } else {
                            Ok(())
                        }
                    },
                    |block| {
                        *block = backup.original.clone();
                        Ok(())
                    },
                    |device, block| backup.target.write(device, block),
                    label,
                )?;
                Ok(())
            }
            Self::MacroTable { original } => {
                device.write_macro(&original)?;
                let readback = read_until_matches(&original, || device.read_macro_table(512))?;
                if readback == original {
                    Ok(())
                } else {
                    Err("Macro table restore differed from captured data.".into())
                }
            }
        }
    }
}

/// Ordered rollback stack for a multi-block wired write. Steps are armed
/// before their write is attempted, so a failure (including a readback
/// verification failure) unwinds every touched block in reverse order using
/// the cached original bytes.
struct BlockTransaction {
    steps: Vec<RollbackStep>,
}

impl BlockTransaction {
    fn new() -> Self {
        Self { steps: Vec::new() }
    }

    fn arm_block(&mut self, prefix: impl Into<String>, label: &'static str, backup: BlockBackup) {
        self.steps.push(RollbackStep::Block {
            prefix: prefix.into(),
            label,
            backup,
        });
    }

    fn arm_macro_table(&mut self, original: Vec<u8>) {
        self.steps.push(RollbackStep::MacroTable { original });
    }

    fn rollback<D: WiredDeviceIo + ?Sized>(self, device: &D) -> Vec<String> {
        let mut errors = Vec::new();
        for step in self.steps.into_iter().rev() {
            let prefix = step.prefix().to_string();
            if let Err(error) = step.run(device) {
                errors.push(format!("{prefix}: {error}"));
            }
        }
        errors
    }
}

fn run_transaction<T, D: WiredDeviceIo + ?Sized>(
    device: &D,
    operation: impl FnOnce(&mut BlockTransaction) -> Result<T, String>,
    format_error: impl FnOnce(&str, &[String]) -> String,
) -> Result<T, String> {
    let mut transaction = BlockTransaction::new();
    match operation(&mut transaction) {
        Ok(value) => Ok(value),
        Err(operation_error) => {
            let rollback_errors = transaction.rollback(device);
            Err(format_error(&operation_error, &rollback_errors))
        }
    }
}

const READBACK_VERIFY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(900);
const READBACK_VERIFY_POLL: std::time::Duration = std::time::Duration::from_millis(12);

/// Poll a readback until it matches the block just written (or the timeout
/// expires), instead of sleeping a fixed 350 ms before the first verify read.
/// The keyboard normally reflects a committed write almost immediately, so
/// this removes hundreds of milliseconds from every config write while still
/// tolerating firmware that needs a little time to apply the change.
fn read_until_matches(
    expected: &[u8],
    mut read: impl FnMut() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let deadline = std::time::Instant::now() + READBACK_VERIFY_TIMEOUT;
    loop {
        let result = read();
        if matches!(&result, Ok(value) if value == expected)
            || std::time::Instant::now() >= deadline
        {
            return result;
        }
        std::thread::sleep(READBACK_VERIFY_POLL);
    }
}

fn write_vendor_block_verified<D: WiredDeviceIo + ?Sized>(
    device: &D,
    header: [u8; 7],
    length: usize,
    block: &[u8],
    write: impl Fn(&D, &[u8]) -> Result<(), String>,
    label: &str,
) -> Result<(), String> {
    let write_result = write(device, block);
    let readback =
        write_result.and_then(|_| read_until_matches(block, || device.read_block(&header, length)));
    match readback {
        Ok(value) if value == block => Ok(()),
        Ok(_) => Err(format!(
            "{label} readback differed from the captured original."
        )),
        Err(error) => Err(format!("{label} readback failed: {error}")),
    }
}

fn modify_verified_block<D: WiredDeviceIo + ?Sized>(
    device: &D,
    header: [u8; 7],
    length: usize,
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    write: impl Fn(&D, &[u8]) -> Result<(), String>,
    label: &str,
) -> Result<Vec<u8>, String> {
    let original = device.read_block(&header, length)?;
    modify_verified_block_from(
        device, header, length, &original, validate, mutate, write, label,
    )
}

#[allow(clippy::too_many_arguments)]
fn modify_verified_block_from<D: WiredDeviceIo + ?Sized>(
    device: &D,
    header: [u8; 7],
    length: usize,
    original: &[u8],
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    write: impl Fn(&D, &[u8]) -> Result<(), String>,
    label: &str,
) -> Result<Vec<u8>, String> {
    validate(original)?;
    let mut updated = original.to_vec();
    mutate(&mut updated)?;
    if updated == original {
        return Ok(updated);
    }
    let write_result = write(device, &updated);
    let readback = write_result
        .and_then(|_| read_until_matches(&updated, || device.read_block(&header, length)));
    if matches!(&readback, Ok(value) if value == &updated) {
        return Ok(updated);
    }
    let restore_write = write(device, original);
    let restoration = restore_write
        .and_then(|_| read_until_matches(original, || device.read_block(&header, length)));
    match restoration {
        Ok(value) if value == original => Err(format!(
            "{label} readback failed ({readback:?}); saved block restored and verified."
        )),
        Ok(_) => Err(format!(
            "{label} readback failed; restore differs from the saved block."
        )),
        Err(error) => Err(format!(
            "{label} readback failed; restore could not be confirmed: {error}"
        )),
    }
}

fn effect_name(mode: u8, model: &ModelSpec) -> &'static str {
    if mode == model.custom_light_mode {
        return "Custom";
    }
    match mode {
        0 => "Off",
        1 => "Steady",
        2 => "Breathing",
        3 => "Rainbow",
        4 => "Reactive",
        5 => "Rain",
        6 => "Rainbow Wheel",
        7 => "Ripple",
        8 => "Stars",
        10 => "Stream",
        11 => "Wave",
        12 => "Shadow",
        13 | 14 => "Sine",
        15 => "Pinwheel",
        16 => "Waterfall",
        17 => "Bloom",
        _ => "Unknown",
    }
}

fn read_core_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    with_wired_device(|device, _| {
        let model = active_model();
        let battery = read_vendor_block_with_header(device, &[0x87, 0, 0, 1, 0, 2, 0], 2)?;
        let perf = read_vendor_block_with_header(device, &PERFORMANCE_READ, model.perf_len)?;
        validate_performance_block(&perf)?;
        let colors_raw = read_vendor_block_with_header(device, &LIGHTING_READ, model.light_len)?;
        build_core_snapshot(false, false, battery, perf, colors_raw)
    })
}

fn read_secondary_state() -> Result<SecondarySnapshot, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    with_wired_device(|device, _| {
        let model = active_model();
        let mut layers = Vec::with_capacity(3);
        for layer in 0..3 {
            layers.push(read_vendor_block_with_header(
                device,
                &[0x83, layer, 0, 1, 0, 0xf8, 1],
                model.key_table_len,
            )?);
        }
        let rgb =
            read_vendor_block_with_header(device, &[0x86, 0, 0, 1, 0, 0x7a, 1], model.rgb_len)?;
        let device_macro_names =
            read_vendor_block_with_header(device, &[0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00], 512)
                .ok()
                .and_then(|raw| decode_macro_table(&raw).ok())
                .map(|macros| macros.into_iter().map(|m| m.name).collect())
                .unwrap_or_default();
        Ok(SecondarySnapshot {
            raw_layers: layers,
            raw_rgb: rgb,
            device_macro_names,
        })
    })
}

fn read_control_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    with_wired_device(|device, _| {
        let model = active_model();
        let battery = read_vendor_block_with_header(device, &[0x87, 0, 0, 1, 0, 2, 0], 2)?;
        let perf = read_vendor_block_with_header(device, &PERFORMANCE_READ, model.perf_len)?;
        validate_performance_block(&perf)?;
        let colors_raw = read_vendor_block_with_header(device, &LIGHTING_READ, model.light_len)?;
        let mut layers = Vec::new();
        for layer in 0..3 {
            layers.push(read_vendor_block_with_header(
                device,
                &[0x83, layer, 0, 1, 0, 0xf8, 1],
                model.key_table_len,
            )?);
        }
        let rgb =
            read_vendor_block_with_header(device, &[0x86, 0, 0, 1, 0, 0x7a, 1], model.rgb_len)?;
        let device_macro_names =
            read_vendor_block_with_header(device, &[0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00], 512)
                .ok()
                .and_then(|raw| decode_macro_table(&raw).ok())
                .map(|macros| macros.into_iter().map(|m| m.name).collect())
                .unwrap_or_default();
        build_snapshot(
            false,
            false,
            battery,
            perf,
            colors_raw,
            layers,
            rgb,
            device_macro_names,
        )
    })
}

pub(super) fn build_core_snapshot(
    is_wireless: bool,
    is_bluetooth: bool,
    battery: Vec<u8>,
    perf: Vec<u8>,
    colors_raw: Vec<u8>,
) -> Result<KeyboardSnapshot, String> {
    let model = active_model();
    if battery.len() < 2 {
        return Err("Battery response was shorter than expected.".into());
    }
    validate_performance_block(&perf)?;
    if colors_raw.len() < model.light_len {
        return Err("Lighting color table was shorter than expected.".into());
    }
    let fields = decode_perf_fields(&perf, model);
    let colors = decode_effect_colors(&colors_raw, model);
    Ok(KeyboardSnapshot {
        is_wireless,
        is_bluetooth,
        battery_raw: battery[0],
        battery_status_raw: battery[1],
        effect_name: fields.effect_name,
        effect_mode: fields.effect_mode,
        brightness: fields.brightness,
        lighting_speed: fields.lighting_speed,
        lighting_multicolor: fields.lighting_multicolor,
        polling_rate: fields.polling_rate,
        latency: fields.latency,
        latency_mode: fields.latency_mode,
        win_key_locked: fields.win_key_locked,
        sleep_raw: fields.sleep_raw,
        mac_mode: fields.mac_mode,
        mac_mode_active: fields.mac_mode_active,
        colors,
        led_colors: Vec::new(),
        device_macro_names: Vec::new(),
        raw_performance: perf,
        raw_lighting: colors_raw,
        raw_layers: Vec::new(),
        raw_rgb: Vec::new(),
        secondary_loaded: false,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_snapshot(
    is_wireless: bool,
    is_bluetooth: bool,
    battery: Vec<u8>,
    perf: Vec<u8>,
    colors_raw: Vec<u8>,
    layers: Vec<Vec<u8>>,
    rgb: Vec<u8>,
    device_macro_names: Vec<String>,
) -> Result<KeyboardSnapshot, String> {
    let model = active_model();
    if battery.len() < 2 {
        return Err("Battery response was shorter than expected.".into());
    }
    validate_performance_block(&perf)?;
    if colors_raw.len() < model.light_len {
        return Err("Lighting color table was shorter than expected.".into());
    }
    if layers.len() != 3 || layers.iter().any(|layer| layer.len() < model.key_table_len) {
        return Err("Key layer table was incomplete.".into());
    }
    if rgb.len() < model.rgb_len {
        return Err("Per-key RGB table was shorter than expected.".into());
    }

    let fields = decode_perf_fields(&perf, model);
    let colors = decode_effect_colors(&colors_raw, model);
    let led_colors = decode_led_colors(&rgb, model);
    Ok(KeyboardSnapshot {
        is_wireless,
        is_bluetooth,
        battery_raw: battery[0],
        battery_status_raw: battery[1],
        effect_name: fields.effect_name,
        effect_mode: fields.effect_mode,
        brightness: fields.brightness,
        lighting_speed: fields.lighting_speed,
        lighting_multicolor: fields.lighting_multicolor,
        polling_rate: fields.polling_rate,
        latency: fields.latency,
        latency_mode: fields.latency_mode,
        win_key_locked: fields.win_key_locked,
        sleep_raw: fields.sleep_raw,
        mac_mode: fields.mac_mode,
        mac_mode_active: fields.mac_mode_active,
        colors,
        led_colors,
        device_macro_names,
        raw_performance: perf,
        raw_lighting: colors_raw,
        raw_layers: layers,
        raw_rgb: rgb,
        secondary_loaded: true,
    })
}

fn probe() -> Result<String, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let model = active_model();

    let mut output = vec![
        label,
        format!(
            "Model profile: {} ({}).",
            model.display_name,
            if model.verified {
                "hardware-verified"
            } else {
                "schema-derived, unverified"
            }
        ),
        "Read-only queries; no configuration writes sent.".into(),
    ];
    let mut queries = vec![
        ("battery", [0x87, 0, 0, 1, 0, 2, 0], 2usize),
        ("performance", PERFORMANCE_READ, model.perf_len),
        ("lighting colors", LIGHTING_READ, model.light_len),
    ];
    for layer in 0..3 {
        queries.push((
            match layer {
                0 => "Default key layer",
                1 => "Fn key layer",
                _ => "Fn2 key layer",
            },
            [0x83, layer, 0, 1, 0, 0xf8, 1],
            model.key_table_len,
        ));
    }
    queries.push(("per-key RGB", [0x86, 0, 0, 1, 0, 0x7a, 1], model.rgb_len));
    for (name, header, length) in queries {
        match read_vendor_block_with_header(&device, &header, length) {
            Ok(data) => output.push(format!(
                "{name}: stable {length}-byte reply; first 16 bytes {:02x?}; final bytes {:02x?}",
                &data[..data.len().min(16)],
                &data[data.len().saturating_sub(4)..]
            )),
            Err(error) => output.push(format!("{name}: {error}")),
        }
    }
    if let Ok(colors) = read_vendor_block_with_header(&device, &LIGHTING_READ, model.light_len) {
        for slot in model.color_slots {
            let offset = slot.offset;
            output.push(format!(
                "lighting effect {} color: #{:02X}{:02X}{:02X}",
                slot.mode,
                colors[offset],
                colors[offset + 1],
                colors[offset + 2]
            ));
        }
    }
    if let Ok(battery) = read_vendor_block_with_header(&device, &[0x87, 0, 0, 1, 0, 2, 0], 2) {
        output.push(format!(
            "battery raw value: {} · status byte {:02X}",
            battery[0], battery[1]
        ));
    }
    Ok(output.join("\n"))
}

fn probe_mhub_commands() -> Result<String, String> {
    let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let mut output = vec![
        format!("Target: {label}"),
        "Read-only M HUB Qhw command probe; no configuration writes sent.".into(),
    ];
    for (name, command, data) in [
        ("base capability and profile metadata", 2304u16, Vec::new()),
        ("onboard macro index list", 2318u16, Vec::new()),
        ("onboard profile 0 name", 2309u16, vec![0]),
    ] {
        match crate::protocol::read_mhub_command(&device, command, &data) {
            Ok(bytes) => output.push(format!(
                "{name} (0x{command:04X}): {} bytes {:02x?}",
                bytes.len(),
                bytes
            )),
            Err(error) => output.push(format!("{name} (0x{command:04X}): {error}")),
        }
    }
    Ok(output.join("\n"))
}

fn rgb_write_test() -> Result<String, String> {
    use std::time::Instant;
    let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let model = active_model();
    let perf_len = model.perf_len;
    let rgb_len = model.rgb_len;
    let led_count = model.led_count;
    let light_type = model.perf_light_type;
    let light_mode = model.perf_light_mode;
    let custom_mode = model.custom_light_mode;
    let original_perf = read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)?;
    validate_performance_block(&original_perf)?;
    let rgb_header = [0x86, 0, 0, 1, 0, 0x7a, 1];
    let original_rgb = read_vendor_block_with_header(&device, &rgb_header, rgb_len)?;
    let Some(index) = (0..led_count).find(|index| {
        original_rgb[*index] == 0
            && original_rgb[led_count + *index] == 0
            && original_rgb[2 * led_count + *index] == 0
    }) else {
        return Err(
            "RGB test stopped before writing: no black LED was available for the reversible test."
                .into(),
        );
    };
    let mut report = vec![
        format!("Target: {label}"),
        format!(
            "Test: LED {index} black -> green -> original black; preserve and verify performance block."
        ),
        "No other LED values are intentionally changed.".into(),
    ];
    let started = Instant::now();
    let mut changed_perf = original_perf.clone();
    changed_perf[light_type] = 1;
    changed_perf[light_mode] = custom_mode;
    let perf_changed = changed_perf != original_perf;
    if perf_changed {
        let mode_write_started = Instant::now();
        let mode_write = send_performance_block(&device, &changed_perf);
        let mode_readback = mode_write.and_then(|_| {
            read_until_matches(&changed_perf, || {
                read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
            })
        });
        if !matches!(&mode_readback, Ok(value) if value == &changed_perf) {
            let restore = send_performance_block(&device, &original_perf);
            let restored = restore.and_then(|_| {
                read_until_matches(&original_perf, || {
                    read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
                })
            });
            return Err(format!(
                "Could not verify custom mode update; RGB was not written. Readback: {mode_readback:?}; original performance restore: {}.",
                if matches!(&restored, Ok(value) if value == &original_perf) {
                    "verified"
                } else {
                    "not verified"
                }
            ));
        }
        report.push(format!(
            "Custom mode write and verification: {:.2}s",
            mode_write_started.elapsed().as_secs_f64()
        ));
    } else {
        report.push(
            "Performance settings already enable custom per-key lighting; left unchanged.".into(),
        );
    }

    let mut changed_rgb = original_rgb.clone();
    changed_rgb[index] = 0;
    changed_rgb[led_count + index] = 255;
    changed_rgb[2 * led_count + index] = 0;
    let rgb_write_started = Instant::now();
    let rgb_write = send_rgb_block(&device, &changed_rgb);
    let rgb_readback = rgb_write.and_then(|_| {
        read_until_matches(&changed_rgb, || {
            read_vendor_block_with_header(&device, &rgb_header, rgb_len)
        })
    });
    let rgb_verified = matches!(&rgb_readback, Ok(value) if value == &changed_rgb);
    report.push(format!(
        "LED {index} green write/readback: {:.2}s · {}",
        rgb_write_started.elapsed().as_secs_f64(),
        if rgb_verified { "verified" } else { "failed" }
    ));

    let restore_rgb_started = Instant::now();
    let restore_rgb = send_rgb_block(&device, &original_rgb);
    let restored_rgb = restore_rgb.and_then(|_| {
        read_until_matches(&original_rgb, || {
            read_vendor_block_with_header(&device, &rgb_header, rgb_len)
        })
    });
    report.push(format!(
        "Original RGB restore/readback: {:.2}s · {}",
        restore_rgb_started.elapsed().as_secs_f64(),
        if matches!(&restored_rgb, Ok(value) if value == &original_rgb) {
            "verified"
        } else {
            "failed"
        }
    ));

    let restore_perf_started = Instant::now();
    let restored_perf = if perf_changed {
        let restore_perf = send_performance_block(&device, &original_perf);
        restore_perf.and_then(|_| {
            read_until_matches(&original_perf, || {
                read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
            })
        })
    } else {
        read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
    };
    report.push(format!(
        "Performance preservation/readback: {:.2}s · {}",
        restore_perf_started.elapsed().as_secs_f64(),
        if matches!(&restored_perf, Ok(value) if value == &original_perf) {
            "verified"
        } else {
            "failed"
        }
    ));
    report.push(format!(
        "Total elapsed: {:.2}s",
        started.elapsed().as_secs_f64()
    ));

    if rgb_verified
        && matches!(&restored_rgb, Ok(value) if value == &original_rgb)
        && matches!(&restored_perf, Ok(value) if value == &original_perf)
    {
        report.push("RESULT: RGB write verified and original settings restored exactly.".into());
        Ok(report.join("\n"))
    } else {
        Err(format!(
            "{}\nRESULT: test/writeback did not fully verify. Preserve these diagnostics and re-read the keyboard before further control writes.",
            report.join("\n")
        ))
    }
}

fn brightness_write_test() -> Result<String, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let model = active_model();
    let perf_len = model.perf_len;
    let light_mode = model.perf_light_mode;
    let Some(brightness_slot) = model.light_slot(1) else {
        return Err(format!(
            "{} has no steady-mode brightness slot for the brightness test.",
            model.display_name
        ));
    };
    let original = read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)?;
    validate_performance_block(&original)?;
    let _lighting_backup = read_vendor_block_with_header(&device, &LIGHTING_READ, model.light_len)?;
    if original[light_mode] != 1 || original[brightness_slot] != 2 {
        return Err(format!(
            "Safety check stopped before writing: expected steady mode 1 with brightness 2; observed mode {} brightness {}",
            original[light_mode], original[brightness_slot]
        ));
    }
    let mut changed = original.clone();
    changed[brightness_slot] = 3;
    let mut result = vec![
        label,
        format!(
            "Brightness test: 2 → 3 → 2; full {perf_len}-byte original performance block retained in memory."
        ),
    ];

    let first_write = send_performance_block(&device, &changed);
    let changed_readback = match &first_write {
        Ok(()) => read_until_matches(&changed, || {
            read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
        }),
        Err(error) => Err(error.clone()),
    };
    let changed_verified = matches!(&changed_readback, Ok(readback) if readback == &changed);
    result.push(match &changed_readback {
        Ok(readback) if changed_verified => {
            "Temporary brightness 3 verified by full-block readback.".to_string()
        }
        Ok(readback) => format!(
            "Temporary write readback differed (brightness byte {}, expected 3); restoring snapshot.",
            readback[brightness_slot]
        ),
        Err(error) => format!("Temporary write/readback failed ({error}); restoring snapshot."),
    });

    let restore_write = send_performance_block(&device, &original);
    let restored = match &restore_write {
        Ok(()) => read_until_matches(&original, || {
            read_vendor_block_with_header(&device, &PERFORMANCE_READ, perf_len)
        }),
        Err(error) => Err(error.clone()),
    };
    match &restored {
        Ok(readback) if readback == &original => result.push(format!(
            "Original {perf_len}-byte performance block restored and verified."
        )),
        Ok(readback) => result.push(format!(
            "RESTORE NOT CONFIRMED: readback differs from original (brightness byte {}).",
            readback[brightness_slot]
        )),
        Err(error) => result.push(format!("RESTORE NOT CONFIRMED: {error}")),
    }
    let restore_verified = matches!(&restored, Ok(readback) if readback == &original);
    if !changed_verified || !restore_verified {
        return Err(result.join("\n"));
    }
    Ok(result.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::local_library::LocalProfile;

    fn g75_profile(model_id: Option<&str>) -> LocalProfile {
        let model = crate::model::ModelSpec::by_id("G75_Pro").unwrap();
        let mut performance = vec![0u8; model.perf_len];
        performance[model.perf_len - 2..].copy_from_slice(&model.perf_fix);
        LocalProfile {
            name: "Test".into(),
            model_id: model_id.map(str::to_string),
            effect_mode: 1,
            brightness: 50,
            polling_rate: "1000 Hz".into(),
            latency: "Speed".into(),
            sleep_raw: 0,
            mac_mode: 0,
            colors: Vec::new(),
            raw_performance: performance,
            raw_lighting: vec![0u8; model.light_len],
            raw_layers: vec![vec![0u8; model.key_table_len]; 3],
            raw_rgb: vec![0u8; model.rgb_len],
        }
    }

    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    struct FakeState {
        blocks: BTreeMap<String, Vec<u8>>,
        ops: Vec<String>,
        fail_writes: BTreeMap<String, usize>,
        ignore_writes: BTreeSet<String>,
    }

    struct FakeWiredIo {
        state: RefCell<FakeState>,
    }

    impl FakeWiredIo {
        fn new(model: &ModelSpec) -> Self {
            let mut blocks = BTreeMap::new();
            let mut perf = vec![0u8; model.perf_len];
            perf[0] = 0x11;
            perf[model.perf_light_mode] = 1;
            perf[model.perf_mac_switch] = model.mac_switch_on;
            if let Some(slot) = model.light_slot(1) {
                perf[slot] = 5;
            }
            perf[model.perf_len - 2..].copy_from_slice(&model.perf_fix);
            blocks.insert("performance".into(), perf);
            blocks.insert("lighting".into(), vec![0x22; model.light_len]);
            for layer in 0..3u8 {
                blocks.insert(
                    format!("layer {layer}"),
                    vec![0x30 + layer; model.key_table_len],
                );
            }
            blocks.insert("rgb".into(), vec![0x44; model.rgb_len]);
            blocks.insert("macro".into(), vec![0u8; 512]);
            Self {
                state: RefCell::new(FakeState {
                    blocks,
                    ops: Vec::new(),
                    fail_writes: BTreeMap::new(),
                    ignore_writes: BTreeSet::new(),
                }),
            }
        }

        fn fail_write_once(&self, name: &str) {
            *self
                .state
                .borrow_mut()
                .fail_writes
                .entry(name.to_string())
                .or_default() += 1;
        }

        fn ignore_writes(&self, name: &str) {
            self.state
                .borrow_mut()
                .ignore_writes
                .insert(name.to_string());
        }

        fn ops(&self) -> Vec<String> {
            self.state.borrow().ops.clone()
        }

        fn blocks(&self) -> BTreeMap<String, Vec<u8>> {
            self.state.borrow().blocks.clone()
        }

        fn header_name(header: &[u8]) -> String {
            if header == &PERFORMANCE_READ[..] {
                "performance".into()
            } else if header == &LIGHTING_READ[..] {
                "lighting".into()
            } else if header.len() >= 2 && header[0] == 0x83 {
                format!("layer {}", header[1])
            } else if header == &[0x86, 0, 0, 1, 0, 0x7a, 1][..] {
                "rgb".into()
            } else if header.first() == Some(&0x82) {
                "macro".into()
            } else {
                panic!("unexpected fake read header {header:02x?}");
            }
        }

        fn read_named(&self, name: &str) -> Result<Vec<u8>, String> {
            let mut state = self.state.borrow_mut();
            state.ops.push(format!("read {name}"));
            state
                .blocks
                .get(name)
                .cloned()
                .ok_or_else(|| format!("missing fake block {name}"))
        }

        fn write_named(&self, name: &str, block: &[u8]) -> Result<(), String> {
            let mut state = self.state.borrow_mut();
            state.ops.push(format!("write {name}"));
            if let Some(remaining) = state.fail_writes.get_mut(name)
                && *remaining > 0
            {
                *remaining -= 1;
                return Err(format!("simulated {name} write failure"));
            }
            if !state.ignore_writes.contains(name) {
                state.blocks.insert(name.to_string(), block.to_vec());
            }
            Ok(())
        }
    }

    impl WiredDeviceIo for FakeWiredIo {
        fn read_block(&self, header: &[u8], _length: usize) -> Result<Vec<u8>, String> {
            self.read_named(&Self::header_name(header))
        }

        fn read_macro_table(&self, _length: usize) -> Result<Vec<u8>, String> {
            self.read_named("macro")
        }

        fn write_performance(&self, block: &[u8]) -> Result<(), String> {
            self.write_named("performance", block)
        }

        fn write_lighting(&self, block: &[u8]) -> Result<(), String> {
            self.write_named("lighting", block)
        }

        fn write_key_layer(&self, layer: u8, block: &[u8]) -> Result<(), String> {
            self.write_named(&format!("layer {layer}"), block)
        }

        fn write_rgb(&self, block: &[u8]) -> Result<(), String> {
            self.write_named("rgb", block)
        }

        fn write_macro(&self, payload: &[u8]) -> Result<(), String> {
            let mut block = vec![0u8; 512];
            let len = payload.len().min(512);
            block[..len].copy_from_slice(&payload[..len]);
            self.write_named("macro", &block)
        }
    }

    fn rollback_profile() -> LocalProfile {
        let mut profile = g75_profile(Some("G75_Pro"));
        profile.raw_performance[0] = 0x7f;
        profile.raw_lighting.fill(0x55);
        for (index, layer) in profile.raw_layers.iter_mut().enumerate() {
            layer.fill(0x60 + index as u8);
        }
        profile.raw_rgb.fill(0x77);
        profile
    }

    fn collapsed_ops(ops: &[String]) -> Vec<String> {
        let mut collapsed: Vec<String> = Vec::new();
        for op in ops {
            if collapsed.last() != Some(op) {
                collapsed.push(op.clone());
            }
        }
        collapsed
    }

    #[test]
    fn profile_validation_rejects_model_mismatch_and_wrong_block_sizes() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();

        assert!(validate_profile_blocks(&g75_profile(Some("G75_Pro"))).is_ok());
        // Legacy profiles without a model id are validated by block sizes.
        assert!(validate_profile_blocks(&g75_profile(None)).is_ok());

        let mismatch = validate_profile_blocks(&g75_profile(Some("G87_V2")))
            .expect_err("model mismatch must be rejected");
        assert!(mismatch.contains("belongs to model G87_V2"));

        let mut bad_light = g75_profile(Some("G75_Pro"));
        bad_light.raw_lighting.pop();
        assert!(validate_profile_blocks(&bad_light).is_err());

        let mut bad_layers = g75_profile(Some("G75_Pro"));
        bad_layers.raw_layers.pop();
        assert!(validate_profile_blocks(&bad_layers).is_err());

        let mut bad_perf = g75_profile(Some("G75_Pro"));
        bad_perf.raw_performance[127] = 0;
        assert!(validate_profile_blocks(&bad_perf).is_err());

        crate::model::reset_active();
    }

    #[test]
    fn brightness_and_sleep_reject_out_of_range_values_before_hardware() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();

        assert!(KeyboardService::apply_perf_ops(&[PerfOp::LightingBrightness(0)]).is_err());
        assert!(KeyboardService::apply_perf_ops(&[PerfOp::LightingBrightness(10)]).is_err());
        assert!(KeyboardService::apply_perf_ops(&[PerfOp::LightingBrightness(101)]).is_err());
        assert!(KeyboardService::apply_perf_ops(&[PerfOp::SleepMinutes(31)]).is_err());

        assert!(crate::model::apply_product_string("MCHOSE G87 V2").is_some());
        assert!(KeyboardService::apply_perf_ops(&[PerfOp::LightingBrightness(101)]).is_err());
        crate::model::reset_active();
    }

    #[test]
    fn snapshot_apply_patch_updates_only_patched_blocks() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let mut perf = vec![0u8; model.perf_len];
        perf[model.perf_len - 2..].copy_from_slice(&model.perf_fix);
        perf[model.perf_light_mode] = 1;
        let steady_slot = model.light_slot(1).unwrap();
        perf[steady_slot] = 5;
        perf[steady_slot + 1] = 0x20;
        let mut snapshot = build_snapshot(
            true,
            false,
            vec![80, 0],
            perf.clone(),
            vec![0u8; model.light_len],
            vec![vec![0u8; model.key_table_len]; 3],
            vec![0u8; model.rgb_len],
            vec!["Macro 1".into()],
        )
        .unwrap();

        let mut next_perf = perf;
        next_perf[model.perf_light_mode] = 2;
        let breath_slot = model.light_slot(2).unwrap();
        next_perf[breath_slot] = 9;
        next_perf[breath_slot + 1] = 0x37;
        let mut next_rgb = vec![0u8; model.rgb_len];
        next_rgb[0] = 0xff;
        let mut next_layer = vec![0u8; model.key_table_len];
        next_layer[0..4].copy_from_slice(&[0, 0, 0, 5]);
        snapshot.apply_patch(SnapshotPatch {
            performance: Some(next_perf),
            lighting_colors: None,
            rgb: Some(next_rgb),
            layer: Some((1, next_layer)),
        });

        assert_eq!(snapshot.effect_mode, 2);
        assert_eq!(snapshot.effect_name, "Breathing");
        assert_eq!(snapshot.brightness, 9);
        assert_eq!(snapshot.lighting_speed, 3);
        assert!(snapshot.lighting_multicolor);
        assert_eq!(snapshot.led_colors[0], 0xff0000);
        assert_eq!(&snapshot.raw_layers[1][0..4], &[0, 0, 0, 5]);
        assert_eq!(snapshot.device_macro_names, vec!["Macro 1".to_string()]);
        assert_eq!(snapshot.battery_raw, 80);
        assert!(snapshot.secondary_loaded);
        crate::model::reset_active();
    }

    #[test]
    fn coalesce_perf_ops_preserves_mode_barriers_and_collapses_duplicates() {
        let mut queue = Vec::new();
        coalesce_perf_ops(&mut queue, PerfOp::LightingMode(2));
        coalesce_perf_ops(&mut queue, PerfOp::LightingMode(3));
        coalesce_perf_ops(&mut queue, PerfOp::LightingBrightness(4));
        coalesce_perf_ops(&mut queue, PerfOp::LightingBrightness(8));
        coalesce_perf_ops(&mut queue, PerfOp::WinKeyLock(true));
        coalesce_perf_ops(&mut queue, PerfOp::WinKeyLock(false));
        assert_eq!(
            queue,
            vec![
                PerfOp::LightingMode(3),
                PerfOp::LightingBrightness(8),
                PerfOp::WinKeyLock(false),
            ]
        );

        // Mode-dependent ops before a second mode switch stay attached to the first mode.
        coalesce_perf_ops(&mut queue, PerfOp::LightingMode(1));
        coalesce_perf_ops(&mut queue, PerfOp::LightingBrightness(5));
        assert_eq!(
            queue,
            vec![
                PerfOp::LightingMode(3),
                PerfOp::LightingBrightness(8),
                PerfOp::WinKeyLock(false),
                PerfOp::LightingMode(1),
                PerfOp::LightingBrightness(5),
            ]
        );
    }

    #[test]
    fn lighting_ops_preserve_mac_switch_for_default_and_group_b_models() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for product in [None, Some("MCHOSE G87 V2")] {
            crate::model::reset_active();
            if let Some(product) = product {
                assert!(crate::model::apply_product_string(product).is_some());
            }
            let model = crate::model::active();
            let mut perf = vec![0u8; model.perf_len];
            perf[model.perf_len - 2..].copy_from_slice(&model.perf_fix);
            perf[model.perf_mac_switch] = model.mac_switch_on;
            perf[model.perf_light_mode] = 1;

            for op in [
                PerfOp::LightingMode(2),
                PerfOp::LightingBrightness(5),
                PerfOp::LightingSpeed(3),
                PerfOp::LightingMulticolor(true),
            ] {
                apply_perf_op_to_block(&mut perf, op).unwrap();
                assert_eq!(
                    perf[model.perf_mac_switch], model.mac_switch_on,
                    "lighting op {op:?} must leave macSwitch untouched on {}",
                    model.display_name
                );
            }

            apply_perf_op_to_block(&mut perf, PerfOp::MacMode(false)).unwrap();
            assert_eq!(perf[model.perf_mac_switch], 0);
            apply_perf_op_to_block(&mut perf, PerfOp::MacMode(true)).unwrap();
            assert_eq!(perf[model.perf_mac_switch], model.mac_switch_on);
        }
        crate::model::reset_active();
    }

    #[test]
    fn only_default_layer_bindings_require_windows_custom_mode() {
        assert!(layer_requires_windows_custom_mode(0));
        assert!(!layer_requires_windows_custom_mode(1));
        assert!(!layer_requires_windows_custom_mode(2));
    }

    #[test]
    fn apply_secondary_keeps_newer_optimistic_performance_state() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let mut perf = vec![0u8; model.perf_len];
        perf[model.perf_len - 2..].copy_from_slice(&model.perf_fix);
        perf[model.perf_light_mode] = 1;
        perf[model.light_slot(1).unwrap()] = 3;

        let mut snapshot =
            build_core_snapshot(true, false, vec![75, 0], perf, vec![0u8; model.light_len])
                .unwrap();
        assert!(!snapshot.secondary_loaded);
        assert!(snapshot.raw_layers.is_empty());

        snapshot
            .apply_optimistic_perf_op(PerfOp::LightingBrightness(9))
            .unwrap();
        assert_eq!(snapshot.brightness, 9);

        let mut rgb = vec![0u8; model.rgb_len];
        rgb[0] = 0x44;
        snapshot.apply_secondary(SecondarySnapshot {
            raw_layers: vec![vec![0u8; model.key_table_len]; 3],
            raw_rgb: rgb,
            device_macro_names: vec!["M1".into()],
        });

        assert!(snapshot.secondary_loaded);
        assert_eq!(snapshot.brightness, 9);
        assert_eq!(snapshot.led_colors[0], 0x440000);
        assert_eq!(snapshot.device_macro_names, vec!["M1".to_string()]);
        crate::model::reset_active();
    }

    #[test]
    fn profile_mid_transaction_write_failure_rolls_back_in_reverse_order() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let io = FakeWiredIo::new(model);
        let initial = io.blocks();
        let profile = rollback_profile();
        io.fail_write_once("layer 2");

        let error = KeyboardService::apply_profile_with(&io, &profile)
            .expect_err("write failure must fail the transaction");

        assert_eq!(
            error,
            "Profile apply failed (profile key layer readback failed (Err(\"simulated layer 2 write failure\")); saved block restored and verified.); previous configuration restored and verified."
        );
        assert_eq!(
            io.ops(),
            vec![
                "read performance",
                "read lighting",
                "read layer 0",
                "read layer 1",
                "read layer 2",
                "read rgb",
                "read performance",
                "write performance",
                "read performance",
                "read lighting",
                "write lighting",
                "read lighting",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "read layer 1",
                "write layer 1",
                "read layer 1",
                "read layer 2",
                "write layer 2",
                "write layer 2",
                "read layer 2",
                "read layer 2",
                "read layer 1",
                "write layer 1",
                "read layer 1",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "read lighting",
                "write lighting",
                "read lighting",
                "read performance",
                "write performance",
                "read performance",
            ]
        );
        assert_eq!(io.blocks(), initial);
        crate::model::reset_active();
    }

    #[test]
    fn profile_verification_failure_rolls_back_in_reverse_order_and_restores_cached_blocks() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let io = FakeWiredIo::new(model);
        let initial = io.blocks();
        let profile = rollback_profile();
        io.ignore_writes("rgb");

        let error = KeyboardService::apply_profile_with(&io, &profile)
            .expect_err("verification failure must fail the transaction");

        assert!(
            error.starts_with("Profile apply failed (profile per-key RGB readback failed (Ok([")
        );
        assert!(error.ends_with(
            "saved block restored and verified.); previous configuration restored and verified."
        ));
        assert_eq!(
            collapsed_ops(&io.ops()),
            vec![
                "read performance",
                "read lighting",
                "read layer 0",
                "read layer 1",
                "read layer 2",
                "read rgb",
                "read performance",
                "write performance",
                "read performance",
                "read lighting",
                "write lighting",
                "read lighting",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "read layer 1",
                "write layer 1",
                "read layer 1",
                "read layer 2",
                "write layer 2",
                "read layer 2",
                "read rgb",
                "write rgb",
                "read rgb",
                "write rgb",
                "read rgb",
                "read layer 2",
                "write layer 2",
                "read layer 2",
                "read layer 1",
                "write layer 1",
                "read layer 1",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "read lighting",
                "write lighting",
                "read lighting",
                "read performance",
                "write performance",
                "read performance",
            ]
        );
        assert_eq!(io.blocks(), initial);
        crate::model::reset_active();
    }

    #[test]
    fn macro_assignment_write_failure_rolls_back_performance_keys_and_macro_table() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let io = FakeWiredIo::new(model);
        let initial = io.blocks();
        io.fail_write_once("performance");
        let draft = crate::services::local_library::LocalMacro {
            name: "Probe".into(),
            default_delay_ms: 50,
            steps: vec![crate::services::local_library::MacroStep::Key("B".into())],
        };

        let error = KeyboardService::write_macros_and_assign_with(&io, &[draft], "Probe", 0, 9, 1)
            .expect_err("write failure must fail the macro transaction");

        assert_eq!(
            error,
            "Macro save/assignment failed (Windows/Custom mode readback failed (Err(\"simulated performance write failure\")); saved block restored and verified.); previous device data was restored and verified."
        );
        assert_eq!(
            io.ops(),
            vec![
                "read macro",
                "read layer 0",
                "read performance",
                "write macro",
                "read macro",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "read performance",
                "write performance",
                "write performance",
                "read performance",
                "read performance",
                "read layer 0",
                "write layer 0",
                "read layer 0",
                "write macro",
                "read macro",
            ]
        );
        assert_eq!(io.blocks(), initial);
        crate::model::reset_active();
    }

    #[test]
    fn per_key_colors_failure_rolls_back_only_the_touched_performance_block() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let io = FakeWiredIo::new(model);
        let initial = io.blocks();
        io.fail_write_once("rgb");

        let error = match KeyboardService::set_all_per_key_colors_with(&io, [1, 2, 3]) {
            Ok(_) => panic!("write failure must fail the per-key RGB transaction"),
            Err(error) => error,
        };

        assert_eq!(
            error,
            "All per-key RGB failed (all per-key RGB readback failed (Err(\"simulated rgb write failure\")); saved block restored and verified.); original performance block restored and verified."
        );
        assert_eq!(
            io.ops(),
            vec![
                "read performance",
                "write performance",
                "read performance",
                "read rgb",
                "write rgb",
                "write rgb",
                "read rgb",
                "read performance",
                "write performance",
                "read performance",
            ]
        );
        assert_eq!(io.blocks(), initial);
        crate::model::reset_active();
    }

    #[test]
    fn per_key_colors_returns_cached_verified_perf_and_filled_rgb_patch() {
        let _guard = crate::model::ACTIVE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::model::reset_active();
        let model = crate::model::active();
        let io = FakeWiredIo::new(model);

        let patch = KeyboardService::set_all_per_key_colors_with(&io, [1, 2, 3])
            .expect("per-key RGB write should verify");

        let perf = patch.performance.expect("performance patch");
        assert_eq!(perf[model.perf_light_type], 1);
        assert_eq!(perf[model.perf_light_mode], model.custom_light_mode);
        let rgb = patch.rgb.expect("rgb patch");
        assert_eq!(rgb.len(), model.rgb_len);
        for channel in 0..3 {
            assert!(
                rgb[channel * model.led_count..(channel + 1) * model.led_count]
                    .iter()
                    .all(|value| *value == channel as u8 + 1)
            );
        }
        crate::model::reset_active();
    }
}
