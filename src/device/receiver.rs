use crate::device::BLUETOOTH_DISABLED_MESSAGE;
use hidapi::{HidApi, HidDevice};
use std::sync::Mutex;

const VENDOR_ID: u16 = 0x41e4;
const PRODUCT_ID: u16 = 0x2001;
const USAGE_PAGE: u16 = 0xff02;
const KEYBOARD_USAGE_PAGE: u16 = 0x0001;
const KEYBOARD_USAGE: u16 = 0x0006;

struct CachedReceiver {
    _api: HidApi,
    device: HidDevice,
    label: String,
}

static RECEIVER_CACHE: Mutex<Option<CachedReceiver>> = Mutex::new(None);

pub(crate) fn invalidate_receiver_cache() {
    *RECEIVER_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Reuse the open 2.4 GHz receiver `HidDevice` across serialized transactions
/// to avoid repeated `HidApi::new()` enumeration and `open_path()` calls. Any
/// forced Bluetooth override still fails closed immediately, and any error
/// drops the cached handle so disconnects or transport switches recover cleanly.
pub(crate) fn with_receiver<T>(
    f: impl FnOnce(&HidDevice, &str) -> Result<T, String>,
) -> Result<T, String> {
    if force_bluetooth_transport() {
        invalidate_receiver_cache();
        return Err(BLUETOOTH_DISABLED_MESSAGE.to_string());
    }
    let mut cache = RECEIVER_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.is_none() {
        let (api, device, label) = open_receiver()?;
        *cache = Some(CachedReceiver {
            _api: api,
            device,
            label,
        });
    }
    let entry = cache.as_ref().expect("just populated");
    let result = f(&entry.device, &entry.label);
    if result.is_err() {
        *cache = None;
    }
    result
}

fn forced_transport() -> Option<String> {
    std::env::var("MCHOSE_TRANSPORT")
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
}

fn force_receiver_transport() -> bool {
    matches!(
        forced_transport().as_deref(),
        Some("receiver" | "dongle" | "24g" | "wireless")
    )
}

fn force_bluetooth_transport() -> bool {
    matches!(
        forced_transport().as_deref(),
        Some("bluetooth" | "ble" | "bt")
    )
}

/// Send one HID output report. Avoid `hidapi::HidDevice::send_output_report`
/// here: its Windows-native backend sizes the transfer buffer from
/// `FeatureReportByteLength`, which is 0 on the MCHOSE receiver interface.
/// `write()` uses `OutputReportByteLength` (20 on the 2.4 GHz receiver).
pub(crate) fn send_hid_output_report(
    device: &HidDevice,
    data: &[u8],
) -> Result<(), hidapi::HidError> {
    device.write(data).map(|_| ())
}

pub(crate) fn open_receiver() -> Result<(HidApi, HidDevice, String), String> {
    // Bluetooth configuration is temporarily disabled because BLE read replies
    // drop most packets and repeated requests can lag keyboard input. A dongle
    // can stay plugged in while the keyboard is in Bluetooth mode, so when a
    // Bluetooth G75 Pro is present refuse to guess and explain how to reconnect.
    if force_bluetooth_transport()
        || (!force_receiver_transport() && crate::device::has_bluetooth_device())
    {
        return Err(BLUETOOTH_DISABLED_MESSAGE.to_string());
    }
    let api = HidApi::new().map_err(|error| format!("HID initialization failed: {error}"))?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == PRODUCT_ID
                && info.usage_page() == USAGE_PAGE
        })
        .collect();
    if candidates.is_empty() {
        return Err(format!(
            "No MCHOSE 2.4 GHz receiver found ({VENDOR_ID:04X}:{PRODUCT_ID:04X}, usage page {USAGE_PAGE:04X})."
        ));
    }
    if candidates.len() != 1 {
        return Err(format!(
            "Found {} matching MCHOSE receiver interfaces; refusing to guess which one to query.",
            candidates.len()
        ));
    }
    let info = candidates[0];
    let label = format!(
        "Target: {} / {} / {:04X}:{:04X}, interface {}, usage {:04X}:{:04X}",
        info.manufacturer_string().unwrap_or("unknown"),
        info.product_string().unwrap_or("unknown"),
        info.vendor_id(),
        info.product_id(),
        info.interface_number(),
        info.usage_page(),
        info.usage()
    );
    let device = api
        .open_path(info.path())
        .map_err(|error| format!("{label}\nOpen failed: {error}"))?;
    Ok((api, device, label))
}

pub(crate) fn open_receiver_keyboard_inputs() -> Result<(HidApi, Vec<HidDevice>, String), String> {
    if force_bluetooth_transport()
        || (!force_receiver_transport() && crate::device::has_bluetooth_device())
    {
        return Err(BLUETOOTH_DISABLED_MESSAGE.to_string());
    }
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
            "No receiver keyboard input collection found (usage {:04X}:{:04X}).",
            KEYBOARD_USAGE_PAGE, KEYBOARD_USAGE
        ));
    }
    let mut devices = Vec::new();
    let mut labels = Vec::new();
    for info in candidates {
        let label = format!(
            "interface {} usage {:04X}:{:04X}",
            info.interface_number(),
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
            "Could not open any receiver keyboard input collection: {}.",
            labels.join("; ")
        ));
    }
    Ok((api, devices, labels.join("; ")))
}
