use super::*;
use crate::services::KeyboardSnapshot;

impl Dashboard {
    pub(super) fn save_local_library(&mut self, cx: &mut Context<Dashboard>) {
        match self.library.save() {
            Ok(()) => {
                self.library_message =
                    "Saved to this computer. Device synchronization is not available yet.".into()
            }
            Err(error) => self.library_message = error,
        }
        cx.notify();
    }

    pub(super) fn run_control_action(
        this: &mut Dashboard,
        cx: &mut Context<Dashboard>,
        pending: &'static str,
        success: &'static str,
        action: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        this.control_message = pending.into();
        // The service action already performs and verifies a full-block readback.
        // Avoid rereading all seven device blocks after every single control change.
        let task = cx.background_executor().spawn(async move { action() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.state_message = "The last change passed its full-block readback. Read device settings to refresh this overview.".into();
                        this.control_message = success.into();
                    }
                    Err(error) => this.control_message = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn device_state_panel(
        snapshot: Option<&KeyboardSnapshot>,
        message: &str,
    ) -> gpui::Div {
        let Some(snapshot) = snapshot else {
            return Self::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("Device settings"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(MUTED))
                        .child(message.to_string()),
                )
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                    "Supports MCHOSE G75 Pro over USB-C wired cable or 2.4 GHz wireless receiver.",
                ));
        };

        let sleep_label = if snapshot.sleep_raw == 0 {
            "Never".to_string()
        } else {
            format!("{} min", snapshot.sleep_raw / 2)
        };
        let mode_label = if snapshot.mac_mode == 2 {
            "Mac mode (built-in layout)"
        } else if snapshot.mac_mode == 0 {
            "Windows / Custom (macros active)"
        } else {
            "Other mode"
        };
        let metrics = [
            (
                if snapshot.is_wireless {
                    "BATTERY · 2.4 GHZ"
                } else {
                    "CONNECTION · WIRED"
                },
                format!("{}%", snapshot.battery_raw.min(100)),
                format!(
                    "{} · status 0x{:02X}",
                    if snapshot.is_wireless { "2.4 GHz wireless" } else { "USB-C wired" },
                    snapshot.battery_status_raw
                ),
            ),
            (
                "LIGHTING",
                snapshot.effect_name.to_string(),
                format!(
                    "Level {}/9 · speed {}/5 · {}",
                    snapshot.brightness,
                    snapshot.lighting_speed + 1,
                    if snapshot.lighting_multicolor { "Multi-color" } else { "Single color" }
                ),
            ),
            (
                "POLLING RATE",
                snapshot.polling_rate.to_string(),
                format!("{} latency", snapshot.latency),
            ),
            (
                "SLEEP & MODE",
                sleep_label,
                format!(
                    "{mode_label} · Win key {}",
                    match snapshot.win_key_locked {
                        Some(true) => "locked",
                        Some(false) => "unlocked",
                        None => "unknown",
                    },
                ),
            ),
        ];
        let metric_cards: Vec<_> = metrics
            .into_iter()
            .map(|(label, value, detail)| {
                Self::surface()
                    .flex_1()
                    .min_w(px(150.))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::section_label(label))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child(value),
                    )
                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(detail))
            })
            .collect();
        let color_swatches: Vec<_> = snapshot
            .colors
            .iter()
            .map(|(effect, color)| {
                Self::surface()
                    .w(px(112.))
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().h(px(26.)).w_full().rounded_md().bg(gpui::rgb(*color)))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("Effect {effect}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(format!("#{color:06X}")),
                    )
            })
            .collect();
        let layers: Vec<_> = snapshot
            .layer_entries
            .iter()
            .map(|(name, entries)| {
                Self::surface()
                    .flex_1()
                    .min_w(px(160.))
                    .p_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(*name),
                    )
                    .child(Self::status_chip(
                        format!("{entries} / 113 entries"),
                        MUTED,
                        PANEL_2,
                    ))
            })
            .collect();

        Self::surface()
            .p_5()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui::rgb(TEXT))
                                    .child("Live device settings"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child(snapshot.device_label.clone()),
                            ),
                    )
                    .child(Self::status_chip("READ VERIFIED", GREEN, 0x193027)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child(message.to_string()),
            )
            .child(div().flex().flex_wrap().gap_3().children(metric_cards))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(Self::section_label("LIGHTING COLORS"))
                    .child(div().flex().flex_wrap().gap_2().children(color_swatches)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(Self::section_label("KEY LAYERS · 113 SLOTS EACH"))
                    .child(div().flex().flex_wrap().gap_3().children(layers)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(28.))
                            .h(px(28.))
                            .rounded_md()
                            .bg(gpui::rgb(snapshot.first_led_rgb)),
                    )
                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(format!(
                        "Per-key RGB · 126 LEDs · first LED #{:06X}",
                        snapshot.first_led_rgb
                    ))),
            )
            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                "Protocol-derived values · shared USB ID; G75 Pro model identity is not confirmed",
            ))
    }

    pub(super) fn section_label(label: &'static str) -> gpui::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(label)
    }

    pub(super) fn status_chip(
        label: impl Into<gpui::SharedString>,
        color: u32,
        background: u32,
    ) -> gpui::Div {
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

    pub(super) fn surface() -> gpui::Div {
        div()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(PANEL))
    }

    pub(super) fn capability_card(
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

    pub(super) fn quick_card(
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
}
