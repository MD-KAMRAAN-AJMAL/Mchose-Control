//! Wired feature-report framing for the supported MCHOSE protocol family.
//!
//! Report ID, payload lengths and lighting tail vary per model in the active
//! registry (`crate::model`). Group-B models use feature report `0x09` and a
//! 483-byte lighting color block; the rest use report `0x06` and 490 bytes.

use crate::model;

/// Reference M HUB `getMacro` read header (11 bytes). The response still
/// echoes the first seven bytes and carries the macro table from byte 8.
pub(crate) const WIRED_MACRO_READ_HEADER: [u8; 11] = [
    0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00,
];

fn report_id() -> u8 {
    model::active().report_id
}

pub(crate) fn read_vendor_block(
    device: &hidapi::HidDevice,
    header: [u8; 7],
    length: usize,
) -> Result<Vec<u8>, String> {
    read_vendor_block_with_header(device, &header, length)
}

pub(crate) fn read_vendor_macro_table(
    device: &hidapi::HidDevice,
    length: usize,
) -> Result<Vec<u8>, String> {
    read_vendor_block_with_header(device, &WIRED_MACRO_READ_HEADER, length)
}

fn read_vendor_block_with_header(
    device: &hidapi::HidDevice,
    header: &[u8],
    length: usize,
) -> Result<Vec<u8>, String> {
    use std::{thread::sleep, time::Duration};
    if header.len() < 7 || header.len() > 64 {
        return Err(format!(
            "Unsupported wired feature read header length {}.",
            header.len()
        ));
    }
    let report = report_id();
    let mut previous: Option<Vec<u8>> = None;
    for _ in 0..6 {
        let mut request = vec![0u8; 520];
        request[0] = report;
        request[1..1 + header.len()].copy_from_slice(header);
        device
            .send_feature_report(&request)
            .map_err(|error| format!("query send failed: {error}"))?;
        sleep(Duration::from_millis(160));
        let mut response = vec![0u8; 520];
        response[0] = report;
        let n = device
            .get_feature_report(&mut response)
            .map_err(|error| format!("query read failed: {error}"))?;
        if n < 8 + length || response[0] != report || response[1..8] != header[..7] {
            continue;
        }
        let data = response[8..8 + length].to_vec();
        let stale = data.len() >= 4 && data[..4] == header[..4];
        if stale {
            continue;
        }
        if previous.as_ref() == Some(&data) {
            return Ok(data);
        }
        previous = Some(data);
    }
    Err("no matching stable reply after 6 read attempts".into())
}

pub(crate) fn send_performance_block(
    device: &hidapi::HidDevice,
    block: &[u8],
) -> Result<(), String> {
    let model = model::active();
    if block.len() != model.perf_len {
        return Err(format!(
            "refusing to write unexpected block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00];
    payload.extend_from_slice(block);
    payload.resize(519, 0);
    send_config_payload(device, &payload, "performance")
}

pub(crate) fn send_lighting_block(device: &hidapi::HidDevice, block: &[u8]) -> Result<(), String> {
    let model = model::active();
    if block.len() != model.light_len {
        return Err(format!(
            "refusing to write unexpected lighting block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x0a, 0x00, 0x00, 0x01, 0x00, 0x00, 0x02];
    payload.extend_from_slice(block);
    // Reference PayloadCodec/Profile writes a 22-byte tail for group A and a
    // 29-byte tail for group-B models, with `5a a5` ending six/five bytes from
    // the end so the header + block + tail fills the 519-byte payload.
    let tail_len = 519 - payload.len();
    if tail_len < 6 {
        return Err(format!(
            "lighting payload for {} does not fit the 519-byte family frame",
            model.display_name
        ));
    }
    let mut tail = vec![0u8; tail_len];
    tail[tail_len - 6] = 0x5a;
    tail[tail_len - 5] = 0xa5;
    payload.extend_from_slice(&tail);
    send_config_payload(device, &payload, "lighting")
}

pub(crate) fn send_key_layer_block(
    device: &hidapi::HidDevice,
    layer: u8,
    table: &[u8],
) -> Result<(), String> {
    let model = model::active();
    if layer > 2 || table.len() != model.key_table_len {
        return Err(format!(
            "refusing to write invalid key layer or table size {} (expected {})",
            table.len(),
            model.key_table_len
        ));
    }
    let payload_tail = model.build_key_write_payload(table)?;
    let mut payload = vec![0x03, layer, 0x00, 0x01, 0x00, 0xf8, 0x01];
    payload.extend_from_slice(&payload_tail);
    payload.resize(519, 0);
    send_config_payload(device, &payload, "key mapping")
}

pub(crate) fn send_rgb_block(device: &hidapi::HidDevice, block: &[u8]) -> Result<(), String> {
    let model = model::active();
    if block.len() != model.rgb_len {
        return Err(format!(
            "refusing to write unexpected per-key RGB block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x06, 0x00, 0x00, 0x01, 0x00, 0x80, 0x01];
    payload.extend_from_slice(block);
    payload.resize(519, 0);
    send_config_payload(device, &payload, "per-key RGB")
}

/// Per-key RGB write without the normal 1.2 s persistence throttle, used by
/// host-driven Music Sync streaming and the guarded RGB streaming benchmark.
/// Callers must hold `DEVICE_TRANSACTION` and restore the original RGB block
/// through the normal guarded path; the shared last-write timestamp is still
/// refreshed so the next normal write observes the full throttle gap.
pub(crate) fn send_rgb_block_streaming(
    device: &hidapi::HidDevice,
    block: &[u8],
) -> Result<(), String> {
    let model = model::active();
    if block.len() != model.rgb_len {
        return Err(format!(
            "refusing to write unexpected per-key RGB block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x06, 0x00, 0x00, 0x01, 0x00, 0x80, 0x01];
    payload.extend_from_slice(block);
    payload.resize(519, 0);
    let report = encode_config_payload(&payload, "per-key RGB")?;
    record_config_write();
    device
        .send_feature_report(&report)
        .map_err(|error| format!("per-key RGB streaming write failed: {error}"))
}

/// Write wired macro table chunks (`command 0x05`, 512-byte chunks) per M HUB `setMacro`.
pub(crate) fn send_macro_block(device: &hidapi::HidDevice, payload: &[u8]) -> Result<(), String> {
    let mut padded = vec![0u8; crate::protocol::RECEIVER_MACRO_TABLE_LEN];
    let copy_len = payload.len().min(padded.len());
    padded[..copy_len].copy_from_slice(&payload[..copy_len]);
    let total_chunks = padded.len().div_ceil(512).max(1) as u8;
    for (chunk_idx, chunk) in padded.chunks(512).enumerate() {
        let len_le = (chunk.len() as u16).to_le_bytes();
        let mut packet = vec![
            0x05,
            0x00,
            0x00,
            total_chunks,
            chunk_idx as u8,
            len_le[0],
            len_le[1],
        ];
        packet.extend_from_slice(chunk);
        packet.resize(519, 0);
        send_config_payload(device, &packet, "wired macro")?;
    }
    Ok(())
}

static LAST_CONFIG_WRITE: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

fn record_config_write() {
    let mut last = LAST_CONFIG_WRITE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    *last = Some(std::time::Instant::now());
}

fn encode_config_payload(payload: &[u8], label: &str) -> Result<Vec<u8>, String> {
    if payload.len() != 519 {
        return Err(format!(
            "refusing to write unexpected {label} payload size {}",
            payload.len()
        ));
    }
    let mut report = vec![0u8; 520];
    report[0] = report_id();
    report[1..].copy_from_slice(payload);
    Ok(report)
}

fn send_config_payload(
    device: &hidapi::HidDevice,
    payload: &[u8],
    label: &str,
) -> Result<(), String> {
    let report = encode_config_payload(payload, label)?;
    let mut last = LAST_CONFIG_WRITE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(previous) = *last {
        let since = previous.elapsed();
        if since < std::time::Duration::from_millis(1200) {
            std::thread::sleep(std::time::Duration::from_millis(1200) - since);
        }
    }
    *last = Some(std::time::Instant::now());
    device
        .send_feature_report(&report)
        .map_err(|error| format!("{label} write failed: {error}"))
}
