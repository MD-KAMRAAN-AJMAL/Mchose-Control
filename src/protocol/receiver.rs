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
    let total_chunks = payload.len().div_ceil(CHUNK_LEN);
    payload
        .chunks(CHUNK_LEN)
        .enumerate()
        .map(|(sequence, chunk)| {
            let mut packet = [0u8; REPORT_LEN + 1];
            packet[0] = REPORT_ID;
            packet[1] = command;
            packet[2] = total_chunks as u8;
            packet[3] = sequence as u8;
            let layer_bits = (layer & 0x0f) << 4;
            let mut length = 14u8;
            if command == 0x03 {
                length = ((sequence * CHUNK_LEN / 512) as u8) << 4 | chunk.len() as u8;
            } else if sequence + 1 == total_chunks {
                match command {
                    // M HUB trims the final packet of key/RGB/lighting tables
                    // to the last non-zero byte; an all-zero tail records 0.
                    0x01 | 0x06 | 0x09 => {
                        length = match chunk.iter().rposition(|byte| *byte != 0) {
                            Some(last) => {
                                (CHUNK_LEN - chunk.len() + 1 + last) as u8
                                    | if command == 0x01 { layer_bits } else { 0 }
                            }
                            None => 0,
                        };
                    }
                    0x04 => length = chunk.len() as u8,
                    _ => {}
                }
            } else if command == 0x01 {
                length |= layer_bits;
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
    // Both frame shapes carry the same checksum: report ID plus the 18 data bytes.
    let expected_checksum = checksum(&data[..REPORT_LEN - 1]).wrapping_add(REPORT_ID);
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
    fn packet_parser_accepts_bare_and_report_id_frames_with_the_same_checksum() {
        let mut bare = [0u8; REPORT_LEN];
        bare[0] = MACRO_READ_COMMAND;
        bare[1] = 1;
        bare[3] = 3;
        bare[4..7].copy_from_slice(&[1, 2, 3]);
        bare[REPORT_LEN - 1] = checksum(&bare[..REPORT_LEN - 1]).wrapping_add(REPORT_ID);

        let parsed = parse_packet_any(&bare).expect("bare 19-byte frame should parse");
        assert_eq!(parsed.command, MACRO_READ_COMMAND);
        assert_eq!(parsed.payload, vec![1, 2, 3]);

        let mut prefixed = [0u8; REPORT_LEN + 1];
        prefixed[0] = REPORT_ID;
        prefixed[1..].copy_from_slice(&bare);
        let parsed = parse_packet_any(&prefixed).expect("prefixed 20-byte frame should parse");
        assert_eq!(parsed.command, MACRO_READ_COMMAND);
        assert_eq!(parsed.payload, vec![1, 2, 3]);

        prefixed[REPORT_LEN] ^= 0x01;
        assert!(parse_packet_any(&prefixed).is_err());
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
        // An all-zero final chunk is encoded with a zero length byte.
        let group_b_colors = vec![0u8; 483];
        let group_b_packets = write_packets(0x09, 0, &group_b_colors);
        assert_eq!(group_b_packets.len(), 35);
        assert_eq!(group_b_packets[34][4], 0);
        // A non-zero byte in a short final chunk uses the padded 14-byte end.
        let mut short_colors = vec![0u8; 483];
        short_colors[476] = 0x33;
        let short_packets = write_packets(0x09, 0, &short_colors);
        assert_eq!(short_packets[34][4], 8);
    }

    #[test]
    fn macro_write_packets_cover_page_zero_and_chunk_lengths() {
        let payload = vec![0u8; MACRO_TABLE_LEN];
        let packets = write_packets(0x03, 0, &payload);
        assert_eq!(packets.len(), 37);
        for packet in &packets[..36] {
            assert_eq!(packet[4], 14);
        }
        assert_eq!(packets[36][4], 8);
        for packet in packets {
            assert_eq!(packet[REPORT_LEN], checksum(&packet[..REPORT_LEN]));
        }
    }

    #[test]
    fn key_write_trims_trailing_zero_bytes_on_last_packet_with_layer_bits() {
        let mut payload = vec![0u8; 512];
        payload[504] = 1;
        let packets = write_packets(0x01, 1, &payload);
        assert_eq!(packets.len(), 37);
        assert_eq!(packets[0][4], 0x1e);
        // 8-byte final chunk ending after byte 0: 14 - (8 - 1 - 0) = 7, plus layer 1.
        assert_eq!(packets[36][4], 0x17);
        for packet in packets {
            assert_eq!(packet[REPORT_LEN], checksum(&packet[..REPORT_LEN]));
        }

        let all_zero_tail = write_packets(0x01, 2, &vec![0u8; 512]);
        assert_eq!(all_zero_tail[35][4], 0x2e);
        assert_eq!(all_zero_tail[36][4], 0);
    }

    #[test]
    fn rgb_and_diy_write_packets_do_not_trim_other_commands() {
        let mut rgb = vec![0u8; 378];
        rgb[377] = 1;
        let rgb_packets = write_packets(0x06, 2, &rgb);
        assert_eq!(rgb_packets.len(), 27);
        assert_eq!(rgb_packets[26][4], 14);

        let mut diy = vec![0u8; 30];
        diy[29] = 1;
        let diy_packets = write_packets(0x02, 0, &diy);
        assert_eq!(diy_packets.len(), 3);
        assert_eq!(diy_packets[2][4], 14);
        assert_eq!(diy_packets[2][5], 0);
        assert_eq!(diy_packets[2][6], 1);
        assert_eq!(
            diy_packets[2][REPORT_LEN],
            checksum(&diy_packets[2][..REPORT_LEN])
        );
    }

    #[test]
    fn group_b_key_layer_packets_carry_layer_bits_on_every_packet() {
        let mut payload = vec![0u8; 510];
        payload[504..508].copy_from_slice(&[0, 0, 0, 0]);
        payload[508..].copy_from_slice(&[0x5a, 0xa5]);
        let packets = write_packets(0x01, 2, &payload);
        assert_eq!(packets.len(), 37);
        for packet in &packets[..36] {
            assert_eq!(packet[4], 14 | (2 << 4));
        }
        assert_eq!(packets[36][4], 14 | (2 << 4));
        for packet in packets {
            assert_eq!(packet[REPORT_LEN], checksum(&packet[..REPORT_LEN]));
        }
    }
}
