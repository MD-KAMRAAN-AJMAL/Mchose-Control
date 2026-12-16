use super::super::*;

fn chip(
    label: String,
    id: (&'static str, usize),
    selected: bool,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> impl IntoElement + 'static {
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(gpui::rgb(if selected { 0x20372f } else { PANEL_2 }))
        .text_xs()
        .text_color(gpui::rgb(if selected { GREEN } else { TEXT }))
        .cursor_pointer()
        .id(id)
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut layers = Vec::new();
    for (index, label) in [(0, "Default"), (1, "Fn"), (2, "Fn2")] {
        layers.push(chip(
            label.into(),
            ("key-layer", usize::from(index)),
            this.selected_layer == index,
            move |this, cx| {
                this.selected_layer = index;
                cx.notify();
            },
            cx,
        ));
    }
    let mut key_slots = Vec::new();
    for index in 0..96 {
        let label = observed_key_label(index)
            .map(|key| format!("{index:02} · {key}"))
            .unwrap_or_else(|| format!("{index:02} · Spacer"));
        key_slots.push(chip(
            label,
            ("key-slot", index),
            this.selected_key == index,
            move |this, cx| {
                this.selected_key = index;
                cx.notify();
            },
            cx,
        ));
    }
    let assignments: [(&'static str, [u8; 4]); 11] = [
        ("Default", [0, 0, 0, 0]),
        ("Esc", [0, 0, 0, 41]),
        ("A", [0, 0, 0, 4]),
        ("B", [0, 0, 0, 5]),
        ("C", [0, 0, 0, 6]),
        ("Enter", [0, 0, 0, 40]),
        ("Space", [0, 0, 0, 44]),
        ("Left Option", [0, 4, 0, 0]),
        ("Left Command", [0, 8, 0, 0]),
        ("Right Ctrl", [0, 16, 0, 0]),
        ("Fn layer", [0x0d, 0, 0, 0]),
    ];
    let assignment_buttons: Vec<_> = assignments
        .into_iter()
        .map(|(label, code)| {
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .border_1()
                .border_color(gpui::rgb(BORDER))
                .bg(gpui::rgb(PANEL_2))
                .text_xs()
                .cursor_pointer()
                .hover(|style| style.bg(gpui::rgb(0x222a35)))
                .id(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let index = this.selected_key;
                    let layer = this.selected_layer;
                    Dashboard::run_control_action(
                        this,
                        cx,
                        "Writing key layer…",
                        "Key layer write verified by full-block readback.",
                        move || {
                            crate::services::KeyboardService::set_key_mapping(layer, index, code)
                        },
                    );
                }))
                .child(label)
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label("KEY MAPPING"))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("Edit a key layer"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(gpui::rgb(MUTED))
                        .child("Select a layer and key slot, then assign a binding. Writing to Layer 0 automatically enables Windows/Custom mode (macSwitch = 0) so remaps take effect immediately."),
                ),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("MACOS QUICK PRESET"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .id("mac-custom-layout")
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(gpui::rgb(0x20372f))
                                .text_xs()
                                .text_color(gpui::rgb(GREEN))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        "Applying Mac Cmd/Opt layout (Win mode)…",
                                        "Enabled Windows/Custom mode and mapped slot 11 to Option + slot 17 to Command.",
                                        crate::services::KeyboardService::apply_mac_custom_layout,
                                    );
                                }))
                                .child("Mac Cmd/Opt layout (Win mode)"),
                        )
                        .child(
                            div()
                                .id("win-default-modifiers")
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(gpui::rgb(BORDER))
                                .bg(gpui::rgb(PANEL_2))
                                .text_xs()
                                .text_color(gpui::rgb(TEXT))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        "Restoring standard Win/Alt modifiers…",
                                        "Restored Layer 0 slot 11 to Win and slot 17 to Alt.",
                                        crate::services::KeyboardService::restore_win_modifiers,
                                    );
                                }))
                                .child("Standard Win/Alt layout"),
                        ),
                )
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                    "Built-in Mac mode (0x02) bypasses Layer 0 remaps and macros. Use \"Mac Cmd/Opt layout (Win mode)\" to keep Mac Option/Command placement alongside active remaps and macros.",
                )),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("LAYER"))
                .child(div().flex().flex_wrap().gap_2().children(layers)),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!(
                    "Selected slot {:02} ({}) · {} layer",
                    this.selected_key,
                    observed_key_label(this.selected_key).unwrap_or("Spacer"),
                    ["Default", "Fn", "Fn2"][this.selected_layer as usize]
                )))
                .child(div().flex().flex_wrap().gap_2().children(assignment_buttons)),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("G75 PRO KEY SLOTS (96 SLOTS · M HUB KEYLIST$6)"))
                .child(div().flex().flex_wrap().gap_1().children(key_slots)),
        )
        .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(this.control_message.clone()))
}
