use hidapi::HidApi;

pub(crate) fn has_wired_device() -> bool {
    let Ok(api) = HidApi::new() else {
        return false;
    };
    api.device_list()
        .any(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c && d.usage_page() == 0xff00)
}

pub(crate) fn open_wired_device() -> Result<(HidApi, hidapi::HidDevice, String), String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c && d.usage_page() == 0xff00)
        .collect();
    if candidates.is_empty() {
        return Err("No 258A:010C vendor HID collection (FF00) found".into());
    }
    if candidates.len() != 1 {
        return Err(format!(
            "Found {} matching wired 258A:010C (FF00) HID interfaces; refusing to guess which device to write.",
            candidates.len()
        ));
    }
    let info = candidates[0];
    let product = info.product_string().unwrap_or("unknown");
    let label = format!(
        "Target: {} / {} / {:04X}:{:04X}, usage {:04X}:{:04X}",
        info.manufacturer_string().unwrap_or("unknown"),
        product,
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage()
    );
    // Model-specific wired descriptors are progressively named by product
    // string; the G75 Pro returns a generic USB product string, so an unmatched
    // string falls back to the verified G75 Pro profile.
    match crate::model::apply_product_string(product) {
        Some(_) => {}
        None => crate::model::reset_active(),
    }
    let device = api
        .open_path(info.path())
        .map_err(|e| format!("{label}\nOpen failed: {e}"))?;
    Ok((api, device, label))
}
