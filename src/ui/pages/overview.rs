use super::super::*;

impl Dashboard {
    fn device_panel(&self, cx: &mut Context<Self>) -> gpui::Div {
        if self.devices.is_empty() {
            return div()
                .w_full()
                .p_5()
                .rounded_xl()
                .bg(gpui::rgb(PANEL))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_4()
                .child(div().flex().flex_col().gap_1()
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child("No keyboard connected"))
                    .child(div().text_sm().text_color(gpui::rgb(MUTED)).child("Connect the 2.4 GHz receiver or USB-C cable, wake the keyboard, then rescan.")))
                .child(Self::status_chip("Disconnected", MUTED, PANEL_2));
        }

        let d = &self.devices[0];
        let is_wireless = d.vendor_id == 0x41e4 && d.product_id == 0x2001;
        let is_wired = d.vendor_id == 0x258a && d.product_id == 0x010c;
        let connection = if is_wireless {
            "2.4 GHz receiver"
        } else if is_wired {
            "USB-C wired"
        } else {
            "HID device"
        };
        let connected = is_wireless || is_wired;

        div()
            .w_full()
            .p_5()
            .rounded_xl()
            .bg(gpui::rgb(PANEL))
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(42.))
                                    .h(px(42.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(PANEL_2))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(ACCENT_BRIGHT))
                                    .child("G75"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child(d.product.clone()),
                                    )
                                    .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(
                                        format!(
                                            "{}  ·  {:04X}:{:04X}  ·  {} HID collections",
                                            d.manufacturer,
                                            d.vendor_id,
                                            d.product_id,
                                            d.collections
                                        ),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(gpui::rgb(if connected { GREEN } else { MUTED })),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui::rgb(if connected { GREEN } else { MUTED }))
                                    .child(connection),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(if d.permission.contains("denied") {
                                AMBER
                            } else {
                                MUTED
                            }))
                            .child(format!("{}  ·  Usages: {}", d.permission, d.usages)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(Self::pill_button(
                                ("ov-go-keys", 0),
                                "Key Mapping",
                                false,
                                |this, cx| {
                                    this.page = Page::Keys;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-go-light", 1),
                                "Lighting",
                                false,
                                |this, cx| {
                                    this.page = Page::Lighting;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-go-macros", 2),
                                "Macros",
                                false,
                                |this, cx| {
                                    this.page = Page::Macros;
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
    }

    pub(in crate::ui) fn overview(&self, cx: &mut Context<Self>) -> gpui::Div {
        let telemetry = if let Some(s) = self.device_state.as_ref() {
            let sleep = if s.sleep_raw == 0 {
                "Never".into()
            } else {
                format!("{} min", s.sleep_raw / 2)
            };
            let mode = if s.mac_mode == 2 {
                "Mac mode"
            } else {
                "Windows / Custom"
            };
            vec![
                (
                    "Battery",
                    format!("{}%", s.battery_raw.min(100)),
                    if s.is_wireless {
                        "2.4 GHz".into()
                    } else {
                        "USB-C".into()
                    },
                    GREEN,
                ),
                (
                    "Lighting",
                    format!("{} · {}", s.effect_name, s.brightness),
                    format!(
                        "Speed {} · {}",
                        s.lighting_speed + 1,
                        if s.lighting_multicolor {
                            "Multi-color"
                        } else {
                            "Single color"
                        }
                    ),
                    ACCENT_BRIGHT,
                ),
                (
                    "Performance",
                    s.polling_rate.into(),
                    s.latency.into(),
                    ACCENT_BRIGHT,
                ),
                (
                    "Keyboard mode",
                    mode.into(),
                    format!("Sleep · {sleep}"),
                    if s.mac_mode == 2 { AMBER } else { GREEN },
                ),
            ]
        } else {
            Vec::new()
        };

        let mut metric_cards = Vec::new();
        if telemetry.is_empty() {
            metric_cards.push(
                div()
                    .flex_1()
                    .min_w(px(170.))
                    .p_4()
                    .rounded_lg()
                    .bg(gpui::rgb(PANEL_2))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("Keyboard settings"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(gpui::rgb(MUTED))
                            .child(self.state_message.clone()),
                    ),
            );
        } else {
            for (_index, (label, value, detail, tint)) in telemetry.into_iter().enumerate() {
                metric_cards.push(
                    div()
                        .flex_1()
                        .min_w(px(170.))
                        .p_4()
                        .rounded_lg()
                        .bg(gpui::rgb(PANEL_2))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::rgb(MUTED))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(value),
                        )
                        .child(div().text_xs().text_color(gpui::rgb(tint)).child(detail)),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.device_panel(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui::rgb(TEXT))
                                    .child("Device settings"),
                            )
                            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                                if self.device_state.is_some() {
                                    "Live from keyboard"
                                } else {
                                    "Sync to load live values"
                                },
                            )),
                    )
                    .child(div().flex().flex_wrap().gap_3().children(metric_cards)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("Quick access"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .child(Self::pill_button(
                                ("ov-action-keys", 0),
                                "Key Mapping",
                                false,
                                |this, cx| {
                                    this.page = Page::Keys;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-action-light", 1),
                                "Lighting Studio",
                                false,
                                |this, cx| {
                                    this.page = Page::Lighting;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-action-macro", 2),
                                "Macro Editor",
                                false,
                                |this, cx| {
                                    this.page = Page::Macros;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-action-performance", 3),
                                "Performance",
                                false,
                                |this, cx| {
                                    this.page = Page::Performance;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-action-profiles", 4),
                                "Profiles",
                                false,
                                |this, cx| {
                                    this.page = Page::Profiles;
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
    }
}
