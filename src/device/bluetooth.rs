use hidapi::{HidApi, HidDevice};

/// MCHOSE G75 Pro over Bluetooth Low Energy HID.
///
/// macOS exposes the BLE HID device as `3554:FA07` ("MCHOSE G75 5.0"). Its
/// vendor collection (`FF02:0002`) uses the same report ID `0x13` packet
/// framing as the 2.4 GHz receiver, so all existing wireless service paths
/// work unchanged once opened through this module.
const VENDOR_ID: u16 = 0x3554;
const PRODUCT_ID: u16 = 0xfa07;
const USAGE_PAGE: u16 = 0xff02;
const VENDOR_USAGE: u16 = 0x0002;
const KEYBOARD_USAGE_PAGE: u16 = 0x0001;
const KEYBOARD_USAGE: u16 = 0x0006;

pub(crate) fn has_bluetooth_device() -> bool {
    let Ok(api) = HidApi::new() else {
        return false;
    };
    api.device_list().any(|info| {
        info.vendor_id() == VENDOR_ID
            && info.product_id() == PRODUCT_ID
            && info.usage_page() == USAGE_PAGE
            && info.usage() == VENDOR_USAGE
    })
}

pub(crate) fn open_bluetooth_device() -> Result<(HidApi, HidDevice, String), String> {
    let api = HidApi::new().map_err(|error| format!("HID initialization failed: {error}"))?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == PRODUCT_ID
                && info.usage_page() == USAGE_PAGE
                && info.usage() == VENDOR_USAGE
        })
        .collect();
    if candidates.is_empty() {
        return Err(format!(
            "No Bluetooth MCHOSE keyboard found ({VENDOR_ID:04X}:{PRODUCT_ID:04X}, usage page {USAGE_PAGE:04X})."
        ));
    }
    if candidates.len() != 1 {
        return Err(format!(
            "Found {} matching Bluetooth MCHOSE vendor interfaces; refusing to guess which one to query.",
            candidates.len()
        ));
    }
    let info = candidates[0];
    let label = format!(
        "Bluetooth · {} ({:04X}:{:04X})",
        info.product_string()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("MCHOSE G75 Pro"),
        info.vendor_id(),
        info.product_id()
    );
    let device = api
        .open_path(info.path())
        .map_err(|error| format!("{label}\nOpen failed: {error}"))?;
    Ok((api, device, label))
}

pub(crate) fn open_bluetooth_keyboard_inputs() -> Result<(HidApi, Vec<HidDevice>, String), String> {
    let api = HidApi::new().map_err(|error| format!("HID initialization failed: {error}"))?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == PRODUCT_ID
                && info.usage_page() == KEYBOARD_USAGE_PAGE
                && info.usage() == KEYBOARD_USAGE
        })
        .collect();
    if candidates.is_empty() {
        return Err(format!(
            "No Bluetooth keyboard input collection found (usage {:04X}:{:04X}).",
            KEYBOARD_USAGE_PAGE, KEYBOARD_USAGE
        ));
    }
    let mut devices = Vec::new();
    let mut labels = Vec::new();
    for info in candidates {
        let label = format!(
            "Bluetooth usage {:04X}:{:04X}",
            info.usage_page(),
            info.usage()
        );
        match api.open_path(info.path()) {
            Ok(device) => {
                devices.push(device);
                labels.push(label);
            }
            Err(error) => labels.push(format!("{label} unavailable: {error}")),
        }
    }
    if devices.is_empty() {
        return Err(format!(
            "Could not open any Bluetooth keyboard input collection: {}.",
            labels.join("; ")
        ));
    }
    Ok((api, devices, labels.join("; ")))
}
