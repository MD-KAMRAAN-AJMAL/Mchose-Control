//! Framing for the G75 Pro 2.4 GHz receiver protocol.
//!
//! Verified against live MCHOSE G75 Pro 2.4 GHz hardware (`41E4:2001`),
//! Bluetooth LE (`3554:FA07`, later temporarily disabled in the app because
//! BLE read replies drop most packets), and M HUB's `G75_Pro` wireless driver.
//! Firmware ignores Layer 0 custom bindings and macros while `macSwitch`
//! (`perf[27]`) is non-zero, so the service forces and verifies `0` when
//! assigning Layer 0 bindings; physical remap (A→B) and macro playback were
//! confirmed on both the 2.4 GHz dongle and Bluetooth LE (see
//! `research/macro-profile-support.md`).

pub(crate) const REPORT_ID: u8 = 0x13;
pub(crate) const REPORT_LEN: usize = 19;
pub(crate) const MACRO_READ_COMMAND: u8 = 0x43;
const CHUNK_LEN: usize = 14;
pub(crate) const MACRO_TABLE_LEN: usize = 512;

/// Encode a receiver key-layer record for a stored macro reference.
/// The Compx receiver format uses command type 0x03, its UI execution mode
/// byte (1, 2, or 4), a fixed marker 0x01, and the macro index.
pub(crate) fn macro_key_record(macro_index: u8, ui_mode: u8) -> Result<[u8; 4], String> {
    if !matches!(ui_mode, 1 | 2 | 4) {
        return Err("Unsupported macro playback mode.".into());
    }
    Ok([0x03, ui_mode, 0x01, macro_index])
}

pub(crate) fn read_request(command: u8) -> [u8; REPORT_LEN + 1] {
    let mut packet = [0u8; REPORT_LEN + 1];
    packet[0] = REPORT_ID;
    packet[1] = command;
    packet[2] = 0x01;
    packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
    packet
}

/// Read page 0 (bytes 0..512) of the receiver macro table.
/// M HUB's unused `getMacro` string sets `YY = 0x10` (`10 03 02`), which
/// queries page 1 (`512..1024`) on the G75 Pro receiver and stays empty when
/// `0x03` writes page 0 (`YY = 0x0e`).
pub(crate) fn macro_table_read_request() -> [u8; REPORT_LEN + 1] {
    read_request(MACRO_READ_COMMAND)
}

pub(crate) fn key_layer_read_request(layer: u8) -> Result<[u8; REPORT_LEN + 1], String> {
    if layer > 2 {
        return Err("Receiver key layer must be 0, 1, or 2.".into());
    }
    Ok(probe_key_layer_read_request(layer))
}

/// Read-only diagnostic probe for key-layer indices beyond the documented
/// 0..=2 range. Never use this request as a template for writes.
pub(crate) fn probe_key_layer_read_request(layer: u8) -> [u8; REPORT_LEN + 1] {
    let mut packet = read_request(0x41);
    packet[4] = layer << 4;
    packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
    packet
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
            let total_chunks = payload.len().div_ceil(CHUNK_LEN);
            if matches!(command, 0x01 | 0x09) {
                // M HUB keeps full 14-byte chunks through key and lighting-color
                // tables and trims trailing zeros only on the final packet's YY.
                if sequence + 1 == total_chunks {
                    let trailing_zeros = chunk.iter().rev().take_while(|byte| **byte == 0).count();
                    length = 14u8.saturating_sub(trailing_zeros as u8);
                } else {
                    length = CHUNK_LEN as u8;
                }
                if command == 0x01 {
                    length |= (layer & 0x0f) << 4;
                }
            } else if command == 0x03 {
                length |= (((sequence * CHUNK_LEN) / 512) as u8) << 4;
            } else if command == 0x04 {
                length = if sequence + 1 == total_chunks {
                    chunk.len() as u8
                } else {
                    CHUNK_LEN as u8
                };
            }
            packet[4] = length;
            packet[5..5 + chunk.len()].copy_from_slice(chunk);
            packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);
            packet
        })
        .collect()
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
    let layer_or_page = data[3] >> 4;
    // The high nibble carries the key layer / macro page. The low nibble is
    // the payload length (M HUB replies use 0x1E for a 14-byte chunk).
    let length = usize::from(data[3] & 0x0f);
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
        layer_or_page,
        payload: data[4..4 + length].to_vec(),
        raw: data[..REPORT_LEN].to_vec(),
    })
}

#[derive(Debug)]
pub(crate) struct ReceiverPacket {
    pub(crate) command: u8,
    pub(crate) count: usize,
    pub(crate) sequence: usize,
    pub(crate) layer_or_page: u8,
    pub(crate) payload: Vec<u8>,
    pub(crate) raw: Vec<u8>,
}

pub(crate) fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_table_request_queries_page_zero_with_valid_checksum() {
        let packet = macro_table_read_request();
        assert_eq!(&packet[..7], &[0x13, 0x43, 0x01, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(packet[REPORT_LEN], checksum(&packet[..REPORT_LEN]));
    }

    #[test]
    fn key_write_uses_full_middle_chunks_like_m_hub() {
        let mut payload = vec![0; 512];
        payload[510..].copy_from_slice(&[0x5a, 0xa5]);

        let packets = write_packets(0x01, 1, &payload);

        assert_eq!(packets.len(), 37);
        assert_eq!(packets[0][4], 0x1e);
        assert_eq!(packets[1][4], 0x1e);
        assert_eq!(packets[2][4], 0x1e);
        assert_eq!(packets[36][4], 0x1e);
        for packet in packets {
            assert_eq!(packet[REPORT_LEN], checksum(&packet[..REPORT_LEN]));
        }
    }

    #[test]
    fn packet_parser_uses_low_nibble_for_payload_length() {
        let mut packet = [0u8; REPORT_LEN + 1];
        packet[0] = REPORT_ID;
        packet[1] = MACRO_READ_COMMAND;
        packet[2] = 37;
        packet[4] = 0x1e;
        packet[REPORT_LEN] = checksum(&packet[..REPORT_LEN]);

        let parsed = parse_packet_any(&packet).expect("M HUB macro reply should parse");

        assert_eq!(parsed.command, MACRO_READ_COMMAND);
        assert_eq!(parsed.count, 37);
        assert_eq!(parsed.sequence, 0);
        assert_eq!(parsed.layer_or_page, 1);
        assert_eq!(parsed.payload, vec![0; CHUNK_LEN]);
    }

    #[test]
    fn performance_and_light_color_write_packets_match_m_hub_yy() {
        let mut perf = vec![0u8; 128];
        perf[126..].copy_from_slice(&[0x5a, 0xa5]);
        let perf_packets = write_packets(0x04, 0, &perf);
        assert_eq!(perf_packets.len(), 10);
        assert_eq!(perf_packets[0][4], 14);
        assert_eq!(perf_packets[9][4], 2);

        let mut colors = vec![0u8; 490];
        colors[488] = 0x15;
        let color_packets = write_packets(0x09, 0, &colors);
        assert_eq!(color_packets.len(), 35);
        assert_eq!(color_packets[0][4], 14);
        assert_eq!(color_packets[34][4], 13);
    }
}
