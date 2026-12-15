//! Framing for the G75 Pro 2.4 GHz receiver protocol.
//!
//! The request and packet layout are ported from the community MchoseBar
//! implementation. The macro table codec remains provisional: its structure
//! is inferred from K99 V2 research and must be confirmed against G75 Pro.

pub(crate) const REPORT_ID: u8 = 0x13;
pub(crate) const REPORT_LEN: usize = 19;
pub(crate) const MACRO_READ_COMMAND: u8 = 0x43;
const CHUNK_LEN: usize = 14;
pub(crate) const MACRO_TABLE_LEN: usize = 512;

pub(crate) fn read_request(command: u8) -> [u8; REPORT_LEN + 1] {
    let mut packet = [0u8; REPORT_LEN + 1];
    packet[0] = REPORT_ID;
    packet[1] = command;
    packet[2] = 0x01;
    packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
    packet
}

pub(crate) fn key_layer_read_request(layer: u8) -> Result<[u8; REPORT_LEN + 1], String> {
    if layer > 2 {
        return Err("Receiver key layer must be 0, 1, or 2.".into());
    }
    let mut packet = read_request(0x41);
    packet[4] = layer << 4;
    packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
    Ok(packet)
}

pub(crate) fn write_packets(command: u8, layer: u8, payload: &[u8]) -> Vec<[u8; REPORT_LEN + 1]> {
    payload
        .chunks(CHUNK_LEN)
        .enumerate()
        .map(|(sequence, chunk)| {
            let mut packet = [0u8; REPORT_LEN + 1];
            packet[0] = REPORT_ID;
            packet[1] = command;
            packet[2] = payload.len().div_ceil(CHUNK_LEN) as u8;
            packet[3] = sequence as u8;
            let mut length = chunk.len() as u8;
            if command == 0x01 {
                length |= (layer & 0x0f) << 4;
            } else if command == 0x03 {
                length |= (((sequence * CHUNK_LEN) / 512) as u8) << 4;
            }
            packet[4] = length;
            packet[5..5 + chunk.len()].copy_from_slice(chunk);
            packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
            packet
        })
        .collect()
}

/// Provisional K99 V2-style macro table encoder. Macro slots contain a
/// little-endian directory followed by length-prefixed UTF-8 names and 4-byte
/// key events. G75 Pro receiver compatibility is not yet verified.
pub(crate) fn provisional_macro_table(name: &str) -> Result<Vec<u8>, String> {
    let name = name.as_bytes();
    if !(2..=15).contains(&name.len()) {
        return Err("Test macro name must be 2–15 UTF-8 bytes.".into());
    }
    // A harmless, unassigned two-event A tap, with a 50 ms gap.
    let body_len = 1 + name.len() + 8;
    let mut table = vec![0u8; 4 + body_len];
    table[..2].copy_from_slice(&4u16.to_le_bytes());
    table[2..4].copy_from_slice(&(body_len as u16).to_le_bytes());
    table[4] = name.len() as u8;
    table[5..5 + name.len()].copy_from_slice(name);
    let event_at = 5 + name.len();
    table[event_at..event_at + 4].copy_from_slice(&[0, 0, 50, 4]);
    table[event_at + 4..event_at + 8].copy_from_slice(&[0x80, 0, 0, 4]);
    Ok(table)
}

pub(crate) fn parse_packet(raw: &[u8], expected_command: u8) -> Result<ReceiverPacket, String> {
    let packet = parse_packet_any(raw)?;
    if packet.command != expected_command {
        return Err(format!(
            "Receiver reply command mismatch: expected 0x{expected_command:02X}, got 0x{:02X}.",
            packet.command
        ));
    }
    Ok(packet)
}

pub(crate) fn parse_packet_any(raw: &[u8]) -> Result<ReceiverPacket, String> {
    let has_report_id = raw.first() == Some(&REPORT_ID) && raw.len() > REPORT_LEN;
    let data = if has_report_id { &raw[1..] } else { raw };
    if data.len() < REPORT_LEN {
        return Err(format!(
            "Receiver reply is short: got {} bytes after report ID; expected {REPORT_LEN}.",
            data.len()
        ));
    }
    let count = usize::from(data[1]);
    let sequence = usize::from(data[2]);
    let length = usize::from(data[3]);
    if (count == 0 && (sequence != 0 || length != 0))
        || (count > 0 && sequence >= count)
        || length > CHUNK_LEN
    {
        return Err(format!(
            "Receiver packet header is invalid (count={count}, sequence={sequence}, payload={length})."
        ));
    }
    let expected_checksum = if has_report_id {
        checksum(&raw[..REPORT_LEN])
    } else {
        let mut sum = REPORT_ID;
        for byte in &data[..REPORT_LEN - 1] {
            sum = sum.wrapping_add(*byte);
        }
        sum
    };
    if data[REPORT_LEN - 1] != expected_checksum {
        return Err(format!(
            "Receiver reply checksum mismatch: expected 0x{expected_checksum:02X}, got 0x{:02X}.",
            data[REPORT_LEN - 1]
        ));
    }
    Ok(ReceiverPacket {
        command: data[0],
        count,
        sequence,
        payload: data[4..4 + length].to_vec(),
        raw: data[..REPORT_LEN].to_vec(),
    })
}

#[derive(Debug)]
pub(crate) struct ReceiverPacket {
    pub(crate) command: u8,
    pub(crate) count: usize,
    pub(crate) sequence: usize,
    pub(crate) payload: Vec<u8>,
    pub(crate) raw: Vec<u8>,
}

pub(crate) fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}
