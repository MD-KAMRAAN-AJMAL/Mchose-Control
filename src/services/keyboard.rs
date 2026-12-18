use crate::{
    device::{has_wired_device, open_wired_device},
    protocol::{
        LIGHTING_READ, PERFORMANCE_READ, decode_macro_table, encode_macro_table, read_vendor_block,
        receiver_macro_key_record, send_key_layer_block, send_lighting_block, send_macro_block,
        send_performance_block, send_rgb_block,
    },
    services::local_library::{LocalMacro, LocalProfile},
};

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
    pub(crate) win_key_locked: Option<bool>,
    pub(crate) sleep_raw: u8,
    pub(crate) mac_mode: u8,
    pub(crate) colors: Vec<(u8, u32)>,
    pub(crate) led_colors: Vec<u32>,
    pub(crate) device_macro_names: Vec<String>,
    pub(crate) raw_performance: Vec<u8>,
    pub(crate) raw_lighting: Vec<u8>,
    pub(crate) raw_layers: Vec<Vec<u8>>,
    pub(crate) raw_rgb: Vec<u8>,
}

impl KeyboardSnapshot {
    /// Decodes `battery_status_raw` nibble layout evidenced in M HUB (`bit4 fullStatus`, `bit4 chargeStatus`).
    pub(crate) fn battery_charging(&self) -> bool {
        (self.battery_status_raw >> 4) == 1
    }

    pub(crate) fn battery_full(&self) -> bool {
        (self.battery_status_raw & 0x0f) != 0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LightingCapabilities {
    pub(crate) brightness: bool,
    pub(crate) speed: bool,
    pub(crate) color: bool,
    pub(crate) multicolor: bool,
}

/// Capabilities per M HUB `lightSetting` matrix for G75 Pro modes `0..=21`.
pub(crate) fn lighting_capabilities(mode: u8) -> LightingCapabilities {
    match mode {
        1 => LightingCapabilities {
            brightness: true,
            speed: false,
            color: true,
            multicolor: true,
        },
        3 | 16 => LightingCapabilities {
            brightness: true,
            speed: true,
            color: false,
            multicolor: false,
        },
        2 | 4 | 5 | 7 | 8 | 10..=13 => LightingCapabilities {
            brightness: true,
            speed: true,
            color: true,
            multicolor: true,
        },
        _ => LightingCapabilities {
            brightness: false,
            speed: false,
            color: false,
            multicolor: false,
        },
    }
}

pub(super) fn validate_performance_block(block: &[u8]) -> Result<(), String> {
    if block.len() != 128 || block[126..128] != [0x5a, 0xa5] {
        return Err(
            "This keyboard did not return the verified performance-block signature.".into(),
        );
    }
    if block[58] > 100 {
        return Err(format!(
            "Brightness value {} is outside the verified 0–100 range.",
            block[58]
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
    pub(crate) fn set_polling_rate(index: u8) -> Result<(), String> {
        modify_performance_active(|block| {
            if !(1..=3).contains(&index) {
                return Err("Polling rate must be 250, 500, or 1000 Hz.".into());
            }
            block[1] = index;
            Ok(())
        })
    }
    pub(crate) fn set_latency_mode(mode: u8) -> Result<(), String> {
        modify_performance_active(|block| {
            if !matches!(mode, 0 | 2) {
                return Err("Latency mode must be speed (0) or standard (2).".into());
            }
            block[3] = mode;
            Ok(())
        })
    }
    pub(crate) fn set_win_key_lock(locked: bool) -> Result<(), String> {
        modify_performance_active(|block| {
            block[15] = u8::from(locked);
            Ok(())
        })
    }
    pub(crate) fn set_mac_mode(enabled: bool) -> Result<(), String> {
        modify_performance_active(|block| {
            block[27] = if enabled { 2 } else { 0 };
            if enabled {
                block[15] = 0;
            }
            Ok(())
        })
    }
    pub(crate) fn set_sleep_minutes(minutes: u8) -> Result<(), String> {
        if minutes > 20 {
            return Err("Sleep timeout must be between 0 (Never) and 20 minutes.".into());
        }
        modify_performance_active(|block| {
            block[24] = minutes * 2;
            Ok(())
        })
    }
    pub(crate) fn set_lighting_mode(mode: u8) -> Result<(), String> {
        modify_performance_active(|block| {
            if !matches!(mode, 0 | 1..=5 | 7..=8 | 10..=13 | 15..=17 | 21) {
                return Err(format!(
                    "Lighting mode {mode} is not in the documented mode list."
                ));
            }
            block[9] = u8::from(mode == 21);
            block[10] = mode;
            Ok(())
        })
    }
    pub(crate) fn set_lighting_brightness(value: u8) -> Result<(), String> {
        if !(1..=9).contains(&value) {
            return Err("G75 Pro brightness must be between level 1 and 9.".into());
        }
        modify_performance_active(|block| {
            let caps = lighting_capabilities(block[10]);
            if !caps.brightness {
                return Err("Current lighting mode does not support brightness adjustment.".into());
            }
            let offset = light_slot(block[10])
                .ok_or_else(|| "Current lighting mode has no brightness slot.".to_string())?;
            block[offset] = value;
            Ok(())
        })
    }
    pub(crate) fn set_lighting_speed(value: u8) -> Result<(), String> {
        if value > 4 {
            return Err("Lighting speed must be between 0 and 4.".into());
        }
        modify_performance_active(|block| {
            if !lighting_capabilities(block[10]).speed {
                return Err("Current lighting mode does not support animation speed.".into());
            }
            let offset = light_slot(block[10])
                .ok_or_else(|| "Current lighting mode has no speed slot.".to_string())?;
            let packed = block[offset + 1];
            let hi = packed >> 4;
            let lo = packed & 0x0f;
            let multi = if hi <= 4 { lo } else { hi };
            block[offset + 1] = (value << 4) | multi;
            Ok(())
        })
    }
    pub(crate) fn set_lighting_multicolor(multi: bool) -> Result<(), String> {
        modify_performance_active(|block| {
            if !lighting_capabilities(block[10]).multicolor {
                return Err(
                    "Current lighting mode does not support single/multi-color switching.".into(),
                );
            }
            let offset = light_slot(block[10])
                .ok_or_else(|| "Current lighting mode has no multi-color setting.".to_string())?;
            let packed = block[offset + 1];
            let hi = packed >> 4;
            let speed = if hi <= 4 { hi } else { packed & 0x0f };
            block[offset + 1] = (speed << 4) | if multi { 7 } else { 0 };
            Ok(())
        })
    }
    pub(crate) fn set_effect_color(mode: u8, rgb: [u8; 3]) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::set_effect_color(mode, rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        let offset =
            color_offset(mode).ok_or_else(|| format!("Effect {mode} has no single-color slot."))?;
        let original_light = read_vendor_block(&device, LIGHTING_READ, 490)?;
        let light_changed = original_light[offset..offset + 3] != rgb;
        modify_verified_block(
            &device,
            LIGHTING_READ,
            490,
            |_| Ok(()),
            |block| {
                block[offset..offset + 3].copy_from_slice(&rgb);
                Ok(())
            },
            send_lighting_block,
            "lighting color",
        )?;
        // Effects ignore their custom color while multiColor == 7 is enabled.
        if let Some(perf_slot) = light_slot(mode)
            && let Err(error) = modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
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
            )
        {
            if !light_changed {
                return Err(error);
            }
            return match write_vendor_block_verified(
                &device,
                LIGHTING_READ,
                490,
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
        Ok(())
    }
    pub(crate) fn set_key_mapping(layer: u8, index: usize, code: [u8; 4]) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::set_key_mapping(layer, index, code);
        }
        if layer > 2 || index >= 113 {
            return Err("Key layer or key index is out of range.".into());
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        let header = [0x83, layer, 0, 1, 0, 0xf8, 1];

        // For Layer 0, ensure macSwitch = 0 after successful key write
        // (firmware ignores Layer 0 custom bindings while macSwitch != 0)
        let needs_mode_switch = layer == 0;
        let original_keys = if needs_mode_switch {
            Some(read_vendor_block(&device, header, 452)?)
        } else {
            None
        };

        modify_verified_block(
            &device,
            header,
            452,
            |_| Ok(()),
            |block| {
                block[index * 4..index * 4 + 4].copy_from_slice(&code);
                Ok(())
            },
            |device, block| send_key_layer_block(device, layer, block),
            "key mapping",
        )?;

        if needs_mode_switch
            && let Err(error) = modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
                validate_performance_block,
                |block| {
                    block[27] = 0;
                    Ok(())
                },
                send_performance_block,
                "Windows/Custom mode (for Layer 0 remap)",
            )
        {
            let original_keys = original_keys.expect("captured for Layer 0");
            let key_changed = original_keys[index * 4..index * 4 + 4] != code;
            if !key_changed {
                return Err(error);
            }
            return match write_vendor_block_verified(
                &device,
                header,
                452,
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
        Ok(())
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

        // Capture originals for rollback
        let original_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
        validate_performance_block(&original_perf)?;
        let key_header = [0x83, 0, 0, 1, 0, 0xf8, 1];
        let original_keys = read_vendor_block(&device, key_header, 452)?;

        let mut perf_touched = false;
        let mut keys_touched = false;

        let operation: Result<(), String> = (|| {
            // 1. Switch to Windows/Custom mode (macSwitch = 0)
            perf_touched = true;
            modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
                validate_performance_block,
                |block| {
                    block[27] = 0;
                    block[15] = 0; // Also unlock Win key
                    Ok(())
                },
                send_performance_block,
                "Windows/Custom mode",
            )?;

            // 2. Set Option on slot 11, Command on slot 17
            keys_touched = true;
            modify_verified_block(
                &device,
                key_header,
                452,
                |_| Ok(()),
                |block| {
                    block[11 * 4..11 * 4 + 4].copy_from_slice(&[0, 4, 0, 0]); // Option
                    block[17 * 4..17 * 4 + 4].copy_from_slice(&[0, 8, 0, 0]); // Command
                    Ok(())
                },
                |device, block| send_key_layer_block(device, 0, block),
                "Mac custom layout key mapping",
            )?;
            Ok(())
        })();

        if let Err(operation_error) = operation {
            let mut rollback_errors = Vec::new();
            if keys_touched
                && let Err(error) = modify_verified_block(
                    &device,
                    key_header,
                    452,
                    |_| Ok(()),
                    |block| {
                        *block = original_keys;
                        Ok(())
                    },
                    |device, block| send_key_layer_block(device, 0, block),
                    "key map rollback",
                )
            {
                rollback_errors.push(format!("key map: {error}"));
            }
            if perf_touched
                && let Err(error) = modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |block| {
                        *block = original_perf;
                        Ok(())
                    },
                    send_performance_block,
                    "performance rollback",
                )
            {
                rollback_errors.push(format!("performance: {error}"));
            }
            if rollback_errors.is_empty() {
                return Err(format!(
                    "Apply Mac custom layout failed ({operation_error}); previous device data was restored and verified."
                ));
            }
            return Err(format!(
                "Apply Mac custom layout failed ({operation_error}); restore needs attention: {}.",
                rollback_errors.join("; ")
            ));
        }
        Ok(())
    }

    /// Restore standard Layer 0 bottom-left Win (slot 11) and Alt (slot 17)
    /// modifier bindings. Atomic: both keys or none. Leaves keyboard in Windows/Custom mode.
    pub(crate) fn restore_win_modifiers() -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::restore_win_modifiers();
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;

        // Capture originals for rollback
        let original_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
        validate_performance_block(&original_perf)?;
        let key_header = [0x83, 0, 0, 1, 0, 0xf8, 1];
        let original_keys = read_vendor_block(&device, key_header, 452)?;

        let mut perf_touched = false;
        let mut keys_touched = false;

        let operation: Result<(), String> = (|| {
            // Ensure Windows/Custom mode so restored bindings execute
            perf_touched = true;
            modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
                validate_performance_block,
                |block| {
                    block[27] = 0;
                    Ok(())
                },
                send_performance_block,
                "Windows/Custom mode",
            )?;

            // Restore Win on slot 11, Alt on slot 17
            keys_touched = true;
            modify_verified_block(
                &device,
                key_header,
                452,
                |_| Ok(()),
                |block| {
                    block[11 * 4..11 * 4 + 4].copy_from_slice(&[0, 8, 0, 0]); // Win
                    block[17 * 4..17 * 4 + 4].copy_from_slice(&[0, 4, 0, 0]); // Alt
                    Ok(())
                },
                |device, block| send_key_layer_block(device, 0, block),
                "Windows modifiers restore",
            )?;
            Ok(())
        })();

        if let Err(operation_error) = operation {
            let mut rollback_errors = Vec::new();
            if keys_touched
                && let Err(error) = modify_verified_block(
                    &device,
                    key_header,
                    452,
                    |_| Ok(()),
                    |block| {
                        *block = original_keys;
                        Ok(())
                    },
                    |device, block| send_key_layer_block(device, 0, block),
                    "key map rollback",
                )
            {
                rollback_errors.push(format!("key map: {error}"));
            }
            if perf_touched
                && let Err(error) = modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |block| {
                        *block = original_perf;
                        Ok(())
                    },
                    send_performance_block,
                    "performance rollback",
                )
            {
                rollback_errors.push(format!("performance: {error}"));
            }
            if rollback_errors.is_empty() {
                return Err(format!(
                    "Restore Windows modifiers failed ({operation_error}); previous device data was restored and verified."
                ));
            }
            return Err(format!(
                "Restore Windows modifiers failed ({operation_error}); restore needs attention: {}.",
                rollback_errors.join("; ")
            ));
        }
        Ok(())
    }

    pub(crate) fn apply_profile(profile: &LocalProfile) -> Result<(), String> {
        validate_performance_block(&profile.raw_performance)?;
        if profile.raw_lighting.len() != 490
            || profile.raw_layers.len() != 3
            || profile.raw_layers.iter().any(|layer| layer.len() < 452)
            || profile.raw_rgb.len() != 378
        {
            return Err("Saved profile does not contain complete G75 Pro data blocks.".into());
        }
        if !has_wired_device() {
            return super::receiver::apply_profile_blocks(profile);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;

        // Snapshot all 6 blocks upfront so partial failures can restore atomically.
        let orig_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
        validate_performance_block(&orig_perf)?;
        let orig_light = read_vendor_block(&device, LIGHTING_READ, 490)?;
        let mut orig_layers = Vec::with_capacity(3);
        for layer in 0..3u8 {
            orig_layers.push(read_vendor_block(
                &device,
                [0x83, layer, 0, 1, 0, 0xf8, 1],
                452,
            )?);
        }
        let orig_rgb = read_vendor_block(&device, [0x86, 0, 0, 1, 0, 0x7a, 1], 378)?;

        let mut perf_touched = false;
        let mut light_touched = false;
        let mut layers_touched = [false; 3];
        let mut rgb_touched = false;

        let op: Result<(), String> = (|| {
            perf_touched = true;
            modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
                validate_performance_block,
                |block| {
                    *block = profile.raw_performance.clone();
                    Ok(())
                },
                send_performance_block,
                "profile performance",
            )?;
            light_touched = true;
            modify_verified_block(
                &device,
                LIGHTING_READ,
                490,
                |_| Ok(()),
                |block| {
                    *block = profile.raw_lighting.clone();
                    Ok(())
                },
                send_lighting_block,
                "profile lighting colors",
            )?;
            for (layer_idx, layer_data) in profile.raw_layers.iter().enumerate() {
                layers_touched[layer_idx] = true;
                let layer = layer_idx as u8;
                let header = [0x83, layer, 0, 1, 0, 0xf8, 1];
                modify_verified_block(
                    &device,
                    header,
                    452,
                    |_| Ok(()),
                    |block| {
                        *block = layer_data[..452].to_vec();
                        Ok(())
                    },
                    |device, block| send_key_layer_block(device, layer, block),
                    "profile key layer",
                )?;
            }
            rgb_touched = true;
            modify_verified_block(
                &device,
                [0x86, 0, 0, 1, 0, 0x7a, 1],
                378,
                |_| Ok(()),
                |block| {
                    *block = profile.raw_rgb.clone();
                    Ok(())
                },
                send_rgb_block,
                "profile per-key RGB",
            )
        })();

        if let Err(err) = op {
            let mut rb_errors = Vec::new();
            if rgb_touched
                && let Err(e) = modify_verified_block(
                    &device,
                    [0x86, 0, 0, 1, 0, 0x7a, 1],
                    378,
                    |_| Ok(()),
                    |b| {
                        *b = orig_rgb;
                        Ok(())
                    },
                    send_rgb_block,
                    "profile RGB rollback",
                )
            {
                rb_errors.push(format!("rgb: {e}"));
            }
            for layer_idx in (0..3).rev() {
                if layers_touched[layer_idx] {
                    let layer = layer_idx as u8;
                    let orig = orig_layers[layer_idx].clone();
                    if let Err(e) = modify_verified_block(
                        &device,
                        [0x83, layer, 0, 1, 0, 0xf8, 1],
                        452,
                        |_| Ok(()),
                        |b| {
                            *b = orig;
                            Ok(())
                        },
                        |d, b| send_key_layer_block(d, layer, b),
                        "profile key layer rollback",
                    ) {
                        rb_errors.push(format!("layer {layer}: {e}"));
                    }
                }
            }
            if light_touched
                && let Err(e) = modify_verified_block(
                    &device,
                    LIGHTING_READ,
                    490,
                    |_| Ok(()),
                    |b| {
                        *b = orig_light;
                        Ok(())
                    },
                    send_lighting_block,
                    "profile lighting rollback",
                )
            {
                rb_errors.push(format!("lighting: {e}"));
            }
            if perf_touched
                && let Err(e) = modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |b| {
                        *b = orig_perf;
                        Ok(())
                    },
                    send_performance_block,
                    "profile performance rollback",
                )
            {
                rb_errors.push(format!("performance: {e}"));
            }
            return if rb_errors.is_empty() {
                Err(format!(
                    "Profile apply failed ({err}); previous configuration restored and verified."
                ))
            } else {
                Err(format!(
                    "Profile apply failed ({err}); rollback incomplete: {}",
                    rb_errors.join("; ")
                ))
            };
        }
        Ok(())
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
        if layer > 2 || key_slot >= 113 || !matches!(mode, 1 | 2 | 4) {
            return Err("Invalid layer, key slot, or macro playback mode.".into());
        }
        let mut sequences = Vec::with_capacity(drafts.len());
        for draft in drafts {
            sequences.push(super::receiver::local_macro_to_sequence(draft)?);
        }

        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;

        // Read existing macro table via M HUB's getMacro header (0x82) to preserve existing entries.
        const WIRED_MACRO_READ: [u8; 7] = [0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00];
        let original_macros =
            read_vendor_block(&device, WIRED_MACRO_READ, 512).unwrap_or_else(|_| vec![0u8; 512]);
        let mut existing_macros = decode_macro_table(&original_macros).unwrap_or_default();

        // Merge local drafts by name
        for draft in drafts {
            let sequence = super::receiver::local_macro_to_sequence(draft)?;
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
        let original_keys = read_vendor_block(&device, key_header, 452)?;

        // Capture original performance block if layer 0 (for macSwitch)
        let original_perf = if layer == 0 {
            Some(read_vendor_block(&device, PERFORMANCE_READ, 128)?)
        } else {
            None
        };

        // Transactional write: macro table, key assignment, macSwitch (if layer 0)
        let mut macro_touched = false;
        let mut keys_touched = false;
        let mut perf_touched = false;

        let operation: Result<(), String> = (|| {
            macro_touched = true;
            send_macro_block(&device, &encoded)?;
            // Verify macro table readback if firmware answers M HUB's 0x82 getMacro read.
            if let Ok(macro_readback) = read_vendor_block(&device, WIRED_MACRO_READ, 512) {
                let mut expected_macros = vec![0u8; 512];
                expected_macros[..encoded.len().min(512)]
                    .copy_from_slice(&encoded[..encoded.len().min(512)]);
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
            }

            keys_touched = true;
            modify_verified_block(
                &device,
                key_header,
                452,
                |_| Ok(()),
                |block| {
                    block[key_slot * 4..key_slot * 4 + 4].copy_from_slice(&assignment);
                    Ok(())
                },
                |device, block| send_key_layer_block(device, layer, block),
                "macro key assignment",
            )?;

            // If layer 0, ensure macSwitch = 0 for Layer 0 macros to execute
            if layer == 0
                && let Some(perf) = &original_perf
                && perf[27] != 0
            {
                perf_touched = true;
                modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |block| {
                        block[27] = 0;
                        Ok(())
                    },
                    send_performance_block,
                    "Windows/Custom mode",
                )?;
            }
            Ok(())
        })();

        // Rollback on any failure
        if let Err(operation_error) = operation {
            let mut rollback_errors = Vec::new();
            if perf_touched
                && let Some(perf) = original_perf
                && let Err(error) = modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |block| {
                        *block = perf;
                        Ok(())
                    },
                    send_performance_block,
                    "performance rollback",
                )
            {
                rollback_errors.push(format!("performance: {error}"));
            }
            if keys_touched
                && let Err(error) = modify_verified_block(
                    &device,
                    key_header,
                    452,
                    |_| Ok(()),
                    |block| {
                        *block = original_keys;
                        Ok(())
                    },
                    |device, block| send_key_layer_block(device, layer, block),
                    "key map rollback",
                )
            {
                rollback_errors.push(format!("key map: {error}"));
            }
            if macro_touched
                && let Err(error) = send_macro_block(&device, &original_macros).and_then(|_| {
                    read_vendor_block(&device, WIRED_MACRO_READ, 512).and_then(|readback| {
                        if readback == original_macros {
                            Ok(())
                        } else {
                            Err("Macro table restore differed from captured data.".into())
                        }
                    })
                })
            {
                rollback_errors.push(format!("macro table: {error}"));
            }
            if rollback_errors.is_empty() {
                return Err(format!(
                    "Macro save/assignment failed ({operation_error}); previous device data was restored and verified."
                ));
            }
            return Err(format!(
                "Macro save/assignment failed ({operation_error}); restore needs attention: {}.",
                rollback_errors.join("; ")
            ));
        }
        Ok(())
    }

    pub(crate) fn set_all_per_key_colors(rgb: [u8; 3]) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::set_all_per_key_colors(rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        let original_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
        validate_performance_block(&original_perf)?;
        let mut perf_touched = false;
        let op: Result<(), String> = (|| {
            if original_perf[9] != 1 || original_perf[10] != 21 {
                perf_touched = true;
                modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |block| {
                        block[9] = 1;
                        block[10] = 21;
                        Ok(())
                    },
                    send_performance_block,
                    "custom lighting mode",
                )?;
            }
            modify_verified_block(
                &device,
                [0x86, 0, 0, 1, 0, 0x7a, 1],
                378,
                |_| Ok(()),
                |block| {
                    for (channel, value) in rgb.into_iter().enumerate() {
                        block[channel * 126..(channel + 1) * 126].fill(value);
                    }
                    Ok(())
                },
                send_rgb_block,
                "all per-key RGB",
            )
        })();
        if let Err(err) = op {
            if perf_touched {
                let _ = modify_verified_block(
                    &device,
                    PERFORMANCE_READ,
                    128,
                    validate_performance_block,
                    |b| {
                        *b = original_perf;
                        Ok(())
                    },
                    send_performance_block,
                    "performance rollback",
                );
            }
            return Err(err);
        }
        Ok(())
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
        let (_api, device, _) = open_wired_device()?;
        let header = [0x83, layer, 0, 1, 0, 0xf8, 1];
        modify_verified_block(
            &device,
            header,
            452,
            |_| Ok(()),
            |block| {
                block.fill(0);
                for (slot, code) in entries {
                    if *slot < 113 {
                        block[*slot * 4..*slot * 4 + 4].copy_from_slice(code);
                    }
                }
                Ok(())
            },
            |device, block| send_key_layer_block(device, layer, block),
            "layer factory defaults",
        )
    }

    pub(crate) fn set_per_key_color(index: usize, rgb: [u8; 3]) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::set_per_key_color(index, rgb);
        }
        if index >= 126 {
            return Err("LED index must be from 0 through 125.".into());
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        let original_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
        validate_performance_block(&original_perf)?;
        let original_rgb = read_vendor_block(&device, [0x86, 0, 0, 1, 0, 0x7a, 1], 378)?;
        let mut updated_perf = original_perf.clone();
        updated_perf[9] = 1;
        updated_perf[10] = 21;
        let mut updated_rgb = original_rgb.clone();
        for (channel, value) in rgb.into_iter().enumerate() {
            updated_rgb[channel * 126 + index] = value;
        }

        if updated_perf != original_perf {
            modify_verified_block(
                &device,
                PERFORMANCE_READ,
                128,
                validate_performance_block,
                |block| {
                    block[9] = 1;
                    block[10] = 21;
                    Ok(())
                },
                send_performance_block,
                "custom lighting mode",
            )?;
        }
        let write = send_rgb_block(&device, &updated_rgb);
        if write.is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
        let verify =
            write.and_then(|_| read_vendor_block(&device, [0x86, 0, 0, 1, 0, 0x7a, 1], 378));
        if matches!(verify, Ok(ref value) if value == &updated_rgb) {
            return Ok(());
        }

        let restore_rgb = send_rgb_block(&device, &original_rgb);
        if restore_rgb.is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
        let rgb_restored =
            restore_rgb.and_then(|_| read_vendor_block(&device, [0x86, 0, 0, 1, 0, 0x7a, 1], 378));
        let perf_restored = if updated_perf != original_perf {
            let restore = send_performance_block(&device, &original_perf);
            if restore.is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(350));
            }
            restore.and_then(|_| read_vendor_block(&device, PERFORMANCE_READ, 128))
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
) -> Result<(), String> {
    if has_wired_device() {
        modify_performance(mutate)
    } else {
        super::receiver::modify_performance(mutate)
    }
}

fn modify_performance(
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
) -> Result<(), String> {
    let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
    let (_api, device, _) = open_wired_device()?;
    modify_verified_block(
        &device,
        PERFORMANCE_READ,
        128,
        validate_performance_block,
        mutate,
        send_performance_block,
        "performance",
    )
}

fn write_vendor_block_verified(
    device: &hidapi::HidDevice,
    header: [u8; 7],
    length: usize,
    block: &[u8],
    write: impl Fn(&hidapi::HidDevice, &[u8]) -> Result<(), String>,
    label: &str,
) -> Result<(), String> {
    use std::{thread::sleep, time::Duration};
    let write_result = write(device, block);
    if write_result.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let readback = write_result.and_then(|_| read_vendor_block(device, header, length));
    match readback {
        Ok(value) if value == block => Ok(()),
        Ok(_) => Err(format!(
            "{label} readback differed from the captured original."
        )),
        Err(error) => Err(format!("{label} readback failed: {error}")),
    }
}

fn modify_verified_block(
    device: &hidapi::HidDevice,
    header: [u8; 7],
    length: usize,
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    write: impl Fn(&hidapi::HidDevice, &[u8]) -> Result<(), String>,
    label: &str,
) -> Result<(), String> {
    use std::{thread::sleep, time::Duration};
    let original = read_vendor_block(device, header, length)?;
    validate(&original)?;
    let mut updated = original.clone();
    mutate(&mut updated)?;
    if updated == original {
        return Ok(());
    }
    let write_result = write(device, &updated);
    if write_result.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let readback = write_result.and_then(|_| read_vendor_block(device, header, length));
    if matches!(&readback, Ok(value) if value == &updated) {
        return Ok(());
    }
    let restore_write = write(device, &original);
    if restore_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let restoration = restore_write.and_then(|_| read_vendor_block(device, header, length));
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

pub(super) fn light_slot(mode: u8) -> Option<usize> {
    match mode {
        1..=5 => Some(58 + (usize::from(mode) - 1) * 2),
        7 | 8 => Some(70 + (usize::from(mode) - 7) * 2),
        10..=13 => Some(76 + (usize::from(mode) - 10) * 2),
        15 => Some(84),
        16 | 17 => Some(88 + (usize::from(mode) - 16) * 2),
        _ => None,
    }
}

pub(super) fn color_offset(mode: u8) -> Option<usize> {
    match mode {
        1 => Some(21),
        2 => Some(42),
        3 => Some(63),
        4 => Some(84),
        5 => Some(105),
        7 => Some(147),
        8 => Some(168),
        10 => Some(210),
        11 => Some(231),
        12 => Some(252),
        13 => Some(273),
        _ => None,
    }
}

fn read_control_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _label) = open_wired_device()?;
    let battery = read_vendor_block(&device, [0x87, 0, 0, 1, 0, 2, 0], 2)?;
    let perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
    validate_performance_block(&perf)?;
    let colors_raw = read_vendor_block(&device, LIGHTING_READ, 490)?;
    let mut layers = Vec::new();
    for layer in 0..3 {
        layers.push(read_vendor_block(
            &device,
            [0x83, layer, 0, 1, 0, 0xf8, 1],
            452,
        )?);
    }
    let rgb = read_vendor_block(&device, [0x86, 0, 0, 1, 0, 0x7a, 1], 378)?;
    let device_macro_names =
        read_vendor_block(&device, [0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00], 512)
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
    if battery.len() < 2 {
        return Err("Battery response was shorter than expected.".into());
    }
    validate_performance_block(&perf)?;
    if colors_raw.len() < 490 {
        return Err("Lighting color table was shorter than expected.".into());
    }
    if layers.len() != 3 || layers.iter().any(|layer| layer.len() < 452) {
        return Err("Key layer table was incomplete.".into());
    }
    if rgb.len() < 378 {
        return Err("Per-key RGB table was shorter than expected.".into());
    }

    let effect_names = [
        (0, "Off"),
        (1, "Steady"),
        (2, "Breathing"),
        (3, "Rainbow"),
        (4, "Reactive"),
        (5, "Rain"),
        (7, "Ripple"),
        (8, "Stars"),
        (10, "Stream"),
        (11, "Wave"),
        (12, "Shadow"),
        (13, "Sine"),
        (15, "Pinwheel"),
        (16, "Waterfall"),
        (17, "Bloom"),
        (21, "Custom"),
    ];
    let mode = perf[10];
    let active_slot = light_slot(mode);
    let brightness = active_slot.map(|slot| perf[slot]).unwrap_or(perf[58]);
    let packed_mode = active_slot.map(|slot| perf[slot + 1]).unwrap_or(0);
    let hi = packed_mode >> 4;
    let lo = packed_mode & 0x0f;
    let lighting_speed = (if hi <= 4 { hi } else { lo }).min(4);
    let lighting_multicolor = (if hi <= 4 { lo } else { hi }) == 7;
    let mode_name = effect_names
        .iter()
        .find(|(id, _)| *id == mode)
        .map(|(_, name)| *name)
        .unwrap_or("Unknown");
    let rate = match perf[1] {
        1 => "250 Hz",
        2 => "500 Hz",
        3 => "1000 Hz",
        _ => "Unknown",
    };
    let latency = match perf[3] {
        0 => "Speed",
        2 => "Standard",
        3 => "Special",
        _ => "Unknown",
    };
    let color_offsets = [
        (1, 21),
        (2, 42),
        (3, 63),
        (4, 84),
        (5, 105),
        (7, 147),
        (8, 168),
        (10, 210),
        (11, 231),
        (12, 252),
        (13, 273),
    ];
    let colors = color_offsets
        .iter()
        .map(|(id, offset)| {
            (
                *id,
                (u32::from(colors_raw[*offset]) << 16)
                    | (u32::from(colors_raw[*offset + 1]) << 8)
                    | u32::from(colors_raw[*offset + 2]),
            )
        })
        .collect();
    let led_colors = (0..126)
        .map(|index| {
            (u32::from(rgb[index]) << 16)
                | (u32::from(rgb[126 + index]) << 8)
                | u32::from(rgb[252 + index])
        })
        .collect();
    Ok(KeyboardSnapshot {
        is_wireless,
        is_bluetooth,
        battery_raw: battery[0],
        battery_status_raw: battery[1],
        effect_name: mode_name,
        effect_mode: mode,
        brightness,
        lighting_speed,
        lighting_multicolor,
        polling_rate: rate,
        latency,
        win_key_locked: match perf[15] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        sleep_raw: perf[24],
        mac_mode: perf[27],
        colors,
        led_colors,
        device_macro_names,
        raw_performance: perf,
        raw_lighting: colors_raw,
        raw_layers: layers,
        raw_rgb: rgb,
    })
}

fn probe() -> Result<String, String> {
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = open_wired_device()?;

    let mut output = vec![
        label,
        "Read-only queries; no configuration writes sent.".into(),
    ];
    let mut queries = vec![
        ("battery", [0x87, 0, 0, 1, 0, 2, 0], 2usize),
        ("performance", [0x84, 0, 0, 1, 0, 0x80, 0], 128usize),
        ("lighting colors", [0x8a, 0, 0, 1, 0, 0, 2], 490usize),
    ];
    for layer in 0..3 {
        queries.push((
            match layer {
                0 => "Default key layer",
                1 => "Fn key layer",
                _ => "Fn2 key layer",
            },
            [0x83, layer, 0, 1, 0, 0xf8, 1],
            452,
        ));
    }
    queries.push(("per-key RGB", [0x86, 0, 0, 1, 0, 0x7a, 1], 378));
    for (name, header, length) in queries {
        match read_vendor_block(&device, header, length) {
            Ok(data) => output.push(format!(
                "{name}: stable {length}-byte reply; first 16 bytes {:02x?}; final bytes {:02x?}",
                &data[..data.len().min(16)],
                &data[data.len().saturating_sub(4)..]
            )),
            Err(error) => output.push(format!("{name}: {error}")),
        }
    }
    if let Ok(colors) = read_vendor_block(&device, LIGHTING_READ, 490) {
        for (mode, offset) in [
            (1, 21),
            (2, 42),
            (3, 63),
            (4, 84),
            (5, 105),
            (7, 147),
            (8, 168),
            (10, 210),
            (11, 231),
            (12, 252),
            (13, 273),
        ] {
            output.push(format!(
                "lighting effect {mode} color: #{:02X}{:02X}{:02X}",
                colors[offset],
                colors[offset + 1],
                colors[offset + 2]
            ));
        }
    }
    if let Ok(battery) = read_vendor_block(&device, [0x87, 0, 0, 1, 0, 2, 0], 2) {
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
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };
    let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let original_perf = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
    validate_performance_block(&original_perf)?;
    let rgb_header = [0x86, 0, 0, 1, 0, 0x7a, 1];
    let original_rgb = read_vendor_block(&device, rgb_header, 378)?;
    let Some(index) = (0..126).find(|index| {
        original_rgb[*index] == 0
            && original_rgb[126 + *index] == 0
            && original_rgb[252 + *index] == 0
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
    changed_perf[9] = 1;
    changed_perf[10] = 21;
    let perf_changed = changed_perf != original_perf;
    if perf_changed {
        let mode_write_started = Instant::now();
        let mode_write = send_performance_block(&device, &changed_perf);
        if mode_write.is_ok() {
            sleep(Duration::from_millis(350));
        }
        let mode_readback =
            mode_write.and_then(|_| read_vendor_block(&device, PERFORMANCE_READ, 128));
        if !matches!(&mode_readback, Ok(value) if value == &changed_perf) {
            let restore = send_performance_block(&device, &original_perf);
            if restore.is_ok() {
                sleep(Duration::from_millis(350));
            }
            let restored = restore.and_then(|_| read_vendor_block(&device, PERFORMANCE_READ, 128));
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
    changed_rgb[126 + index] = 255;
    changed_rgb[252 + index] = 0;
    let rgb_write_started = Instant::now();
    let rgb_write = send_rgb_block(&device, &changed_rgb);
    if rgb_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let rgb_readback = rgb_write.and_then(|_| read_vendor_block(&device, rgb_header, 378));
    let rgb_verified = matches!(&rgb_readback, Ok(value) if value == &changed_rgb);
    report.push(format!(
        "LED {index} green write/readback: {:.2}s · {}",
        rgb_write_started.elapsed().as_secs_f64(),
        if rgb_verified { "verified" } else { "failed" }
    ));

    let restore_rgb_started = Instant::now();
    let restore_rgb = send_rgb_block(&device, &original_rgb);
    if restore_rgb.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let restored_rgb = restore_rgb.and_then(|_| read_vendor_block(&device, rgb_header, 378));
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
        if restore_perf.is_ok() {
            sleep(Duration::from_millis(350));
        }
        restore_perf.and_then(|_| read_vendor_block(&device, PERFORMANCE_READ, 128))
    } else {
        read_vendor_block(&device, PERFORMANCE_READ, 128)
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
    use std::{thread::sleep, time::Duration};
    let _transaction = DEVICE_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = open_wired_device()?;
    let original = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
    validate_performance_block(&original)?;
    let _lighting_backup = read_vendor_block(&device, LIGHTING_READ, 490)?;
    if original[10] != 1 || original[58] != 2 {
        return Err(format!(
            "Safety check stopped before writing: expected steady mode 1 with brightness 2; observed mode {} brightness {}",
            original[10], original[58]
        ));
    }
    let mut changed = original.clone();
    changed[58] = 3;
    let mut result = vec![
        label,
        "Brightness test: 2 → 3 → 2; full 128-byte original performance block retained in memory."
            .to_string(),
    ];

    let first_write = send_performance_block(&device, &changed);
    let changed_readback = match &first_write {
        Ok(()) => {
            sleep(Duration::from_millis(350));
            read_vendor_block(&device, PERFORMANCE_READ, 128)
        }
        Err(error) => Err(error.clone()),
    };
    let changed_verified = matches!(&changed_readback, Ok(readback) if readback == &changed);
    result.push(match &changed_readback {
        Ok(readback) if changed_verified => {
            "Temporary brightness 3 verified by full-block readback.".to_string()
        }
        Ok(readback) => format!(
            "Temporary write readback differed (brightness byte {}, expected 3); restoring snapshot.",
            readback[58]
        ),
        Err(error) => format!("Temporary write/readback failed ({error}); restoring snapshot."),
    });

    sleep(Duration::from_millis(1200));
    let restore_write = send_performance_block(&device, &original);
    let restored = match &restore_write {
        Ok(()) => {
            sleep(Duration::from_millis(350));
            read_vendor_block(&device, PERFORMANCE_READ, 128)
        }
        Err(error) => Err(error.clone()),
    };
    match &restored {
        Ok(readback) if readback == &original => {
            result.push("Original 128-byte performance block restored and verified.".to_string())
        }
        Ok(readback) => result.push(format!(
            "RESTORE NOT CONFIRMED: readback differs from original (brightness byte {}).",
            readback[58]
        )),
        Err(error) => result.push(format!("RESTORE NOT CONFIRMED: {error}")),
    }
    let restore_verified = matches!(&restored, Ok(readback) if readback == &original);
    if !changed_verified || !restore_verified {
        return Err(result.join("\n"));
    }
    Ok(result.join("\n"))
}
