use super::super::components::KeyboardViewMode;
use super::super::*;

impl Dashboard {
    fn device_panel(&self, cx: &mut Context<Self>) -> gpui::Div {
        if self.devices.is_empty() {
            return Self::surface()
                .p_5()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(260.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child("No MCHOSE G75 Pro detected"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(gpui::rgb(MUTED))
                                .child("Connect the receiver or USB-C cable, wake the keyboard, then rescan devices."),
                        ),
                )
                .child(Self::status_chip("DISCONNECTED", MUTED, PANEL_2));
        }

        let d = &self.devices[0];
        let is_wireless = d.vendor_id == 0x41e4 && d.product_id == 0x2001;
        let is_wired = d.vendor_id == 0x258a && d.product_id == 0x010c;
        let badge_label = if is_wireless {
            "G75 PRO · 2.4 GHZ RECEIVER"
        } else if is_wired {
            "G75 PRO · USB-C WIRED"
        } else {
            "HID DEVICE"
        };

        Self::surface()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(46.))
                                    .h(px(46.))
                                    .rounded_xl()
                                    .bg(gpui::rgb(PANEL_2))
                                    .border_1()
                                    .border_color(gpui::rgb(BORDER_STRONG))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_lg()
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
                                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                                        format!(
                                            "{} · VID:PID {:04X}:{:04X} · {} HID collections",
                                            d.manufacturer,
                                            d.vendor_id,
                                            d.product_id,
                                            d.collections
                                        ),
                                    )),
                            ),
                    )
                    .child(Self::status_chip(
                        badge_label,
                        if is_wireless || is_wired {
                            GREEN
                        } else {
                            MUTED
                        },
                        if is_wireless || is_wired {
                            GREEN_SURFACE
                        } else {
                            PANEL_2
                        },
                    )),
            )
            .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(if d.permission.contains("denied") {
                                AMBER
                            } else {
                                MUTED
                            }))
                            .child(format!("{} · Usages: {}", d.permission, d.usages)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(Self::pill_button(
                                ("ov-go-keys", 0),
                                "Remap Keys",
                                false,
                                |this, cx| {
                                    this.page = Page::Keys;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-go-light", 1),
                                "Lighting Studio",
                                false,
                                |this, cx| {
                                    this.page = Page::Lighting;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::pill_button(
                                ("ov-go-macros", 2),
                                "Macro Studio",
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
        let preview_keyboard = self.render_physical_keyboard(
            "ov-kb",
            KeyboardViewMode::Inspect,
            self.selected_layer,
            |this, key, cx| {
                this.selected_key = key.slot;
                this.selected_led = key.slot;
                this.page = Page::Keys;
                cx.notify();
            },
            cx,
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(Self::device_state_panel(
                self.device_state.as_ref(),
                &self.state_message,
            ))
            .child(Self::section_label("YOUR KEYBOARD"))
            .child(
                Self::surface()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                    .child(Self::section_label("LIVE LAYOUT  ·  CLICK A KEY TO CONFIGURE"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child("82 physical keys · Cobalt = remapped · Green = macro · Bar = RGB LED"),
                            ),
                    )
                    .child(preview_keyboard),
            )
            .child(self.device_panel(cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(Self::capability_card(
                        "01",
                        "Lighting Studio",
                        "Available",
                        "16 effects, 1–9 brightness, speed 1–5, single/multi color, and 82-key RGB canvas",
                        GREEN,
                    ))
                    .child(Self::capability_card(
                        "02",
                        "Key Mapping",
                        "Available",
                        "Default / Fn / Fn2 layers, shortcuts, media, mouse, and Mac Opt/Cmd preset",
                        GREEN,
                    ))
                    .child(Self::capability_card(
                        "03",
                        "Macros",
                        "Available",
                        "Page-0 macro table (0x03/0x05), Run-once/Toggle/Hold modes, and click-to-bind keys",
                        GREEN,
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .flex_wrap()
                    .child(Self::quick_card(
                        "DUAL TRANSPORT",
                        "Wired USB-C + 2.4 GHz Receiver",
                        "Automatically routes reads and verified writes over USB-C (258A:010C) when plugged in or 2.4 GHz (41E4:2001) wirelessly.",
                        "M HUB PARITY",
                    ))
                    .child(Self::quick_card(
                        "MACOS + CUSTOM LAYERS",
                        "Mac Option / Command with Active Macros",
                        "Built-in Mac mode (0x02) bypasses Layer 0 remaps/macros. Assigning Layer 0 keys or macros switches to 0x00, where our preset keeps Mac Option + Command.",
                        "VERIFIED",
                    )),
            )
    }
}
