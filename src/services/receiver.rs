use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
    time::{Duration, Instant},
};

const KEY_READ: u8 = 0x41;
const KEY_WRITE: u8 = 0x01;
/// Full key-layer read response size: 36 packets x 14 bytes. The active
/// model's key table (`model.key_table_len`) occupies the leading bytes.
const KEY_READ_REPLY_LEN: usize = 504;

fn active_model() -> &'static crate::model::ModelSpec {
    crate::model::active()
}

static RECEIVER_TRANSACTION: Mutex<()> = Mutex::new(());
/// Reference MchoseHub keeps at least 1.2 s between wireless configuration
/// writes: the firmware needs time to persist a block and rejects writes that
/// arrive too soon after the previous one.
static RECEIVER_LAST_WRITE: Mutex<Option<Instant>> = Mutex::new(None);
const WRITE_GAP: Duration = Duration::from_millis(1200);
/// First-packet response window for a dongle read. An awake G75 Pro answers
/// within a few milliseconds; a sleeping keyboard is silent, so a shorter
/// window fails fast and lets the caller re-wake/retry instead of stalling.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(1);
const RETRY_ATTEMPTS: usize = 40;
const RETRY_GAP: Duration = Duration::from_millis(150);
const RETRY_WINDOW: Duration = Duration::from_secs(1);
const RETRY_IDLE: Duration = Duration::from_millis(180);
const RETRY_TOTAL: Duration = Duration::from_secs(20);
/// Bluetooth HID drops packets when the keyboard bursts a multi-packet reply.
/// Nothing on the host side recovers a dropped notification, so a Bluetooth
/// read keeps asking at roughly the connection interval and assembles the
/// reply from the union of every packet that does arrive.
const BLE_REQUEST_INTERVAL: Duration = Duration::from_millis(15);
const BLE_READ_POLL_MS: i32 = 4;
const BLE_READ_NO_REPLY: Duration = Duration::from_millis(2500);
const BLE_READ_STALL: Duration = Duration::from_secs(8);
const BLE_READ_TOTAL: Duration = Duration::from_secs(20);
const BLE_TRANSIENT_ERRORS: usize = 8;
const ACK_ATTEMPTS: usize = 6;
const ACK_WINDOW: Duration = Duration::from_millis(600);
const ACK_GAP: Duration = Duration::from_millis(60);
const BATTERY_READ: u8 = 0x4a;
const PERFORMANCE_READ: u8 = 0x44;
const PERFORMANCE_WRITE: u8 = 0x04;
const DIY_RGB_READ: u8 = 0x42;
const DIY_RGB_WRITE: u8 = 0x02;
const LIGHT_COLOR_READ: u8 = 0x49;
const LIGHT_COLOR_WRITE: u8 = 0x09;
const MACRO_WRITE: u8 = 0x03;

use crate::services::{
    keyboard::{
        KeyboardSnapshot, SecondarySnapshot, SnapshotPatch, build_core_snapshot, build_snapshot,
        validate_performance_block,
    },
    local_library::LocalProfile,
};

/// Return the standard 8-byte keyboard report shape. 2.4 GHz keyboard
/// collections deliver it bare; Bluetooth LE HID prefixes the same eight
/// bytes with report ID `0x01` (observed live as 9-byte reports).
fn standard_keyboard_report(report: &[u8]) -> Option<&[u8]> {
    if report.len() == 8 {
        Some(report)
    } else if report.len() == 9 && report[0] == 0x01 {
        Some(&report[1..])
    } else {
        None
    }
}

fn keyboard_report_usages(report: &[u8]) -> BTreeSet<u8> {
    // The receiver exposes a 20-byte vendor report alongside the standard
    // keyboard reports. Both collections advertise Generic Desktop / Keyboard,
    // but the vendor payload can contain values such as 0x01 that are not HID
    // key usages. Only decode the standard keyboard report shape.
    let Some(report) = standard_keyboard_report(report) else {
        return BTreeSet::new();
    };
    let mut usages = report
        .get(2..8)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|usage| (0x04..=0xe7).contains(usage))
        .collect::<BTreeSet<_>>();
    let modifiers = report.first().copied().unwrap_or_default();
    for bit in 0..8 {
        if modifiers & (1 << bit) != 0 {
            usages.insert(0xe0 + bit);
        }
    }
    usages
}

pub(crate) fn read_macro_raw() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    // Battery/performance reads wake the vendor channel before the macro request.
    let wake_battery = read_receiver_payload(&device, BATTERY_READ)?;
    let wake_performance = read_receiver_payload(&device, PERFORMANCE_READ)?;
    let result = read_receiver_payload_with_request(
        &device,
        crate::protocol::receiver_macro_table_read_request(),
        crate::protocol::RECEIVER_MACRO_READ_COMMAND,
        &[crate::protocol::RECEIVER_MACRO_READ_COMMAND],
        Some(0),
    )?;
    let mut output = vec![
        label,
        "Read-only receiver macro query (page-0 request 0x43; accepted reply 0x43); no configuration writes sent."
            .to_string(),
        format!(
            "Wake reads: battery packets {}, performance packets {}.",
            wake_battery.packets.len(),
            wake_performance.packets.len()
        ),
    ];
    let Some(total) = result.count else {
        output.push("No matching macro response arrived in the read window.".into());
        if !result.observed_reports.is_empty() {
            output.push(format!(
                "Raw reports received during the macro query: {:02x?}",
                result.observed_reports
            ));
        }
        return Ok(output.join("\n"));
    };
    output.push(format!(
        "Received {}/{} packets.",
        result.packets.len(),
        total
    ));
    for raw in &result.raw_packets {
        output.push(format!("packet {:02}: {:02x?}", raw[2], raw));
    }
    if total == 0 {
        output.push("Receiver reported an empty macro payload.".into());
    } else if result.packets.len() == total {
        let payload = (0..total)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        output.push(format!("reassembled raw payload: {:02x?}", payload));
    } else {
        let missing = (0..total)
            .filter(|sequence| !result.packets.contains_key(sequence))
            .map(|sequence| sequence.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        output.push(format!("Missing packet sequences: {missing}."));
        output
            .push("Partial bytes are retained per packet; no combined payload is claimed.".into());
    }
    Ok(output.join("\n"))
}

/// Probe the wireless model signature (`0x05`) on an awake keyboard and apply
/// the matching registry entry. A missing or incomplete reply leaves the active
/// model unchanged; an unrecognized complete signature falls back to G75 Pro
/// with `detected = false`.
fn resolve_wireless_model(device: &hidapi::HidDevice) {
    let Ok(result) = read_receiver_payload(device, 0x05) else {
        return;
    };
    let Some(count) = result.count else {
        return;
    };
    if count == 0 || result.packets.len() != count {
        return;
    }
    let bytes: Vec<u8> = (0..count)
        .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
        .collect();
    if bytes.len() < 6 {
        return;
    }
    if crate::model::apply_wireless_signature(&bytes).is_none() {
        crate::model::set_active(crate::model::ModelSpec::default_model(), false);
    }
}

fn wait_for_awake_receiver(device: &hidapi::HidDevice, wait: Duration) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + wait;
    loop {
        let result = read_receiver_payload(device, BATTERY_READ)?;
        if let Some(count) = result.count
            && count > 0
        {
            let payload: Vec<u8> = (0..count)
                .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
                .collect();
            if payload.len() >= 2 {
                resolve_wireless_model(device);
                return Ok(payload[..2].to_vec());
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "Keyboard did not wake within the wait window; press a key on the keyboard to wake it and retry."
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Guarded diagnostic: temporarily switch the lighting effect to a visibly
/// different effect through the wireless protocol, wait, then restore and
/// verify. If the LEDs change and return, wireless configuration writes do
/// reach the keyboard's active configuration.
pub(crate) fn test_receiver_light_visible() -> Result<String, String> {
    let marker = std::env::temp_dir().join("mchose-receiver-light-test-ready.txt");
    std::fs::write(
        &marker,
        "Wake and watch: press any key on the keyboard to wake it (do not hold Fn).\n\
         The lighting effect will switch to a bright test effect for ~10 seconds and then be restored.\n\
         Watch the keyboard LEDs: the whole keyboard should visibly change, then return to the previous effect.\n",
    )
    .map_err(|error| format!("Could not create light-test marker: {error}"))?;

    let result = (|| -> Result<String, String> {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(90))?;
        let _ = std::fs::remove_file(&marker);
        let model = active_model();
        let perf_len = model.perf_len;
        let light_mode = model.perf_light_mode;
        let light_type = model.perf_light_type;
        let original = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        validate_performance_block(&original)?;
        let original_mode = original[light_mode];
        // Off (0) is invisible if the current Custom layout lights only a few
        // keys, so pick a bright animation (or steady color if already on it).
        let mut test_mode = if original_mode == 3 { 1 } else { 3 };
        if !model.supports_mode(test_mode) {
            test_mode = model
                .effect_modes()
                .into_iter()
                .find(|mode| *mode != 0 && *mode != original_mode)
                .ok_or_else(|| {
                    format!(
                        "{} has no usable lighting mode for this test.",
                        model.display_name
                    )
                })?;
        }
        let mut updated = original.clone();
        updated[light_type] = 0;
        updated[light_mode] = test_mode;
        write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &updated)?;
        std::thread::sleep(Duration::from_millis(300));
        let readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        if readback != updated {
            let _ = write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &original);
            return Err(format!(
                "Test-effect performance readback differed (mode {original_mode} -> {test_mode})."
            ));
        }
        let test_written_at = Instant::now();
        std::thread::sleep(Duration::from_secs(10));
        write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &original)?;
        std::thread::sleep(Duration::from_millis(300));
        let restored = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        if restored != original {
            return Err("Original performance block was not restored byte-for-byte.".into());
        }
        let restore_ms = test_written_at.elapsed().as_millis();
        Ok(format!(
            "{label}\nEffect mode {original_mode} -> {test_mode} for 10 s, restored after {restore_ms} ms.\nReadback matched after test effect and after restore; original performance block restored and verified.\nExpected visible behavior: keyboard LEDs should visibly switch to the test effect for ~10 s, then return to effect {original_mode}."
        ))
    })();
    let _ = std::fs::remove_file(&marker);
    result
}

/// Guarded diagnostic: force Custom lighting and write a solid-green per-key
/// RGB table through the wireless RGB write command, hold ~10 s, then restore
/// the captured RGB and performance blocks with readback verification.
pub(crate) fn test_receiver_rgb_visible() -> Result<String, String> {
    let marker = std::env::temp_dir().join("mchose-receiver-rgb-test-ready.txt");
    std::fs::write(
        &marker,
        "Wake and watch: press any key on the keyboard to wake it (do not hold Fn).\n\
         All LEDs will turn solid green for ~10 seconds through the wireless per-key RGB write, then be restored.\n\
         Watch the keyboard LEDs: the whole keyboard should visibly turn green, then return to the previous effect.\n",
    )
    .map_err(|error| format!("Could not create RGB-test marker: {error}"))?;

    let result = (|| -> Result<String, String> {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(90))?;
        let _ = std::fs::remove_file(&marker);
        let model = active_model();
        let perf_len = model.perf_len;
        let rgb_len = model.rgb_len;
        let led_count = model.led_count;
        let light_type = model.perf_light_type;
        let light_mode = model.perf_light_mode;
        let custom_mode = model.custom_light_mode;
        let original_perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        validate_performance_block(&original_perf)?;
        let original_rgb = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
        let mut updated_perf = original_perf.clone();
        updated_perf[light_type] = 1;
        updated_perf[light_mode] = custom_mode;
        let mut updated_rgb = vec![0u8; rgb_len];
        // Channel planes are R[0..N], G[N..2N], B[2N..3N].
        updated_rgb[led_count..2 * led_count].fill(255);

        let mut perf_touched = false;
        let mut rgb_touched = false;
        let setup: Result<(), String> = (|| {
            if updated_perf != original_perf {
                perf_touched = true;
                write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &updated_perf)?;
                settle_receiver_write();
                let readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
                if readback != updated_perf {
                    return Err("Custom lighting mode readback differed.".into());
                }
            }
            rgb_touched = true;
            write_receiver_packets(&device, DIY_RGB_WRITE, 0, &updated_rgb)?;
            settle_receiver_write();
            let readback = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
            if readback != updated_rgb {
                return Err("Per-key RGB write readback differed.".into());
            }
            Ok(())
        })();
        if let Err(error) = setup {
            let mut rollback_errors = Vec::new();
            if rgb_touched
                && let Err(restore_error) = (|| -> Result<(), String> {
                    write_receiver_packets(&device, DIY_RGB_WRITE, 0, &original_rgb)?;
                    settle_receiver_write();
                    let readback = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
                    if readback == original_rgb {
                        Ok(())
                    } else {
                        Err("Restored RGB block differed from captured data.".into())
                    }
                })()
            {
                rollback_errors.push(format!("RGB: {restore_error}"));
            }
            if perf_touched
                && let Err(restore_error) = (|| -> Result<(), String> {
                    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &original_perf)?;
                    settle_receiver_write();
                    let readback =
                        read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
                    if readback == original_perf {
                        Ok(())
                    } else {
                        Err("Restored performance block differed from captured data.".into())
                    }
                })()
            {
                rollback_errors.push(format!("performance: {restore_error}"));
            }
            return if rollback_errors.is_empty() {
                Err(format!(
                    "Per-key RGB visible test failed ({error}); original RGB and performance blocks restored and verified."
                ))
            } else {
                Err(format!(
                    "Per-key RGB visible test failed ({error}); restore needs attention: {}.",
                    rollback_errors.join("; ")
                ))
            };
        }

        let written_at = Instant::now();
        std::thread::sleep(Duration::from_secs(10));
        let mut restore_errors = Vec::new();
        if let Err(error) = (|| -> Result<(), String> {
            write_receiver_packets(&device, DIY_RGB_WRITE, 0, &original_rgb)?;
            settle_receiver_write();
            let readback = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
            if readback == original_rgb {
                Ok(())
            } else {
                Err("Restored RGB block differed from captured data.".into())
            }
        })() {
            restore_errors.push(format!("RGB: {error}"));
        }
        if updated_perf != original_perf
            && let Err(error) = (|| -> Result<(), String> {
                write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &original_perf)?;
                settle_receiver_write();
                let readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
                if readback == original_perf {
                    Ok(())
                } else {
                    Err("Restored performance block differed from captured data.".into())
                }
            })()
        {
            restore_errors.push(format!("performance: {error}"));
        }
        if !restore_errors.is_empty() {
            return Err(format!(
                "Per-key RGB visible test wrote successfully, but restore needs attention: {}.",
                restore_errors.join("; ")
            ));
        }
        let restore_ms = written_at.elapsed().as_millis();
        Ok(format!(
            "{label}\nAll {led_count} per-key LEDs written green for 10 s via wireless RGB write (0x02), restored after {restore_ms} ms.\nRGB readback matched after write and after restore; original RGB and performance blocks restored and verified.\nExpected visible behavior: keyboard LEDs should turn solid green for ~10 s, then return to the previous effect."
        ))
    })();
    let _ = std::fs::remove_file(marker);
    result
}

/// Guarded readback-and-restore exercise of the remaining UI-facing wireless
/// operations (effect color, single per-key LED, Mac layout preset/restore,
/// and profile apply) over the currently selected wireless transport.
pub(crate) fn test_receiver_parity_ops() -> Result<String, String> {
    let (orig_perf, orig_light, orig_layers, orig_rgb, label) = {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wake_receiver(&device)?;
        let model = active_model();
        let perf = read_assembled(&device, PERFORMANCE_READ, model.perf_len, "performance")?;
        validate_performance_block(&perf)?;
        let light = read_assembled(&device, LIGHT_COLOR_READ, model.light_len, "lighting color")?;
        let mut layers = Vec::with_capacity(3);
        for layer in 0..3u8 {
            layers.push(read_key_layer_table(&device, layer)?);
        }
        let rgb = read_assembled(&device, DIY_RGB_READ, model.rgb_len, "per-key RGB")?;
        (perf, light, layers, rgb, label)
    };
    let model = active_model();
    let perf_len = model.perf_len;
    let light_len = model.light_len;
    let rgb_len = model.rgb_len;
    let key_len = model.key_table_len;
    let led_count = model.led_count;
    let light_type = model.perf_light_type;
    let light_mode = model.perf_light_mode;
    let custom_mode = model.custom_light_mode;
    let mac_switch = model.perf_mac_switch;
    let win_lock = model.perf_win_lock;

    let mut notes = Vec::new();
    let operation: Result<(), String> = (|| {
        // 1. Effect color (mode 3) + single-color mode bit.
        let started = Instant::now();
        let color = [0u8, 220, 0];
        set_effect_color(3, color)?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let light = read_assembled(&device, LIGHT_COLOR_READ, light_len, "lighting color")?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let offset = model.color_offset(3).ok_or("Effect 3 has no color slot.")?;
            if light[offset..offset + 3] != color {
                return Err("Effect color readback differed from the requested color.".into());
            }
            let slot = model
                .light_slot(3)
                .ok_or("Effect 3 has no performance slot.")?;
            if perf[slot + 1] & 0x0f != 0 {
                return Err("Single-color mode did not clear the multi-color bits.".into());
            }
        }
        notes.push(format!(
            "Effect color (mode 3 green) and single-color mode: readback verified ({} ms).",
            started.elapsed().as_millis()
        ));

        // 2. Single per-key LED.
        let started = Instant::now();
        let led = [220u8, 0, 0];
        set_per_key_color(0, led)?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let rgb = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
            if perf[light_type] != 1 || perf[light_mode] != custom_mode {
                return Err("Per-key RGB write did not select custom lighting mode.".into());
            }
            for (channel, value) in led.into_iter().enumerate() {
                if rgb[channel * led_count] != value {
                    return Err("Per-key RGB readback differed for LED 0.".into());
                }
                if rgb[channel * led_count + 1..(channel + 1) * led_count]
                    != orig_rgb[channel * led_count + 1..(channel + 1) * led_count]
                {
                    return Err("Per-key RGB write altered LEDs other than LED 0.".into());
                }
            }
        }
        notes.push(format!(
            "Single per-key LED (LED 0 red) via custom lighting mode: readback verified ({} ms).",
            started.elapsed().as_millis()
        ));

        // 3. Mac layout preset and Windows modifier restore.
        let started = Instant::now();
        apply_mac_custom_layout()?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let layer0 = read_key_layer_table(&device, 0)?;
            if perf[mac_switch] != 0 || perf[win_lock] != 0 {
                return Err(
                    "Mac layout preset did not set Windows/Custom mode and Win unlock.".into(),
                );
            }
            if layer0[11 * 4..11 * 4 + 4] != [0, 4, 0, 0]
                || layer0[17 * 4..17 * 4 + 4] != [0, 8, 0, 0]
            {
                return Err(
                    "Mac layout preset modifier slots differed from Option/Command.".into(),
                );
            }
        }
        restore_win_modifiers()?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let layer0 = read_key_layer_table(&device, 0)?;
            if perf[mac_switch] != 0 {
                return Err("Windows modifier restore did not keep Windows/Custom mode.".into());
            }
            if layer0[11 * 4..11 * 4 + 4] != [0, 8, 0, 0]
                || layer0[17 * 4..17 * 4 + 4] != [0, 4, 0, 0]
            {
                return Err("Windows modifier restore slots differed from Win/Alt.".into());
            }
        }
        notes.push(format!(
            "Mac layout preset (Option/Command) and Windows modifier restore (Win/Alt): readback verified ({} ms).",
            started.elapsed().as_millis()
        ));

        // 4. Profile apply through the production service path, then apply the
        // original profile back. This exercises performance, lighting, layer 0,
        // and per-key RGB profile writes together.
        let started = Instant::now();
        let color_mode3 = model.color_offset(3).ok_or("Effect 3 has no color slot.")?;
        let mut tweaked_light = orig_light.clone();
        tweaked_light[color_mode3..color_mode3 + 3].copy_from_slice(&[0, 0, 220]);
        let tweaked_profile = LocalProfile {
            name: "Parity readback test".into(),
            model_id: Some(model.id.to_string()),
            effect_mode: 0,
            brightness: 0,
            polling_rate: String::new(),
            latency: String::new(),
            sleep_raw: 0,
            mac_mode: 0,
            colors: Vec::new(),
            raw_performance: orig_perf.clone(),
            raw_lighting: tweaked_light.clone(),
            raw_layers: orig_layers.clone(),
            raw_rgb: orig_rgb.clone(),
        };
        apply_profile_blocks(&tweaked_profile)?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let light = read_assembled(&device, LIGHT_COLOR_READ, light_len, "lighting color")?;
            let layer0 = read_key_layer_table(&device, 0)?;
            let rgb = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
            if perf != orig_perf || light != tweaked_light || rgb != orig_rgb {
                return Err("Profile apply readback differed from the supplied profile.".into());
            }
            if layer0[..key_len] != orig_layers[0][..key_len] {
                return Err("Profile apply key layer readback differed from the profile.".into());
            }
        }
        let original_profile = LocalProfile {
            raw_lighting: orig_light.clone(),
            ..tweaked_profile
        };
        apply_profile_blocks(&original_profile)?;
        {
            let _transaction = RECEIVER_TRANSACTION
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let (_api, device, _) = crate::device::open_receiver()?;
            let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
            let light = read_assembled(&device, LIGHT_COLOR_READ, light_len, "lighting color")?;
            let layer0 = read_key_layer_table(&device, 0)?;
            let rgb = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
            if perf != orig_perf
                || light != orig_light
                || rgb != orig_rgb
                || layer0[..key_len] != orig_layers[0][..key_len]
            {
                return Err(
                    "Profile apply restore readback differed from the captured state.".into(),
                );
            }
        }
        notes.push(format!(
            "Profile apply (performance, lighting, Layer 0, per-key RGB) and original-profile restore: readback verified ({} ms).",
            started.elapsed().as_millis()
        ));
        Ok(())
    })();

    // Always restore every captured block, regardless of where the exercise failed.
    let restore: Result<(), String> = (|| {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, _) = crate::device::open_receiver()?;
        wake_receiver(&device)?;
        let mut rollback_errors = Vec::new();
        if let Err(error) = modify_receiver_verified(
            &device,
            PERFORMANCE_READ,
            perf_len,
            PERFORMANCE_WRITE,
            validate_performance_block,
            |block| {
                *block = orig_perf.clone();
                Ok(())
            },
            "final performance restore",
        ) {
            rollback_errors.push(format!("performance: {error}"));
        }
        if let Err(error) = modify_receiver_verified(
            &device,
            LIGHT_COLOR_READ,
            light_len,
            LIGHT_COLOR_WRITE,
            |_| Ok(()),
            |block| {
                *block = orig_light.clone();
                Ok(())
            },
            "final lighting restore",
        ) {
            rollback_errors.push(format!("lighting: {error}"));
        }
        if let Err(error) = modify_receiver_verified(
            &device,
            DIY_RGB_READ,
            rgb_len,
            DIY_RGB_WRITE,
            |_| Ok(()),
            |block| {
                *block = orig_rgb.clone();
                Ok(())
            },
            "final RGB restore",
        ) {
            rollback_errors.push(format!("RGB: {error}"));
        }
        for (layer, original) in orig_layers.iter().enumerate() {
            let layer = layer as u8;
            match read_key_layer_table(&device, layer) {
                Ok(current) if current[..key_len] == original[..key_len] => {}
                Ok(_) => {
                    if let Err(error) = write_and_verify_layer_restore(&device, layer, original) {
                        rollback_errors.push(format!("layer {layer}: {error}"));
                    }
                }
                Err(error) => rollback_errors.push(format!("layer {layer} read: {error}")),
            }
        }
        if !rollback_errors.is_empty() {
            return Err(rollback_errors.join("; "));
        }
        let perf = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        let light = read_assembled(&device, LIGHT_COLOR_READ, light_len, "lighting color")?;
        let rgb = read_assembled(&device, DIY_RGB_READ, rgb_len, "per-key RGB")?;
        if perf != orig_perf || light != orig_light || rgb != orig_rgb {
            return Err("Final readback differed from the captured blocks.".into());
        }
        for (layer, original) in orig_layers.iter().enumerate() {
            let current = read_key_layer_table(&device, layer as u8)?;
            if current[..key_len] != original[..key_len] {
                return Err(format!("Final readback of layer {layer} differed."));
            }
        }
        Ok(())
    })();

    match (operation, restore) {
        (Ok(()), Ok(())) => Ok(format!(
            "{label}\nRemaining wireless UI-operation parity exercise (readback based).\n{}\nAll original blocks (performance, lighting colors, key layers 0-2, per-key RGB) restored and verified.",
            notes.join("\n")
        )),
        (Err(error), Ok(())) => Err(format!(
            "{label}\n{error}\nAll original blocks (performance, lighting colors, key layers 0-2, per-key RGB) restored and verified."
        )),
        (Ok(()), Err(error)) => Err(format!(
            "{label}\n{}\nFinal restore needs attention: {error}",
            notes.join("\n")
        )),
        (Err(error), Err(restore_error)) => Err(format!(
            "{label}\n{error}\nFinal restore needs attention: {restore_error}"
        )),
    }
}

pub(crate) fn read_receiver_signature() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let _ = wake_receiver(&device);
    let mut output = vec![
        label,
        "Read-only receiver model-signature check (wireless read command 0x05); no configuration writes sent.".into(),
    ];
    let result = read_receiver_payload(&device, 0x05)?;
    let Some(count) = result.count else {
        output.push(format!(
            "0x05: no reply. Observed reports: {:02x?}",
            result.observed_reports
        ));
        return Ok(output.join("\n"));
    };
    let bytes = (0..count)
        .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
        .collect::<Vec<_>>();
    output.push(format!(
        "0x05: {}/{} packets, {} bytes {:02x?}",
        result.packets.len(),
        count,
        bytes.len(),
        bytes
    ));
    if bytes.len() >= 6 {
        let id: String = bytes[..6]
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        output.push(format!("Signature prefix: {id}"));
        if let Some(model) = crate::model::ModelSpec::by_wireless_signature(&bytes) {
            output.push(format!(
                "Resolved model: {} ({}).",
                model.display_name,
                if model.verified {
                    "hardware-verified"
                } else {
                    "schema-derived, unverified"
                }
            ));
        } else {
            output.push(
                "Signature is not in the 18-model registry; active model falls back to G75 Pro."
                    .into(),
            );
        }
    }
    Ok(output.join("\n"))
}

pub(crate) fn read_link_state() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let _ = wake_receiver(&device);
    let mut output = vec![
        label,
        "Read-only receiver link check (battery 0x4A, performance 0x44, model signature 0x05); no configuration writes sent.".into(),
        format!(
            "Active model: {} ({}).",
            active_model().display_name,
            if active_model().verified {
                "hardware-verified"
            } else {
                "schema-derived, unverified"
            }
        ),
    ];
    for (name, command) in [
        ("battery", BATTERY_READ),
        ("performance/settings", PERFORMANCE_READ),
    ] {
        let result = read_receiver_payload(&device, command)?;
        let Some(count) = result.count else {
            output.push(format!("{name} (0x{command:02X}): no reply."));
            continue;
        };
        let bytes = (0..count)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        output.push(format!(
            "{name} (0x{command:02X}): {}/{} packets, {} bytes {:02x?}",
            result.packets.len(),
            count,
            bytes.len(),
            bytes
        ));
    }
    Ok(output.join("\n"))
}

/// Observe one HID keyboard usage from the receiver, without recording text.
pub(crate) fn capture_receiver_key_usage() -> Result<String, String> {
    use std::collections::BTreeSet;

    let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
    let mut report = [0u8; 64];
    for keyboard in &keyboards {
        while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
    }

    let mut usages = BTreeSet::new();
    let mut reports = Vec::new();
    let mut observed_lengths = std::collections::BTreeMap::<usize, usize>::new();
    let mut raw_samples = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut first_key_at = None;
    while Instant::now() < deadline {
        let mut received_any = false;
        for keyboard in &keyboards {
            let received = keyboard
                .read_timeout(&mut report, 30)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            if received == 0 {
                continue;
            }
            received_any = true;
            *observed_lengths.entry(received).or_default() += 1;
            if raw_samples.len() < 8 && report[..received].iter().any(|byte| *byte != 0) {
                raw_samples.push(format!(
                    "len {received}: {:02x?}",
                    &report[..received.min(24)]
                ));
            }
            if standard_keyboard_report(&report[..received]).is_none() {
                continue;
            }
            let current = keyboard_report_usages(&report[..received]);
            if !current.is_empty() {
                first_key_at.get_or_insert_with(Instant::now);
                usages.extend(current.iter().copied());
                if reports.len() < 4 {
                    reports.push(format!("{:02x?}", &report[..received]));
                }
            }
        }
        if first_key_at.is_some_and(|at| at.elapsed() >= Duration::from_millis(350)) {
            break;
        }
        if !received_any {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    let lengths = if observed_lengths.is_empty() {
        "none".to_string()
    } else {
        observed_lengths
            .iter()
            .map(|(length, count)| format!("{length} bytes ×{count}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if usages.is_empty() {
        return Ok(format!(
            "No standard key usage arrived during the 45-second capture. Observed input reports: {lengths}; non-empty samples: [{}]. Collections: {collections}.",
            raw_samples.join("; ")
        ));
    }
    Ok(format!(
        "Captured HID keyboard usage(s): {}. Reports: {}. Observed input reports: {lengths}. Only key usages were retained; no typed text was recorded. Collections: {collections}.",
        usages
            .iter()
            .map(|usage| format!("0x{usage:02X}"))
            .collect::<Vec<_>>()
            .join(", "),
        reports.join("; ")
    ))
}

/// Capture an ordered batch of distinct key presses without recording text.
pub(crate) fn capture_receiver_key_batch() -> Result<String, String> {
    use std::collections::BTreeSet;

    let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
    let mut report = [0u8; 64];
    for keyboard in &keyboards {
        while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
    }

    let mut pressed = Vec::new();
    let mut previous = BTreeSet::new();
    let mut interface_states = vec![BTreeSet::new(); keyboards.len()];
    let mut reports = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut last_press = None;
    while Instant::now() < deadline && pressed.len() < 32 {
        let mut received_any = false;
        for (interface_index, keyboard) in keyboards.iter().enumerate() {
            let received = keyboard
                .read_timeout(&mut report, 30)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            let Some(_) = standard_keyboard_report(&report[..received]) else {
                continue;
            };
            received_any = true;
            let current = keyboard_report_usages(&report[..received]);
            interface_states[interface_index] = current;
            if reports.len() < 8 {
                reports.push(format!(
                    "interface {interface_index}: {:02x?}",
                    &report[..received]
                ));
            }
        }
        let current = interface_states
            .iter()
            .flat_map(|state| state.iter().copied())
            .collect::<BTreeSet<_>>();
        for usage in current.difference(&previous) {
            pressed.push(*usage);
            last_press = Some(Instant::now());
        }
        previous = current;
        if last_press.is_some_and(|at| at.elapsed() >= Duration::from_secs(10)) {
            break;
        }
        if !received_any {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    if pressed.is_empty() {
        return Ok(format!(
            "No standard key usage arrived during the 60-second batch capture. Collections: {collections}."
        ));
    }
    Ok(format!(
        "Captured ordered HID key presses: {}. Reports: {}. Only key usages were retained; no typed text was recorded. Collections: {collections}.",
        pressed
            .iter()
            .map(|usage| format!("0x{usage:02X}"))
            .collect::<Vec<_>>()
            .join(", "),
        reports.join("; ")
    ))
}

pub(crate) fn read_key_layers() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let _ = wake_receiver(&device)?;
    let model = active_model();
    let key_len = model.key_table_len;
    let perf = read_assembled(&device, PERFORMANCE_READ, model.perf_len, "performance")?;
    let mut output = vec![
        label,
        format!(
            "Model: {} ({}).",
            model.display_name,
            if model.verified {
                "hardware-verified"
            } else {
                "schema-derived, unverified"
            }
        ),
        format!("Performance raw {:02x?}", perf),
    ];
    // Layers 0..=2 are the documented tables. Higher indices are probed
    // read-only only to see whether another bank exists; never write them.
    for layer in 0..=7u8 {
        let request = crate::protocol::probe_receiver_key_layer_read_request(layer);
        let result = match read_receiver_payload_with_request(
            &device,
            request,
            KEY_READ,
            &[KEY_READ],
            Some(layer),
        ) {
            Ok(result) => result,
            Err(error) => {
                output.push(format!("Layer {layer}: read failed ({error})"));
                continue;
            }
        };
        let Some(total) = result.count else {
            output.push(format!("Layer {layer}: no reply."));
            continue;
        };
        let bytes = (0..total)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        if bytes.len() < key_len {
            output.push(format!(
                "Layer {layer}: received only {} bytes, expected at least {key_len}.",
                bytes.len()
            ));
            continue;
        }
        let populated = bytes[..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|value| **value != [0, 0, 0, 0])
            .count();
        let a_slots = bytes[..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, value)| **value == [0, 0, 0, 4])
            .map(|(index, _)| index.to_string())
            .collect::<Vec<_>>();
        let reserved_tail = if bytes.len() >= KEY_READ_REPLY_LEN {
            format!("{:02x?}", &bytes[key_len..KEY_READ_REPLY_LEN])
        } else {
            format!(
                "{:02x?} (truncated, {} bytes)",
                &bytes[key_len..],
                bytes.len() - key_len
            )
        };
        output.push(format!(
            "Layer {layer}: {}/{} packets, {} bytes; {populated} populated key records; HID A usage at slots [{}]; reserved tail {}; raw {:02x?}",
            result.packets.len(),
            total,
            bytes.len(),
            a_slots.join(", "),
            reserved_tail,
            &bytes[..key_len]
        ));
    }
    Ok(output.join("\n"))
}

pub(crate) fn write_macros_and_assign(
    drafts: &[crate::services::local_library::LocalMacro],
    selected_name: &str,
    layer: u8,
    key_slot: usize,
    mode: u8,
) -> Result<(), String> {
    if layer > 2 || !matches!(mode, 1 | 2 | 4) {
        return Err("Invalid layer, key slot, or macro playback mode.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        let _ = wake_receiver(device)?;
        let model = active_model();
        if key_slot >= model.key_records {
            return Err("Invalid layer, key slot, or macro playback mode.".into());
        }
        let key_len = model.key_table_len;
        let perf_len = model.perf_len;
        let mac_switch = model.perf_mac_switch;
        // Only Layer 0 assignments need the performance block (for the macSwitch
        // gate). Fn/Fn2 assignments leave Mac mode untouched and skip the perf
        // write; a single perf read still warms the channel before the macro read.
        let original_perf = if super::keyboard::layer_requires_windows_custom_mode(layer) {
            Some(read_assembled(
                device,
                PERFORMANCE_READ,
                perf_len,
                "performance",
            )?)
        } else {
            let _ = read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
            None
        };
        // The initial wake read already confirmed the receiver is awake; avoid a
        // second wake + performance warm-up read before the macro table read.
        let original_macros = read_complete_macro_table_awake(device)?;
        let original_keys = read_key_layer_table(device, layer)?;
        let mut macros = crate::protocol::decode_macro_table(&original_macros)?;
        for draft in drafts {
            let sequence = local_macro_to_sequence(draft)?;
            if let Some(existing) = macros.iter_mut().find(|item| item.name == sequence.name) {
                *existing = sequence;
            } else {
                macros.push(sequence);
            }
        }
        let macro_index = macros
            .iter()
            .position(|item| item.name == selected_name)
            .ok_or_else(|| format!("Macro '{selected_name}' is not in the local library."))?;
        let updated_macros = crate::protocol::encode_macro_table(&macros)?;
        let mut updated_keys = original_keys[..key_len].to_vec();
        let offset = key_slot * 4;
        let macro_index = u8::try_from(macro_index)
            .map_err(|_| "Receiver macro index exceeds the one-byte key record limit.")?;
        let assignment = crate::protocol::receiver_macro_key_record(macro_index, mode)?;
        updated_keys[offset..offset + 4].copy_from_slice(&assignment);
        let key_write = key_write_payload(&updated_keys)?;

        let mut macro_touched = false;
        let mut keys_touched = false;
        let mut perf_touched = false;
        let operation: Result<(), String> = (|| {
            macro_touched = true;
            write_macro_table(device, &updated_macros)?;
            settle_receiver_write();
            let macro_readback = read_complete_macro_table_awake(device)?;
            let mut expected_macros = vec![0u8; crate::protocol::RECEIVER_MACRO_TABLE_LEN];
            expected_macros[..updated_macros.len()].copy_from_slice(&updated_macros);
            if macro_readback != expected_macros {
                let first_difference = macro_readback
                    .iter()
                    .zip(expected_macros.iter())
                    .position(|(actual, expected)| actual != expected);
                let (offset, expected, actual) = first_difference
                    .map(|offset| {
                        (
                            offset,
                            expected_macros.get(offset).copied().unwrap_or(0),
                            macro_readback.get(offset).copied().unwrap_or(0),
                        )
                    })
                    .unwrap_or((usize::MAX, 0, 0));
                return Err(format!(
                    "Macro table readback differed at offset {offset}: expected 0x{expected:02X}, received 0x{actual:02X}."
                ));
            }

            keys_touched = true;
            write_key_layer(device, layer, &key_write)?;
            settle_receiver_write();
            let key_readback = read_key_layer_table(device, layer)?;
            if key_readback[..key_len] != updated_keys {
                let differing_record = key_readback[..key_len]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(updated_keys.as_chunks::<4>().0.iter())
                    .enumerate()
                    .find(|(_, (actual, expected))| actual != expected);
                return Err(differing_record
                .map(|(slot, (actual, expected))| {
                    format!(
                        "Macro key assignment readback differed at slot {slot}: expected {expected:02x?}, received {actual:02x?}."
                    )
                })
                .unwrap_or_else(|| "Macro key assignment did not match the key-layer readback.".into()));
            }

            // G75 Pro firmware ignores Layer 0 custom bindings/macros while
            // macSwitch != 0. Only a Default Layer assignment requires switching
            // out of Mac mode; Fn/Fn2 assignments preserve Mac mode.
            if super::keyboard::layer_requires_windows_custom_mode(layer)
                && let Some(original_perf) = &original_perf
                && original_perf[mac_switch] != 0
            {
                perf_touched = true;
                let mut updated_perf = original_perf.clone();
                updated_perf[mac_switch] = 0;
                write_receiver_packets(device, PERFORMANCE_WRITE, 0, &updated_perf)?;
                settle_receiver_write();
                let perf_readback =
                    read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
                if perf_readback != updated_perf {
                    return Err(
                        "Switching out of Mac mode to activate macros could not be verified."
                            .into(),
                    );
                }
            }
            Ok(())
        })();

        if let Err(operation_error) = operation {
            let mut rollback_errors = Vec::new();
            if perf_touched
                && let Some(original_perf) = &original_perf
                && let Err(error) = (|| -> Result<(), String> {
                    write_receiver_packets(device, PERFORMANCE_WRITE, 0, original_perf)?;
                    settle_receiver_write();
                    let readback =
                        read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
                    if readback == *original_perf {
                        Ok(())
                    } else {
                        Err("Performance block restore differed from the captured data.".into())
                    }
                })()
            {
                rollback_errors.push(format!("performance: {error}"));
            }
            if keys_touched {
                let backup = key_write_payload(&original_keys[..key_len])?;
                if let Err(error) = (|| -> Result<(), String> {
                    write_key_layer(device, layer, &backup)?;
                    settle_receiver_write();
                    let readback = read_key_layer_table(device, layer)?;
                    if readback[..key_len] == original_keys[..key_len] {
                        Ok(())
                    } else {
                        Err("Key-layer restore differed from the captured table.".into())
                    }
                })() {
                    rollback_errors.push(format!("key map: {error}"));
                }
            }
            if macro_touched
                && let Err(error) = (|| -> Result<(), String> {
                    write_macro_table(device, &original_macros)?;
                    settle_receiver_write();
                    let readback = read_complete_macro_table_awake(device)?;
                    if readback == original_macros {
                        Ok(())
                    } else {
                        Err("Macro restore differed from the captured table.".into())
                    }
                })()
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
    })
}

pub(super) fn local_macro_to_sequence(
    draft: &crate::services::local_library::LocalMacro,
) -> Result<crate::protocol::MacroSequence, String> {
    use crate::protocol::{MacroEvent, MacroEventKind, MacroSequence};
    let mut events: Vec<MacroEvent> = Vec::new();
    let mut pending_leading_delay: u32 = 0;
    for step in &draft.steps {
        match step {
            crate::services::local_library::MacroStep::Key(key) => {
                let usage = hid_usage(key)
                    .ok_or_else(|| format!("The macro key '{key}' has no HID usage mapping."))?;
                let press_delay = u32::from(draft.default_delay_ms)
                    .saturating_add(std::mem::take(&mut pending_leading_delay));
                events.push(MacroEvent {
                    kind: MacroEventKind::Key,
                    usage,
                    pressed: true,
                    delay_ms: press_delay,
                });
                events.push(MacroEvent {
                    kind: MacroEventKind::Key,
                    usage,
                    pressed: false,
                    delay_ms: 0,
                });
            }
            crate::services::local_library::MacroStep::Delay(delay) => {
                if let Some(previous) = events.last_mut() {
                    previous.delay_ms = previous.delay_ms.saturating_add(u32::from(*delay));
                } else {
                    pending_leading_delay = pending_leading_delay.saturating_add(u32::from(*delay));
                }
            }
        }
    }
    if pending_leading_delay > 0 && events.is_empty() {
        return Err("Macro must contain at least one key step, not delays alone.".into());
    }
    Ok(MacroSequence {
        name: draft.name.clone(),
        events,
    })
}

fn hid_usage(label: &str) -> Option<u8> {
    let upper = label.to_ascii_uppercase();
    if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        if byte.is_ascii_uppercase() {
            return Some(byte - b'A' + 4);
        }
        if byte.is_ascii_digit() {
            return Some(if byte == b'0' { 39 } else { byte - b'1' + 30 });
        }
    }
    match label {
        "-" => Some(45),
        "=" => Some(46),
        "[" => Some(47),
        "]" => Some(48),
        "\\" => Some(49),
        ";" => Some(51),
        "'" => Some(52),
        "`" => Some(53),
        "," => Some(54),
        "." => Some(55),
        "/" => Some(56),
        "Escape" => Some(41),
        "Tab" => Some(43),
        "Caps Lock" => Some(57),
        "Shift" => Some(0xe1),
        "Right Shift" => Some(0xe5),
        "Control" => Some(0xe0),
        "Right Control" => Some(0xe4),
        "Alt" => Some(0xe2),
        "Right Alt" => Some(0xe6),
        "Command" => Some(0xe3),
        "Right Command" => Some(0xe7),
        "Enter" => Some(40),
        "Space" => Some(44),
        "Backspace" => Some(42),
        "Delete" => Some(76),
        "Insert" => Some(73),
        "Home" => Some(74),
        "Page Up" => Some(75),
        "End" => Some(77),
        "Page Down" => Some(78),
        "Arrow Right" => Some(79),
        "Arrow Left" => Some(80),
        "Arrow Down" => Some(81),
        "Arrow Up" => Some(82),
        _ if label.starts_with('F') => label[1..]
            .parse::<u8>()
            .ok()
            .filter(|number| (1..=12).contains(number))
            .map(|number| 57 + number),
        _ => None,
    }
}

/// Temporarily bind a B-tap macro to the existing A key, observe only A/B
/// receiver key usages for 60 seconds, then restore both captured tables.
pub(crate) fn test_macro_playback() -> Result<String, String> {
    let (label, macro_backup, key_backup, perf_backup, a_slot) = {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(60))?;
        let model = active_model();
        let perf_len = model.perf_len;
        let key_len = model.key_table_len;
        let perf_backup = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        let macro_backup = read_complete_macro_table_awake(&device)?;
        let key_backup = read_key_layer_table(&device, 0)?;
        let a_slots = key_backup[..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, record)| **record == [0, 0, 0, 4])
            .map(|(slot, _)| slot)
            .collect::<Vec<_>>();
        if a_slots.len() != 1 {
            return Err(format!(
                "Refusing the assignment test: expected one unmodified A key slot, found {}.",
                a_slots.len()
            ));
        }
        (label, macro_backup, key_backup, perf_backup, a_slots[0])
    };

    let probe = crate::services::local_library::LocalMacro {
        name: "MBProbe".into(),
        default_delay_ms: 50,
        steps: vec![crate::services::local_library::MacroStep::Key("B".into())],
    };
    let setup_result = write_macros_and_assign(&[probe], "MBProbe", 0, a_slot, 1);
    if let Err(error) = setup_result {
        let restore_result =
            restore_receiver_macro_key_and_perf(&macro_backup, &key_backup, 0, &perf_backup);
        return match restore_result {
            Ok(()) => Ok(format!(
                "{label}\nPlayback setup failed ({error}); original macro, key, and performance tables were restored and verified."
            )),
            Err(restore_error) => Err(format!(
                "CRITICAL: playback setup failed ({error}); restoration could not be verified ({restore_error})."
            )),
        };
    }

    let input_result = capture_macro_key_output();
    let restore_result =
        restore_receiver_macro_key_and_perf(&macro_backup, &key_backup, 0, &perf_backup);
    match (input_result, restore_result) {
        (Ok((usages, nonempty_reports)), Ok(())) => Ok(format!(
            "{label}\nMacro table, macro key record, and Windows-layer mode read back. After the single-key prompt, captured {} non-empty report(s), HID key-down usages: {usages:02x?}. Compare this sequence with the physical key press to confirm playback. Original macro, key, and performance tables were restored and verified.",
            nonempty_reports
        )),
        (Err(test_error), Ok(())) => Ok(format!(
            "{label}\nPlayback capture failed ({test_error}); original macro, key, and performance tables were restored and verified."
        )),
        (test_result, Err(restore_error)) => Err(format!(
            "CRITICAL: macro/key/performance restoration could not be verified ({restore_error}); playback result: {}",
            test_result
                .err()
                .unwrap_or_else(|| "input capture completed".into())
        )),
    }
}

/// Temporarily remap the protocol slot carrying HID A to HID B, observe the
/// physical A response, optionally test a keyboard power-cycle, then restore.
///
/// Reference MchoseHub writes the key layer without changing the performance
/// block and leaves `macSwitch` untouched. This test follows that behavior:
/// performance is only read for context and verified byte-for-byte at the end.
fn restore_receiver_layers_and_perf(
    layers_backup: &[Vec<u8>],
    perf_backup: &[u8],
) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    let model = active_model();
    let key_len = model.key_table_len;
    let perf_len = model.perf_len;
    for (layer, backup) in layers_backup.iter().enumerate() {
        let payload = key_write_payload(&backup[..key_len])?;
        write_key_layer(&device, layer as u8, &payload)?;
        std::thread::sleep(Duration::from_millis(300));
    }
    for (layer, backup) in layers_backup.iter().enumerate() {
        let readback = read_key_layer_table(&device, layer as u8)?;
        if readback[..key_len] != backup[..key_len] {
            return Err(format!(
                "Restored key layer {layer} differs from its captured data."
            ));
        }
    }
    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, perf_backup)?;
    std::thread::sleep(Duration::from_millis(300));
    let perf_readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
    if perf_readback != perf_backup {
        return Err("Restored performance block differs from its captured data.".into());
    }
    Ok(())
}

/// Guarded diagnostic: probe the model signature (read-only), then write a
/// temporary A->B remap into all three key layers plus a same-value
/// performance rewrite (M HUB restore order), capture the physical A usage,
/// and restore every touched block with readback verification.
pub(crate) fn test_receiver_key_sync() -> Result<String, String> {
    let signature = read_receiver_signature()
        .unwrap_or_else(|error| format!("Signature probe failed: {error}"));

    let (label, perf_backup, layers_backup, a_slot) = {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(60))?;
        let model = active_model();
        let key_len = model.key_table_len;
        let perf_len = model.perf_len;
        let perf_backup = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        let mut layers = Vec::with_capacity(3);
        for layer in 0..3u8 {
            layers.push(read_key_layer_table(&device, layer)?);
        }
        let a_slots = layers[0][..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, record)| **record == [0, 0, 0, 4])
            .map(|(slot, _)| slot)
            .collect::<Vec<_>>();
        if a_slots.len() != 1 {
            return Err(format!(
                "Refusing the sync test: expected one default-layer HID A entry, found {}.",
                a_slots.len()
            ));
        }
        (label, perf_backup, layers, a_slots[0])
    };
    let model = active_model();
    let key_len = model.key_table_len;
    let perf_len = model.perf_len;
    let mac_switch = model.perf_mac_switch;

    let mut updated = layers_backup.clone();
    for layer in updated.iter_mut() {
        layer[a_slot * 4..a_slot * 4 + 4].copy_from_slice(&[0, 0, 0, 5]);
    }
    // Layer 2 is empty on a stock G75 Pro. Fill it with the remapped base layer
    // so it stays fully usable if the firmware really types from layer 2.
    updated[2] = updated[0].clone();

    let setup_result: Result<(), String> = (|| {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, _) = crate::device::open_receiver()?;
        for layer in 0..3u8 {
            let payload = key_write_payload(&updated[layer as usize][..key_len])?;
            write_key_layer(&device, layer, &payload)?;
            std::thread::sleep(Duration::from_millis(300));
        }
        // M HUB restore order writes key layers first and the performance
        // block last; rewrite the identical captured block as a possible
        // apply trigger.
        write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &perf_backup)?;
        std::thread::sleep(Duration::from_millis(300));
        for layer in 0..3u8 {
            let readback = read_key_layer_table(&device, layer)?;
            if readback[..key_len] != updated[layer as usize][..key_len] {
                return Err(format!("Temporary key layer {layer} readback differed."));
            }
        }
        let perf_readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        if perf_readback != perf_backup {
            return Err("Performance block readback differed after same-value rewrite.".into());
        }
        Ok(())
    })();
    if let Err(error) = setup_result {
        let restore = restore_receiver_layers_and_perf(&layers_backup, &perf_backup);
        return match restore {
            Ok(()) => Ok(format!(
                "{signature}\n{label}\nSync-test setup failed ({error}); original key layers and performance block restored and verified."
            )),
            Err(restore_error) => Err(format!(
                "CRITICAL: sync-test setup failed ({error}); restore failed ({restore_error})."
            )),
        };
    }

    let input_result = (|| {
        let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
        for keyboard in &keyboards {
            let mut report = [0u8; 64];
            while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
        }
        capture_slot_stage(
            &keyboards,
            &format!(
                "Sync test ready: press physical A once (if the keyboard is asleep, press Space to wake it first, then press A). Capture stays open for 8 seconds after the first key. A->B is temporarily written to all three key layers and the performance block was rewritten.\n\
                 Expected standard keyboard report: B usage 0x05 (8-byte dongle report or 9-byte Bluetooth report prefixed by report ID 0x01). Vendor 20-byte reports are logged and ignored.\n\
                 Collections: {collections}"
            ),
        )
    })();

    let restore_result = restore_receiver_layers_and_perf(&layers_backup, &perf_backup);
    match (input_result, restore_result) {
        (Ok(stage), Ok(())) => Ok(format!(
            "{signature}\n{label}\nTemporarily remapped raw slot {a_slot} A->B in layers 0, 1, and 2 (layer 2 filled from layer 0) and rewrote the identical performance block (macSwitch {}).\nCapture after writes: {}\nOriginal key layers and performance block restored and verified.",
            perf_backup[mac_switch],
            stage.describe()
        )),
        (Err(error), Ok(())) => Ok(format!(
            "{signature}\n{label}\nSync-test capture failed ({error}); original key layers and performance block restored and verified."
        )),
        (_, Err(error)) => Err(format!(
            "CRITICAL: sync-test restore could not be verified ({error})."
        )),
    }
}

pub(crate) fn test_receiver_key_slot() -> Result<String, String> {
    let (label, layer, key_backup, perf_backup, a_slot) = {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(60))?;
        let model = active_model();
        let perf_len = model.perf_len;
        let key_len = model.key_table_len;
        let perf_backup = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
        let layer = 0;
        let key_backup = read_key_layer_table(&device, layer)?;
        let a_slots = key_backup[..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, record)| **record == [0, 0, 0, 4])
            .map(|(slot, _)| slot)
            .collect::<Vec<_>>();
        if a_slots.len() != 1 {
            return Err(format!(
                "Refusing the slot check: expected one default-layer HID A entry, found {}.",
                a_slots.len()
            ));
        }
        (label, layer, key_backup, perf_backup, a_slots[0])
    };
    let model = active_model();
    let key_len = model.key_table_len;
    let perf_len = model.perf_len;
    let mac_switch = model.perf_mac_switch;

    let mut updated_keys = key_backup[..key_len].to_vec();
    updated_keys[a_slot * 4..a_slot * 4 + 4].copy_from_slice(&[0, 0, 0, 5]);
    let setup_result: Result<Option<Vec<u8>>, String> = (|| {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        {
            let (_api, device, _) = crate::device::open_receiver()?;
            let payload = key_write_payload(&updated_keys)?;
            write_key_layer(&device, layer, &payload)?;
            // Match production: Layer 0 custom bindings only execute while
            // `macSwitch` is 0 (Windows/Custom mode).
            if perf_backup[mac_switch] != 0 {
                let mut updated_perf = perf_backup.clone();
                updated_perf[mac_switch] = 0;
                write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &updated_perf)?;
                settle_receiver_write();
                let perf_readback =
                    read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
                if perf_readback != updated_perf {
                    return Err("Temporary Windows/Custom mode readback differed.".into());
                }
            } else {
                settle_receiver_write();
            }
            let readback = read_key_layer_table(&device, layer)?;
            if readback[..key_len] != updated_keys {
                return Err("Temporary A-to-B key-layer readback differed.".into());
            }
        }
        // Reopen the receiver and read the layer again. A fresh handle rules
        // out the firmware's shared reply buffer echoing our own write, so a
        // mismatch here means the remap never reached persistent storage.
        let (_api, device, _) = crate::device::open_receiver()?;
        let fresh = read_key_layer_table(&device, layer)?;
        if fresh[..key_len] != updated_keys {
            return Ok(Some(fresh));
        }
        Ok(None)
    })();
    let fresh_mismatch = match setup_result {
        Ok(fresh) => fresh,
        Err(error) => {
            let restore = restore_receiver_key(&key_backup, layer)
                .and_then(|()| restore_receiver_performance(&perf_backup));
            return match restore {
                Ok(()) => Ok(format!(
                    "{label}\nSlot-check setup failed ({error}); original key layer and performance block restored and verified."
                )),
                Err(restore_error) => Err(format!(
                    "CRITICAL: slot-check setup failed ({error}); restore failed ({restore_error})."
                )),
            };
        }
    };

    let input_result: Result<(SlotStage, Option<SlotStage>), String> = (|| {
        let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
        // Flush any reports queued before the temporary remap took effect.
        for keyboard in &keyboards {
            let mut report = [0u8; 64];
            while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
        }
        let stage1 = capture_slot_stage(
            &keyboards,
            &format!(
                "Stage 1 ready: press physical A once (if the keyboard is asleep, press Space to wake it first, then press A). Capture stays open for 8 seconds after the first key. Raw slot {a_slot} temporarily maps A to B, and performance macSwitch was forced to 0 (Windows/Custom mode).\n\
                 Expected standard keyboard report: B usage 0x05 (8-byte dongle report or 9-byte Bluetooth report prefixed by report ID 0x01). Vendor 20-byte reports are logged and ignored.\n\
                 If the captured usage is still 0x04 (A), the test will next ask for a keyboard power-cycle.\n\
                 Collections: {collections}"
            ),
        )?;
        let remap_active_immediately = stage1.usages.contains(&0x05);
        let stage2 = if remap_active_immediately {
            None
        } else {
            Some(capture_slot_stage(
                &keyboards,
                &format!(
                    "Stage 2 ready: turn the keyboard off and on (or switch away from 2.4G and back), wait 5 seconds, then press physical A once. Capture stays open for 8 seconds after the first key.\n\
                     Expected standard keyboard report: B usage 0x05 (not A 0x04).\n\
                     Collections: {collections}"
                ),
            )?)
        };
        Ok((stage1, stage2))
    })();
    let restore_result = restore_receiver_key(&key_backup, layer)
        .and_then(|()| restore_receiver_performance(&perf_backup));
    let fresh_summary = match &fresh_mismatch {
        None => "Fresh receiver handle readback matched the temporary remap.".to_string(),
        Some(fresh) => format!(
            "Fresh receiver handle readback DID NOT match the temporary remap (slot {a_slot} record is {:02x?}; shared reply buffer likely echoed the write).",
            &fresh[a_slot * 4..a_slot * 4 + 4]
        ),
    };
    match (input_result, restore_result) {
        (Ok((stage1, stage2)), Ok(())) => {
            let mut output = vec![
                label,
                format!(
                    "Temporarily remapped default-layer raw slot {a_slot} from A to B and switched macSwitch {} -> 0 (Windows/Custom mode).",
                    perf_backup[mac_switch]
                ),
                fresh_summary,
                format!("Stage 1 after write: {}", stage1.describe()),
            ];
            if let Some(stage2) = stage2 {
                output.push(format!("Stage 2 after power-cycle: {}", stage2.describe()));
            } else {
                output.push(
                    "Stage 2 skipped: Stage 1 already showed B without a power-cycle.".into(),
                );
            }
            output.push(
                "Original key layer and performance block (including macSwitch) restored and verified."
                    .into(),
            );
            Ok(output.join("\n"))
        }
        (Err(error), Ok(())) => Ok(format!(
            "{label}\nSlot input capture failed ({error}); original key layer and performance block restored and verified."
        )),
        (_, Err(error)) => Err(format!(
            "CRITICAL: original key-layer or performance restoration could not be verified ({error})."
        )),
    }
}

fn restore_receiver_performance(perf_backup: &[u8]) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, perf_backup)?;
    settle_receiver_write();
    let readback = read_assembled(
        &device,
        PERFORMANCE_READ,
        active_model().perf_len,
        "performance",
    )?;
    if readback != perf_backup {
        return Err("Restored performance block differs from its captured data.".into());
    }
    Ok(())
}

#[derive(Default)]
struct SlotStage {
    usages: BTreeSet<u8>,
    events: Vec<String>,
    standard_reports: Vec<String>,
    vendor_count: usize,
    vendor_examples: Vec<String>,
}

impl SlotStage {
    fn describe(&self) -> String {
        let usages = if self.usages.is_empty() {
            "none".to_string()
        } else {
            self.usages
                .iter()
                .map(|usage| format!("0x{usage:02X}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "HID usages [{usages}], key-down order [{}]; standard keyboard reports [{}]; ignored vendor/non-standard reports {} ({})",
            self.events.join(", "),
            self.standard_reports.join("; "),
            self.vendor_count,
            if self.vendor_examples.is_empty() {
                "none".to_string()
            } else {
                self.vendor_examples.join("; ")
            }
        )
    }
}

fn capture_slot_stage(
    keyboards: &[hidapi::HidDevice],
    marker_text: &str,
) -> Result<SlotStage, String> {
    let marker_path = std::env::temp_dir().join("mchose-receiver-slot-test-ready.txt");
    std::fs::write(&marker_path, marker_text)
        .map_err(|error| format!("Could not create slot-test marker: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(120);
    // Keep capturing for a few seconds after the first key so a wake-up tap does
    // not end the stage before the key under test.
    let mut finish_after: Option<Instant> = None;
    let mut pressed = vec![BTreeSet::new(); keyboards.len()];
    let mut stage = SlotStage::default();
    let mut report = [0u8; 64];
    while Instant::now() < deadline {
        if finish_after.is_some_and(|at: Instant| at.elapsed() >= Duration::from_secs(8)) {
            break;
        }
        for (interface_index, keyboard) in keyboards.iter().enumerate() {
            let received = keyboard
                .read_timeout(&mut report, 50)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            if received == 0 {
                continue;
            }
            if standard_keyboard_report(&report[..received]).is_some() {
                let usages = keyboard_report_usages(&report[..received]);
                if !usages.is_empty() {
                    finish_after.get_or_insert_with(Instant::now);
                }
                for usage in usages.difference(&pressed[interface_index]) {
                    stage.events.push(format!("0x{usage:02X}"));
                }
                pressed[interface_index] = usages.clone();
                stage.usages.extend(usages);
                if (finish_after.is_some() || !stage.usages.is_empty())
                    && stage.standard_reports.len() < 60
                {
                    stage
                        .standard_reports
                        .push(format!("{:02x?}", &report[..received]));
                }
            } else {
                stage.vendor_count += 1;
                if stage.vendor_examples.len() < 4
                    && report[..received].iter().any(|byte| *byte != 0)
                {
                    stage.vendor_examples.push(format!(
                        "len {received}: {:02x?}",
                        &report[..received.min(24)]
                    ));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&marker_path);
    Ok(stage)
}

fn restore_receiver_key(key_backup: &[u8], layer: u8) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    let key_len = active_model().key_table_len;
    let payload = key_write_payload(&key_backup[..key_len])?;
    write_key_layer(&device, layer, &payload)?;
    std::thread::sleep(Duration::from_millis(250));
    let key_readback = read_key_layer_table(&device, layer)?;
    if key_readback[..key_len] != key_backup[..key_len] {
        return Err("Restored key layer differs from its captured data.".into());
    }
    Ok(())
}

fn capture_macro_key_output() -> Result<(Vec<u8>, usize), String> {
    use std::time::Instant;
    let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
    let mut report = [0u8; 64];
    let mut interface_states = vec![BTreeSet::new(); keyboards.len()];
    let mut previous = BTreeSet::new();
    for keyboard in &keyboards {
        while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
    }
    let marker_path = std::env::temp_dir().join("mchose-receiver-macro-playback-ready.txt");
    std::fs::write(
        &marker_path,
        format!(
            "Ready: if the keyboard is asleep, press Space once to wake it (wait 1–2 seconds), then press physical A once; macro output should be B. Capture stays open 8 seconds after the first key. Waiting up to 120s. {collections}"
        ),
    )
    .map_err(|error| format!("Could not create playback-ready marker: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut first_key_at = None;
    let mut usages = Vec::new();
    let mut nonempty_reports = 0usize;
    while Instant::now() < deadline {
        if first_key_at.is_some_and(|at: Instant| at.elapsed() >= Duration::from_secs(8)) {
            break;
        }
        for (interface_index, keyboard) in keyboards.iter().enumerate() {
            let received = keyboard
                .read_timeout(&mut report, 50)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            let Some(data) = standard_keyboard_report(&report[..received]) else {
                continue;
            };
            if data.iter().any(|byte| *byte != 0) {
                nonempty_reports += 1;
            }
            interface_states[interface_index] = keyboard_report_usages(&report[..received]);
        }
        let current = interface_states
            .iter()
            .flat_map(|state| state.iter().copied())
            .collect::<BTreeSet<_>>();
        for usage in current.difference(&previous) {
            first_key_at.get_or_insert_with(Instant::now);
            usages.push(*usage);
        }
        previous = current;
    }
    let _ = std::fs::remove_file(&marker_path);
    Ok((usages, nonempty_reports))
}

fn restore_receiver_macro_key_and_perf(
    macro_backup: &[u8],
    key_backup: &[u8],
    layer: u8,
    perf_backup: &[u8],
) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    let model = active_model();
    let key_len = model.key_table_len;
    let perf_len = model.perf_len;
    write_macro_table(&device, macro_backup)?;
    settle_receiver_write();
    let _ = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
    let macro_readback = read_complete_macro_table_awake(&device)?;
    if macro_readback != macro_backup {
        return Err("Restored macro table differs from its captured data.".into());
    }
    let payload = key_write_payload(&key_backup[..key_len])?;
    write_key_layer(&device, layer, &payload)?;
    settle_receiver_write();
    let key_readback = read_key_layer_table(&device, layer)?;
    if key_readback[..key_len] != key_backup[..key_len] {
        return Err("Restored key table differs from its captured data.".into());
    }
    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, perf_backup)?;
    settle_receiver_write();
    let perf_readback = read_assembled(&device, PERFORMANCE_READ, perf_len, "performance")?;
    if perf_readback != perf_backup {
        return Err("Restored performance block differs from its captured data.".into());
    }
    Ok(())
}

pub(crate) fn read_state_summary() -> Result<String, String> {
    {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, _) = crate::device::open_receiver()?;
        wait_for_awake_receiver(&device, Duration::from_secs(90))?;
    }
    let snapshot = read_control_state()?;
    let model = active_model();
    let key_len = model.key_table_len;
    let led_count = model.led_count;
    let nonzero_leds = snapshot
        .led_colors
        .iter()
        .filter(|color| **color != 0)
        .count();
    let first_leds = snapshot
        .led_colors
        .iter()
        .enumerate()
        .filter(|(_, color)| **color != 0)
        .take(8)
        .map(|(index, color)| format!("{index}=#{color:06X}"))
        .collect::<Vec<_>>();
    let colors = snapshot
        .colors
        .iter()
        .map(|(mode, rgb)| format!("{mode}=#{rgb:06X}"))
        .collect::<Vec<_>>();
    Ok(format!(
        "Read-only full control-state probe (battery, performance, lighting colors, all 3 key layers, per-key RGB, macros).\n\
         Model: {} ({})\n\
         Transport: {}\n\
         Battery: raw {} status 0x{:02X}\n\
         Effect: {} ({}) brightness {} speed {} multicolor {}\n\
         Polling: {} · latency: {} · Mac mode: {} · Win lock: {:?} · sleep raw {}\n\
         Lighting colors: {}\n\
         Per-key RGB: {nonzero_leds}/{led_count} LEDs non-zero; first non-zero: {}\n\
         Key layers: {} records populated (layer 0: {}, layer 1: {}, layer 2: {})\n\
         Device macro names: {:?}",
        model.display_name,
        if model.verified {
            "hardware-verified"
        } else {
            "schema-derived, unverified"
        },
        if snapshot.is_bluetooth {
            "Bluetooth"
        } else {
            "2.4 GHz"
        },
        snapshot.battery_raw,
        snapshot.battery_status_raw,
        snapshot.effect_name,
        snapshot.effect_mode,
        snapshot.brightness,
        snapshot.lighting_speed,
        snapshot.lighting_multicolor,
        snapshot.polling_rate,
        snapshot.latency,
        snapshot.mac_mode,
        snapshot.win_key_locked,
        snapshot.sleep_raw,
        colors.join(", "),
        first_leds.join(", "),
        snapshot
            .raw_layers
            .iter()
            .map(|layer| layer[..key_len]
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|record| **record != [0, 0, 0, 0])
                .count())
            .sum::<usize>(),
        snapshot.raw_layers[0][..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|record| **record != [0, 0, 0, 0])
            .count(),
        snapshot.raw_layers[1][..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|record| **record != [0, 0, 0, 0])
            .count(),
        snapshot.raw_layers[2][..key_len]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|record| **record != [0, 0, 0, 0])
            .count(),
        snapshot.device_macro_names,
    ))
}

pub(super) fn read_core_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        let battery = wake_receiver_with_signature(device, true)?;
        let model = active_model();
        let perf = read_assembled(device, PERFORMANCE_READ, model.perf_len, "performance")?;
        let colors_raw =
            read_assembled(device, LIGHT_COLOR_READ, model.light_len, "lighting color")?;
        let is_bluetooth = is_bluetooth_device(device);
        build_core_snapshot(true, is_bluetooth, battery, perf, colors_raw)
    })
}

pub(super) fn read_secondary_state() -> Result<SecondarySnapshot, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        // Stage 1 already woke the receiver and resolved its signature. Each
        // read retries with a wake if the keyboard went back to sleep.
        let model = active_model();
        let mut layers = Vec::with_capacity(3);
        for layer in 0..3 {
            layers.push(read_key_layer_table(device, layer)?);
        }
        let rgb = read_assembled(device, DIY_RGB_READ, model.rgb_len, "per-key RGB")?;
        let device_macro_names = read_complete_macro_table_awake(device)
            .ok()
            .and_then(|raw| crate::protocol::decode_macro_table(&raw).ok())
            .map(|macros| macros.into_iter().map(|m| m.name).collect())
            .unwrap_or_default();
        Ok(SecondarySnapshot {
            raw_layers: layers,
            raw_rgb: rgb,
            device_macro_names,
        })
    })
}

pub(super) fn read_control_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        let battery = wake_receiver_with_signature(device, true)?;
        let model = active_model();
        let perf = read_assembled(device, PERFORMANCE_READ, model.perf_len, "performance")?;
        let colors_raw =
            read_assembled(device, LIGHT_COLOR_READ, model.light_len, "lighting color")?;
        let mut layers = Vec::with_capacity(3);
        for layer in 0..3 {
            layers.push(read_key_layer_table(device, layer)?);
        }
        let rgb = read_assembled(device, DIY_RGB_READ, model.rgb_len, "per-key RGB")?;
        // Device is already awake and performance has already been read; skip the
        // redundant wake/signature/perf warm-up here.
        let device_macro_names = read_complete_macro_table_awake(device)
            .ok()
            .and_then(|raw| crate::protocol::decode_macro_table(&raw).ok())
            .map(|macros| macros.into_iter().map(|m| m.name).collect())
            .unwrap_or_default();
        let is_bluetooth = is_bluetooth_device(device);
        build_snapshot(
            true,
            is_bluetooth,
            battery,
            perf,
            colors_raw,
            layers,
            rgb,
            device_macro_names,
        )
    })
}

pub(super) fn modify_performance(
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        modify_receiver_verified(
            device,
            PERFORMANCE_READ,
            active_model().perf_len,
            PERFORMANCE_WRITE,
            validate_performance_block,
            mutate,
            "performance",
        )
    })
}

pub(super) fn set_effect_color(mode: u8, rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        // Wake resolves the model signature, so read the active model afterwards.
        let model = active_model();
        let offset = model
            .color_offset(mode)
            .ok_or_else(|| format!("Effect {mode} has no single-color slot."))?;
        let light_len = model.light_len;
        let perf_len = model.perf_len;
        let original_light = read_assembled(device, LIGHT_COLOR_READ, light_len, "lighting color")?;
        let light_changed = original_light[offset..offset + 3] != rgb;
        let verified_light = modify_receiver_verified_from(
            device,
            LIGHT_COLOR_READ,
            light_len,
            LIGHT_COLOR_WRITE,
            &original_light,
            |_| Ok(()),
            |block| {
                block[offset..offset + 3].copy_from_slice(&rgb);
                Ok(())
            },
            "lighting color",
        )?;
        // Effects ignore their custom color while multiColor == 7 is enabled.
        let mut verified_perf = None;
        if let Some(perf_slot) = model.light_slot(mode) {
            match modify_receiver_verified(
                device,
                PERFORMANCE_READ,
                perf_len,
                PERFORMANCE_WRITE,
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
                "single-color mode",
            ) {
                Ok(perf) => verified_perf = Some(perf),
                Err(error) => {
                    if !light_changed {
                        return Err(error);
                    }
                    return match modify_receiver_verified(
                        device,
                        LIGHT_COLOR_READ,
                        light_len,
                        LIGHT_COLOR_WRITE,
                        |_| Ok(()),
                        |block| {
                            *block = original_light;
                            Ok(())
                        },
                        "lighting color rollback",
                    ) {
                        Ok(_) => Err(format!(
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

pub(super) fn set_key_mapping(
    layer: u8,
    index: usize,
    code: [u8; 4],
) -> Result<SnapshotPatch, String> {
    if layer > 2 {
        return Err("Key layer or key index is out of range.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        // Wake resolves the model signature, so read the active model afterwards.
        let model = active_model();
        let key_records = model.key_records;
        let key_len = model.key_table_len;
        if index >= key_records {
            return Err("Key layer or key index is out of range.".into());
        }
        let original = read_key_layer_table(device, layer)?;
        let mut updated = original[..key_len].to_vec();
        updated[index * 4..index * 4 + 4].copy_from_slice(&code);
        let key_changed = original[..key_len] != updated[..key_len];
        write_verified_key_layer_full(
            device,
            layer,
            &original,
            &updated,
            &format!("Key slot {index}"),
        )?;
        let mut verified_perf = None;
        if super::keyboard::layer_requires_windows_custom_mode(layer) && key_changed {
            match ensure_windows_custom_mode(device) {
                Ok(perf) => verified_perf = Some(perf),
                Err(error) => {
                    if !key_changed {
                        return Err(error);
                    }
                    return match write_and_verify_layer_restore(device, layer, &original) {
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
            layer: Some((layer, updated)),
            ..SnapshotPatch::default()
        })
    })
}

pub(super) fn set_per_key_color(index: usize, rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        // Wake resolves the model signature, so read the active model afterwards.
        let model = active_model();
        let led_count = model.led_count;
        let perf_len = model.perf_len;
        let rgb_len = model.rgb_len;
        let light_type = model.perf_light_type;
        let light_mode = model.perf_light_mode;
        let custom_mode = model.custom_light_mode;
        if index >= led_count {
            return Err(format!(
                "LED index must be from 0 through {}.",
                led_count - 1
            ));
        }

        // Capture original performance block for potential rollback
        let original_perf = read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
        validate_performance_block(&original_perf)?;

        let mut perf_touched = false;

        let operation: Result<(Vec<u8>, Vec<u8>), String> = (|| {
            // Enable custom lighting mode only when needed (avoids a redundant
            // perf write, 1.2s write gap, and readback while already in Custom).
            let verified_perf =
                if original_perf[light_type] != 1 || original_perf[light_mode] != custom_mode {
                    perf_touched = true;
                    modify_receiver_verified_from(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        PERFORMANCE_WRITE,
                        &original_perf,
                        validate_performance_block,
                        |block| {
                            block[light_type] = 1;
                            block[light_mode] = custom_mode;
                            Ok(())
                        },
                        "custom lighting mode",
                    )?
                } else {
                    original_perf.clone()
                };

            // Write per-key RGB
            let verified_rgb = modify_receiver_verified(
                device,
                DIY_RGB_READ,
                rgb_len,
                DIY_RGB_WRITE,
                |_| Ok(()),
                |block| {
                    for (channel, value) in rgb.into_iter().enumerate() {
                        block[channel * led_count + index] = value;
                    }
                    Ok(())
                },
                "per-key RGB",
            )?;
            Ok((verified_perf, verified_rgb))
        })();

        match operation {
            Ok((verified_perf, verified_rgb)) => Ok(SnapshotPatch {
                performance: Some(verified_perf),
                rgb: Some(verified_rgb),
                ..SnapshotPatch::default()
            }),
            Err(operation_error) => {
                let mut rollback_errors = Vec::new();
                if perf_touched
                    && let Err(error) = modify_receiver_verified(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        PERFORMANCE_WRITE,
                        validate_performance_block,
                        |block| {
                            *block = original_perf;
                            Ok(())
                        },
                        "performance rollback",
                    )
                {
                    rollback_errors.push(format!("performance: {error}"));
                }
                if rollback_errors.is_empty() {
                    return Err(format!(
                        "Per-key RGB failed ({operation_error}); original performance block restored and verified."
                    ));
                }
                Err(format!(
                    "Per-key RGB failed ({operation_error}); restore needs attention: {}.",
                    rollback_errors.join("; ")
                ))
            }
        }
    })
}

pub(super) fn set_all_per_key_colors(rgb: [u8; 3]) -> Result<SnapshotPatch, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        // Wake resolves the model signature, so read the active model afterwards.
        let model = active_model();
        let led_count = model.led_count;
        let perf_len = model.perf_len;
        let rgb_len = model.rgb_len;
        let light_type = model.perf_light_type;
        let light_mode = model.perf_light_mode;
        let custom_mode = model.custom_light_mode;

        // Capture original performance block for potential rollback
        let original_perf = read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
        validate_performance_block(&original_perf)?;

        let mut perf_touched = false;

        let operation: Result<(Vec<u8>, Vec<u8>), String> = (|| {
            // Enable custom lighting mode only when needed.
            let verified_perf =
                if original_perf[light_type] != 1 || original_perf[light_mode] != custom_mode {
                    perf_touched = true;
                    modify_receiver_verified_from(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        PERFORMANCE_WRITE,
                        &original_perf,
                        validate_performance_block,
                        |block| {
                            block[light_type] = 1;
                            block[light_mode] = custom_mode;
                            Ok(())
                        },
                        "custom lighting mode",
                    )?
                } else {
                    original_perf.clone()
                };

            // Write all per-key RGB
            let verified_rgb = modify_receiver_verified(
                device,
                DIY_RGB_READ,
                rgb_len,
                DIY_RGB_WRITE,
                |_| Ok(()),
                |block| {
                    for (channel, value) in rgb.into_iter().enumerate() {
                        block[channel * led_count..(channel + 1) * led_count].fill(value);
                    }
                    Ok(())
                },
                "all per-key RGB",
            )?;
            Ok((verified_perf, verified_rgb))
        })();

        match operation {
            Ok((verified_perf, verified_rgb)) => Ok(SnapshotPatch {
                performance: Some(verified_perf),
                rgb: Some(verified_rgb),
                ..SnapshotPatch::default()
            }),
            Err(operation_error) => {
                let mut rollback_errors = Vec::new();
                if perf_touched
                    && let Err(error) = modify_receiver_verified(
                        device,
                        PERFORMANCE_READ,
                        perf_len,
                        PERFORMANCE_WRITE,
                        validate_performance_block,
                        |block| {
                            *block = original_perf;
                            Ok(())
                        },
                        "performance rollback",
                    )
                {
                    rollback_errors.push(format!("performance: {error}"));
                }
                if rollback_errors.is_empty() {
                    return Err(format!(
                        "All per-key RGB failed ({operation_error}); original performance block restored and verified."
                    ));
                }
                Err(format!(
                    "All per-key RGB failed ({operation_error}); restore needs attention: {}.",
                    rollback_errors.join("; ")
                ))
            }
        }
    })
}

pub(super) fn restore_layer_defaults(
    layer: u8,
    entries: &[(usize, [u8; 4])],
) -> Result<(), String> {
    if layer > 2 {
        return Err("Key layer must be 0, 1, or 2.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        // Wake resolves the model signature, so read the active model afterwards.
        let model = active_model();
        let key_records = model.key_records;
        let key_len = model.key_table_len;
        let original = read_key_layer_table(device, layer)?;
        let mut updated = vec![0u8; key_len];
        for (slot, code) in entries {
            if *slot < key_records {
                updated[*slot * 4..*slot * 4 + 4].copy_from_slice(code);
            }
        }
        if updated == original[..key_len] {
            return Ok(());
        }
        let payload = key_write_payload(&updated)?;
        write_key_layer(device, layer, &payload)?;
        settle_receiver_write();
        let readback = read_key_layer_table(device, layer)?;
        if readback[..key_len] == updated {
            return Ok(());
        }
        // Verify the rollback
        let restore_payload = key_write_payload(&original[..key_len])?;
        let restore_write = write_key_layer(device, layer, &restore_payload);
        if restore_write.is_ok() {
            settle_receiver_write();
        }
        let restore_readback = restore_write.and_then(|()| read_key_layer_table(device, layer));
        match restore_readback {
            Ok(readback) if readback[..key_len] == original[..key_len] => Err(format!(
                "Restoring key layer {layer} defaults failed readback; previous layer restored and verified."
            )),
            Ok(_) => Err(format!(
                "Restoring key layer {layer} defaults failed readback; restore differed from original."
            )),
            Err(error) => Err(format!(
                "Restoring key layer {layer} defaults failed readback; restore could not be confirmed: {error}"
            )),
        }
    })
}

pub(super) fn apply_mac_custom_layout() -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        apply_mac_layout_blocks(device, true)
    })
}

pub(super) fn restore_win_modifiers() -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;
        apply_mac_layout_blocks(device, false)
    })
}

/// Shared atomic implementation for `apply_mac_custom_layout` and
/// `restore_win_modifiers` over a wireless transport. Mirrors the wired
/// behavior: switch to Windows/Custom mode (`macSwitch = 0`) and write both
/// modifier slots as one layer update, restoring everything on failure.
fn apply_mac_layout_blocks(device: &hidapi::HidDevice, mac_layout: bool) -> Result<(), String> {
    let label = if mac_layout {
        "Apply Mac custom layout"
    } else {
        "Restore Windows modifiers"
    };
    let model = active_model();
    let perf_len = model.perf_len;
    let key_len = model.key_table_len;
    let mac_switch = model.perf_mac_switch;
    let win_lock = model.perf_win_lock;
    let original_perf = read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
    validate_performance_block(&original_perf)?;
    let original_keys = read_key_layer_table(device, 0)?;
    let mut updated_keys = original_keys[..key_len].to_vec();
    let (win_slot, alt_slot) = if mac_layout {
        ([0, 4, 0, 0], [0, 8, 0, 0]) // Option on slot 11, Command on slot 17
    } else {
        ([0, 8, 0, 0], [0, 4, 0, 0]) // Win on slot 11, Alt on slot 17
    };
    updated_keys[11 * 4..11 * 4 + 4].copy_from_slice(&win_slot);
    updated_keys[17 * 4..17 * 4 + 4].copy_from_slice(&alt_slot);

    let mut perf_touched = false;
    let operation: Result<(), String> = (|| -> Result<(), String> {
        perf_touched = true;
        modify_receiver_verified(
            device,
            PERFORMANCE_READ,
            perf_len,
            PERFORMANCE_WRITE,
            validate_performance_block,
            |block| {
                block[mac_switch] = 0;
                if mac_layout {
                    block[win_lock] = 0; // Also unlock Win key, matching wired layout
                }
                Ok(())
            },
            "Windows/Custom mode",
        )?;
        write_verified_key_layer_full(
            device,
            0,
            &original_keys,
            &updated_keys,
            if mac_layout {
                "Mac custom layout key mapping"
            } else {
                "Windows modifiers restore"
            },
        )
    })();

    if let Err(operation_error) = operation {
        let mut rollback_errors = Vec::new();
        if perf_touched
            && let Err(error) = modify_receiver_verified(
                device,
                PERFORMANCE_READ,
                perf_len,
                PERFORMANCE_WRITE,
                validate_performance_block,
                |block| {
                    *block = original_perf.clone();
                    Ok(())
                },
                "performance rollback",
            )
        {
            rollback_errors.push(format!("performance: {error}"));
        }
        if rollback_errors.is_empty() {
            return Err(format!(
                "{label} failed ({operation_error}); previous device data was restored and verified."
            ));
        }
        return Err(format!(
            "{label} failed ({operation_error}); restore needs attention: {}.",
            rollback_errors.join("; ")
        ));
    }
    Ok(())
}

pub(super) fn apply_profile_blocks(profile: &LocalProfile) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crate::device::with_receiver(|device, _| {
        wake_receiver(device)?;

        // Capture all 6 original blocks upfront for atomic profile rollback.
        // Wake resolves the model signature, so validate against the active model.
        let model = active_model();
        crate::services::keyboard::validate_profile_blocks(profile)?;
        let perf_len = model.perf_len;
        let light_len = model.light_len;
        let rgb_len = model.rgb_len;
        let key_len = model.key_table_len;
        let orig_perf = read_assembled(device, PERFORMANCE_READ, perf_len, "performance")?;
        validate_performance_block(&orig_perf)?;
        let orig_light = read_assembled(device, LIGHT_COLOR_READ, light_len, "lighting color")?;
        let mut orig_layers = Vec::with_capacity(3);
        for layer in 0..3u8 {
            orig_layers.push(read_key_layer_table(device, layer)?);
        }
        let orig_rgb = read_assembled(device, DIY_RGB_READ, rgb_len, "per-key RGB")?;

        let mut perf_touched = false;
        let mut light_touched = false;
        let mut layers_touched = [false; 3];
        let mut rgb_touched = false;

        let op: Result<(), String> = (|| {
            perf_touched = true;
            modify_receiver_verified(
                device,
                PERFORMANCE_READ,
                perf_len,
                PERFORMANCE_WRITE,
                validate_performance_block,
                |block| {
                    *block = profile.raw_performance.clone();
                    Ok(())
                },
                "profile performance",
            )?;
            light_touched = true;
            modify_receiver_verified(
                device,
                LIGHT_COLOR_READ,
                light_len,
                LIGHT_COLOR_WRITE,
                |_| Ok(()),
                |block| {
                    *block = profile.raw_lighting.clone();
                    Ok(())
                },
                "profile lighting colors",
            )?;
            for (layer_idx, layer_data) in profile.raw_layers.iter().enumerate() {
                layers_touched[layer_idx] = true;
                let layer = layer_idx as u8;
                write_verified_key_layer_full(
                    device,
                    layer,
                    &orig_layers[layer_idx],
                    &layer_data[..key_len],
                    "profile key layer",
                )?;
            }
            rgb_touched = true;
            modify_receiver_verified(
                device,
                DIY_RGB_READ,
                rgb_len,
                DIY_RGB_WRITE,
                |_| Ok(()),
                |block| {
                    *block = profile.raw_rgb.clone();
                    Ok(())
                },
                "profile per-key RGB",
            )
            .map(|_| ())
        })();

        if let Err(err) = op {
            let mut rb_errors = Vec::new();
            if rgb_touched
                && let Err(e) = modify_receiver_verified(
                    device,
                    DIY_RGB_READ,
                    rgb_len,
                    DIY_RGB_WRITE,
                    |_| Ok(()),
                    |b| {
                        *b = orig_rgb;
                        Ok(())
                    },
                    "profile RGB rollback",
                )
            {
                rb_errors.push(format!("rgb: {e}"));
            }
            for layer_idx in (0..3).rev() {
                if layers_touched[layer_idx] {
                    let layer = layer_idx as u8;
                    let expected = &orig_layers[layer_idx][..key_len];
                    if let Err(e) = write_and_verify_layer_restore(device, layer, expected) {
                        rb_errors.push(format!("layer {layer}: {e}"));
                    }
                }
            }
            if light_touched
                && let Err(e) = modify_receiver_verified(
                    device,
                    LIGHT_COLOR_READ,
                    light_len,
                    LIGHT_COLOR_WRITE,
                    |_| Ok(()),
                    |b| {
                        *b = orig_light;
                        Ok(())
                    },
                    "profile lighting rollback",
                )
            {
                rb_errors.push(format!("lighting: {e}"));
            }
            if perf_touched
                && let Err(e) = modify_receiver_verified(
                    device,
                    PERFORMANCE_READ,
                    perf_len,
                    PERFORMANCE_WRITE,
                    validate_performance_block,
                    |b| {
                        *b = orig_perf;
                        Ok(())
                    },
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
                    "Profile apply failed ({err}); rollback needs attention: {}",
                    rb_errors.join("; ")
                ))
            };
        }
        Ok(())
    })
}

fn write_and_verify_layer_restore(
    device: &hidapi::HidDevice,
    layer: u8,
    original_entries: &[u8],
) -> Result<(), String> {
    let key_len = active_model().key_table_len;
    let payload = key_write_payload(original_entries)?;
    write_key_layer(device, layer, &payload)?;
    std::thread::sleep(Duration::from_millis(250));
    let readback = read_key_layer_table(device, layer)?;
    if readback[..key_len] == original_entries[..key_len] {
        Ok(())
    } else {
        Err("Restored key layer differed from captured original.".into())
    }
}

fn write_verified_key_layer_full(
    device: &hidapi::HidDevice,
    layer: u8,
    original: &[u8],
    updated_entries: &[u8],
    label: &str,
) -> Result<(), String> {
    let key_len = active_model().key_table_len;
    if original[..key_len] == updated_entries[..key_len] {
        return Ok(());
    }
    let payload = key_write_payload(updated_entries)?;
    let write_res = write_key_layer(device, layer, &payload);
    if write_res.is_ok() {
        std::thread::sleep(Duration::from_millis(250));
    }
    let readback = write_res.and_then(|()| read_key_layer_table(device, layer));
    if matches!(&readback, Ok(val) if val[..key_len] == updated_entries[..key_len]) {
        return Ok(());
    }
    match write_and_verify_layer_restore(device, layer, original) {
        Ok(()) => Err(format!(
            "{label} (layer {layer}) failed verification ({readback:?}); original layer restored and verified."
        )),
        Err(rb_err) => Err(format!(
            "{label} (layer {layer}) failed verification ({readback:?}); restore could not be confirmed: {rb_err}"
        )),
    }
}

fn ensure_windows_custom_mode(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    let model = active_model();
    let mac_switch = model.perf_mac_switch;
    modify_receiver_verified(
        device,
        PERFORMANCE_READ,
        model.perf_len,
        PERFORMANCE_WRITE,
        validate_performance_block,
        |block| {
            block[mac_switch] = 0;
            Ok(())
        },
        "Windows/Custom mode",
    )
}

fn wake_receiver(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    wake_receiver_with_signature(device, !crate::model::active_is_detected())
}

fn wake_receiver_with_signature(
    device: &hidapi::HidDevice,
    resolve_signature: bool,
) -> Result<Vec<u8>, String> {
    for attempt in 0..2 {
        let result = read_receiver_payload(device, BATTERY_READ)?;
        if result.count.is_some() && !result.packets.is_empty() {
            let total = result.count.unwrap_or_default();
            let payload: Vec<u8> = (0..total)
                .flat_map(|seq| result.packets.get(&seq).into_iter().flatten().copied())
                .collect();
            if payload.len() >= 2 {
                if resolve_signature {
                    resolve_wireless_model(device);
                }
                return Ok(payload[..2].to_vec());
            }
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Err("Keyboard did not answer. Wake the keyboard and try again.".into())
}

fn with_receiver_read_retry<T>(
    device: &hidapi::HidDevice,
    mut read: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    match read() {
        Ok(value) => Ok(value),
        Err(first_error) => {
            // BLE drops notifications and a sleeping/waking keyboard can leave
            // one read incomplete. A dongle read can likewise miss a reply
            // while the keyboard is waking. One clean retry (re-waking the
            // dongle path first) recovers without masking a persistent mismatch.
            std::thread::sleep(Duration::from_millis(150));
            if !is_bluetooth_device(device)
                && let Err(wake_error) = wake_receiver(device)
            {
                return Err(format!("{first_error} (wake retry failed: {wake_error})"));
            }
            read().map_err(|second_error| format!("{second_error} (retried: {first_error})"))
        }
    }
}

fn read_assembled(
    device: &hidapi::HidDevice,
    command: u8,
    expected_len: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    with_receiver_read_retry(device, || {
        let result = read_receiver_payload(device, command)?;
        let total = result
            .count
            .ok_or_else(|| format!("No response to receiver {label} read (0x{command:02X})."))?;
        if total == 0 || result.packets.len() != total {
            return Err(format!(
                "Incomplete {label} response: received {} of {total} packets.",
                result.packets.len()
            ));
        }
        let payload = (0..total)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        if payload.len() < expected_len {
            return Err(format!(
                "Receiver {label} read returned {} bytes; expected at least {expected_len}.",
                payload.len()
            ));
        }
        Ok(payload[..expected_len].to_vec())
    })
}

fn modify_receiver_verified(
    device: &hidapi::HidDevice,
    read_command: u8,
    expected_len: usize,
    write_command: u8,
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    label: &str,
) -> Result<Vec<u8>, String> {
    let original = read_assembled(device, read_command, expected_len, label)?;
    modify_receiver_verified_from(
        device,
        read_command,
        expected_len,
        write_command,
        &original,
        validate,
        mutate,
        label,
    )
}

#[allow(clippy::too_many_arguments)]
fn modify_receiver_verified_from(
    device: &hidapi::HidDevice,
    read_command: u8,
    expected_len: usize,
    write_command: u8,
    original: &[u8],
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    label: &str,
) -> Result<Vec<u8>, String> {
    validate(original)?;
    let mut updated = original.to_vec();
    mutate(&mut updated)?;
    if updated == original {
        return Ok(updated);
    }
    let write_result = write_receiver_packets(device, write_command, 0, &updated);
    // Match the reference 250 ms settle before reading back a written block.
    if write_result.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let readback =
        write_result.and_then(|()| read_assembled(device, read_command, expected_len, label));
    if matches!(&readback, Ok(value) if value == &updated) {
        return Ok(updated);
    }
    let restore_write = write_receiver_packets(device, write_command, 0, original);
    if restore_write.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let restore =
        restore_write.and_then(|()| read_assembled(device, read_command, expected_len, label));
    match restore {
        Ok(value) if value == original => Err(format!(
            "{label} readback failed ({readback:?}); original block restored and verified."
        )),
        Ok(_) => Err(format!(
            "{label} readback failed; restore differed from original."
        )),
        Err(error) => Err(format!("{label} readback failed; restore failed: {error}")),
    }
}

fn read_complete_macro_table_once(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    let result = read_receiver_payload_with_request(
        device,
        crate::protocol::receiver_macro_table_read_request(),
        crate::protocol::RECEIVER_MACRO_READ_COMMAND,
        &[crate::protocol::RECEIVER_MACRO_READ_COMMAND],
        Some(0),
    )?;
    let total = result
        .count
        .ok_or_else(|| "No response to receiver macro read command 0x43.".to_string())?;
    if total == 0 || result.packets.len() != total {
        return Err(format!(
            "Incomplete macro table response: received {} of {total} packets.",
            result.packets.len()
        ));
    }
    let payload = (0..total)
        .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
        .collect::<Vec<_>>();
    if payload.len() < crate::protocol::RECEIVER_MACRO_TABLE_LEN {
        return Err(format!(
            "Macro read returned {} bytes; expected at least {}.",
            payload.len(),
            crate::protocol::RECEIVER_MACRO_TABLE_LEN
        ));
    }
    Ok(payload[..crate::protocol::RECEIVER_MACRO_TABLE_LEN].to_vec())
}

fn read_complete_macro_table_awake(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    with_receiver_read_retry(device, || read_complete_macro_table_once(device))
}

fn read_key_layer_table(device: &hidapi::HidDevice, layer: u8) -> Result<Vec<u8>, String> {
    with_receiver_read_retry(device, || {
        let request = crate::protocol::receiver_key_layer_read_request(layer)?;
        let key_len = active_model().key_table_len;
        let result = read_receiver_payload_with_request(
            device,
            request,
            KEY_READ,
            &[KEY_READ],
            Some(layer),
        )?;
        let total = result.count.ok_or_else(|| {
            format!(
                "No receiver key-layer {layer} response; raw reports: {:02x?}.",
                result.observed_reports
            )
        })?;
        if total == 0 || result.packets.len() != total {
            return Err(format!("Key layer {layer} read was incomplete."));
        }
        let payload = (0..total)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        if payload.len() < key_len {
            return Err(format!(
                "Key layer {layer} returned {} bytes; expected at least {key_len} for {}.",
                payload.len(),
                active_model().display_name
            ));
        }
        // Keep the model's key table length only. The wire reply can include a
        // reserved tail (504 bytes on G75 Pro for a 384-byte table); stored
        // snapshots and saved profiles expect the exact key-table length.
        Ok(payload[..key_len].to_vec())
    })
}

fn write_macro_table(device: &hidapi::HidDevice, payload: &[u8]) -> Result<(), String> {
    let mut padded = vec![0u8; crate::protocol::RECEIVER_MACRO_TABLE_LEN];
    let copy_len = payload.len().min(padded.len());
    padded[..copy_len].copy_from_slice(&payload[..copy_len]);
    write_receiver_packets(device, MACRO_WRITE, 0, &padded)
}

fn write_key_layer(device: &hidapi::HidDevice, layer: u8, payload: &[u8]) -> Result<(), String> {
    write_receiver_packets(device, KEY_WRITE, layer, payload)
}

fn wait_for_write_slot() {
    let mut last = RECEIVER_LAST_WRITE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(previous) = *last {
        let elapsed = previous.elapsed();
        if elapsed < WRITE_GAP {
            std::thread::sleep(WRITE_GAP - elapsed);
        }
    }
    *last = Some(Instant::now());
}

/// Reference MchoseHub lets the firmware persist a written wireless block for
/// ~250 ms before reading it back; reading immediately can return the old data,
/// especially over BLE.
fn settle_receiver_write() {
    std::thread::sleep(Duration::from_millis(250));
}

/// Drop stale notifications before starting a new transaction. The vendor
/// report queue is shared between reads and write ACKs, so leftovers from a
/// previous command must not be mistaken for this packet's acknowledgement.
fn clear_receiver_inbox(device: &hidapi::HidDevice) {
    let mut report = [0u8; 64];
    // BLE reads may have queued many repeated notification bursts while
    // re-requesting missing packets, so drain generously rather than a fixed
    // small cap that could leave old block data in front of a fresh readback.
    for _ in 0..4096 {
        match device.read_timeout(&mut report, 0) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

fn write_receiver_packets(
    device: &hidapi::HidDevice,
    command: u8,
    layer: u8,
    payload: &[u8],
) -> Result<(), String> {
    wait_for_write_slot();
    let total_packets = payload.len().div_ceil(14);
    for (sequence, packet) in crate::protocol::receiver_write_packets(command, layer, payload)
        .iter()
        .enumerate()
    {
        let mut acknowledged = false;
        let mut last_error = None;
        for attempt in 0..ACK_ATTEMPTS {
            clear_receiver_inbox(device);
            if let Err(error) = crate::device::send_hid_output_report(device, packet) {
                last_error = Some(format!("send failed: {error}"));
            } else {
                let deadline = Instant::now() + ACK_WINDOW;
                let mut report = [0u8; 64];
                while Instant::now() < deadline {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    match device
                        .read_timeout(&mut report, remaining.as_millis().clamp(1, 250) as i32)
                    {
                        Ok(0) => continue,
                        Ok(received) => {
                            let Ok(ack) = crate::protocol::parse_receiver_packet(
                                &report[..received],
                                command,
                            ) else {
                                continue;
                            };
                            if ack.sequence == sequence && ack.count == total_packets {
                                acknowledged = true;
                                break;
                            }
                        }
                        Err(error) => {
                            last_error = Some(format!("ACK read failed: {error}"));
                            break;
                        }
                    }
                }
            }
            if acknowledged {
                break;
            }
            if attempt + 1 < ACK_ATTEMPTS {
                std::thread::sleep(ACK_GAP);
            }
        }
        if !acknowledged {
            return Err(match last_error {
                Some(error) => format!(
                    "No ACK for receiver 0x{command:02X} packet {sequence} after {ACK_ATTEMPTS} attempts ({error})."
                ),
                None => format!(
                    "No ACK for receiver 0x{command:02X} packet {sequence} after {ACK_ATTEMPTS} attempts."
                ),
            });
        }
    }
    Ok(())
}

fn key_write_payload_for(
    model: &crate::model::ModelSpec,
    entries: &[u8],
) -> Result<Vec<u8>, String> {
    model.build_key_write_payload(entries)
}

fn key_write_payload(entries: &[u8]) -> Result<Vec<u8>, String> {
    key_write_payload_for(active_model(), entries)
}

struct ReadResult {
    count: Option<usize>,
    packets: BTreeMap<usize, Vec<u8>>,
    raw_packets: Vec<Vec<u8>>,
    observed_reports: Vec<Vec<u8>>,
}

fn read_receiver_payload(device: &hidapi::HidDevice, command: u8) -> Result<ReadResult, String> {
    read_receiver_payload_accepting(device, command, &[command])
}

fn read_receiver_payload_accepting(
    device: &hidapi::HidDevice,
    command: u8,
    accepted_replies: &[u8],
) -> Result<ReadResult, String> {
    let request = crate::protocol::receiver_read_request(command);
    read_receiver_payload_with_request(device, request, command, accepted_replies, None)
}

fn read_receiver_payload_with_request(
    device: &hidapi::HidDevice,
    request: [u8; 20],
    command: u8,
    accepted_replies: &[u8],
    expected_nibble: Option<u8>,
) -> Result<ReadResult, String> {
    if is_bluetooth_device(device) {
        return read_receiver_payload_bluetooth(
            device,
            request,
            command,
            accepted_replies,
            expected_nibble,
        );
    }
    let started = Instant::now();
    let mut count = None;
    let mut packets = BTreeMap::new();
    let mut raw_packets = Vec::new();
    let mut observed_reports = Vec::new();
    let mut attempts = 0;
    let mut saw_any = false;

    while attempts < RETRY_ATTEMPTS && started.elapsed() < RETRY_TOTAL {
        attempts += 1;
        // Drop stale input reports before starting a new request, matching the
        // reference MchoseHub transport. Leftovers from an interrupted read or
        // write ACK must not be mistaken for this request's reply.
        clear_receiver_inbox(device);
        crate::device::send_hid_output_report(device, &request).map_err(|error| {
            format!("Receiver read command 0x{command:02X} send failed: {error}")
        })?;

        // Give the first attempt the full response window. Later attempts only
        // need to recover the packets that the first burst lost.
        let attempt_timeout = if attempts == 1 {
            RESPONSE_TIMEOUT
        } else {
            RETRY_WINDOW
        };
        let attempt_start = Instant::now();
        let mut last_data: Option<Instant> = None;
        let mut saw_this_attempt = false;

        loop {
            if attempt_start.elapsed() >= attempt_timeout {
                break;
            }
            let timeout_ms = if last_data.is_some() { 40 } else { 120 };
            let mut report = [0u8; 64];
            let received = device
                .read_timeout(&mut report, timeout_ms)
                .map_err(|error| {
                    format!("Reading receiver command 0x{command:02X} failed: {error}")
                })?;
            if received == 0 {
                if last_data.is_some_and(|at| at.elapsed() >= RETRY_IDLE) {
                    break;
                }
                continue;
            }
            saw_this_attempt = true;
            saw_any = true;
            last_data = Some(Instant::now());
            if observed_reports.len() < 8 {
                observed_reports.push(report[..received].to_vec());
            }
            let Ok(parsed) = crate::protocol::parse_receiver_packet_any(&report[..received]) else {
                continue;
            };
            if !accepted_replies.contains(&parsed.command) {
                continue;
            }
            if let Some(expected) = expected_nibble
                && parsed.layer_or_page != expected
            {
                continue;
            }
            if count.is_some_and(|expected| expected != parsed.count) {
                return Err(format!(
                    "Receiver command 0x{command:02X} changed packet count during one read."
                ));
            }
            count = Some(parsed.count);
            if parsed.count == 0 {
                raw_packets.push(parsed.raw);
                break;
            }
            if let Some(previous) = packets.get(&parsed.sequence) {
                if previous != &parsed.payload {
                    return Err(format!(
                        "Receiver command 0x{command:02X} packet {} changed during the same read: first {previous:02x?}, then {:02x?}.",
                        parsed.sequence, parsed.payload
                    ));
                }
            } else {
                packets.insert(parsed.sequence, parsed.payload);
                raw_packets.push(parsed.raw);
            }
            if packets.len() == count.unwrap_or_default() {
                break;
            }
        }

        if packets.len() == count.unwrap_or_default() && count.is_some() {
            break;
        }
        if !saw_this_attempt && !saw_any {
            // No reply at all: the keyboard is asleep or out of range.
            break;
        }
        if attempts < RETRY_ATTEMPTS && started.elapsed() < RETRY_TOTAL {
            std::thread::sleep(RETRY_GAP);
        }
    }

    Ok(ReadResult {
        count,
        packets,
        raw_packets,
        observed_reports,
    })
}

fn is_bluetooth_device(device: &hidapi::HidDevice) -> bool {
    device
        .get_device_info()
        .is_ok_and(|info| matches!(info.bus_type(), hidapi::BusType::Bluetooth))
}

fn read_receiver_payload_bluetooth(
    device: &hidapi::HidDevice,
    request: [u8; 20],
    command: u8,
    accepted_replies: &[u8],
    expected_nibble: Option<u8>,
) -> Result<ReadResult, String> {
    // Drop any notifications still queued from the previous read so they
    // cannot be mistaken for the reply to this request.
    clear_receiver_inbox(device);
    let started = Instant::now();
    let mut count = None;
    let mut packets = BTreeMap::new();
    let mut raw_packets = Vec::new();
    let mut observed_reports = Vec::new();
    let mut next_send = started;
    let mut last_progress = started;
    let mut complete = false;
    let mut consecutive_send_errors = 0usize;
    let mut consecutive_read_errors = 0usize;

    while !complete && started.elapsed() < BLE_READ_TOTAL {
        if Instant::now() >= next_send {
            match crate::device::send_hid_output_report(device, &request) {
                Ok(()) => consecutive_send_errors = 0,
                Err(error) => {
                    consecutive_send_errors += 1;
                    if consecutive_send_errors >= BLE_TRANSIENT_ERRORS {
                        return Err(format!(
                            "Receiver read command 0x{command:02X} send failed: {error}"
                        ));
                    }
                }
            }
            next_send = Instant::now() + BLE_REQUEST_INTERVAL;
        }

        let mut report = [0u8; 64];
        match device.read_timeout(&mut report, BLE_READ_POLL_MS) {
            Ok(0) => {
                consecutive_read_errors = 0;
            }
            Ok(received) => {
                consecutive_read_errors = 0;
                if observed_reports.len() < 8 {
                    observed_reports.push(report[..received].to_vec());
                }
                if let Ok(parsed) = crate::protocol::parse_receiver_packet_any(&report[..received])
                {
                    let accepted = accepted_replies.contains(&parsed.command)
                        && expected_nibble.is_none_or(|expected| parsed.layer_or_page == expected);
                    if accepted {
                        if count.is_some_and(|expected| expected != parsed.count) {
                            return Err(format!(
                                "Receiver command 0x{command:02X} changed packet count during one read."
                            ));
                        }
                        count = Some(parsed.count);
                        if parsed.count == 0 {
                            raw_packets.push(parsed.raw);
                            complete = true;
                        } else if let Some(previous) = packets.get(&parsed.sequence) {
                            if previous != &parsed.payload {
                                return Err(format!(
                                    "Receiver command 0x{command:02X} packet {} changed during the same read: first {previous:02x?}, then {:02x?}.",
                                    parsed.sequence, parsed.payload
                                ));
                            }
                        } else {
                            packets.insert(parsed.sequence, parsed.payload);
                            raw_packets.push(parsed.raw);
                            last_progress = Instant::now();
                            if packets.len() == parsed.count {
                                complete = true;
                            }
                        }
                    }
                }
            }
            Err(error) => {
                consecutive_read_errors += 1;
                if consecutive_read_errors >= BLE_TRANSIENT_ERRORS {
                    return Err(format!(
                        "Reading receiver command 0x{command:02X} failed: {error}"
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        let elapsed = started.elapsed();
        if count.is_none() && elapsed >= BLE_READ_NO_REPLY
            || last_progress.elapsed() >= BLE_READ_STALL
        {
            break;
        }
    }

    Ok(ReadResult {
        count,
        packets,
        raw_packets,
        observed_reports,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::local_library::{LocalMacro, MacroStep};

    #[test]
    fn macro_wait_steps_preserve_leading_and_consecutive_delays() {
        let macro_def = LocalMacro {
            name: "WaitTest".into(),
            default_delay_ms: 50,
            steps: vec![
                MacroStep::Delay(100),
                MacroStep::Key("A".into()),
                MacroStep::Delay(200),
                MacroStep::Delay(300),
                MacroStep::Key("B".into()),
            ],
        };
        let seq = local_macro_to_sequence(&macro_def).expect("valid macro steps");
        assert_eq!(seq.events.len(), 4);
        // Key A press includes default 50ms + leading 100ms
        assert_eq!(seq.events[0].delay_ms, 150);
        // Key A release sums consecutive post delays (200 + 300)
        assert_eq!(seq.events[1].delay_ms, 500);
        // Key B press keeps default hold, release is 0
        assert_eq!(seq.events[2].delay_ms, 50);
        assert_eq!(seq.events[3].delay_ms, 0);
    }

    #[test]
    fn macro_with_only_delays_is_rejected() {
        let macro_def = LocalMacro {
            name: "OnlyWait".into(),
            default_delay_ms: 50,
            steps: vec![MacroStep::Delay(100)],
        };
        assert!(local_macro_to_sequence(&macro_def).is_err());
    }

    #[test]
    fn standard_keyboard_report_accepts_dongle_and_bluetooth_shapes() {
        let dongle = [0u8, 0, 0x05, 0, 0, 0, 0, 0];
        assert_eq!(
            standard_keyboard_report(&dongle).map(<[u8]>::to_vec),
            Some(dongle[..].to_vec())
        );
        let bluetooth = [0x01u8, 0, 0, 0x05, 0, 0, 0, 0, 0];
        assert_eq!(
            standard_keyboard_report(&bluetooth).map(<[u8]>::to_vec),
            Some(bluetooth[1..].to_vec())
        );
        let vendor = [0x13u8; 20];
        assert!(standard_keyboard_report(&vendor).is_none());
    }

    #[test]
    fn keyboard_report_usages_decodes_bluetooth_prefix_and_ignores_vendor() {
        let bluetooth = [0x01u8, 0x02, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00];
        let usages = keyboard_report_usages(&bluetooth);
        assert!(usages.contains(&0x05));
        assert!(usages.contains(&0xe1));
        assert_eq!(usages.len(), 2);

        let vendor = [0x13u8; 20];
        assert!(keyboard_report_usages(&vendor).is_empty());
    }

    #[test]
    fn key_write_payload_matches_512_byte_reference_layout() {
        let model = crate::model::ModelSpec::by_id("G75_Pro").unwrap();
        let mut entries = vec![0u8; model.key_table_len];
        entries[0..4].copy_from_slice(&[0, 0, 0, 5]);
        let payload = key_write_payload_for(model, &entries).unwrap();
        assert_eq!(payload.len(), 512);
        assert_eq!(&payload[..model.key_table_len], &entries[..]);
        let space_end = model.key_table_len + model.key_space15_len;
        assert_eq!(&payload[model.key_table_len..space_end], model.key_space15);
        assert_eq!(&payload[space_end..], &[0x5a, 0xa5]);

        let group_b = crate::model::ModelSpec::by_id("G87_V2").unwrap();
        let mut entries_b = vec![0u8; group_b.key_table_len];
        entries_b[0..4].copy_from_slice(&[0, 0, 0, 5]);
        let payload_b = key_write_payload_for(group_b, &entries_b).unwrap();
        assert_eq!(payload_b.len(), 510);
        assert_eq!(&payload_b[..504], &entries_b[..]);
        assert_eq!(&payload_b[504..508], &[0u8; 4]);
        assert_eq!(&payload_b[508..], &[0x5a, 0xa5]);
        assert!(key_write_payload_for(model, &entries_b).is_err());
    }
}
