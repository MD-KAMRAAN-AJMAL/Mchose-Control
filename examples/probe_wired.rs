//! Read-only probe for the community-documented 258A:010C feature protocol.
//! It sends GET-style query headers only; it never writes settings.
use hidapi::HidApi;
use std::{thread::sleep, time::Duration};

fn read_block(dev: &hidapi::HidDevice, query: [u8; 7], data_len: usize) -> Result<Vec<u8>, String> {
    for attempt in 1..=6 {
        let mut request = vec![0u8; 520];
        request[0] = 0x06;
        request[1..8].copy_from_slice(&query);
        dev.send_feature_report(&request)
            .map_err(|e| format!("feature query send failed: {e}"))?;
        sleep(Duration::from_millis(100 + attempt * 20));
        let mut response = vec![0u8; 520];
        response[0] = 0x06;
        let n = dev
            .get_feature_report(&mut response)
            .map_err(|e| format!("feature read failed: {e}"))?;
        if n >= 8 + data_len && response[1..8] == query {
            return Ok(response[8..8 + data_len].to_vec());
        }
        eprintln!(
            "attempt {attempt}: {n} bytes, prefix {:02x?}",
            &response[..n.min(20)]
        );
    }
    Err("device did not echo the documented read header".into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c && d.usage_page() == 0xff00)
        .ok_or("no 258A:010C vendor HID collection (FF00) found")?;
    eprintln!(
        "Read-only query target: {} / {} / {:04X}:{:04X}, usage {:04X}:{:04X}",
        info.manufacturer_string().unwrap_or("unknown"),
        info.product_string().unwrap_or("unknown"),
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage()
    );
    let dev = api.open_path(info.path())?;

    match read_block(&dev, [0x87, 0, 0, 1, 0, 2, 0], 2) {
        Ok(data) => eprintln!(
            "battery query replied: level={}%, status=0x{:02X}",
            data[0], data[1]
        ),
        Err(e) => eprintln!("battery query: {e}"),
    }
    match read_block(&dev, [0x84, 0, 0, 1, 0, 0x80, 0], 128) {
        Ok(data) => eprintln!(
            "performance query replied: {} bytes, first 16={:02x?}",
            data.len(),
            &data[..16]
        ),
        Err(e) => eprintln!("performance query: {e}"),
    }
    Ok(())
}
