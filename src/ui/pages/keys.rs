use super::super::components::KeyboardViewMode;
use super::super::keyboard_layout::{
    BASIC_KEY_CHOICES, G75_PRO_KEYS, MEDIA_CHOICES, MOUSE_CHOICES, SHORTCUT_CHOICES,
    SPECIAL_CHOICES, decode_key_code, physical_key,
};
use super::super::*;

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut layer_buttons = Vec::new();
    for (index, label) in [(0u8, "Default"), (1, "Fn"), (2, "Fn2")] {
        layer_buttons.push(Dashboard::pill_button(
            ("key-layer", usize::from(index)),
            label,
            this.selected_layer == index,
            move |this, cx| {
                this.selected_layer = index;
                cx.notify();
            },
            cx,
        ));
    }

    let selected_info = physical_key(this.selected_key);
    let selected_name = selected_info.map(|k| k.label).unwrap_or("Slot");
    let current_code = this
        .device_state
        .as_ref()
        .and_then(|s| s.raw_layers.get(usize::from(this.selected_layer)))
        .and_then(|bytes| bytes.get(this.selected_key * 4..this.selected_key * 4 + 4))
        .and_then(|slice| <[u8; 4]>::try_from(slice).ok());

    let keyboard = this.render_physical_keyboard(
        "keys-kb",
        KeyboardViewMode::KeyMap,
        this.selected_layer,
        |this, key, cx| {
            this.selected_key = key.slot;
            cx.notify();
        },
        cx,
    );

    let category_specs = [
        (KeyCategory::Basic, "Basic Keys"),
        (KeyCategory::Shortcuts, "Shortcuts"),
        (KeyCategory::Media, "Media & Sys"),
        (KeyCategory::Mouse, "Mouse"),
        (KeyCategory::Macros, "Macros"),
        (KeyCategory::Special, "Special"),
    ];
    let mut categories = Vec::new();
    for (cat, label) in category_specs {
        categories.push(Dashboard::pill_button(
            ("key-cat", cat as usize),
            label,
            this.key_category == cat,
            move |this, cx| {
                this.key_category = cat;
                cx.notify();
            },
            cx,
        ));
    }

    let mut action_buttons: Vec<gpui::AnyElement> = Vec::new();
    let target_layer = this.selected_layer;
    let target_slot = this.selected_key;

    if this.key_category == KeyCategory::Macros {
        if this.library.macros.is_empty() {
            action_buttons.push(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child("No local macros saved yet. Create one in the Macros tab.")
                    .into_any_element(),
            );
        } else {
            for (idx, item) in this.library.macros.iter().enumerate() {
                let macro_name = item.name.clone();
                let drafts = this.library.macros.clone();
                let mode = this.macro_mode;
                action_buttons.push(Dashboard::pill_button(
                    ("key-macro-bind", idx),
                    format!("Bind Macro · {}", item.name),
                    false,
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
        if this.key_category == KeyCategory::Special {
            if let Some(info) = selected_info {
                let reset_code = if target_layer == 0 {
                    info.default_code
                } else {
                    [0, 0, 0, 0]
                };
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

    let current_decoded = current_code
        .map(|code| {
            format!(
                "{}  [{:02X} {:02X} {:02X} {:02X}]",
                decode_key_code(code),
                code[0],
                code[1],
                code[2],
                code[3]
            )
        })
        .unwrap_or_else(|| "Sync keyboard to inspect current binding".into());

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .w_full()
                .px_4()
                .py_3()
                .rounded_lg()
                .bg(gpui::rgb(PANEL))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().flex().items_center().gap_3()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child("Layer"))
                    .child(div().flex().flex_wrap().gap_2().children(layer_buttons)))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(Dashboard::primary_button(
                            ("keys-mac-custom", 0),
                            "Mac Cmd/Opt Layout (Win Mode)",
                            |this, cx| {
                                Dashboard::run_control_action(
                                    this,
                                    cx,
                                    "Applying Mac Cmd/Opt layout…",
                                    "Enabled Win/Custom mode and mapped Option (11) + Command (17).",
                                    crate::services::KeyboardService::apply_mac_custom_layout,
                                );
                            },
                            cx,
                        ))
                        .child(Dashboard::pill_button(
                            ("keys-win-restore", 1),
                            "Standard Win/Alt",
                            false,
                            |this, cx| {
                                Dashboard::run_control_action(
                                    this,
                                    cx,
                                    "Restoring Win/Alt modifiers…",
                                    "Restored standard Win (11) and Alt (17) modifiers.",
                                    crate::services::KeyboardService::restore_win_modifiers,
                                );
                            },
                            cx,
                        ))
                        .child(Dashboard::pill_button(
                            ("keys-layer-reset", 2),
                            "Restore Layer Defaults",
                            false,
                            move |this, cx| {
                                let entries: Vec<(usize, [u8; 4])> = if target_layer == 0 {
                                    G75_PRO_KEYS
                                        .iter()
                                        .map(|k| (k.slot, k.default_code))
                                        .collect()
                                } else {
                                    Vec::new()
                                };
                                Dashboard::run_control_action(
                                    this,
                                    cx,
                                    "Restoring layer defaults…",
                                    "Layer restored to factory defaults and verified.",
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
        )
        .when(
            this.device_state
                .as_ref()
                .is_some_and(|s| s.mac_mode == 2),
            |page| {
                page.child(
                    div()
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .bg(gpui::rgb(AMBER_SURFACE))
                        .text_sm()
                        .text_color(gpui::rgb(TEXT))
                        .child("Built-in Mac Mode (0x02) is currently active on hardware. Applying any Layer 0 remap automatically switches macSwitch to 0 (Windows/Custom Mode) so your binding executes physically."),
                )
            },
        )
        .child(keyboard)
        .child(
            div()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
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
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .child(format!(
                                            "Selected Key: {} (Slot {:02}) · {} Layer",
                                            selected_name,
                                            this.selected_key,
                                            ["Default", "Fn", "Fn2"][this.selected_layer as usize]
                                        )),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(gpui::rgb(ACCENT_BRIGHT))
                                        .child(format!("Current binding: {current_decoded}")),
                                ),
                        )
                        .when_some(selected_info, |row, info| {
                            row.child(Dashboard::pill_button(
                                ("key-quick-reset", info.slot),
                                "Reset This Key",
                                false,
                                move |this, cx| {
                                    let code = if target_layer == 0 {
                                        info.default_code
                                    } else {
                                        [0, 0, 0, 0]
                                    };
                                    Dashboard::run_control_action(
                                        this,
                                        cx,
                                        "Resetting key…",
                                        "Key restored to default and verified.",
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
                            ))
                        }),
                )
                .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child(format!("Choose an action for {}", selected_name)))
                .child(div().flex().flex_wrap().gap_2().children(categories))
                .child(div().flex().flex_wrap().gap_2().children(action_buttons))
                .when(this.action_busy, |card| {
                    card.child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(ACCENT_BRIGHT))
                            .child("Saving to keyboard and checking the readback…"),
                    )
                }),
        )
}
