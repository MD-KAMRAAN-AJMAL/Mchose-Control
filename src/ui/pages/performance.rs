use super::super::keyboard_layout::G75_PRO_KEYS;
use super::super::*;

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let snapshot = this.device_state.as_ref();
    let mac_active = snapshot.is_some_and(|state| state.mac_mode == 2);

    // ── Polling rate ─────────────────────────────────────────────────────
    let mut rate_buttons = Vec::new();
    for (label, index) in [("250 Hz", 1u8), ("500 Hz", 2), ("1000 Hz", 3)] {
        let active = snapshot.is_some_and(|state| state.raw_performance.get(1) == Some(&index));
        rate_buttons.push(Dashboard::pill_button(
            ("perf-rate", usize::from(index)),
            label,
            active,
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Updating polling rate…",
                    "Polling rate saved and verified.",
                    move || crate::services::KeyboardService::set_polling_rate(index),
                );
            },
            cx,
        ));
    }

    // ── Latency ──────────────────────────────────────────────────────────
    let mut latency_buttons = Vec::new();
    for (idx, (label, mode)) in [("Speed (Low Latency)", 0u8), ("Standard", 2)]
        .into_iter()
        .enumerate()
    {
        let active = snapshot.is_some_and(|state| state.raw_performance.get(3) == Some(&mode));
        latency_buttons.push(Dashboard::pill_button(
            ("perf-lat", idx),
            label,
            active,
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Updating latency mode…",
                    "Latency mode saved and verified.",
                    move || crate::services::KeyboardService::set_latency_mode(mode),
                );
            },
            cx,
        ));
    }

    // ── Windows key lock ─────────────────────────────────────────────────
    let mut win_buttons = Vec::new();
    for (idx, (label, value)) in [("Unlocked", false), ("Locked", true)]
        .into_iter()
        .enumerate()
    {
        let active = snapshot.and_then(|state| state.win_key_locked) == Some(value);
        win_buttons.push(Dashboard::pill_button(
            ("perf-win", idx),
            label,
            active,
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Updating Windows key lock…",
                    "Windows key lock saved and verified.",
                    move || crate::services::KeyboardService::set_win_key_lock(value),
                );
            },
            cx,
        ));
    }

    // ── Operating mode ───────────────────────────────────────────────────
    let mut mac_buttons = Vec::new();
    for (idx, (label, value)) in [("Windows / Custom", false), ("Mac mode", true)]
        .into_iter()
        .enumerate()
    {
        let active = snapshot.is_some_and(|state| (state.mac_mode == 2) == value);
        mac_buttons.push(Dashboard::pill_button(
            ("perf-mac", idx),
            label,
            active,
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Switching keyboard OS mode…",
                    "Keyboard OS mode saved and verified.",
                    move || crate::services::KeyboardService::set_mac_mode(value),
                );
            },
            cx,
        ));
    }

    // ── Wireless sleep ───────────────────────────────────────────────────
    let mut sleep_buttons = Vec::new();
    for (idx, (label, minutes)) in [
        ("Never", 0u8),
        ("1 min", 1),
        ("2 min", 2),
        ("5 min", 5),
        ("10 min", 10),
        ("15 min", 15),
        ("20 min", 20),
    ]
    .into_iter()
    .enumerate()
    {
        let active = snapshot.is_some_and(|state| state.sleep_raw == minutes * 2);
        sleep_buttons.push(Dashboard::pill_button(
            ("perf-sleep", idx),
            label,
            active,
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Updating wireless sleep timeout…",
                    "Sleep timeout saved and verified.",
                    move || crate::services::KeyboardService::set_sleep_minutes(minutes),
                );
            },
            cx,
        ));
    }

    // ── Live readout text ────────────────────────────────────────────────
    let sleep_label = snapshot
        .map(|state| {
            if state.sleep_raw == 0 {
                "Never".to_string()
            } else {
                format!("{} min", state.sleep_raw / 2)
            }
        })
        .unwrap_or_else(|| "—".to_string());

    let response_chip = snapshot.map(|state| {
        let rate = match state.raw_performance.get(1).copied() {
            Some(1) => "250 Hz",
            Some(2) => "500 Hz",
            Some(3) => "1000 Hz",
            _ => "—",
        };
        let latency = match state.raw_performance.get(3).copied() {
            Some(0) => "Speed",
            Some(2) => "Standard",
            Some(3) => "Special",
            _ => "—",
        };
        Dashboard::status_chip(format!("{rate} · {latency}"), MUTED, PANEL_2).into_any_element()
    });

    let mode_chip = snapshot.map(|state| {
        let label = Dashboard::os_mode_label(state.mac_mode);
        if mac_active {
            Dashboard::status_chip(label, AMBER, AMBER_SURFACE).into_any_element()
        } else {
            Dashboard::status_chip(label, MUTED, PANEL_2).into_any_element()
        }
    });

    let sleep_chip = snapshot.map(|_| {
        Dashboard::status_chip(format!("Sleep · {sleep_label}"), MUTED, PANEL_2).into_any_element()
    });

    // ── Cards ────────────────────────────────────────────────────────────
    let response_card = Dashboard::card()
        .flex_1()
        .min_w(px(460.))
        .child(Dashboard::card_header(
            "Device response",
            "Report timing, verified after every change",
            response_chip,
        ))
        .child(rows(vec![
            setting_row(
                "Polling rate",
                "USB-C and 2.4 GHz report frequency",
                rate_buttons,
            ),
            setting_row(
                "Latency",
                "Speed (Low Latency) or the standard profile",
                latency_buttons,
            ),
        ]));

    let behavior_card = Dashboard::card()
        .flex_1()
        .min_w(px(420.))
        .child(Dashboard::card_header(
            "Keyboard behavior",
            "OS mode and Windows key handling",
            mode_chip,
        ))
        .child(rows(vec![
            setting_row(
                "Operating mode",
                "Mac mode uses the built-in layout; Windows / Custom adds remaps",
                mac_buttons,
            ),
            setting_row(
                "Windows key",
                "Blocks the Windows key during play",
                win_buttons,
            ),
        ]))
        .when(mac_active, |card| {
            card.child(Dashboard::notice(
                "Mac mode is active. Custom remaps and macros on the Default Layer are paused until you switch back to Windows / Custom.",
                AMBER,
                AMBER_SURFACE,
            ))
        });

    let wireless_card = Dashboard::card()
        .child(Dashboard::card_header(
            "Wireless",
            "Power saving on the 2.4 GHz receiver",
            sleep_chip,
        ))
        .child(setting_row(
            "Sleep after",
            "Idle minutes before the keyboard powers down",
            sleep_buttons,
        ))
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(MUTED))
                .child("Sleep applies on 2.4 GHz wireless. USB-C keeps the keyboard awake."),
        );

    let maintenance_card = Dashboard::card()
        .child(Dashboard::card_header(
            "Maintenance",
            "Factory restore for the Default Layer",
            Some(Dashboard::status_chip("Layer 0", MUTED, PANEL_2).into_any_element()),
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_5()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(300.))
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(summary_strip(vec![
                            ("Sleep timeout", sleep_label.clone()),
                            ("Restore target", "Default Layer".to_string()),
                        ]))
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child("Factory restore writes the original G75 Pro layout to every key on the Default Layer. Fn and Fn2 layers, lighting, and saved profiles are left untouched."),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(320.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(restore_controls(this.confirm_factory_reset, cx)),
                ),
        );

    div()
        .flex()
        .flex_col()
        .gap_5()
        .w_full()
        .when(snapshot.is_none(), |page| {
            page.child(Dashboard::notice(
                "Connect and sync the G75 Pro to view current settings. Every change is verified against the keyboard before it is shown here.",
                AMBER,
                AMBER_SURFACE,
            ))
        })
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_5()
                .child(response_card)
                .child(behavior_card),
        )
        .child(wireless_card)
        .child(maintenance_card)
}

/// A macOS System Settings style row: label + hint on the left, the
/// segmented control right-aligned. Wraps to a second line instead of
/// clipping when the card gets narrow.
fn setting_row(
    label: &'static str,
    hint: &'static str,
    controls: Vec<gpui::AnyElement>,
) -> gpui::Div {
    div()
        .w_full()
        .py_3()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w(px(190.))
                .flex()
                .flex_col()
                .gap_1()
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
                .flex_wrap()
                .justify_end()
                .gap_2()
                .min_w(px(0.))
                .children(controls),
        )
}

/// Stacks rows with hairline separators instead of nested outlined boxes.
fn rows(rows: Vec<gpui::Div>) -> gpui::Div {
    let mut column = div().w_full().flex().flex_col();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            column = column.child(Dashboard::hairline());
        }
        column = column.child(row);
    }
    column
}

/// Quiet inset summary used by the maintenance card.
fn summary_strip(items: Vec<(&'static str, String)>) -> gpui::Div {
    let mut strip = div()
        .w_full()
        .p_4()
        .rounded_xl()
        .bg(gpui::rgb(PANEL_2))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_4();
    for (index, (label, value)) in items.into_iter().enumerate() {
        if index > 0 {
            strip = strip.child(div().w(px(1.)).h(px(26.)).bg(gpui::rgb(BORDER)));
        }
        strip = strip.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(MUTED))
                        .child(label),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(gpui::rgb(TEXT))
                        .child(value),
                ),
        );
    }
    strip
}

/// Two-step factory key-mapping restore. The armed state is an inset
/// warning panel with the destructive action and a way out.
fn restore_controls(armed: bool, cx: &mut Context<Dashboard>) -> gpui::Div {
    if armed {
        return div()
            .w_full()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(gpui::rgb(AMBER))
            .bg(gpui::rgb(AMBER_SURFACE))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(gpui::rgb(AMBER)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("Replace the Default Layer?"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(TEXT))
                    .child("All Layer 0 remaps and macro assignments will be replaced by the factory layout."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(Dashboard::danger_button(
                        ("perf-reset-confirm", 0),
                        "Restore default key mapping",
                        |this, cx| {
                            this.confirm_factory_reset = false;
                            let entries: Vec<(usize, [u8; 4])> = G75_PRO_KEYS
                                .iter()
                                .map(|key| (key.slot, key.default_code))
                                .collect();
                            Dashboard::run_control_action(
                                this,
                                cx,
                                "Restoring Default Layer factory key map…",
                                "Default Layer keys restored to factory layout.",
                                move || {
                                    crate::services::KeyboardService::restore_layer_defaults(
                                        0, &entries,
                                    )
                                },
                            );
                        },
                        cx,
                    ))
                    .child(Dashboard::secondary_button(
                        ("perf-reset-cancel", 0),
                        "Cancel",
                        |this, cx| {
                            this.confirm_factory_reset = false;
                            cx.notify();
                        },
                        cx,
                    )),
            );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .child(Dashboard::secondary_button(
                    ("perf-reset-arm", 0),
                    "Restore default key mapping",
                    |this, cx| {
                        this.confirm_factory_reset = true;
                        cx.notify();
                    },
                    cx,
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(MUTED))
                .child("Two-step confirmation. Nothing is written until you confirm."),
        )
}
