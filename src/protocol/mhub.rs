use hidapi::HidDevice;
use std::sync::atomic::{AtomicU8, Ordering};

const REPORT_ID: u8 = 0x4d;
const MAX_PACKET_LENGTH: usize = 31;
static NEXT_SEQUENCE: AtomicU8 = AtomicU8::new(0);

/// Read one M HUB Qhw channel command. This command channel is distinct from
/// the verified K99-style 0x06 feature report protocol.
pub(crate) fn read_command(
    device: &HidDevice,
    command: u16,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    if data.len() > MAX_PACKET_LENGTH - 8 {
        return Err(format!(
            "M HUB read payload is too large: {} bytes",
            data.len()
        ));
    }
    let mut report = vec![0u8; MAX_PACKET_LENGTH + 1];
    let sequence = NEXT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    report[0] = REPORT_ID;
    report[1] = 1; // version
    report[2] = 3; // request flags
    report[3] = data.len() as u8;
    report[4..6].copy_from_slice(&command.to_le_bytes());
    report[6] = 0; // business code
    report[7] = sequence;
    report[8..8 + data.len()].copy_from_slice(data);
    report[8 + data.len()] = report[2..8 + data.len()]
        .iter()
        .fold(0, |sum, byte| sum ^ byte);

    crate::device::send_hid_output_report(device, &report)
        .map_err(|error| format!("M HUB read command 0x{command:04X} send failed: {error}"))?;
    std::thread::sleep(std::time::Duration::from_millis(80));
    let mut response = vec![0u8; MAX_PACKET_LENGTH + 1];
    response[0] = REPORT_ID;
    let received = read_input_report(device, &mut response, command)?;
    if received < 9 || response[0] != REPORT_ID {
        return Err(format!(
            "M HUB read command 0x{command:04X} returned only {received} bytes."
        ));
    }
    let length = usize::from(response[3]);
    if response[1] != 1
        || u16::from_le_bytes([response[4], response[5]]) != command
        || response[7] != sequence
        || length + 9 > received
    {
        return Err(format!(
            "M HUB reply did not match command 0x{command:04X}: {:02x?}",
            &response[..received.min(16)]
        ));
    }
    let checksum = response[2..8 + length]
        .iter()
        .fold(0, |sum, byte| sum ^ byte);
    if response[8 + length] != checksum {
        return Err(format!(
            "M HUB reply checksum mismatch for command 0x{command:04X}."
        ));
    }
    Ok(response[8..8 + length].to_vec())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn read_input_report(
    device: &HidDevice,
    response: &mut [u8],
    command: u16,
) -> Result<usize, String> {
    device
        .get_input_report(response)
        .map_err(|error| format!("M HUB read command 0x{command:04X} receive failed: {error}"))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_input_report(
    _device: &HidDevice,
    _response: &mut [u8],
    command: u16,
) -> Result<usize, String> {
    Err(format!(
        "M HUB input report reads (0x{command:04X}) are not supported by the native HID backend on this platform."
    ))
}
