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

    pub(in crate::ui) fn overview(&self) -> gpui::Div {
        let device = self.device_panel();
        div().flex().flex_col().gap_5()
            .child(div().flex().justify_between().items_end()
                .child(div().flex().flex_col().gap_2().child(Self::section_label("CONNECTED DEVICE")).child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Your keyboard, at a glance")))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("Steady brightness verified · other controls follow an unconfirmed protocol")))
            .child(device)
            .child(div().flex().flex_col().gap_3()
                .child(Self::section_label("CAPABILITIES"))
                .child(div().flex().flex_wrap().gap_3()
                    .child(Self::capability_card("01", "Lighting", "Partially verified", "Steady brightness confirmed; other controls use unverified writes", GREEN))
                    .child(Self::capability_card("02", "Key mapping", "Read verified", "Layer reads stable; writes not verified on this model", GREEN))
                    .child(Self::capability_card("03", "Macros", "Storage verified", "Receiver reads back macro data; physical key execution is unverified", AMBER))))
            .child(div().flex().gap_3().flex_wrap()
                .child(Self::quick_card("PROTOCOL STATUS", "Wired path partially verified", "Seven configuration blocks read stably. Steady brightness was changed, read back, and restored; other hardware writes remain unverified.", "PARTIAL"))
                .child(Self::quick_card("FEATURE PARITY", "Official M HUB features", "Receiver macro storage is verified. Macro execution, onboard profiles, firmware, and lighting sync still need G75 Pro-specific verification.", "IN PROGRESS")))
    }
}
