use super::super::*;

impl Dashboard {
    fn device_panel(&self) -> gpui::Div {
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
            .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
            .child(
                div()
                    .flex()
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
                            .child(d.permission.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(format!("{} HID collections · {}", d.collections, d.usages)),
                    ),
            )
    }

    pub(in crate::ui) fn overview(&self, _cx: &mut Context<Self>) -> gpui::Div {
        let rows = if let Some(s) = self.device_state.as_ref() {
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
                ),
                (
                    "Lighting",
                    format!("{} · level {}", s.effect_name, s.brightness),
                    format!(
                        "Speed {} · {}",
                        s.lighting_speed + 1,
                        if s.lighting_multicolor {
                            "Multi-color"
                        } else {
                            "Single color"
                        }
                    ),
                ),
                (
                    "Polling rate",
                    s.polling_rate.to_string(),
                    s.latency.to_string(),
                ),
                ("Keyboard mode", mode.into(), format!("Sleep · {sleep}")),
            ]
        } else {
            vec![(
                "Keyboard state",
                self.state_message.clone(),
                "Sync to read current settings".into(),
            )]
        };

        let mut settings_rows = Vec::new();
        for (index, (label, value, detail)) in rows.into_iter().enumerate() {
            if index > 0 {
                settings_rows.push(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)));
            }
            settings_rows.push(
                div()
                    .w_full()
                    .px_4()
                    .py_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(div().text_sm().text_color(gpui::rgb(TEXT)).child(label))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui::rgb(TEXT))
                                    .child(value),
                            )
                            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(detail)),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.device_panel())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui::rgb(TEXT))
                                    .child("Current settings"),
                            )
                            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                                if self.device_state.is_some() {
                                    "Read from keyboard"
                                } else {
                                    "Waiting for sync"
                                },
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .rounded_lg()
                            .border_1()
                            .border_color(gpui::rgb(BORDER))
                            .bg(gpui::rgb(PANEL))
                            .flex()
                            .flex_col()
                            .children(settings_rows),
                    ),
            )
    }
}
