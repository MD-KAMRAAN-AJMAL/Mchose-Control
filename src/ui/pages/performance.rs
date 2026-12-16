use super::super::keyboard_layout::G75_PRO_KEYS;
use super::super::*;

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let snapshot = this.device_state.as_ref();

    let mut rate_buttons = Vec::new();
    for (label, index) in [("250 Hz", 1u8), ("500 Hz", 2), ("1000 Hz", 3)] {
        let active = snapshot.is_some_and(|s| s.raw_performance.get(1) == Some(&index));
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

    let mut latency_buttons = Vec::new();
    for (idx, (label, mode)) in [("Speed (Low Latency)", 0u8), ("Standard", 2)]
        .into_iter()
        .enumerate()
    {
        let active = snapshot.is_some_and(|s| s.raw_performance.get(3) == Some(&mode));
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

    let mut win_buttons = Vec::new();
    for (idx, (label, value)) in [("Unlocked", false), ("Locked", true)]
        .into_iter()
        .enumerate()
    {
        let active = snapshot.and_then(|s| s.win_key_locked) == Some(value);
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

    let mut mac_buttons = Vec::new();
    for (idx, (label, value)) in [
        ("Windows / Custom Mode (Macros & Remaps Active)", false),
        ("Mac Mode (Built-in Layout, Ignores Layer 0)", true),
    ]
    .into_iter()
    .enumerate()
    {
        let active = snapshot.is_some_and(|s| (s.mac_mode == 2) == value);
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
        let active = snapshot.is_some_and(|s| s.sleep_raw == minutes * 2);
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

    let sleep_status = snapshot
        .map(|state| {
            if state.sleep_raw == 0 {
                "Active sleep timer: Never (0x00)".to_string()
            } else {
                format!(
                    "Active sleep timer: {} min (raw 0x{:02X})",
                    state.sleep_raw / 2,
                    state.sleep_raw
                )
            }
        })
        .unwrap_or_else(|| "Sync keyboard to inspect current performance settings.".into());

    let reset_controls = if this.confirm_factory_reset {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("perf-reset-confirm")
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(gpui::rgb(RED_SURFACE))
                    .border_1()
                    .border_color(gpui::rgb(RED))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(RED))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_factory_reset = false;
                        let entries: Vec<(usize, [u8; 4])> = G75_PRO_KEYS
                            .iter()
                            .map(|k| (k.slot, k.default_code))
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
                    }))
                    .child("Confirm Restore Default Keys"),
            )
            .child(Dashboard::pill_button(
                ("perf-reset-cancel", 0),
                "Cancel",
                false,
                |this, cx| {
                    this.confirm_factory_reset = false;
                    cx.notify();
                },
                cx,
            ))
    } else {
        div().flex().child(Dashboard::pill_button(
            ("perf-reset-arm", 0),
            "Restore Default Layer Factory Keys",
            false,
            |this, cx| {
                this.confirm_factory_reset = true;
                cx.notify();
            },
            cx,
        ))
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .when(snapshot.is_none(), |page| {
            page.child(
                Dashboard::surface()
                    .p_4()
                    .border_1()
                    .border_color(gpui::rgb(AMBER))
                    .bg(gpui::rgb(AMBER_SURFACE))
                    .text_sm()
                    .text_color(gpui::rgb(TEXT))
                    .child("Connect and sync the G75 Pro to view current settings. Changes are verified against the keyboard."),
            )
        })
        .child(performance_group("DEVICE RESPONSE", vec![
            performance_row("Polling rate", "USB-C and 2.4 GHz report frequency", rate_buttons),
            performance_row("Latency", "Choose the response profile", latency_buttons),
        ]))
        .child(performance_group("KEYBOARD BEHAVIOR", vec![
            performance_row("Operating mode", "Custom mode enables remaps and macros", mac_buttons),
            performance_row("Windows key", "Lock is available in custom mode", win_buttons),
        ]))
        .child(performance_group("WIRELESS", vec![
            performance_row("Sleep after", "Idle timeout for the wireless keyboard", sleep_buttons),
        ]))
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("TELEMETRY & MAINTENANCE"))
                .child(div().text_xs().text_color(gpui::rgb(TEXT)).child(sleep_status))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                    "G75 Pro encodes sleep timeout as minutes × 2 in perf[24]. Mac mode (perf[27] = 0x02) ignores Layer 0 remaps & macros; use Windows/Custom mode (0x00) for custom bindings.",
                ))
                .child(reset_controls),
        )
}

fn performance_group(title: &'static str, rows: Vec<gpui::Div>) -> gpui::Div {
    Dashboard::surface()
        .px_5()
        .py_2()
        .flex()
        .flex_col()
        .child(
            div()
                .py_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(MUTED))
                .child(title),
        )
        .children(rows)
}

fn performance_row(
    title: &'static str,
    description: &'static str,
    buttons: Vec<gpui::AnyElement>,
) -> gpui::Div {
    div()
        .w_full()
        .py_4()
        .border_t_1()
        .border_color(gpui::rgb(BORDER))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w(px(180.))
                .flex()
                .flex_col()
                .gap_1()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT))
                .child(title)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(gpui::rgb(MUTED))
                        .child(description),
                ),
        )
        .child(div().flex().flex_wrap().gap_1().children(buttons))
}
