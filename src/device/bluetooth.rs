use super::{BLUETOOTH_PRODUCT_ID, BLUETOOTH_VENDOR_ID};
use hidapi::HidApi;

/// MCHOSE keyboards over Bluetooth Low Energy HID (macOS exposes `3554:FA07`,
/// `MCHOSE G75 5.0`).
///
/// Bluetooth configuration is temporarily disabled: live probing showed this
/// keyboard drops most BLE notifications in multi-packet vendor read replies
/// (only a few packets per request arrive, with no protocol-level way to ask
/// for missing sequences). Rebuilding replies with repeated requests made
/// syncs slow/unreliable and competed with keyboard input, causing lags and
/// dropped keystrokes. We still detect the BLE device so the UI can explain
/// why Bluetooth mode is disabled.
pub(crate) const BLUETOOTH_DISABLED_MESSAGE: &str = "Bluetooth mode is temporarily disabled because Bluetooth is unreliable on this keyboard (settings reads drop packets and can lag typing). Connect this keyboard over its 2.4 GHz receiver or USB-C.";

pub(crate) fn has_bluetooth_device() -> bool {
    let Ok(api) = HidApi::new() else {
        return false;
    };
    api.device_list().any(|info| {
        info.vendor_id() == BLUETOOTH_VENDOR_ID && info.product_id() == BLUETOOTH_PRODUCT_ID
    })
}
