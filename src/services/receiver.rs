use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
    time::{Duration, Instant},
};

const KEY_READ: u8 = 0x41;
const KEY_WRITE: u8 = 0x01;
const KEY_RECORDS: usize = 113;
const KEY_DATA_LEN: usize = KEY_RECORDS * 4;

static RECEIVER_TRANSACTION: Mutex<()> = Mutex::new(());
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_ATTEMPTS: usize = 40;
const RETRY_GAP: Duration = Duration::from_millis(150);
const RETRY_WINDOW: Duration = Duration::from_secs(2);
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
        KeyboardSnapshot, build_snapshot, color_offset, light_slot, validate_performance_block,
    },
    local_library::LocalProfile,
};

fn keyboard_report_usages(report: &[u8]) -> BTreeSet<u8> {
    // The receiver exposes a 20-byte vendor report alongside the standard
    // 8-byte keyboard reports. Both collections advertise Generic Desktop /
    // Keyboard, but the vendor payload can contain values such as 0x01 that
    // are not HID key usages. Only decode the standard report shape.
    if report.len() != 8 {
        return BTreeSet::new();
    }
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
        format!(
            "Read-only receiver macro query (page-0 request 0x43; accepted reply 0x43); no configuration writes sent."
        ),
        format!(
            "Wake reads: battery packets {}, performance packets {}.",
            wake_battery.packets.len(),
            wake_performance.packets.len()
        ),
    ];
    let Some(total) = result.count else {
        output.push("No matching macro response arrived within 5 seconds.".into());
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

pub(crate) fn read_link_state() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let mut output = vec![
        label,
        "Read-only receiver link check (battery 0x4A, performance 0x44); no configuration writes sent.".into(),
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
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut first_key_at = None;
    while Instant::now() < deadline {
        let mut received_any = false;
        for keyboard in &keyboards {
            let received = keyboard
                .read_timeout(&mut report, 30)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            if received < 8 {
                continue;
            }
            received_any = true;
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

    if usages.is_empty() {
        return Ok(format!(
            "No standard key usage arrived during the 30-second capture. Collections: {collections}."
        ));
    }
    Ok(format!(
        "Captured HID keyboard usage(s): {}. Reports: {}. Only key usages were retained; no typed text was recorded. Collections: {collections}.",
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
            if received < 8 {
                continue;
            }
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
    let _ = read_receiver_payload(&device, BATTERY_READ)?;
    let mut output = vec![label];
    for layer in 0..=2 {
        let request = crate::protocol::receiver_key_layer_read_request(layer)?;
        let result = read_receiver_payload_with_request(
            &device,
            request,
            KEY_READ,
            &[KEY_READ],
            Some(layer),
        )?;
        let Some(total) = result.count else {
            output.push(format!("Layer {layer}: no reply."));
            continue;
        };
        let bytes = (0..total)
            .flat_map(|sequence| result.packets.get(&sequence).into_iter().flatten().copied())
            .collect::<Vec<_>>();
        if bytes.len() < KEY_DATA_LEN {
            output.push(format!(
                "Layer {layer}: received only {} bytes, expected at least {KEY_DATA_LEN}.",
                bytes.len()
            ));
            continue;
        }
        let populated = bytes[..KEY_DATA_LEN]
            .chunks_exact(4)
            .filter(|value| **value != [0, 0, 0, 0])
            .count();
        let a_slots = bytes[..KEY_DATA_LEN]
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, value)| **value == [0, 0, 0, 4])
            .map(|(index, _)| index.to_string())
            .collect::<Vec<_>>();
        let reserved_tail = if bytes.len() >= 504 {
            format!("{:02x?}", &bytes[KEY_DATA_LEN..504])
        } else {
            format!(
                "{:02x?} (truncated, {} bytes)",
                &bytes[KEY_DATA_LEN..],
                bytes.len() - KEY_DATA_LEN
            )
        };
        output.push(format!(
            "Layer {layer}: {}/{} packets, {} bytes; {populated} populated key records; HID A usage at slots [{}]; reserved tail {}; raw {:02x?}",
            result.packets.len(),
            total,
            bytes.len(),
            a_slots.join(", "),
            reserved_tail,
            &bytes[..KEY_DATA_LEN]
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
    if layer > 2 || key_slot >= KEY_RECORDS || !matches!(mode, 1 | 2 | 4) {
        return Err("Invalid layer, key slot, or macro playback mode.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    let original_macros = read_complete_macro_table(&device)?;
    let original_perf = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    let original_keys = read_key_layer_table(&device, layer)?;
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
    let mut updated_keys = original_keys[..KEY_DATA_LEN].to_vec();
    let offset = key_slot * 4;
    let macro_index = u8::try_from(macro_index)
        .map_err(|_| "Receiver macro index exceeds the one-byte key record limit.")?;
    let assignment = crate::protocol::receiver_macro_key_record(macro_index, mode)?;
    updated_keys[offset..offset + 4].copy_from_slice(&assignment);
    let key_write = key_write_payload(&updated_keys);

    let mut macro_touched = false;
    let mut keys_touched = false;
    let mut perf_touched = false;
    let operation: Result<(), String> = (|| {
        macro_touched = true;
        write_macro_table(&device, &updated_macros)?;
        let macro_readback = read_complete_macro_table(&device)?;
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
        write_key_layer(&device, layer, &key_write)?;
        let key_readback = read_key_layer_table(&device, layer)?;
        if key_readback[..KEY_DATA_LEN] != updated_keys {
            let differing_record = key_readback[..KEY_DATA_LEN]
                .chunks_exact(4)
                .zip(updated_keys.chunks_exact(4))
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

        // G75 Pro firmware ignores Layer 0 custom bindings/macros while macSwitch != 0.
        if original_perf[27] != 0 {
            perf_touched = true;
            let mut updated_perf = original_perf.clone();
            updated_perf[27] = 0;
            write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &updated_perf)?;
            let perf_readback = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
            if perf_readback != updated_perf {
                return Err(
                    "Switching out of Mac mode to activate macros could not be verified.".into(),
                );
            }
        }
        Ok(())
    })();

    if let Err(operation_error) = operation {
        let mut rollback_errors = Vec::new();
        if perf_touched
            && let Err(error) =
                write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &original_perf)
                    .and_then(|()| read_assembled(&device, PERFORMANCE_READ, 128, "performance"))
                    .and_then(|readback| {
                        if readback == original_perf {
                            Ok(())
                        } else {
                            Err("Performance block restore differed from the captured data.".into())
                        }
                    })
        {
            rollback_errors.push(format!("performance: {error}"));
        }
        if keys_touched {
            let backup = key_write_payload(&original_keys[..KEY_DATA_LEN]);
            if let Err(error) = write_key_layer(&device, layer, &backup)
                .and_then(|()| read_key_layer_table(&device, layer))
                .and_then(|readback| {
                    if readback[..KEY_DATA_LEN] == original_keys[..KEY_DATA_LEN] {
                        Ok(())
                    } else {
                        Err("Key-layer restore differed from the captured table.".into())
                    }
                })
            {
                rollback_errors.push(format!("key map: {error}"));
            }
        }
        if macro_touched
            && let Err(error) = write_macro_table(&device, &original_macros)
                .and_then(|()| read_complete_macro_table(&device))
                .and_then(|readback| {
                    if readback == original_macros {
                        Ok(())
                    } else {
                        Err("Macro restore differed from the captured table.".into())
                    }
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
        wake_receiver(&device)?;
        let perf_backup = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
        let macro_backup = read_complete_macro_table(&device)?;
        if macro_backup.iter().any(|byte| *byte != 0) {
            return Err(
                "Refusing the isolated macro test because the device already has macros; no bytes were written.".into(),
            );
        }
        let key_backup = read_key_layer_table(&device, 0)?;
        let a_slots = key_backup[..KEY_DATA_LEN]
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, record)| *record == [0, 0, 0, 4])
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
        (Ok(usages), Ok(())) => Ok(format!(
            "{label}\nMacro table, macro key record, and Windows-layer mode read back. After the single-key prompt, captured HID key-down usages: {usages:02x?}. Compare this sequence with the physical key press to confirm playback. Original macro, key, and performance tables were restored and verified."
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

/// Temporarily remap the protocol slot carrying HID A to HID B, so the user
/// can verify that this receiver slot changes the physical A key.
pub(crate) fn test_receiver_key_slot() -> Result<String, String> {
    let (label, layer, key_backup, perf_backup, a_slot) = {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, label) = crate::device::open_receiver()?;
        wake_receiver(&device)?;
        let perf_backup = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
        let layer = 0;
        let key_backup = read_key_layer_table(&device, layer)?;
        let a_slots = key_backup[..KEY_DATA_LEN]
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, record)| *record == [0, 0, 0, 4])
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

    let mut updated_keys = key_backup[..KEY_DATA_LEN].to_vec();
    updated_keys[a_slot * 4..a_slot * 4 + 4].copy_from_slice(&[0, 0, 0, 5]);
    let setup_result: Result<(), String> = (|| {
        let _transaction = RECEIVER_TRANSACTION
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (_api, device, _) = crate::device::open_receiver()?;
        write_key_layer(&device, layer, &key_write_payload(&updated_keys))?;
        let readback = read_key_layer_table(&device, layer)?;
        if readback[..KEY_DATA_LEN] != updated_keys {
            return Err("Temporary A-to-B key-layer readback differed.".into());
        }
        if perf_backup[27] != 0 {
            let mut updated_perf = perf_backup.clone();
            updated_perf[27] = 0;
            write_receiver_packets(&device, PERFORMANCE_WRITE, 0, &updated_perf)?;
            let perf_readback = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
            if perf_readback != updated_perf {
                return Err("Temporary Windows-mode switch readback differed.".into());
            }
        }
        Ok(())
    })();
    if let Err(error) = setup_result {
        let restore = restore_receiver_key_and_perf(&key_backup, layer, &perf_backup);
        return match restore {
            Ok(()) => Ok(format!(
                "{label}\nSlot-check setup failed ({error}); original key and performance tables were restored and verified."
            )),
            Err(restore_error) => Err(format!(
                "CRITICAL: slot-check setup failed ({error}); key/performance restore failed ({restore_error})."
            )),
        };
    }

    let input_result: Result<Vec<String>, String> = (|| {
        let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
        let mut report = [0u8; 64];
        for keyboard in &keyboards {
            while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
        }
        std::fs::write(
            "/tmp/mchose-receiver-slot-test-ready.txt",
            format!("Ready: press physical A once; raw slot {a_slot} temporarily maps A to B. {collections}"),
        )
        .map_err(|error| format!("Could not create slot-test marker: {error}"))?;
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        let mut finish_after: Option<Instant> = None;
        let mut reports = Vec::new();
        while std::time::Instant::now() < deadline {
            if let Some(end) = finish_after
                && Instant::now() >= end
            {
                break;
            }
            for keyboard in &keyboards {
                let received = keyboard
                    .read_timeout(&mut report, 50)
                    .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
                if received > 0
                    && reports.len() < 20
                    && report[..received].iter().any(|byte| *byte != 0)
                {
                    if finish_after.is_none() {
                        finish_after = Some(Instant::now() + Duration::from_millis(900));
                    }
                    reports.push(format!("{:02x?}", &report[..received]));
                }
            }
        }
        let _ = std::fs::remove_file("/tmp/mchose-receiver-slot-test-ready.txt");
        Ok(reports)
    })();
    let restore_result = restore_receiver_key_and_perf(&key_backup, layer, &perf_backup);
    match (input_result, restore_result) {
        (Ok(reports), Ok(())) => Ok(format!(
            "{label}\nTemporarily remapped default-layer raw slot {a_slot} from A to B; captured {} non-empty reports: {}\nOriginal key layer and performance settings restored and verified.",
            reports.len(),
            reports.join("; ")
        )),
        (Err(error), Ok(())) => Ok(format!(
            "{label}\nSlot input capture failed ({error}); original key layer and performance settings restored and verified."
        )),
        (_, Err(error)) => Err(format!(
            "CRITICAL: original key/performance restoration could not be verified ({error})."
        )),
    }
}

fn capture_macro_key_output() -> Result<Vec<u8>, String> {
    use std::time::Instant;
    let (_api, keyboards, collections) = crate::device::open_receiver_keyboard_inputs()?;
    let mut report = [0u8; 64];
    let mut interface_states = vec![BTreeSet::new(); keyboards.len()];
    let mut previous = BTreeSet::new();
    for keyboard in &keyboards {
        while keyboard.read_timeout(&mut report, 5).unwrap_or(0) > 0 {}
    }
    std::fs::write(
        "/tmp/mchose-receiver-macro-playback-ready.txt",
        format!("Ready: press the physical A key once; macro output should be B. {collections}"),
    )
    .map_err(|error| format!("Could not create playback-ready marker: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut first_key_at = None;
    let mut usages = Vec::new();
    while Instant::now() < deadline {
        if first_key_at.is_some_and(|at: Instant| at.elapsed() >= Duration::from_millis(900)) {
            break;
        }
        for (interface_index, keyboard) in keyboards.iter().enumerate() {
            let received = keyboard
                .read_timeout(&mut report, 50)
                .map_err(|error| format!("Reading receiver keyboard input failed: {error}"))?;
            if received != 8 {
                continue;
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
    let _ = std::fs::remove_file("/tmp/mchose-receiver-macro-playback-ready.txt");
    Ok(usages)
}

fn restore_receiver_key_and_perf(
    key_backup: &[u8],
    layer: u8,
    perf_backup: &[u8],
) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    write_key_layer(
        &device,
        layer,
        &key_write_payload(&key_backup[..KEY_DATA_LEN]),
    )?;
    let key_readback = read_key_layer_table(&device, layer)?;
    if key_readback[..KEY_DATA_LEN] != key_backup[..KEY_DATA_LEN] {
        return Err("Restored key table differs from its captured data.".into());
    }
    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, perf_backup)?;
    let perf_readback = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    if perf_readback != perf_backup {
        return Err("Restored performance block differs from its captured data.".into());
    }
    Ok(())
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
    write_macro_table(&device, macro_backup)?;
    let macro_readback = read_complete_macro_table(&device)?;
    if macro_readback != macro_backup {
        return Err("Restored macro table differs from its captured data.".into());
    }
    write_key_layer(
        &device,
        layer,
        &key_write_payload(&key_backup[..KEY_DATA_LEN]),
    )?;
    let key_readback = read_key_layer_table(&device, layer)?;
    if key_readback[..KEY_DATA_LEN] != key_backup[..KEY_DATA_LEN] {
        return Err("Restored key table differs from its captured data.".into());
    }
    write_receiver_packets(&device, PERFORMANCE_WRITE, 0, perf_backup)?;
    let perf_readback = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    if perf_readback != perf_backup {
        return Err("Restored performance block differs from its captured data.".into());
    }
    Ok(())
}

pub(super) fn read_control_state() -> Result<KeyboardSnapshot, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let battery = wake_receiver(&device)?;
    let perf = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    let colors_raw = read_assembled(&device, LIGHT_COLOR_READ, 490, "lighting color")?;
    let mut layers = Vec::with_capacity(3);
    for layer in 0..3 {
        layers.push(read_key_layer_table(&device, layer)?);
    }
    let rgb = read_assembled(&device, DIY_RGB_READ, 378, "per-key RGB")?;
    let device_macro_names = read_complete_macro_table(&device)
        .ok()
        .and_then(|raw| crate::protocol::decode_macro_table(&raw).ok())
        .map(|macros| macros.into_iter().map(|m| m.name).collect())
        .unwrap_or_default();
    let is_bluetooth = label.starts_with("Bluetooth");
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
}

pub(super) fn modify_performance(
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    modify_receiver_verified(
        &device,
        PERFORMANCE_READ,
        128,
        PERFORMANCE_WRITE,
        validate_performance_block,
        mutate,
        "performance",
    )
}

pub(super) fn set_effect_color(mode: u8, rgb: [u8; 3]) -> Result<(), String> {
    let offset =
        color_offset(mode).ok_or_else(|| format!("Effect {mode} has no single-color slot."))?;
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    modify_receiver_verified(
        &device,
        LIGHT_COLOR_READ,
        490,
        LIGHT_COLOR_WRITE,
        |_| Ok(()),
        |block| {
            block[offset..offset + 3].copy_from_slice(&rgb);
            Ok(())
        },
        "lighting color",
    )?;
    // Effects ignore their custom color while multiColor == 7 is enabled.
    if let Some(perf_slot) = light_slot(mode) {
        modify_receiver_verified(
            &device,
            PERFORMANCE_READ,
            128,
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
        )?;
    }
    Ok(())
}

pub(super) fn set_key_mapping(layer: u8, index: usize, code: [u8; 4]) -> Result<(), String> {
    if layer > 2 || index >= KEY_RECORDS {
        return Err("Key layer or key index is out of range.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    write_verified_key_slot(&device, layer, index, code)?;
    if layer == 0 {
        ensure_windows_custom_mode(&device)?;
    }
    Ok(())
}

pub(super) fn set_per_key_color(index: usize, rgb: [u8; 3]) -> Result<(), String> {
    if index >= 126 {
        return Err("LED index must be from 0 through 125.".into());
    }
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;

    // Capture original performance block for potential rollback
    let original_perf = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    validate_performance_block(&original_perf)?;

    let mut perf_touched = false;

    let operation: Result<(), String> = (|| {
        // Enable custom lighting mode
        perf_touched = true;
        modify_receiver_verified(
            &device,
            PERFORMANCE_READ,
            128,
            PERFORMANCE_WRITE,
            validate_performance_block,
            |block| {
                block[9] = 1;
                block[10] = 21;
                Ok(())
            },
            "custom lighting mode",
        )?;

        // Write per-key RGB
        modify_receiver_verified(
            &device,
            DIY_RGB_READ,
            378,
            DIY_RGB_WRITE,
            |_| Ok(()),
            |block| {
                for (channel, value) in rgb.into_iter().enumerate() {
                    block[channel * 126 + index] = value;
                }
                Ok(())
            },
            "per-key RGB",
        )?;
        Ok(())
    })();

    if let Err(operation_error) = operation {
        let mut rollback_errors = Vec::new();
        if perf_touched
            && let Err(error) = modify_receiver_verified(
                &device,
                PERFORMANCE_READ,
                128,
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
        return Err(format!(
            "Per-key RGB failed ({operation_error}); restore needs attention: {}.",
            rollback_errors.join("; ")
        ));
    }
    Ok(())
}

pub(super) fn set_all_per_key_colors(rgb: [u8; 3]) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;

    // Capture original performance block for potential rollback
    let original_perf = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    validate_performance_block(&original_perf)?;

    let mut perf_touched = false;
    let mut rgb_touched = false;

    let operation: Result<(), String> = (|| {
        // Enable custom lighting mode
        perf_touched = true;
        modify_receiver_verified(
            &device,
            PERFORMANCE_READ,
            128,
            PERFORMANCE_WRITE,
            validate_performance_block,
            |block| {
                block[9] = 1;
                block[10] = 21;
                Ok(())
            },
            "custom lighting mode",
        )?;

        // Write all per-key RGB
        rgb_touched = true;
        modify_receiver_verified(
            &device,
            DIY_RGB_READ,
            378,
            DIY_RGB_WRITE,
            |_| Ok(()),
            |block| {
                for (channel, value) in rgb.into_iter().enumerate() {
                    block[channel * 126..(channel + 1) * 126].fill(value);
                }
                Ok(())
            },
            "all per-key RGB",
        )?;
        Ok(())
    })();

    if let Err(operation_error) = operation {
        let mut rollback_errors = Vec::new();
        if perf_touched
            && let Err(error) = modify_receiver_verified(
                &device,
                PERFORMANCE_READ,
                128,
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
        return Err(format!(
            "All per-key RGB failed ({operation_error}); restore needs attention: {}.",
            rollback_errors.join("; ")
        ));
    }
    Ok(())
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
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    let original = read_key_layer_table(&device, layer)?;
    let mut updated = vec![0u8; KEY_DATA_LEN];
    for (slot, code) in entries {
        if *slot < KEY_RECORDS {
            updated[*slot * 4..*slot * 4 + 4].copy_from_slice(code);
        }
    }
    if updated == original[..KEY_DATA_LEN] {
        return Ok(());
    }
    write_key_layer(&device, layer, &key_write_payload(&updated))?;
    let readback = read_key_layer_table(&device, layer)?;
    if readback[..KEY_DATA_LEN] == updated {
        return Ok(());
    }
    // Verify the rollback
    let restore_write = write_key_layer(
        &device,
        layer,
        &key_write_payload(&original[..KEY_DATA_LEN]),
    );
    let restore_readback = restore_write.and_then(|()| read_key_layer_table(&device, layer));
    match restore_readback {
        Ok(readback) if readback[..KEY_DATA_LEN] == original[..KEY_DATA_LEN] => Err(format!(
            "Restoring key layer {layer} defaults failed readback; previous layer restored and verified."
        )),
        Ok(_) => Err(format!(
            "Restoring key layer {layer} defaults failed readback; restore differed from original."
        )),
        Err(error) => Err(format!(
            "Restoring key layer {layer} defaults failed readback; restore could not be confirmed: {error}"
        )),
    }
}

pub(super) fn apply_mac_custom_layout() -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    ensure_windows_custom_mode(&device)?;
    write_verified_key_slot(&device, 0, 11, [0, 4, 0, 0])?;
    write_verified_key_slot(&device, 0, 17, [0, 8, 0, 0])
}

pub(super) fn restore_win_modifiers() -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;
    write_verified_key_slot(&device, 0, 11, [0, 8, 0, 0])?;
    write_verified_key_slot(&device, 0, 17, [0, 4, 0, 0])
}

pub(super) fn apply_profile_blocks(profile: &LocalProfile) -> Result<(), String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, _) = crate::device::open_receiver()?;
    wake_receiver(&device)?;

    // Capture all 6 original blocks upfront for atomic profile rollback.
    let orig_perf = read_assembled(&device, PERFORMANCE_READ, 128, "performance")?;
    validate_performance_block(&orig_perf)?;
    let orig_light = read_assembled(&device, LIGHT_COLOR_READ, 490, "lighting color")?;
    let mut orig_layers = Vec::with_capacity(3);
    for layer in 0..3u8 {
        orig_layers.push(read_key_layer_table(&device, layer)?);
    }
    let orig_rgb = read_assembled(&device, DIY_RGB_READ, 378, "per-key RGB")?;

    let mut perf_touched = false;
    let mut light_touched = false;
    let mut layers_touched = [false; 3];
    let mut rgb_touched = false;

    let op: Result<(), String> = (|| {
        perf_touched = true;
        modify_receiver_verified(
            &device,
            PERFORMANCE_READ,
            128,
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
            &device,
            LIGHT_COLOR_READ,
            490,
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
                &device,
                layer,
                &orig_layers[layer_idx],
                &layer_data[..KEY_DATA_LEN],
                "profile key layer",
            )?;
        }
        rgb_touched = true;
        modify_receiver_verified(
            &device,
            DIY_RGB_READ,
            378,
            DIY_RGB_WRITE,
            |_| Ok(()),
            |block| {
                *block = profile.raw_rgb.clone();
                Ok(())
            },
            "profile per-key RGB",
        )
    })();

    if let Err(err) = op {
        let mut rb_errors = Vec::new();
        if rgb_touched
            && let Err(e) = modify_receiver_verified(
                &device,
                DIY_RGB_READ,
                378,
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
                let expected = &orig_layers[layer_idx][..KEY_DATA_LEN];
                if let Err(e) = write_and_verify_layer_restore(&device, layer, expected) {
                    rb_errors.push(format!("layer {layer}: {e}"));
                }
            }
        }
        if light_touched
            && let Err(e) = modify_receiver_verified(
                &device,
                LIGHT_COLOR_READ,
                490,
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
                &device,
                PERFORMANCE_READ,
                128,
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
}

fn write_and_verify_layer_restore(
    device: &hidapi::HidDevice,
    layer: u8,
    original_entries: &[u8],
) -> Result<(), String> {
    write_key_layer(device, layer, &key_write_payload(original_entries))?;
    std::thread::sleep(Duration::from_millis(200));
    let readback = read_key_layer_table(device, layer)?;
    if readback[..KEY_DATA_LEN] == original_entries[..KEY_DATA_LEN] {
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
    if original[..KEY_DATA_LEN] == updated_entries[..KEY_DATA_LEN] {
        return Ok(());
    }
    let write_res = write_key_layer(device, layer, &key_write_payload(updated_entries));
    if write_res.is_ok() {
        std::thread::sleep(Duration::from_millis(200));
    }
    let readback = write_res.and_then(|()| read_key_layer_table(device, layer));
    if matches!(&readback, Ok(val) if val[..KEY_DATA_LEN] == updated_entries[..KEY_DATA_LEN]) {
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

fn ensure_windows_custom_mode(device: &hidapi::HidDevice) -> Result<(), String> {
    modify_receiver_verified(
        device,
        PERFORMANCE_READ,
        128,
        PERFORMANCE_WRITE,
        validate_performance_block,
        |block| {
            block[27] = 0;
            Ok(())
        },
        "Windows/Custom mode",
    )
}

fn write_verified_key_slot(
    device: &hidapi::HidDevice,
    layer: u8,
    index: usize,
    code: [u8; 4],
) -> Result<(), String> {
    let original = read_key_layer_table(device, layer)?;
    let mut updated = original[..KEY_DATA_LEN].to_vec();
    updated[index * 4..index * 4 + 4].copy_from_slice(&code);
    write_verified_key_layer_full(
        device,
        layer,
        &original,
        &updated,
        &format!("Key slot {index}"),
    )
}

fn wake_receiver(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    for attempt in 0..2 {
        let result = read_receiver_payload(device, BATTERY_READ)?;
        if result.count.is_some() && !result.packets.is_empty() {
            let total = result.count.unwrap_or_default();
            let payload: Vec<u8> = (0..total)
                .flat_map(|seq| result.packets.get(&seq).into_iter().flatten().copied())
                .collect();
            if payload.len() >= 2 {
                return Ok(payload[..2].to_vec());
            }
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Err("Keyboard did not answer within 5s. Wake the G75 Pro and try again.".into())
}

fn read_assembled(
    device: &hidapi::HidDevice,
    command: u8,
    expected_len: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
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
}

fn modify_receiver_verified(
    device: &hidapi::HidDevice,
    read_command: u8,
    expected_len: usize,
    write_command: u8,
    validate: impl Fn(&[u8]) -> Result<(), String>,
    mutate: impl FnOnce(&mut Vec<u8>) -> Result<(), String>,
    label: &str,
) -> Result<(), String> {
    let original = read_assembled(device, read_command, expected_len, label)?;
    validate(&original)?;
    let mut updated = original.clone();
    mutate(&mut updated)?;
    if updated == original {
        return Ok(());
    }
    let write_result = write_receiver_packets(device, write_command, 0, &updated);
    // Add settle delay (~200ms) after write before readback, similar to wired path
    if write_result.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let readback =
        write_result.and_then(|()| read_assembled(device, read_command, expected_len, label));
    if matches!(&readback, Ok(value) if value == &updated) {
        return Ok(());
    }
    let restore_write = write_receiver_packets(device, write_command, 0, &original);
    if restore_write.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(200));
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

fn read_complete_macro_table(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    wake_receiver(device)?;
    let _ = read_receiver_payload(device, PERFORMANCE_READ)?;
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

fn read_key_layer_table(device: &hidapi::HidDevice, layer: u8) -> Result<Vec<u8>, String> {
    let request = crate::protocol::receiver_key_layer_read_request(layer)?;
    let result =
        read_receiver_payload_with_request(device, request, KEY_READ, &[KEY_READ], Some(layer))?;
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
    if payload.len() != 504 {
        return Err(format!(
            "Key layer {layer} returned {} bytes; expected 504.",
            payload.len()
        ));
    }
    Ok(payload)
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

fn write_receiver_packets(
    device: &hidapi::HidDevice,
    command: u8,
    layer: u8,
    payload: &[u8],
) -> Result<(), String> {
    let total_packets = payload.len().div_ceil(14);
    for (sequence, packet) in crate::protocol::receiver_write_packets(command, layer, payload)
        .iter()
        .enumerate()
    {
        let mut acknowledged = false;
        let mut last_error = None;
        for attempt in 0..ACK_ATTEMPTS {
            if let Err(error) = device.send_output_report(packet) {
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

fn key_write_payload(entries: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(512);
    payload.extend_from_slice(&entries[..KEY_DATA_LEN]);
    payload.extend_from_slice(&[0u8; 58]);
    payload.extend_from_slice(&[0x5a, 0xa5]);
    payload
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
        device.send_output_report(&request).map_err(|error| {
            format!("Receiver read command 0x{command:02X} send failed: {error}")
        })?;

        // Give the first attempt the full wake window. Later attempts only need
        // to recover the packets that the first burst lost.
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
                        "Receiver command 0x{command:02X} packet {} changed during the same read.",
                        parsed.sequence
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
    let mut stale = [0u8; 64];
    for _ in 0..64 {
        match device.read_timeout(&mut stale, 0) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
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
            match device.send_output_report(&request) {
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
                                    "Receiver command 0x{command:02X} packet {} changed during the same read.",
                                    parsed.sequence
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
}
