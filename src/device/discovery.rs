use super::{
    BLUETOOTH_PRODUCT_ID, BLUETOOTH_VENDOR_ID, RECEIVER_PRODUCT_ID, RECEIVER_USAGE_PAGE,
    RECEIVER_VENDOR_ID, WIRED_PRODUCT_ID, WIRED_USAGE_PAGE, WIRED_VENDOR_ID,
};
use hidapi::HidApi;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct DeviceSummary {
    pub(crate) vendor_id: u16,
    pub(crate) product_id: u16,
    pub(crate) manufacturer: String,
    pub(crate) product: String,
    pub(crate) serial: String,
    pub(crate) collections: usize,
    pub(crate) usages: String,
    pub(crate) permission: String,
}

impl DeviceSummary {
    pub(crate) fn is_bluetooth_g75(&self) -> bool {
        self.vendor_id == BLUETOOTH_VENDOR_ID && self.product_id == BLUETOOTH_PRODUCT_ID
    }

    pub(crate) fn is_receiver_g75(&self) -> bool {
        self.vendor_id == RECEIVER_VENDOR_ID && self.product_id == RECEIVER_PRODUCT_ID
    }

    pub(crate) fn is_wired_g75(&self) -> bool {
        self.vendor_id == WIRED_VENDOR_ID && self.product_id == WIRED_PRODUCT_ID
    }
}

/// Pick the device the services will actually talk to. Wired takes precedence,
/// then Bluetooth (temporarily disabled) while a dongle may remain enumerated,
/// then the 2.4 GHz receiver. Unmatched HID devices (for example virtual machine
/// HID devices) must not shadow a real MCHOSE keyboard in the Device overview.
pub(crate) fn select_active_device(devices: &[DeviceSummary]) -> Option<&DeviceSummary> {
    devices
        .iter()
        .find(|device| device.is_wired_g75())
        .or_else(|| devices.iter().find(|device| device.is_bluetooth_g75()))
        .or_else(|| devices.iter().find(|device| device.is_receiver_g75()))
        .or_else(|| devices.first())
}

type DeviceKey = (u16, u16, String, String, String);
type UsageEntry = (i32, u16, u16);

pub(crate) fn scan_devices() -> Vec<DeviceSummary> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let mut grouped: BTreeMap<DeviceKey, BTreeSet<UsageEntry>> = BTreeMap::new();
    for d in api.device_list() {
        if d.vendor_id() == 0 || d.vendor_id() == 0x05ac {
            continue;
        }
        let key = (
            d.vendor_id(),
            d.product_id(),
            d.manufacturer_string()
                .unwrap_or("Unknown manufacturer")
                .to_string(),
            d.product_string().unwrap_or("USB HID device").to_string(),
            d.serial_number().unwrap_or("Not provided").to_string(),
        );
        grouped
            .entry(key)
            .or_default()
            .insert((d.interface_number(), d.usage_page(), d.usage()));
    }
    let devices: Vec<DeviceSummary> = grouped
        .into_iter()
        .map(
            |((vendor_id, product_id, manufacturer, product, serial), usage_records)| {
                let usages = usage_records
                    .iter()
                    .map(|(_, page, usage)| format!("{:04X}:{:04X}", page, usage))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
                    .join(" · ");
                let is_bluetooth =
                    vendor_id == BLUETOOTH_VENDOR_ID && product_id == BLUETOOTH_PRODUCT_ID;
                let permission = if is_bluetooth {
                    "Bluetooth disabled · low reliability · use 2.4 GHz receiver or USB-C"
                        .to_string()
                } else if (vendor_id == WIRED_VENDOR_ID && product_id == WIRED_PRODUCT_ID)
                    || (vendor_id == RECEIVER_VENDOR_ID && product_id == RECEIVER_PRODUCT_ID)
                {
                    let target_page = if vendor_id == RECEIVER_VENDOR_ID {
                        RECEIVER_USAGE_PAGE
                    } else {
                        WIRED_USAGE_PAGE
                    };
                    usage_records
                        .iter()
                        .find(|(_, page, _)| *page == target_page)
                        .and_then(|(interface, _, _)| {
                            api.device_list().find(|d| {
                                d.vendor_id() == vendor_id
                                    && d.product_id() == product_id
                                    && d.interface_number() == *interface
                                    && d.usage_page() == target_page
                            })
                        })
                        .map(|d| match api.open_path(d.path()) {
                            Ok(_) if vendor_id == RECEIVER_VENDOR_ID => {
                                let model = if crate::model::active_is_detected() {
                                    crate::model::active().display_name
                                } else {
                                    "MCHOSE keyboard"
                                };
                                format!("2.4 GHz receiver open · {model}")
                            }
                            Ok(_) => {
                                "Vendor HID open · shared USB ID; model protocol checked separately"
                                    .to_string()
                            }
                            Err(_) => hid_access_error().to_string(),
                        })
                        .unwrap_or_else(|| "Vendor HID collection not available".to_string())
                } else {
                    "HID device found · MCHOSE protocol not matched".to_string()
                };
                DeviceSummary {
                    vendor_id,
                    product_id,
                    manufacturer,
                    product,
                    serial,
                    collections: usage_records.len(),
                    usages,
                    permission,
                }
            },
        )
        .collect();
    let wired_present = api.device_list().any(|d| {
        d.vendor_id() == WIRED_VENDOR_ID
            && d.product_id() == WIRED_PRODUCT_ID
            && d.usage_page() == WIRED_USAGE_PAGE
    });
    let receiver_present = api.device_list().any(|d| {
        d.vendor_id() == RECEIVER_VENDOR_ID
            && d.product_id() == RECEIVER_PRODUCT_ID
            && d.usage_page() == RECEIVER_USAGE_PAGE
    });
    let bt_present = api
        .device_list()
        .any(|d| d.vendor_id() == BLUETOOTH_VENDOR_ID && d.product_id() == BLUETOOTH_PRODUCT_ID);
    crate::device::set_wired_present(wired_present);
    if !receiver_present || bt_present {
        crate::device::invalidate_receiver_cache();
    }
    devices
}

#[cfg(target_os = "macos")]
fn hid_access_error() -> &'static str {
    "macOS denied vendor HID access · Input Monitoring permission required"
}
#[cfg(target_os = "windows")]
fn hid_access_error() -> &'static str {
    "Could not open vendor HID · check device driver or other software access"
}
#[cfg(target_os = "linux")]
fn hid_access_error() -> &'static str {
    "Could not open vendor HID · check udev access rules and device permissions"
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn hid_access_error() -> &'static str {
    "Could not open vendor HID on this platform"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(vendor_id: u16, product_id: u16, product: &str) -> DeviceSummary {
        DeviceSummary {
            vendor_id,
            product_id,
            manufacturer: "Test".into(),
            product: product.into(),
            serial: "".into(),
            collections: 1,
            usages: String::new(),
            permission: String::new(),
        }
    }

    #[test]
    fn active_device_prefers_mchose_transports_over_unmatched_hid() {
        let vm = summary(0x0e0f, 0x0003, "VMware Virtual USB Keyboard");
        let receiver = summary(0x41e4, 0x2001, "MCHOSE 2.4G Wireless");
        let wired = summary(0x258a, 0x010c, "Gaming Keyboard");
        let bluetooth = summary(0x3554, 0xfa07, "MCHOSE G75 5.0");

        let receiver_first = [
            vm.clone(),
            receiver.clone(),
            wired.clone(),
            bluetooth.clone(),
        ];
        assert!(select_active_device(&receiver_first).is_some_and(|d| d.is_wired_g75()));

        let disabled_bt_with_dongle = [vm.clone(), receiver.clone(), bluetooth.clone()];
        assert!(
            select_active_device(&disabled_bt_with_dongle).is_some_and(|d| d.is_bluetooth_g75())
        );

        let dongle_only = [vm.clone(), receiver.clone()];
        assert!(select_active_device(&dongle_only).is_some_and(|d| d.is_receiver_g75()));

        let unmatched_only = [vm.clone()];
        assert!(
            select_active_device(&unmatched_only)
                .is_some_and(|d| d.vendor_id == 0x0e0f && d.product_id == 0x0003)
        );
        assert!(select_active_device(&[]).is_none());
    }
}
