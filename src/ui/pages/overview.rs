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

    /// Label-over-value fact used in the hero card's secondary strip.
    fn overview_fact(label: &'static str, value: impl Into<String>, mono: bool) -> gpui::Div {
        let value = value.into();
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(MUTED))
                    .child(label),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::rgb(TEXT))
                    .when(mono, |el| el.font_family("Menlo").text_size(px(11.5)))
                    .child(value),
            )
    }

    /// Right-aligned setting value in the "Current settings" card.
    fn overview_value(text: impl Into<String>) -> gpui::Div {
        div()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::rgb(TEXT))
            .child(text.into())
    }

    /// One label/value row inside the "Current settings" card.
    fn overview_setting_row(
        label: &'static str,
        hint: &'static str,
        value: gpui::Div,
        sub: Option<String>,
    ) -> gpui::Div {
        div()
            .w_full()
            .py_3()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap_x_4()
            .gap_y_1()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .flex_1()
                    .min_w(px(220.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(TEXT))
                            .child(label),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(hint),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(3.))
                    .min_w(px(160.))
                    .child(value)
                    .when_some(sub, |col, sub| {
                        col.child(div().text_xs().text_color(gpui::rgb(MUTED)).child(sub))
                    }),
            )
    }

    /// Inset battery / power panel on the right side of the hero card.
    fn overview_battery_panel(&self, connection: &str) -> gpui::Div {
        let sync_failed = self.state_status == OperationStatus::Error;

        let mut eyebrow = "BATTERY";
        let mut value = "—".to_string();
        let mut value_color = MUTED;
        let mut bar = Self::overview_bar(0, GREEN);
        let mut caption = "Sync to read battery level".to_string();
        let mut caption_color = MUTED;
        let mut caption_right = Some(connection.to_string());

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
                caption_right = Some(connection.to_string());
            } else {
                eyebrow = "POWER";
                value = "USB-C".into();
                value_color = TEXT;
                bar = Self::overview_bar(100, GREEN);
                caption = "USB power".into();
                caption_color = MUTED;
                caption_right = Some(connection.to_string());
            }
        } else if self.reading_state {
            caption = "Reading battery level…".into();
            caption_color = ACCENT_BRIGHT;
        } else if sync_failed {
            caption = "Could not read battery level".into();
            caption_color = AMBER;
        }

        div()
            .w(px(280.))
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
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x_3()
                    .gap_y_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(caption_color))
                            .child(caption),
                    )
                    .when_some(caption_right, |row, right| {
                        row.child(div().text_xs().text_color(gpui::rgb(MUTED)).child(right))
                    }),
            )
    }

    /// Calm empty state shown when no G75 Pro is enumerated on USB or the receiver.
    fn overview_empty_state() -> gpui::Div {
        Self::card()
            .child(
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
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(MUTED))
                                    .child("G75"),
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
                                        "Connect the MCHOSE G75 Pro with its 2.4 GHz receiver or a USB-C cable, wake the keyboard, then choose Rescan in the top bar.",
                                    ),
                            ),
                    ),
            )
            .child(Self::hairline())
            .child(
                div()
                    .w_full()
                    .px_4()
                    .py_3()
                    .rounded_xl()
                    .bg(gpui::rgb(PANEL_2))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("After the first verified sync"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(
                                "Device identity, USB access, battery or USB-C power, the active lighting effect, polling rate, and keyboard mode appear here.",
                            ),
                    ),
            )
    }

    /// Navigation shortcuts for the disconnected state (Rescan lives in the shell header).
    fn overview_offline_links(cx: &mut Context<Self>) -> gpui::Div {
        Self::card()
            .child(Self::card_header(
                "Available while offline",
                "Saved profiles and macro drafts live on this Mac. Pages can be browsed now; hardware changes need the keyboard connected.",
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

    pub(in crate::ui) fn overview(&self, cx: &mut Context<Self>) -> gpui::Div {
        let root = div().flex().flex_col().gap_5().w_full();

        if self.devices.is_empty() {
            return root
                .child(Self::overview_empty_state())
                .child(Self::overview_offline_links(cx));
        }

        let d = &self.devices[0];
        let is_wireless = d.vendor_id == 0x41e4 && d.product_id == 0x2001;
        let is_wired = d.vendor_id == 0x258a && d.product_id == 0x010c;
        let supported = is_wireless || is_wired;
        let connection = if is_wireless {
            "2.4 GHz receiver"
        } else if is_wired {
            "USB-C wired"
        } else {
            "HID device"
        };
        let product_name = if supported {
            "MCHOSE G75 Pro".to_string()
        } else {
            d.product.clone()
        };
        let sync_failed = self.state_status == OperationStatus::Error;
        let target_label = self
            .device_state
            .as_ref()
            .map(|s| s.device_label.clone())
            .filter(|label| !label.is_empty());

        // ── Hero identity card ───────────────────────────────────────────────
        let status = if supported {
            Self::overview_pill("Connected", GREEN, GREEN_SURFACE)
        } else {
            Self::overview_pill("Unrecognized", MUTED, PANEL_2)
        };

        let identity = div()
            .flex()
            .items_center()
            .gap_3()
            .min_w(px(0.))
            .child(
                div()
                    .flex_none()
                    .w(px(48.))
                    .h(px(48.))
                    .rounded_xl()
                    .bg(gpui::rgb(KB_CHASSIS))
                    .border_1()
                    .border_color(gpui::rgb(KB_CHASSIS_EDGE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::rgb(KEYCAP_BG))
                            .child("G75"),
                    ),
            )
            .child(
                div()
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
                            .child(format!("{} · {}", d.manufacturer, connection)),
                    )
                    .when(target_label.is_some(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child(target_label.clone().unwrap_or_default()),
                        )
                    }),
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

        let permission = if d.permission.contains("denied") {
            Self::notice(
                format!("Device access · {}", d.permission),
                AMBER,
                AMBER_SURFACE,
            )
        } else {
            let dot = if d.permission.contains("open") {
                GREEN
            } else {
                MUTED
            };
            div()
                .w_full()
                .px_4()
                .py_3()
                .rounded_xl()
                .bg(gpui::rgb(PANEL_2))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(gpui::rgb(dot)))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(MUTED))
                        .child("Device access"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(TEXT))
                        .child(d.permission.clone()),
                )
        };

        let hero = Self::card()
            .child(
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
                    .child(self.overview_battery_panel(connection)),
            )
            .child(Self::hairline())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x_6()
                    .gap_y_3()
                    .child(Self::overview_fact(
                        "USB ID",
                        format!("{:04X}:{:04X}", d.vendor_id, d.product_id),
                        true,
                    ))
                    .child(Self::overview_fact(
                        "MANUFACTURER",
                        d.manufacturer.clone(),
                        false,
                    ))
                    .child(Self::overview_fact(
                        "HID COLLECTIONS",
                        d.collections.to_string(),
                        false,
                    ))
                    .child(
                        Self::overview_fact("HID USAGES", d.usages.clone(), true)
                            .flex_1()
                            .min_w(px(220.)),
                    ),
            )
            .child(permission);

        // ── Metric tiles ─────────────────────────────────────────────────────
        let stats = if let Some(snapshot) = self.device_state.as_ref() {
            let pct = snapshot.battery_raw.min(100);
            let color_mode = if snapshot.lighting_multicolor {
                "Multi-color"
            } else {
                "Single color"
            };
            let (battery_value, battery_detail, battery_accent) = if snapshot.is_wireless {
                let low = pct <= 15 && !snapshot.battery_charging() && !snapshot.battery_full();
                let detail = if snapshot.battery_full() {
                    format!("{connection} · full")
                } else if snapshot.battery_charging() {
                    format!("{connection} · charging")
                } else if low {
                    format!("{connection} · low battery")
                } else {
                    connection.to_string()
                };
                (
                    format!("{pct}%"),
                    detail,
                    if low { AMBER } else { GREEN },
                )
            } else {
                ("USB-C".to_string(), "Wired connection".to_string(), GREEN)
            };

            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(Self::stat_card(
                    "Active effect",
                    snapshot.effect_name,
                    format!(
                        "Brightness {}/9 · {} · Speed {}",
                        snapshot.brightness,
                        color_mode,
                        snapshot.lighting_speed + 1
                    ),
                    ACCENT,
                ))
                .child(Self::stat_card(
                    "Polling rate",
                    snapshot.polling_rate,
                    format!("{} latency mode", snapshot.latency),
                    ACCENT,
                ))
                .child(Self::stat_card(
                    "Battery / link",
                    battery_value,
                    battery_detail,
                    battery_accent,
                ))
        } else {
            let pending_detail = if self.reading_state {
                "Reading from keyboard…"
            } else if sync_failed {
                "Could not read · sync again"
            } else {
                "Sync to read live settings"
            };
            let link_detail = if self.reading_state {
                format!("{connection} · reading…")
            } else if sync_failed {
                format!("{connection} · not synced")
            } else {
                format!("{connection} · awaiting sync")
            };

            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(Self::stat_card(
                    "Active effect",
                    "—",
                    pending_detail,
                    MUTED,
                ))
                .child(Self::stat_card(
                    "Polling rate",
                    "—",
                    pending_detail,
                    MUTED,
                ))
                .child(Self::stat_card(
                    "Battery / link",
                    "—",
                    link_detail,
                    MUTED,
                ))
        };

        // ── Current settings card ────────────────────────────────────────────
        let mut rows: Vec<gpui::Div> = Vec::new();
        let settings_hint;

        if let Some(snapshot) = self.device_state.as_ref() {
            settings_hint = "Read from the keyboard";

            let color_mode = if snapshot.lighting_multicolor {
                "Multi-color"
            } else {
                "Single color"
            };
            rows.push(Self::overview_setting_row(
                "Lighting",
                "Effect, brightness, color mode, and speed",
                Self::overview_value(format!(
                    "{} · brightness {}/9",
                    snapshot.effect_name, snapshot.brightness
                )),
                Some(format!(
                    "{color_mode} · Speed {}",
                    snapshot.lighting_speed + 1
                )),
            ));
            rows.push(Self::hairline());

            rows.push(Self::overview_setting_row(
                "Polling rate & latency",
                "Report rate and response mode",
                Self::overview_value(snapshot.polling_rate),
                Some(format!("{} latency mode", snapshot.latency)),
            ));
            rows.push(Self::hairline());

            let sleep = if snapshot.sleep_raw == 0 {
                "Never".to_string()
            } else {
                format!("{} min", snapshot.sleep_raw / 2)
            };
            let mode_value = if snapshot.mac_mode == 2 {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Self::status_chip(
                        Self::os_mode_label(snapshot.mac_mode),
                        AMBER,
                        AMBER_SURFACE,
                    ))
            } else {
                Self::overview_value(Self::os_mode_label(snapshot.mac_mode))
            };
            rows.push(Self::overview_setting_row(
                "Keyboard mode & sleep timeout",
                "OS layout and idle sleep timer",
                mode_value,
                Some(format!("Sleep timeout · {sleep}")),
            ));
            rows.push(Self::hairline());

            let (battery_value, battery_sub, status_chip) = if snapshot.is_wireless {
                let pct = snapshot.battery_raw.min(100);
                let chip = if snapshot.battery_full() {
                    Some(Self::status_chip("Full", GREEN, GREEN_SURFACE))
                } else if snapshot.battery_charging() {
                    Some(Self::status_chip("Charging", GREEN, GREEN_SURFACE))
                } else if pct <= 15 {
                    Some(Self::status_chip("Low battery", AMBER, AMBER_SURFACE))
                } else {
                    None
                };
                (format!("{pct}%"), connection.to_string(), chip)
            } else {
                ("USB-C".to_string(), "Wired connection".to_string(), None)
            };
            let mut battery_cell = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap_2()
                .child(Self::overview_value(battery_value));
            if let Some(chip) = status_chip {
                battery_cell = battery_cell.child(chip);
            }
            rows.push(Self::overview_setting_row(
                "Battery / connection",
                "Power source and live link",
                battery_cell,
                Some(battery_sub),
            ));
        } else {
            let (state_title, state_hint, state_color) = if self.reading_state {
                (
                    "Reading settings…",
                    "Reading configuration blocks from the keyboard. Values appear after readback.",
                    TEXT,
                )
            } else if sync_failed {
                (
                    "Could not read settings",
                    "Wake the keyboard, then choose Sync Keyboard in the top bar.",
                    AMBER,
                )
            } else {
                (
                    "Not synced",
                    "Choose Sync Keyboard in the top bar to read the current configuration.",
                    TEXT,
                )
            };
            settings_hint = if self.reading_state {
                "Reading from the keyboard…"
            } else if sync_failed {
                "Keyboard found · read failed"
            } else {
                "Waiting for the first sync"
            };
            let state_value = div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(gpui::rgb(state_color))
                .child(state_title);
            rows.push(Self::overview_setting_row(
                "Keyboard state",
                state_hint,
                state_value,
                None,
            ));
        }

        let shortcuts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Self::secondary_button(
                ("overview-shortcut", 0),
                "Edit lighting",
                Self::overview_nav(Page::Lighting),
                cx,
            ))
            .child(Self::secondary_button(
                ("overview-shortcut", 1),
                "Remap keys",
                Self::overview_nav(Page::Keys),
                cx,
            ))
            .child(Self::secondary_button(
                ("overview-shortcut", 2),
                "Open performance",
                Self::overview_nav(Page::Performance),
                cx,
            ));

        let settings_card = Self::card()
            .child(Self::card_header(
                "Current settings",
                settings_hint,
                Some(shortcuts.into_any_element()),
            ))
            .child(div().w_full().flex().flex_col().children(rows));

        root.child(hero).child(stats).child(settings_card)
    }
}
