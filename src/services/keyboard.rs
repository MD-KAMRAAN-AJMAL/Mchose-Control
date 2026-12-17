use crate::{
    device::{has_wired_device, open_wired_device},
    protocol::{
        LIGHTING_READ, PERFORMANCE_READ, encode_macro_table, read_vendor_block,
        receiver_macro_key_record, send_key_layer_block, send_lighting_block, send_macro_block,
        send_performance_block, send_rgb_block,
    },
    services::local_library::{LocalMacro, LocalProfile},
};

static DEVICE_TRANSACTION: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) struct KeyboardService;

#[derive(Clone)]
pub(crate) struct KeyboardSnapshot {
    pub(crate) device_label: String,
    pub(crate) is_wireless: bool,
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
    pub(crate) raw_performance: Vec<u8>,
    pub(crate) raw_lighting: Vec<u8>,
    pub(crate) raw_layers: Vec<Vec<u8>>,
    pub(crate) raw_rgb: Vec<u8>,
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
        if value > 100 {
            return Err("Brightness must be between 0 and 100.".into());
        }
        modify_performance_active(|block| {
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
        if let Some(perf_slot) = light_slot(mode) {
            modify_verified_block(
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
            )?;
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
        )
    }

    /// Switch to Windows/Custom mode (`macSwitch = 0`) so Layer 0 remaps and
    /// macros execute physically, while placing Option on slot 11 and Command on
    /// slot 17 to match Mac keycaps.
    pub(crate) fn apply_mac_custom_layout() -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::apply_mac_custom_layout();
        }
        Self::set_mac_mode(false)?;
        Self::set_key_mapping(0, 11, [0, 4, 0, 0])?;
        Self::set_key_mapping(0, 17, [0, 8, 0, 0])
    }

    /// Restore standard Layer 0 bottom-left Win (slot 11) and Alt (slot 17)
    /// modifier bindings.
    pub(crate) fn restore_win_modifiers() -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::restore_win_modifiers();
        }
        Self::set_key_mapping(0, 11, [0, 8, 0, 0])?;
        Self::set_key_mapping(0, 17, [0, 4, 0, 0])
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
        let macro_index = sequences
            .iter()
            .position(|item| item.name == selected_name)
            .ok_or_else(|| format!("Macro '{selected_name}' is not in the local library."))?;
        let macro_index = u8::try_from(macro_index)
            .map_err(|_| "Macro index exceeds the one-byte key record limit.")?;
        let encoded = encode_macro_table(&sequences)?;
        let assignment = receiver_macro_key_record(macro_index, mode)?;

        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
        send_macro_block(&device, &encoded)?;
        let header = [0x83, layer, 0, 1, 0, 0xf8, 1];
        modify_verified_block(
            &device,
            header,
            452,
            |_| Ok(()),
            |block| {
                block[key_slot * 4..key_slot * 4 + 4].copy_from_slice(&assignment);
                Ok(())
            },
            |device, block| send_key_layer_block(device, layer, block),
            "macro key assignment",
        )?;
        if layer == 0 {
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
    }

    pub(crate) fn set_all_per_key_colors(rgb: [u8; 3]) -> Result<(), String> {
        if !has_wired_device() {
            return super::receiver::set_all_per_key_colors(rgb);
        }
        let _transaction = DEVICE_TRANSACTION.lock().unwrap_or_else(|e| e.into_inner());
        let (_api, device, _) = open_wired_device()?;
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
        |device, block| send_performance_block(device, block),
        "performance",
    )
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
    let (_api, device, label) = open_wired_device()?;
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
    build_snapshot(label, false, battery, perf, colors_raw, layers, rgb)
}

pub(super) fn build_snapshot(
    device_label: String,
    is_wireless: bool,
    battery: Vec<u8>,
    perf: Vec<u8>,
    colors_raw: Vec<u8>,
    layers: Vec<Vec<u8>>,
    rgb: Vec<u8>,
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
        device_label,
        is_wireless,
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
    if first_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let changed_readback = if first_write.is_ok() {
        read_vendor_block(&device, PERFORMANCE_READ, 128)
    } else {
        Err(first_write.as_ref().unwrap_err().clone())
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
    if restore_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let restored = if restore_write.is_ok() {
        read_vendor_block(&device, PERFORMANCE_READ, 128)
    } else {
        Err(restore_write.as_ref().unwrap_err().clone())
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
