pub(crate) fn read_vendor_block(
    device: &hidapi::HidDevice,
    header: [u8; 7],
    length: usize,
) -> Result<Vec<u8>, String> {
    use std::{thread::sleep, time::Duration};
    let mut previous: Option<Vec<u8>> = None;
    for _ in 0..6 {
        let mut request = vec![0u8; 520];
        request[0] = 0x06;
        request[1..8].copy_from_slice(&header);
        device
            .send_feature_report(&request)
            .map_err(|error| format!("query send failed: {error}"))?;
        sleep(Duration::from_millis(160));
        let mut response = vec![0u8; 520];
        response[0] = 0x06;
        let n = device
            .get_feature_report(&mut response)
            .map_err(|error| format!("query read failed: {error}"))?;
        if n < 8 + length || response[1..8] != header {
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
    if block.len() != 128 {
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
    if block.len() != 490 {
        return Err(format!(
            "refusing to write unexpected lighting block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x0a, 0x00, 0x00, 0x01, 0x00, 0x00, 0x02];
    payload.extend_from_slice(block);
    payload.extend_from_slice(&[0u8; 16]);
    payload.extend_from_slice(&[0x5a, 0xa5, 0, 0, 0, 0]);
    send_config_payload(device, &payload, "lighting")
}

pub(crate) fn send_key_layer_block(
    device: &hidapi::HidDevice,
    layer: u8,
    block: &[u8],
) -> Result<(), String> {
    if layer > 2 || block.len() != 452 {
        return Err("refusing to write invalid key layer or block size".into());
    }
    let mut payload = vec![0x03, layer, 0x00, 0x01, 0x00, 0xf8, 0x01];
    payload.extend_from_slice(block);
    payload.extend_from_slice(&[0u8; 58]);
    payload.extend_from_slice(&[0x5a, 0xa5]);
    send_config_payload(device, &payload, "key mapping")
}

pub(crate) fn send_rgb_block(device: &hidapi::HidDevice, block: &[u8]) -> Result<(), String> {
    if block.len() != 378 {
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

fn send_config_payload(
    device: &hidapi::HidDevice,
    payload: &[u8],
    label: &str,
) -> Result<(), String> {
    if payload.len() != 519 {
        return Err(format!(
            "refusing to write unexpected {label} payload size {}",
            payload.len()
        ));
    }
    let mut report = vec![0u8; 520];
    report[0] = 0x06;
    report[1..].copy_from_slice(&payload);
    static LAST_WRITE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let mut last = LAST_WRITE.lock().unwrap_or_else(|error| error.into_inner());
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
