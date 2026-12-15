use hidapi::{HidApi, HidDevice};

const VENDOR_ID: u16 = 0x41e4;
const PRODUCT_ID: u16 = 0x2001;
const USAGE_PAGE: u16 = 0xff02;

pub(crate) fn open_receiver() -> Result<(HidApi, HidDevice, String), String> {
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
