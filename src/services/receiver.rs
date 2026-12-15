use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};

static RECEIVER_TRANSACTION: Mutex<()> = Mutex::new(());
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const BATTERY_READ: u8 = 0x4a;
const PERFORMANCE_READ: u8 = 0x44;
const MACRO_WRITE: u8 = 0x03;

pub(crate) fn read_macro_raw() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let result = read_receiver_payload(&device, crate::protocol::RECEIVER_MACRO_READ_COMMAND)?;
    let mut output = vec![
        label,
        "Read-only receiver macro query (command 0x43); no configuration writes sent.".into(),
    ];
    let Some(total) = result.count else {
        output.push("No matching macro response arrived within 5 seconds.".into());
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

/// Guarded protocol experiment: store one unassigned inert macro, read it back,
/// then restore the exact captured table and verify restoration.
pub(crate) fn test_macro_roundtrip() -> Result<String, String> {
    let _transaction = RECEIVER_TRANSACTION
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (_api, device, label) = crate::device::open_receiver()?;
    let backup = read_complete_macro_table(&device)?;
    if backup.len() != crate::protocol::RECEIVER_MACRO_TABLE_LEN {
        return Err(format!(
            "Refusing to write: receiver macro backup is {} bytes; expected {}.",
            backup.len(),
            crate::protocol::RECEIVER_MACRO_TABLE_LEN
        ));
    }
    if backup.iter().any(|byte| *byte != 0) {
        return Err(
            "Refusing the initial codec test: macro storage is non-empty, and this probe cannot safely preserve unknown entries.".into(),
        );
    }
    let test_table = crate::protocol::provisional_receiver_macro_table("MCProbe")?;
    let mut log = vec![
        label,
        "Provisional receiver macro write test; test macro is not assigned to a key.".into(),
    ];
    let write_result = write_macro_table(&device, &test_table)
        .and_then(|()| read_complete_macro_table(&device))
        .and_then(|actual| {
            if actual.get(..test_table.len()) == Some(test_table.as_slice())
                && actual[test_table.len()..].iter().all(|byte| *byte == 0)
            {
                Ok(())
            } else {
                Err("Macro readback did not match the provisional test table.".into())
            }
        });
    let restore_result = write_macro_table(&device, &backup)
        .and_then(|()| read_complete_macro_table(&device))
        .and_then(|actual| {
            if actual == backup {
                Ok(())
            } else {
                Err("Restoration readback differs from the original macro table.".into())
            }
        });
    match (write_result, restore_result) {
        (Ok(()), Ok(())) => log.push(
            "PASS: test macro read back exactly; original all-zero table was restored and verified.".into(),
        ),
        (Err(test_error), Ok(())) => log.push(format!(
            "Test did not pass ({test_error}); original table was restored and verified."
        )),
        (test_result, Err(restore_error)) => {
            log.push(format!("CRITICAL: restore could not be verified: {restore_error}"));
            if let Err(error) = test_result {
                log.push(format!("Initial test result: {error}"));
            }
        }
    }
    Ok(log.join("\n"))
}

fn read_complete_macro_table(device: &hidapi::HidDevice) -> Result<Vec<u8>, String> {
    let result = read_receiver_payload(device, crate::protocol::RECEIVER_MACRO_READ_COMMAND)?;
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
    if payload.len() != crate::protocol::RECEIVER_MACRO_TABLE_LEN {
        return Err(format!(
            "Macro read returned {} bytes; expected {}.",
            payload.len(),
            crate::protocol::RECEIVER_MACRO_TABLE_LEN
        ));
    }
    Ok(payload)
}

fn write_macro_table(device: &hidapi::HidDevice, payload: &[u8]) -> Result<(), String> {
    for (sequence, packet) in crate::protocol::receiver_write_packets(MACRO_WRITE, payload)
        .iter()
        .enumerate()
    {
        device
            .send_output_report(packet)
            .map_err(|error| format!("Macro write packet {sequence} failed: {error}"))?;
        let deadline = Instant::now() + Duration::from_millis(800);
        let mut report = [0u8; 64];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("No ACK for macro write packet {sequence}."));
            }
            let received = device
                .read_timeout(
                    &mut report,
                    remaining.as_millis().min(i32::MAX as u128) as i32,
                )
                .map_err(|error| format!("Reading macro write ACK {sequence} failed: {error}"))?;
            if received == 0 {
                return Err(format!("No ACK for macro write packet {sequence}."));
            }
            let Ok(ack) = crate::protocol::parse_receiver_packet(&report[..received], MACRO_WRITE)
            else {
                continue;
            };
            if ack.sequence == sequence && ack.count == payload.len().div_ceil(14) {
                break;
            }
        }
    }
    Ok(())
}

struct ReadResult {
    count: Option<usize>,
    packets: BTreeMap<usize, Vec<u8>>,
    raw_packets: Vec<Vec<u8>>,
}

fn read_receiver_payload(device: &hidapi::HidDevice, command: u8) -> Result<ReadResult, String> {
    let request = crate::protocol::receiver_read_request(command);
    device
        .send_output_report(&request)
        .map_err(|error| format!("Receiver read command 0x{command:02X} send failed: {error}"))?;

    let deadline = Instant::now() + RESPONSE_TIMEOUT;
    let mut count = None;
    let mut packets = BTreeMap::new();
    let mut raw_packets = Vec::new();
    while Instant::now() < deadline {
        let mut report = [0u8; 64];
        let remaining = deadline.saturating_duration_since(Instant::now());
        let timeout_ms = remaining.as_millis().min(i32::MAX as u128) as i32;
        let received = device
            .read_timeout(&mut report, timeout_ms.max(1))
            .map_err(|error| format!("Reading receiver command 0x{command:02X} failed: {error}"))?;
        if received == 0 {
            break;
        }
        let Ok(parsed) = crate::protocol::parse_receiver_packet(&report[..received], command)
        else {
            continue;
        };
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
    Ok(ReadResult {
        count,
        packets,
        raw_packets,
    })
}
