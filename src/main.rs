use gpui::{
    App, Application, Bounds, Context, FontWeight, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};
use hidapi::HidApi;
use std::collections::{BTreeMap, BTreeSet};

const BG: u32 = 0x0b0e13;
const PANEL: u32 = 0x141922;
const PANEL_2: u32 = 0x1a202a;
const BORDER: u32 = 0x252d39;
const TEXT: u32 = 0xf1f4f8;
const MUTED: u32 = 0x8b97a7;
const GREEN: u32 = 0x62d6b1;
const AMBER: u32 = 0xf1b969;

#[derive(Clone)]
struct DeviceSummary {
    vendor_id: u16,
    product_id: u16,
    manufacturer: String,
    product: String,
    serial: String,
    collections: usize,
    usages: String,
    permission: String,
}

fn scan_devices() -> Vec<DeviceSummary> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let mut grouped: BTreeMap<(u16, u16, String, String, String), BTreeSet<(i32, u16, u16)>> =
        BTreeMap::new();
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
    grouped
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
                let permission = if vendor_id == 0x258a && product_id == 0x010c {
                    usage_records
                        .iter()
                        .find(|(_, page, _)| *page == 0xff00)
                        .and_then(|(interface, _, _)| {
                            api.device_list().find(|d| {
                                d.vendor_id() == vendor_id
                                    && d.product_id() == product_id
                                    && d.interface_number() == *interface
                                    && d.usage_page() == 0xff00
                            })
                        })
                        .map(|d| match api.open_path(d.path()) {
                            Ok(_) => "Vendor HID access available · protocol still unverified"
                                .to_string(),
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
        .collect()
}

fn read_vendor_block(
    device: &hidapi::HidDevice,
    header: [u8; 7],
    length: usize,
) -> Result<Vec<u8>, String> {
    use std::{thread::sleep, time::Duration};
    let mut previous: Option<Vec<u8>> = None;
    for _ in 0..6 {
        let mut request = vec![0u8; 520];
        request[0] = 0x06;
        request[1..8].copy_from_slice(&header);
        device
            .send_feature_report(&request)
            .map_err(|error| format!("query send failed: {error}"))?;
        sleep(Duration::from_millis(160));
        let mut response = vec![0u8; 520];
        response[0] = 0x06;
        let n = device
            .get_feature_report(&mut response)
            .map_err(|error| format!("query read failed: {error}"))?;
        if n < 8 + length || response[1..8] != header {
            continue;
        }
        let data = response[8..8 + length].to_vec();
        let stale = data.len() >= 4 && data[..4] == header[..4];
        if stale {
            continue;
        }
        if previous.as_ref() == Some(&data) {
            return Ok(data);
        }
        previous = Some(data);
    }
    Err("no matching stable reply after 6 read attempts".into())
}

fn open_wired_device() -> Result<(HidApi, hidapi::HidDevice, String), String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let info = api
        .device_list()
        .find(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c && d.usage_page() == 0xff00)
        .ok_or("No 258A:010C vendor HID collection (FF00) found".to_string())?;
    let label = format!(
        "Target: {} / {} / {:04X}:{:04X}, usage {:04X}:{:04X}",
        info.manufacturer_string().unwrap_or("unknown"),
        info.product_string().unwrap_or("unknown"),
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage()
    );
    let device = api
        .open_path(info.path())
        .map_err(|e| format!("{label}\nOpen failed: {e}"))?;
    Ok((api, device, label))
}

fn probe_wired_device() -> Result<String, String> {
    let (_api, device, label) = open_wired_device()?;

    let mut output = vec![
        label,
        "Read-only queries; no configuration writes sent.".into(),
    ];
    let mut queries = vec![
        ("battery", [0x87, 0, 0, 1, 0, 2, 0], 2usize),
        ("performance", [0x84, 0, 0, 1, 0, 0x80, 0], 128usize),
        ("lighting colors", [0x8a, 0, 0, 1, 0, 0, 2], 490usize),
    ];
    for layer in 0..3 {
        queries.push((
            match layer {
                0 => "Default key layer",
                1 => "Fn key layer",
                _ => "Fn2 key layer",
            },
            [0x83, layer, 0, 1, 0, 0xf8, 1],
            452,
        ));
    }
    queries.push(("per-key RGB", [0x86, 0, 0, 1, 0, 0x7a, 1], 378));
    for (name, header, length) in queries {
        match read_vendor_block(&device, header, length) {
            Ok(data) => output.push(format!(
                "{name}: stable {length}-byte reply; first 16 bytes {:02x?}; final bytes {:02x?}",
                &data[..data.len().min(16)],
                &data[data.len().saturating_sub(4)..]
            )),
            Err(error) => output.push(format!("{name}: {error}")),
        }
    }
    Ok(output.join("\n"))
}

fn send_performance_block(device: &hidapi::HidDevice, block: &[u8]) -> Result<(), String> {
    if block.len() != 128 {
        return Err(format!(
            "refusing to write unexpected block size {}",
            block.len()
        ));
    }
    let mut payload = vec![0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00];
    payload.extend_from_slice(block);
    payload.resize(519, 0);
    let mut report = vec![0u8; 520];
    report[0] = 0x06;
    report[1..].copy_from_slice(&payload);
    device
        .send_feature_report(&report)
        .map_err(|error| format!("performance write failed: {error}"))
}

fn brightness_write_test() -> Result<String, String> {
    use std::{thread::sleep, time::Duration};
    const PERFORMANCE_READ: [u8; 7] = [0x84, 0, 0, 1, 0, 0x80, 0];
    const LIGHTING_READ: [u8; 7] = [0x8a, 0, 0, 1, 0, 0, 2];
    let (_api, device, label) = open_wired_device()?;
    let original = read_vendor_block(&device, PERFORMANCE_READ, 128)?;
    let _lighting_backup = read_vendor_block(&device, LIGHTING_READ, 490)?;
    if original[10] != 1 || original[58] != 2 {
        return Err(format!(
            "Safety check stopped before writing: expected steady mode 1 with brightness 2; observed mode {} brightness {}",
            original[10], original[58]
        ));
    }
    let mut changed = original.clone();
    changed[58] = 3;
    let mut result = vec![
        label,
        "Brightness test: 2 → 3 → 2; full 128-byte original performance block retained in memory."
            .to_string(),
    ];

    let first_write = send_performance_block(&device, &changed);
    if first_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let changed_readback = if first_write.is_ok() {
        read_vendor_block(&device, PERFORMANCE_READ, 128)
    } else {
        Err(first_write.as_ref().unwrap_err().clone())
    };
    let changed_verified = matches!(&changed_readback, Ok(readback) if readback == &changed);
    result.push(match &changed_readback {
        Ok(readback) if changed_verified => {
            "Temporary brightness 3 verified by full-block readback.".to_string()
        }
        Ok(readback) => format!(
            "Temporary write readback differed (brightness byte {}, expected 3); restoring snapshot.",
            readback[58]
        ),
        Err(error) => format!("Temporary write/readback failed ({error}); restoring snapshot."),
    });

    sleep(Duration::from_millis(1200));
    let restore_write = send_performance_block(&device, &original);
    if restore_write.is_ok() {
        sleep(Duration::from_millis(350));
    }
    let restored = if restore_write.is_ok() {
        read_vendor_block(&device, PERFORMANCE_READ, 128)
    } else {
        Err(restore_write.as_ref().unwrap_err().clone())
    };
    match &restored {
        Ok(readback) if readback == &original => {
            result.push("Original 128-byte performance block restored and verified.".to_string())
        }
        Ok(readback) => result.push(format!(
            "RESTORE NOT CONFIRMED: readback differs from original (brightness byte {}).",
            readback[58]
        )),
        Err(error) => result.push(format!("RESTORE NOT CONFIRMED: {error}")),
    }
    let restore_verified = matches!(&restored, Ok(readback) if readback == &original);
    if !changed_verified || !restore_verified {
        return Err(result.join("\n"));
    }
    Ok(result.join("\n"))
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

#[cfg(target_os = "macos")]
fn permission_help() -> &'static str {
    "Add MCHOSE Control under System Settings → Privacy & Security → Input Monitoring, then relaunch. This permission allows keyboard input access."
}
#[cfg(target_os = "windows")]
fn permission_help() -> &'static str {
    "Close M HUB and other keyboard utilities, reconnect the keyboard, then refresh device access."
}
#[cfg(target_os = "linux")]
fn permission_help() -> &'static str {
    "Install a udev rule for this device and grant your user access to its vendor HID collection, then reconnect it."
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn permission_help() -> &'static str {
    "This platform does not have a configured vendor HID permission path."
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Lighting,
    Keys,
    Macros,
    Performance,
    Profiles,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Lighting => "Lighting",
            Self::Keys => "Key mapping",
            Self::Macros => "Macros",
            Self::Performance => "Performance",
            Self::Profiles => "Profiles",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Overview => "Device status and protocol readiness",
            Self::Lighting => "Effects, brightness, speed, and color",
            Self::Keys => "Review and change your keyboard layout",
            Self::Macros => "Build and manage key sequences",
            Self::Performance => "Polling rate, sleep, and connection behavior",
            Self::Profiles => "Manage profiles saved to the keyboard",
        }
    }
}

struct Dashboard {
    page: Page,
    devices: Vec<DeviceSummary>,
}

impl Dashboard {
    fn nav_item(
        current: Page,
        page: Page,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + 'static {
        let active = current == page;
        div()
            .id(page.title())
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_3()
            .rounded_lg()
            .bg(if active {
                gpui::rgb(PANEL_2)
            } else {
                gpui::rgb(BG)
            })
            .text_color(if active {
                gpui::rgb(TEXT)
            } else {
                gpui::rgb(MUTED)
            })
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgb(PANEL_2)).text_color(gpui::rgb(TEXT)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(24.))
                    .text_center()
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(page.title()),
            )
    }

    fn section_label(label: &'static str) -> gpui::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(label)
    }

    fn status_chip(label: impl Into<gpui::SharedString>, color: u32, background: u32) -> gpui::Div {
        div()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(gpui::rgb(background))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::rgb(color))
            .child(label.into())
    }

    fn surface() -> gpui::Div {
        div()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(PANEL))
    }

    fn device_panel(&self) -> gpui::Div {
        let Some(d) = self.devices.first() else {
            return Self::surface()
                .p_6()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child("No external keyboard found"),
                        )
                        .child(
                            div().text_sm().text_color(gpui::rgb(MUTED)).child(
                                "Connect a keyboard by USB, then use Refresh to scan again.",
                            ),
                        ),
                )
                .child(Self::status_chip("Disconnected", MUTED, PANEL_2));
        };
        let target = d.vendor_id == 0x258a && d.product_id == 0x010c;
        Self::surface()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_start()
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .items_center()
                            .child(
                                div()
                                    .w(px(56.))
                                    .h(px(56.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(0x20372f))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(GREEN))
                                    .child("⌨"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child(d.product.clone()),
                                    )
                                    .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(
                                        format!(
                                            "{} · {:04X}:{:04X}",
                                            d.manufacturer, d.vendor_id, d.product_id
                                        ),
                                    )),
                            ),
                    )
                    .child(Self::status_chip(
                        if target {
                            "MODEL MATCH PENDING"
                        } else {
                            "UNMATCHED DEVICE"
                        },
                        if target { AMBER } else { MUTED },
                        if target { 0x33291d } else { PANEL_2 },
                    )),
            )
            .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Self::status_chip("USB connected", GREEN, 0x193027))
                    .child(Self::status_chip(
                        format!("{} HID usage entries", d.collections),
                        0xb3bdca,
                        PANEL_2,
                    ))
                    .child(Self::status_chip(
                        if d.serial.is_empty() {
                            "No serial provided"
                        } else {
                            "Serial available"
                        },
                        MUTED,
                        PANEL_2,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if d.permission.contains("denied") {
                                gpui::rgb(AMBER)
                            } else {
                                gpui::rgb(MUTED)
                            })
                            .child(d.permission.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(format!("HID usages: {}", d.usages)),
                    ),
            )
    }

    fn overview(&self) -> gpui::Div {
        let device = self.device_panel();
        div().flex().flex_col().gap_5()
            .child(div().flex().justify_between().items_end()
                .child(div().flex().flex_col().gap_2().child(Self::section_label("CONNECTED DEVICE")).child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Your keyboard, at a glance")))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("Changes are blocked until the device protocol is confirmed")))
            .child(device)
            .child(div().flex().flex_col().gap_3()
                .child(Self::section_label("CAPABILITIES"))
                .child(div().flex().flex_wrap().gap_3()
                    .child(Self::capability_card("01", "Lighting", "Not available", "No verified wired command map", AMBER))
                    .child(Self::capability_card("02", "Key mapping", "Not available", "Device layout is not yet identified", AMBER))
                    .child(Self::capability_card("03", "Macros", "Not available", "No verified macro protocol", AMBER))))
            .child(div().flex().gap_3().flex_wrap()
                .child(Self::quick_card("PROTOCOL STATUS", "Read-only discovery", "The attached keyboard uses a shared USB ID. No configuration packets have been sent.", "SAFE MODE"))
                .child(Self::quick_card("NEXT CHECK", "Grant device access", permission_help(), "PERMISSION")))
    }

    fn capability_card(
        index: &'static str,
        title: &'static str,
        status: &'static str,
        detail: &'static str,
        color: u32,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(210.))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .w(px(30.))
                            .h(px(30.))
                            .rounded_md()
                            .bg(gpui::rgb(PANEL_2))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(MUTED))
                            .child(index),
                    )
                    .child(Self::status_chip(
                        status,
                        color,
                        if color == AMBER { 0x33291d } else { 0x193027 },
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(detail))
    }

    fn quick_card(
        eyebrow: &'static str,
        title: &'static str,
        body: &'static str,
        tag: &'static str,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(280.))
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(Self::section_label(eyebrow))
                    .child(Self::status_chip(tag, AMBER, 0x33291d)),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(body))
    }

    fn module_page(&self) -> gpui::Div {
        let (eyebrow, headline, explanation, icon) = match self.page {
            Page::Lighting => (
                "LIGHTING",
                "Make it yours",
                "When the wired protocol is verified, lighting controls will appear here.",
                "✦",
            ),
            Page::Keys => (
                "KEY MAPPING",
                "Every key, your way",
                "The keyboard layout and remap commands need model-specific verification.",
                "⌘",
            ),
            Page::Macros => (
                "MACROS",
                "Automate your inputs",
                "Macro storage is not yet implemented for this device.",
                "⌁",
            ),
            Page::Performance => (
                "PERFORMANCE",
                "Tune the response",
                "Polling rate and sleep settings are locked until a safe read/write path is verified.",
                "◷",
            ),
            Page::Profiles => (
                "PROFILES",
                "Your saved setups",
                "Onboard profile support varies by MCHOSE model and firmware.",
                "▤",
            ),
            Page::Overview => unreachable!(),
        };
        div().flex().flex_col().gap_5()
            .child(div().flex().flex_col().gap_2().child(Self::section_label(eyebrow)).child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child(headline)).child(div().text_sm().text_color(gpui::rgb(MUTED)).child(explanation)))
            .child(Self::surface().p_8().flex().flex_col().items_center().justify_center().gap_4()
                .child(div().w(px(64.)).h(px(64.)).rounded_lg().bg(gpui::rgb(PANEL_2)).flex().items_center().justify_center().text_3xl().text_color(gpui::rgb(GREEN)).child(icon))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child("Waiting for verified device access"))
                .child(div().max_w(px(480.)).text_center().text_sm().text_color(gpui::rgb(MUTED)).child("These controls stay inactive until we can read the keyboard safely and confirm the exact G75 Pro protocol. Nothing on this page will send commands yet."))
                .child(Self::status_chip("NO DEVICE WRITES", GREEN, 0x193027)))
            .child(Self::quick_card("DEVICE", "BY Tech · Gaming Keyboard", "USB 258A:010C is shared by multiple products, so the product name alone can’t establish the model.", "MODEL UNKNOWN"))
    }
}

impl Render for Dashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_spec = [
            (Page::Overview, "◫"),
            (Page::Lighting, "✦"),
            (Page::Keys, "⌘"),
            (Page::Macros, "⌁"),
            (Page::Performance, "◷"),
            (Page::Profiles, "▤"),
        ];
        let mut nav = Vec::new();
        for (page, icon) in nav_spec {
            nav.push(Self::nav_item(self.page, page, icon, cx));
        }
        let refresh = cx.listener(|this, _, _, cx| {
            this.devices = scan_devices();
            cx.notify();
        });
        let page_content = if self.page == Page::Overview {
            self.overview()
        } else {
            self.module_page()
        };
        div()
            .size_full()
            .flex()
            .bg(gpui::rgb(BG))
            .text_color(gpui::rgb(TEXT))
            .child(
                div()
                    .w(px(236.))
                    .h_full()
                    .bg(gpui::rgb(0x10141b))
                    .border_r_1()
                    .border_color(gpui::rgb(BORDER))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_2()
                            .py_2()
                            .child(
                                div()
                                    .w(px(38.))
                                    .h(px(38.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(0x20372f))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(GREEN))
                                    .child("M"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child("MCHOSE Control"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("DESKTOP · GPUI"),
                                    ),
                            ),
                    )
                    .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
                    .child(div().flex().flex_col().gap_1().children(nav))
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                Self::surface()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(GREEN))
                                            .child("SAFE MODE"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("All device writes are currently disabled."),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0x5f6b7a))
                                    .child("Version 0.1 · Protocol research"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(74.))
                            .px_7()
                            .border_b_1()
                            .border_color(gpui::rgb(BORDER))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child(self.page.title()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child(self.page.description()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(Self::status_chip(
                                        if self.devices.is_empty() {
                                            "NO DEVICE"
                                        } else {
                                            "USB DEVICE FOUND"
                                        },
                                        if self.devices.is_empty() {
                                            MUTED
                                        } else {
                                            GREEN
                                        },
                                        if self.devices.is_empty() {
                                            PANEL_2
                                        } else {
                                            0x193027
                                        },
                                    ))
                                    .child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(gpui::rgb(BORDER))
                                            .bg(gpui::rgb(PANEL))
                                            .text_xs()
                                            .text_color(gpui::rgb(TEXT))
                                            .id("refresh-button")
                                            .cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgb(PANEL_2)))
                                            .on_click(refresh)
                                            .child("Refresh"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("page-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p_7()
                            .child(page_content),
                    ),
            )
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--test-brightness") {
        let result = brightness_write_test().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-brightness-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-wired") {
        let result = probe_wired_device().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-probe-result.txt", &result);
        println!("{result}");
        return;
    }
    let devices = scan_devices();
    if std::env::args().any(|arg| arg == "--list-devices") {
        for d in &devices {
            println!(
                "{} | {} | VID:PID {:04X}:{:04X} | serial: {} | {} HID usage entries [{}] | {}",
                d.manufacturer,
                d.product,
                d.vendor_id,
                d.product_id,
                d.serial,
                d.collections,
                d.usages,
                d.permission
            );
        }
        return;
    }
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        cx.activate(true);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| Dashboard {
                    page: Page::Overview,
                    devices: devices.clone(),
                })
            },
        )
        .unwrap();
    });
}
