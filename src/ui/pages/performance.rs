use super::super::*;

fn setting_button(
    label: &'static str,
    success: &'static str,
    action: std::sync::Arc<dyn Fn() -> Result<(), String> + Send + Sync>,
    cx: &mut Context<Dashboard>,
) -> impl IntoElement + 'static {
    div()
        .px_4()
        .py_3()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(PANEL_2))
        .text_sm()
        .cursor_pointer()
        .hover(|style| style.bg(gpui::rgb(0x222a35)))
        .id(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            let action = action.clone();
            Dashboard::run_control_action(
                this,
                cx,
                "Applying performance setting…",
                success,
                move || action(),
            );
        }))
        .child(label)
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut rate_buttons = Vec::new();
    for (label, index) in [("250 Hz", 1), ("500 Hz", 2), ("1000 Hz", 3)] {
        rate_buttons.push(setting_button(
            label,
            "Polling rate saved and read back.",
            std::sync::Arc::new(move || crate::services::KeyboardService::set_polling_rate(index)),
            cx,
        ));
    }
    let mut latency_buttons = Vec::new();
    for (label, mode) in [("Speed", 0), ("Standard", 2)] {
        latency_buttons.push(setting_button(
            label,
            "Latency setting saved and read back.",
            std::sync::Arc::new(move || crate::services::KeyboardService::set_latency_mode(mode)),
            cx,
        ));
    }
    let mut win_buttons = Vec::new();
    for (label, value) in [("Unlock Windows key", false), ("Lock Windows key", true)] {
        win_buttons.push(setting_button(
            label,
            "Windows key setting saved and read back.",
            std::sync::Arc::new(move || crate::services::KeyboardService::set_win_key_lock(value)),
            cx,
        ));
    }
    let mut mac_buttons = Vec::new();
    for (label, value) in [
        ("Windows / Custom mode (macros active)", false),
        ("Mac mode (built-in layout)", true),
    ] {
        mac_buttons.push(setting_button(
            label,
            "Keyboard mode saved and read back.",
            std::sync::Arc::new(move || crate::services::KeyboardService::set_mac_mode(value)),
            cx,
        ));
    }
    let mut sleep_buttons = Vec::new();
    for (label, minutes) in [
        ("Never", 0u8),
        ("1 min", 1),
        ("2 min", 2),
        ("5 min", 5),
        ("10 min", 10),
        ("15 min", 15),
        ("20 min", 20),
    ] {
        sleep_buttons.push(setting_button(
            label,
            "Sleep timeout saved and read back.",
            std::sync::Arc::new(move || {
                crate::services::KeyboardService::set_sleep_minutes(minutes)
            }),
            cx,
        ));
    }

    let sleep_status = this
        .device_state
        .as_ref()
        .map(|state| {
            if state.sleep_raw == 0 {
                "Current sleep timeout: Never (0x00)".to_string()
            } else {
                format!(
                    "Current sleep timeout: {} min (raw byte 0x{:02X})",
                    state.sleep_raw / 2,
                    state.sleep_raw
                )
            }
        })
        .unwrap_or_else(|| "Read device settings on Overview to inspect the sleep timeout.".into());

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label("PERFORMANCE"))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("Tune keyboard response"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(gpui::rgb(MUTED))
                        .child("Each change preserves the remaining performance bytes and checks the full readback."),
                ),
        )
        .child(performance_card("Polling rate", rate_buttons))
        .child(performance_card("Latency", latency_buttons))
        .child(performance_card("Windows key lock", win_buttons))
        .child(performance_card("Keyboard mode", mac_buttons))
        .child(performance_card("Sleep timeout (2.4 GHz wireless)", sleep_buttons))
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label("SLEEP & MODE NOTES"))
                .child(div().text_sm().text_color(gpui::rgb(TEXT)).child(sleep_status))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                    "G75 Pro encodes sleep timeout as minutes × 2 in perf[24]. Mac mode (perf[27] = 0x02) uses the firmware Mac layout and ignores Layer 0 remaps/macros; choose Windows/Custom mode (0x00) to enable custom keys and macros.",
                )),
        )
        .child(
            div()
                .text_sm()
                .text_color(gpui::rgb(MUTED))
                .child(this.control_message.clone()),
        )
}

fn performance_card(title: &'static str, buttons: Vec<impl IntoElement + 'static>) -> gpui::Div {
    Dashboard::surface()
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT))
                .child(title),
        )
        .child(div().flex().flex_wrap().gap_2().children(buttons))
}
