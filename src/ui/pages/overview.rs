use super::super::*;

impl Dashboard {
    /// Navigate to another page from an Overview shortcut.
    fn overview_nav(page: Page) -> impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static {
        move |this, cx| {
            this.page = page;
            this.confirm_factory_reset = false;
            this.confirm_delete_profile = None;
            cx.notify();
        }
    }

    /// Rounded status pill with a leading dot, used for connection state.
    fn overview_pill(label: impl Into<String>, fg: u32, bg: u32) -> gpui::Div {
        div()
            .h(px(24.))
            .px_2p5()
            .rounded_full()
            .bg(gpui::rgb(bg))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(gpui::rgb(fg)))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(fg))
                    .child(label.into()),
            )
    }

    /// Horizontal battery / power bar with a rounded track and relative fill.
    fn overview_bar(percent: u8, fill: u32) -> gpui::Div {
        let percent = percent.min(100);
        div()
            .w_full()
            .h(px(8.))
            .rounded_full()
            .bg(gpui::rgb(BORDER_STRONG))
            .when(percent > 0, |track| {
                track.child(
                    div()
                        .h(px(8.))
                        .w(gpui::relative(f32::from(percent) / 100.0))
                        .rounded_full()
                        .bg(gpui::rgb(fill)),
                )
            })
    }

    /// Inset battery / power panel on the right side of the hero card.
    fn overview_battery_panel(&self) -> gpui::Div {
        let sync_failed = self.state_status == OperationStatus::Error;

        let mut eyebrow = "BATTERY";
        let mut value = "—".to_string();
        let mut value_color = MUTED;
        let mut bar = Self::overview_bar(0, GREEN);
        let mut caption = "Sync to read battery".to_string();
        let mut caption_color = MUTED;

        if let Some(snapshot) = self.device_state.as_ref() {
            if snapshot.is_wireless {
                let pct = snapshot.battery_raw.min(100);
                let low = pct <= 15 && !snapshot.battery_charging() && !snapshot.battery_full();
                value = format!("{pct}%");
                value_color = TEXT;
                bar = Self::overview_bar(pct, if low { AMBER } else { GREEN });
                caption = if snapshot.battery_full() {
                    "Fully charged".into()
                } else if snapshot.battery_charging() {
                    "Charging".into()
                } else if low {
                    "Low battery".into()
                } else {
                    "Remaining charge".into()
                };
                caption_color = if low { AMBER } else { MUTED };
            } else {
                eyebrow = "POWER";
                value = "USB-C".into();
                value_color = TEXT;
                bar = Self::overview_bar(100, GREEN);
                caption = "USB power".into();
                caption_color = MUTED;
            }
        } else if self.reading_state {
            caption = "Reading battery level…".into();
            caption_color = ACCENT_BRIGHT;
        } else if sync_failed {
            caption = "Could not read battery level".into();
            caption_color = AMBER;
        }

        div()
            .w(px(260.))
            .flex_none()
            .p_4()
            .rounded_xl()
            .bg(gpui::rgb(PANEL_2))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(MUTED))
                    .child(eyebrow),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(28.))
                    .text_color(gpui::rgb(value_color))
                    .child(value),
            )
            .child(bar)
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::rgb(caption_color))
                    .child(caption),
            )
    }

    /// Calm empty state shown when no supported MCHOSE keyboard is enumerated.
    fn overview_empty_state() -> gpui::Div {
        Self::card().child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_4()
                .child(
                    div()
                        .flex_none()
                        .w(px(52.))
                        .h(px(52.))
                        .rounded_xl()
                        .bg(gpui::rgb(PANEL_2))
                        .border_1()
                        .border_color(gpui::rgb(BORDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_size(px(9.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui::rgb(MUTED))
                                .child("MCHOSE"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w(px(240.))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .child("No keyboard connected"),
                                )
                                .child(Self::overview_pill("Disconnected", MUTED, PANEL_2)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(gpui::rgb(MUTED))
                                .child(
                                    "Connect your MCHOSE keyboard over its 2.4 GHz receiver or USB-C, then choose Rescan. Bluetooth mode is temporarily disabled because it is unreliable.",
                                ),
                        ),
                ),
        )
    }

    /// Navigation shortcuts for the disconnected state (Rescan lives in the shell header).
    fn overview_offline_links(cx: &mut Context<Self>) -> gpui::Div {
        Self::card()
            .child(Self::card_header(
                "Available offline",
                "Profiles and macros are saved on this computer.",
                None,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(Self::secondary_button(
                        ("overview-offline", 0),
                        "Open profiles",
                        Self::overview_nav(Page::Profiles),
                        cx,
                    ))
                    .child(Self::secondary_button(
                        ("overview-offline", 1),
                        "Open macros",
                        Self::overview_nav(Page::Macros),
                        cx,
                    ))
                    .child(Self::secondary_button(
                        ("overview-offline", 2),
                        "Browse key map",
                        Self::overview_nav(Page::Keys),
                        cx,
                    )),
            )
    }

    fn overview_status_line(message: impl Into<String>, color: u32) -> gpui::Div {
        Self::surface()
            .w_full()
            .px_4()
            .py_3()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(7.))
                    .h(px(7.))
                    .rounded_full()
                    .bg(gpui::rgb(color)),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::rgb(TEXT))
                    .child(message.into()),
            )
    }

    pub(in crate::ui) fn overview(&self, cx: &mut Context<Self>) -> gpui::Div {
        let root = div().flex().flex_col().gap_5().w_full();

        if self.devices.is_empty() {
            return root
                .child(Self::overview_empty_state())
                .child(Self::overview_offline_links(cx));
        }

        let d = &self.devices[0];
        let is_bluetooth = d.is_bluetooth_g75();
        let is_receiver = d.is_receiver_g75();
        let is_wired = d.is_wired_g75();
        let supported = is_bluetooth || is_receiver || is_wired;
        let connection = if is_bluetooth {
            "Bluetooth · temporarily disabled (low reliability)"
        } else if is_receiver {
            "2.4 GHz receiver"
        } else if is_wired {
            "USB-C wired"
        } else {
            "HID device"
        };
        let product_name = if supported {
            format!("MCHOSE {}", crate::model::active().display_name)
        } else {
            d.product.trim().to_string()
        };
        let sync_failed = self.state_status == OperationStatus::Error;

        // ── Hero identity card ───────────────────────────────────────────────
        let status = if is_bluetooth {
            Self::overview_pill("Temporarily disabled", AMBER, AMBER_SURFACE)
        } else if supported {
            Self::overview_pill("Connected", GREEN, GREEN_SURFACE)
        } else {
            Self::overview_pill("Unrecognized", MUTED, PANEL_2)
        };

        let identity = div()
            .flex()
            .flex_col()
            .gap_1()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(24.))
                            .text_color(gpui::rgb(TEXT))
                            .child(product_name),
                    )
                    .child(status),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child(connection),
            );

        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Self::primary_button(
                ("overview-action", 0),
                "Edit lighting",
                Self::overview_nav(Page::Lighting),
                cx,
            ))
            .child(Self::secondary_button(
                ("overview-action", 1),
                "Remap keys",
                Self::overview_nav(Page::Keys),
                cx,
            ))
            .child(Self::secondary_button(
                ("overview-action", 2),
                "Open macros",
                Self::overview_nav(Page::Macros),
                cx,
            ));

        let hero = Self::card().child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_5()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .flex_1()
                        .min_w(px(320.))
                        .child(identity)
                        .child(actions),
                )
                .child(self.overview_battery_panel()),
        );

        // Only surface an access warning when something actually needs attention.
        let access_notice = if is_bluetooth {
            Some(Self::notice(
                crate::device::BLUETOOTH_DISABLED_MESSAGE,
                AMBER,
                AMBER_SURFACE,
            ))
        } else if d.permission.contains("denied")
            || d.permission.contains("Could not open")
            || d.permission.contains("not matched")
            || d.permission.contains("not available")
        {
            Some(Self::notice(d.permission.clone(), AMBER, AMBER_SURFACE))
        } else {
            None
        };

        // Schema-derived models are usable but not yet exercised on hardware here.
        let model_notice = (!crate::model::active().verified).then(|| {
            Self::notice(
                format!(
                    "{} is schema-derived and has not been tested on live hardware here. Writes use the guarded transactional path, but model-specific behavior is unverified.",
                    crate::model::active().display_name
                ),
                MUTED,
                PANEL_2,
            )
        });

        // ── Live status summary ──────────────────────────────────────────────
        let summary = if let Some(snapshot) = self.device_state.as_ref() {
            let color_mode = if snapshot.lighting_multicolor {
                "Multi-color"
            } else {
                "Single color"
            };
            let sleep_label = if snapshot.sleep_raw == 0 {
                "Never".to_string()
            } else {
                format!("{} min", snapshot.sleep_raw / 2)
            };
            let mode_accent = if snapshot.mac_mode_active {
                AMBER
            } else {
                GREEN
            };
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(Self::stat_card(
                    "Lighting",
                    snapshot.effect_name,
                    format!(
                        "Brightness {} · {} · Speed {}",
                        crate::model::active().format_brightness_compact(snapshot.brightness),
                        color_mode,
                        snapshot.lighting_speed + 1
                    ),
                    ACCENT,
                ))
                .child(Self::stat_card(
                    "Polling rate",
                    snapshot.polling_rate,
                    format!("Latency · {}", snapshot.latency),
                    ACCENT,
                ))
                .child(Self::stat_card(
                    "Keyboard mode",
                    Self::os_mode_label(snapshot.mac_mode_active),
                    format!("Sleep timeout · {sleep_label}"),
                    mode_accent,
                ))
        } else if is_bluetooth {
            Self::overview_status_line(
                "Bluetooth operations are disabled · switch the keyboard to its 2.4 GHz dongle or USB-C to edit settings.",
                AMBER,
            )
        } else if self.reading_state {
            Self::overview_status_line("Reading keyboard settings…", ACCENT_BRIGHT)
        } else if sync_failed {
            Self::overview_status_line(
                "Could not read keyboard settings. Wake the keyboard and choose Sync Keyboard.",
                AMBER,
            )
        } else {
            Self::overview_status_line("Choose Sync Keyboard to read live settings.", MUTED)
        };

        root.child(hero)
            .when_some(access_notice, |col, notice| col.child(notice))
            .when_some(model_notice, |col, notice| col.child(notice))
            .child(summary)
    }
}
