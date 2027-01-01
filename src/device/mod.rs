mod bluetooth;
mod discovery;
mod receiver;
mod transport;

pub(crate) const WIRED_VENDOR_ID: u16 = 0x258a;
pub(crate) const WIRED_PRODUCT_ID: u16 = 0x010c;
pub(crate) const WIRED_USAGE_PAGE: u16 = 0xff00;
pub(crate) const RECEIVER_VENDOR_ID: u16 = 0x41e4;
pub(crate) const RECEIVER_PRODUCT_ID: u16 = 0x2001;
pub(crate) const RECEIVER_USAGE_PAGE: u16 = 0xff02;
pub(crate) const BLUETOOTH_VENDOR_ID: u16 = 0x3554;
pub(crate) const BLUETOOTH_PRODUCT_ID: u16 = 0xfa07;

pub(crate) use bluetooth::{BLUETOOTH_DISABLED_MESSAGE, has_bluetooth_device};
pub(crate) use discovery::{DeviceSummary, scan_devices, select_active_device};
pub(crate) use receiver::{
    invalidate_receiver_cache, open_receiver, open_receiver_keyboard_inputs,
    send_hid_output_report, with_receiver,
};
pub(crate) use transport::{
    has_wired_device, open_wired_device, set_wired_present, with_wired_device,
};
