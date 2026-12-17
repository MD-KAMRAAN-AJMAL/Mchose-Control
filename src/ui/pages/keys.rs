use super::super::components::KeyboardViewMode;
use super::super::keyboard_layout::{
    decode_key_code, physical_key, BASIC_KEY_CHOICES, G75_PRO_KEYS, MEDIA_CHOICES, MOUSE_CHOICES,
    SHORTCUT_CHOICES, SPECIAL_CHOICES,
};
use super::super::*;

fn layer_name(layer: u8) -> &'static str {
    match layer {
        1 => "Fn",
        2 => "Fn2",
        _ => "Default",
    }
}

fn layer_hint(layer: u8) -> &'static str {
    match layer {
        1 => "Function",
        2 => "Second Fn",
        _ => "Base",
    }
}

/// Two-line layer option inside the segmented control: name plus a tiny hint.
fn layer_segment(index: u8, selected: bool, cx: &mut Context<Dashboard>) -> gpui::AnyElement {
    div()
        .id(("key-layer", usize::from(index)))
        .h(px(44.))
        .min_w(px(84.))
        .px_3()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(if selected { ACCENT } else { PANEL_2 }))
        .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL_2 }))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(1.))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(gpui::rgb(if selected {
                    ACCENT_SURFACE
                } else {
                    PANEL_HOVER
                }))
                .border_color(gpui::rgb(if selected { ACCENT } else { BORDER_STRONG }))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.selected_layer = index;
            cx.notify();
        }))
        .child(
            div()
                .text_xs()
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(gpui::rgb(if selected { ACCENT } else { TEXT }))
                .child(layer_name(index)),
        )
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(gpui::rgb(if selected { ACCENT } else { MUTED }))
                .child(layer_hint(index)),
        )
        .into_any_element()
}

fn legend_row(fill: u32, border: u32, label: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(12.))
                .h(px(12.))
                .rounded_md()
                .border_1()
                .border_color(gpui::rgb(border))
                .bg(gpui::rgb(fill)),
        )
        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(label))
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let layer = this.selected_layer;
    let target_layer = layer;
    let target_slot = this.selected_key;

    let selected_info = physical_key(this.selected_key);
    let selected_name = selected_info.map(|key| key.label).unwrap_or("Slot");
    let current_code = this
        .device_state
        .as_ref()
        .and_then(|state| state.raw_layers.get(usize::from(layer)))
        .and_then(|bytes| bytes.get(target_slot * 4..target_slot * 4 + 4))
        .and_then(|slice| <[u8; 4]>::try_from(slice).ok());
    let current_decoded = current_code
        .map(|code| {
            if code[0] == 3 {
                let idx = usize::from(code[3]);
                this.device_state
                    .as_ref()
                    .and_then(|s| s.device_macro_names.get(idx))
                    .filter(|name| !name.is_empty())
                    .map(|name| format!("Macro #{idx} · {name} ({})", decode_key_code(code)))
                    .unwrap_or_else(|| decode_key_code(code))
            } else {
                decode_key_code(code)
            }
        })
        .unwrap_or_else(|| "Sync the keyboard to read this key".into());

    let mut layer_buttons = Vec::new();
    for index in 0u8..=2 {
        layer_buttons.push(layer_segment(index, layer == index, cx));
    }

    // ── Toolbar: layer selector + modifier presets ──────────────────────────
    let toolbar = Dashboard::card().child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Dashboard::section_label("LAYER"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .p_1()
                            .rounded_xl()
                            .bg(gpui::rgb(PANEL_2))
                            .children(layer_buttons),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Dashboard::section_label("MODIFIER LAYOUT"))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(gpui::rgb(MUTED))
                                    .child("Layer 0"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(Dashboard::primary_button(
                                ("keys-mac-custom", 0),
                                "Mac Cmd / Option",
                                |this, cx| {
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        "Applying Mac modifier layout…",
                                        "Mac Cmd / Option layout saved and verified in Win/Custom mode.",
                                        crate::services::KeyboardService::apply_mac_custom_layout,
                                    );
                                },
                                cx,
                            ))
                            .child(Dashboard::secondary_button(
                                ("keys-win-restore", 1),
                                "Standard Win / Alt",
                                |this, cx| {
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        "Restoring standard modifiers…",
                                        "Standard Win / Alt layout saved and verified.",
                                        crate::services::KeyboardService::restore_win_modifiers,
                                    );
                                },
                                cx,
                            ))
                            .child(Dashboard::secondary_button(
                                ("keys-layer-reset", 2),
                                match target_layer {
                                    0 => "Restore Default Layer",
                                    1 => "Restore Fn Defaults",
                                    _ => "Clear Fn2 Layer",
                                },
                                move |this, cx| {
                                    let entries: Vec<(usize, [u8; 4])> = match target_layer {
                                        0 => G75_PRO_KEYS
                                            .iter()
                                            .map(|key| (key.slot, key.default_code))
                                            .collect(),
                                        1 => G75_PRO_KEYS
                                            .iter()
                                            .map(|key| (key.slot, key.default_fn_code))
                                            .collect(),
                                        _ => Vec::new(),
                                    };
                                    let (pending, done) = if target_layer == 2 {
                                        (
                                            "Clearing Fn2 layer bindings…",
                                            "Fn2 layer cleared and verified.",
                                        )
                                    } else {
                                        (
                                            "Restoring layer defaults…",
                                            "Layer restored to factory defaults and verified.",
                                        )
                                    };
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        pending,
                                        done,
                                        move || {
                                            crate::services::KeyboardService::restore_layer_defaults(
                                                target_layer,
                                                &entries,
                                            )
                                        },
                                    );
                                },
                                cx,
                            )),
                    ),
            ),
    );

    // ── Physical keyboard canvas ───────────────────────────────────────────
    let keyboard = this.render_physical_keyboard(
        "keys-kb",
        KeyboardViewMode::KeyMap,
        layer,
        |this, key, cx| {
            this.selected_key = key.slot;
            cx.notify();
        },
        cx,
    );

    let keyboard_card = Dashboard::card()
        .child(Dashboard::card_header(
            "G75 Pro layout",
            format!(
                "Click any key to inspect and remap it · {} keys",
                G75_PRO_KEYS.len()
            ),
            None,
        ))
        .child(
            div()
                .id("keys-kb-scroll")
                .w_full()
                .min_w(px(0.))
                .flex()
                .overflow_x_scroll()
                .child(keyboard.flex_none()),
        );

    // ── Action chooser categories ──────────────────────────────────────────
    let category_specs = [
        (KeyCategory::Basic, "Basic Keys"),
        (KeyCategory::Shortcuts, "Shortcuts"),
        (KeyCategory::Media, "Media & Sys"),
        (KeyCategory::Mouse, "Mouse"),
        (KeyCategory::Macros, "Macros"),
        (KeyCategory::Special, "Special"),
    ];
    let mut categories = Vec::new();
    for (category, label) in category_specs {
        categories.push(Dashboard::pill_button(
            ("key-cat", category as usize),
            label,
            this.key_category == category,
            move |this, cx| {
                this.key_category = category;
                cx.notify();
            },
            cx,
        ));
    }

    let mut action_buttons: Vec<gpui::AnyElement> = Vec::new();

    if this.key_category == KeyCategory::Macros {
        if this.library.macros.is_empty() {
            action_buttons.push(
                div()
                    .w_full()
                    .px_4()
                    .py_4()
                    .rounded_xl()
                    .bg(gpui::rgb(PANEL_2))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(TEXT))
                            .child("No local macros yet"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child("Create and save a macro on the Macros page, then return here to bind it to a key."),
                    )
                    .into_any_element(),
            );
        } else {
            for (idx, item) in this.library.macros.iter().enumerate() {
                let macro_name = item.name.clone();
                let drafts = this.library.macros.clone();
                let mode = this.macro_mode;
                let active = current_code.is_some_and(|code| {
                    if code[0] != 3 {
                        return false;
                    }
                    let slot = usize::from(code[3]);
                    match this
                        .device_state
                        .as_ref()
                        .and_then(|s| s.device_macro_names.get(slot))
                        .filter(|name| !name.is_empty())
                    {
                        Some(hw_name) => hw_name == &item.name,
                        None => slot == idx,
                    }
                });
                action_buttons.push(Dashboard::pill_button(
                    ("key-macro-bind", idx),
                    format!("Bind Macro · {}", item.name),
                    active,
                    move |this, cx| {
                        let drafts = drafts.clone();
                        let name = macro_name.clone();
                        Dashboard::run_control_action(
                            this,
                            cx,
                            "Writing macro and assigning key…",
                            "Macro assigned to key and verified.",
                            move || {
                                crate::services::KeyboardService::write_macros_and_assign(
                                    &drafts,
                                    &name,
                                    target_layer,
                                    target_slot,
                                    mode,
                                )
                            },
                        );
                    },
                    cx,
                ));
            }
        }
    } else {
        let catalog = match this.key_category {
            KeyCategory::Basic => BASIC_KEY_CHOICES,
            KeyCategory::Shortcuts => SHORTCUT_CHOICES,
            KeyCategory::Media => MEDIA_CHOICES,
            KeyCategory::Mouse => MOUSE_CHOICES,
            KeyCategory::Special => SPECIAL_CHOICES,
            KeyCategory::Macros => &[],
        };

        if this.key_category == KeyCategory::Special
            && let Some(info) = selected_info
        {
            let reset_code = info.default_for_layer(target_layer);
            action_buttons.push(Dashboard::pill_button(
                ("key-action-reset", target_slot),
                format!("Reset '{}' to Factory Default", info.label),
                current_code == Some(reset_code),
                move |this, cx| {
                    Dashboard::run_control_action(
                        this,
                        cx,
                        "Resetting key binding…",
                        "Key restored to default and verified.",
                        move || {
                            crate::services::KeyboardService::set_key_mapping(
                                target_layer,
                                target_slot,
                                reset_code,
                            )
                        },
                    );
                },
                cx,
            ));
        }

        for (idx, action) in catalog.iter().enumerate() {
            let code = action.code;
            let active = current_code == Some(code);
            action_buttons.push(Dashboard::pill_button(
                ("key-action", idx),
                action.label,
                active,
                move |this, cx| {
                    Dashboard::run_control_action(
                        this,
                        cx,
                        "Writing key mapping…",
                        "Key mapping saved and verified.",
                        move || {
                            crate::services::KeyboardService::set_key_mapping(
                                target_layer,
                                target_slot,
                                code,
                            )
                        },
                    );
                },
                cx,
            ));
        }
    }

    let option_count = match this.key_category {
        KeyCategory::Basic => BASIC_KEY_CHOICES.len(),
        KeyCategory::Shortcuts => SHORTCUT_CHOICES.len(),
        KeyCategory::Media => MEDIA_CHOICES.len(),
        KeyCategory::Mouse => MOUSE_CHOICES.len(),
        KeyCategory::Macros => this.library.macros.len(),
        KeyCategory::Special => SPECIAL_CHOICES.len() + usize::from(selected_info.is_some()),
    };
    let option_summary =
        if this.key_category == KeyCategory::Macros && this.library.macros.is_empty() {
            "No local macros".to_string()
        } else {
            format!("{option_count} available")
        };

    // ── Selected key inspector ─────────────────────────────────────────────
    let reset_button = selected_info.map(|info| {
        let reset_slot = info.slot;
        let reset_code = info.default_for_layer(target_layer);
        Dashboard::danger_button(
            ("key-quick-reset", info.slot),
            "Reset This Key",
            move |this, cx| {
                Dashboard::run_control_action(
                    this,
                    cx,
                    "Resetting key…",
                    "Key restored to default and verified.",
                    move || {
                        crate::services::KeyboardService::set_key_mapping(
                            target_layer,
                            reset_slot,
                            reset_code,
                        )
                    },
                );
            },
            cx,
        )
    });

    let default_label = selected_info.map(|info| {
        let default_code = info.default_for_layer(layer);
        if default_code == [0, 0, 0, 0] {
            "Unassigned by default".to_string()
        } else {
            format!("Factory · {}", decode_key_code(default_code))
        }
    });

    let slot_label = selected_info
        .map(|info| format!("Slot {}", info.slot))
        .unwrap_or_else(|| "No key".to_string());

    let selected_card = Dashboard::card()
        .w(px(300.))
        .min_w(px(280.))
        .flex_none()
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(Dashboard::section_label("SELECTED KEY"))
                .child(Dashboard::status_chip(slot_label, MUTED, PANEL_2)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child(selected_name),
                )
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(format!(
                    "{} layer · {}",
                    layer_name(layer),
                    layer_hint(layer)
                ))),
        )
        .child(
            div()
                .w_full()
                .px_4()
                .py_3()
                .rounded_xl()
                .bg(gpui::rgb(ACCENT_SURFACE))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(ACCENT))
                        .child("CURRENT BINDING"),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(ACCENT))
                        .child(current_decoded),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .when_some(reset_button, |row, button| row.child(button))
                .when_some(default_label, |row, label| {
                    row.child(div().text_xs().text_color(gpui::rgb(MUTED)).child(label))
                }),
        )
        .child(Dashboard::hairline())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label("LEGEND"))
                .child(legend_row(ACCENT_SURFACE, ACCENT, "Selected key"))
                .child(legend_row(KEYCAP_BG, ACCENT_BRIGHT, "Remapped binding"))
                .child(legend_row(KEYCAP_BG, GREEN, "Macro assignment")),
        );

    // ── Action chooser ─────────────────────────────────────────────────────
    let chooser_card = Dashboard::card()
        .flex_1()
        .min_w(px(380.))
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(format!("Assign a new action to {selected_name}")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child("Changes save to the keyboard immediately and are checked against readback."),
                        ),
                )
                .child(Dashboard::status_chip(
                    format!("{} layer", layer_name(layer)),
                    MUTED,
                    PANEL_2,
                )),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(categories),
        )
        .child(Dashboard::hairline())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(Dashboard::section_label("OPTIONS"))
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(gpui::rgb(MUTED))
                        .child(option_summary),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(action_buttons),
        )
        .when(this.action_busy, |card| {
            card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(7.))
                            .h(px(7.))
                            .rounded_full()
                            .bg(gpui::rgb(ACCENT_BRIGHT)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(ACCENT_BRIGHT))
                            .child("Saving to keyboard and checking the readback…"),
                    ),
            )
        });

    div()
        .flex()
        .flex_col()
        .gap_5()
        .w_full()
        .child(toolbar)
        .when(
            this.device_state
                .as_ref()
                .is_some_and(|state| state.mac_mode == 2),
            |page| {
                page.child(Dashboard::notice(
                    "Built-in Mac Mode (0x02) is currently active on hardware. Applying any Layer 0 remap automatically switches to Windows / Custom Mode so your binding executes physically.",
                    AMBER,
                    AMBER_SURFACE,
                ))
            },
        )
        .child(keyboard_card)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_4()
                .child(selected_card)
                .child(chooser_card),
        )
}
