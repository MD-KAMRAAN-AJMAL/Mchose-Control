use super::super::*;

impl Dashboard {
    pub(in crate::ui) fn device_panel(&self) -> gpui::Div {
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
                        if d.vendor_id == 0x41e4 && d.product_id == 0x2001 {
                            "G75 PRO · 2.4 GHZ RECEIVER"
                        } else if target {
                            "G75 PRO · USB-C WIRED"
                        } else {
                            "UNMATCHED DEVICE"
                        },
                        if target || (d.vendor_id == 0x41e4 && d.product_id == 0x2001) {
                            GREEN
                        } else {
                            MUTED
                        },
                        if target || (d.vendor_id == 0x41e4 && d.product_id == 0x2001) {
                            0x193027
                        } else {
                            PANEL_2
                        },
                    )),
            )
            .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Self::status_chip(
                        if d.vendor_id == 0x41e4 {
                            "2.4 GHz link"
                        } else {
                            "USB connected"
                        },
                        GREEN,
                        0x193027,
                    ))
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

    pub(in crate::ui) fn overview(&self) -> gpui::Div {
        let device = self.device_panel();
        div().flex().flex_col().gap_5()
            .child(div().flex().justify_between().items_end()
                .child(div().flex().flex_col().gap_2().child(Self::section_label("CONNECTED DEVICE")).child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Your keyboard, at a glance")))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("G75 Pro wired & 2.4 GHz receiver · readback-verified writes")))
            .child(device)
            .child(div().flex().flex_col().gap_3()
                .child(Self::section_label("CAPABILITIES"))
                .child(div().flex().flex_wrap().gap_3()
                    .child(Self::capability_card("01", "Lighting", "2.4 GHz & Wired", "Effects, 1–9 brightness levels, speed, single/multi-color, and 126 per-key RGB LEDs", GREEN))
                    .child(Self::capability_card("02", "Key mapping", "Verified (Win mode)", "82 physical keys across 96 G75 Pro slots; Mac Opt/Cmd layout preset in Win mode", GREEN))
                    .child(Self::capability_card("03", "Macros", "Verified playback", "512-byte page-0 macro storage & Layer 0 assignment verified over 2.4 GHz", GREEN))))
            .child(div().flex().gap_3().flex_wrap()
                .child(Self::quick_card("PROTOCOL STATUS", "G75 Pro dual-transport ready", "Supports 2.4 GHz wireless (41E4:2001) and USB-C wired (258A:010C). Reads battery, performance, lighting colors, 3 key layers, per-key RGB, and macro table.", "VERIFIED"))
                .child(Self::quick_card("MAC & CUSTOM KEYS", "How Mac mode behaves", "Mac mode (0x02) uses built-in Mac layout and ignores Layer 0 remaps/macros. Remapping keys or assigning macros switches to 0x00, where you can still set Option + Command.", "M HUB PARITY")))
    }
}
