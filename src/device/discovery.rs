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
        self.vendor_id == 0x3554 && self.product_id == 0xfa07
    }

    pub(crate) fn is_receiver_g75(&self) -> bool {
        self.vendor_id == 0x41e4 && self.product_id == 0x2001
    }

    pub(crate) fn is_wired_g75(&self) -> bool {
        self.vendor_id == 0x258a && self.product_id == 0x010c
    }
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
                let is_bluetooth = vendor_id == 0x3554 && product_id == 0xfa07;
                let permission = if is_bluetooth {
                    "Bluetooth disabled · low reliability · use 2.4 GHz receiver or USB-C"
                        .to_string()
                } else if (vendor_id == 0x258a && product_id == 0x010c)
                    || (vendor_id == 0x41e4 && product_id == 0x2001)
                {
                    let target_page = if vendor_id == 0x41e4 { 0xff02 } else { 0xff00 };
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
                            Ok(_) if vendor_id == 0x41e4 => {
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
    let wired_present = api
        .device_list()
        .any(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c && d.usage_page() == 0xff00);
    let receiver_present = api
        .device_list()
        .any(|d| d.vendor_id() == 0x41e4 && d.product_id() == 0x2001 && d.usage_page() == 0xff02);
    let bt_present = api
        .device_list()
        .any(|d| d.vendor_id() == 0x3554 && d.product_id() == 0xfa07);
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
