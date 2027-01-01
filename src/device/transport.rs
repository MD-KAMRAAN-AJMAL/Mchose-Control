use super::{WIRED_PRODUCT_ID, WIRED_USAGE_PAGE, WIRED_VENDOR_ID};
use hidapi::{HidApi, HidDevice};
use std::sync::Mutex;

struct CachedWired {
    _api: HidApi,
    device: HidDevice,
    label: String,
}

static WIRED_CACHE: Mutex<Option<CachedWired>> = Mutex::new(None);
static WIRED_PRESENT: Mutex<Option<bool>> = Mutex::new(None);

pub(crate) fn set_wired_present(present: bool) {
    let mut cached_present = WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner());
    let changed = *cached_present != Some(present);
    *cached_present = Some(present);
    if changed || !present {
        invalidate_wired_cache();
    }
}

pub(crate) fn invalidate_wired_cache() {
    *WIRED_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn has_wired_device() -> bool {
    if let Some(present) = *WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner()) {
        return present;
    }
    let Ok(api) = HidApi::new() else {
        return false;
    };
    let present = api.device_list().any(|d| {
        d.vendor_id() == WIRED_VENDOR_ID
            && d.product_id() == WIRED_PRODUCT_ID
            && d.usage_page() == WIRED_USAGE_PAGE
    });
    *WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(present);
    present
}

/// Reuse the open wired `HidDevice` across serialized transactions to avoid
/// repeated `HidApi::new()` enumeration and `open_path()` calls. Any error
/// invalidates both handle and presence caches so disconnects recover cleanly.
pub(crate) fn with_wired_device<T>(
    f: impl FnOnce(&HidDevice, &str) -> Result<T, String>,
) -> Result<T, String> {
    let mut cache = WIRED_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.is_none() {
        let (api, device, label) = open_wired_device().inspect_err(|_| {
            *WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        })?;
        *WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(true);
        *cache = Some(CachedWired {
            _api: api,
            device,
            label,
        });
    }
    let entry = cache.as_ref().expect("just populated");
    let result = f(&entry.device, &entry.label);
    if result.is_err() {
        *cache = None;
        *WIRED_PRESENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    result
}

pub(crate) fn open_wired_device() -> Result<(HidApi, HidDevice, String), String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == WIRED_VENDOR_ID
                && d.product_id() == WIRED_PRODUCT_ID
                && d.usage_page() == WIRED_USAGE_PAGE
        })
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
    if crate::model::apply_product_string(product).is_none() {
        crate::model::reset_active();
    }
    let device = api
        .open_path(info.path())
        .map_err(|e| format!("{label}\nOpen failed: {e}"))?;
    Ok((api, device, label))
}
