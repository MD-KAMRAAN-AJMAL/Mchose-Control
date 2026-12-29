use super::super::components::KeyboardViewMode;
use super::super::keyboard_layout::physical_key;
use super::super::*;
use crate::services::local_library::{LocalMacro, MacroStep};

const KEY_CHOICES: [&str; 83] = [
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "0",
    "-",
    "=",
    "[",
    "]",
    "\\",
    ";",
    "'",
    "`",
    ",",
    ".",
    "/",
    "Command",
    "Control",
    "Alt",
    "Shift",
    "Right Shift",
    "Right Control",
    "Right Alt",
    "Right Command",
    "Caps Lock",
    "Enter",
    "Space",
    "Tab",
    "Escape",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "Page Up",
    "End",
    "Page Down",
    "Arrow Up",
    "Arrow Down",
    "Arrow Left",
    "Arrow Right",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
];

const WAIT_PRESETS: [(u16, &str); 6] = [
    (25, "+ 25ms"),
    (50, "+ 50ms"),
    (100, "+ 100ms"),
    (250, "+ 250ms"),
    (500, "+ 500ms"),
    (1000, "+ 1000ms"),
];

/// Shared pill used for the wait-step presets.
fn step_chip_button(
    id: (&'static str, usize),
    label: &'static str,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> gpui::AnyElement {
    Dashboard::pill_button(id, label, false, on_click, cx)
}

/// Compact keycap-like choice button for appending a key tap step.
fn key_choice_button(
    id: (&'static str, usize),
    label: &'static str,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> gpui::AnyElement {
    div()
        .id(id)
        .min_w(px(44.))
        .h(px(34.))
        .px_2()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(PANEL))
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::rgb(TEXT))
        .cursor_pointer()
        .hover(|s| {
            s.border_color(gpui::rgb(ACCENT))
                .bg(gpui::rgb(ACCENT_SURFACE))
                .text_color(gpui::rgb(ACCENT))
        })
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
        .into_any_element()
}

/// Compact text action used on sequence step rows (reorder / remove).
fn step_action_button(
    id: (&'static str, usize),
    label: &'static str,
    danger: bool,
    enabled: bool,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> gpui::AnyElement {
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::rgb(if !enabled {
            BORDER_STRONG
        } else if danger {
            RED
        } else {
            MUTED
        }))
        .cursor_pointer()
        .hover(move |s| {
            if !enabled {
                s
            } else if danger {
                s.bg(gpui::rgb(RED_SURFACE)).text_color(gpui::rgb(RED))
            } else {
                s.bg(gpui::rgb(PANEL)).text_color(gpui::rgb(TEXT))
            }
        })
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
        .into_any_element()
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    // ── Macro library ────────────────────────────────────────────────────
    let mut macro_cards = Vec::new();
    for (index, item) in this.library.macros.iter().enumerate() {
        let selected = index == this.selected_macro;
        let name = item.name.clone();
        let delay_ms = item.default_delay_ms;
        let step_count = item.steps.len();
        let summary = item
            .steps
            .iter()
            .map(|step| match step {
                MacroStep::Key(key) => key.clone(),
                MacroStep::Delay(ms) => format!("Wait {ms} ms"),
            })
            .collect::<Vec<_>>()
            .join(" → ");

        let select_card = cx.listener(move |this, _, _, cx| {
            this.selected_macro = index;
            cx.notify();
        });
        let duplicate = cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let Some(source) = this.library.macros.get(index).cloned() else {
                return;
            };
            let base = format!("{} Copy", source.name);
            let mut candidate = base.clone();
            let mut n = 2;
            while this.library.macros.iter().any(|m| m.name == candidate) {
                candidate = format!("{base} {n}");
                n += 1;
            }
            let mut copy = source;
            copy.name = candidate;
            this.library.macros.push(copy);
            this.selected_macro = this.library.macros.len() - 1;
            this.save_local_library(cx);
        });
        let remove = cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            if index < this.library.macros.len() {
                this.library.macros.remove(index);
                this.selected_macro = this
                    .selected_macro
                    .min(this.library.macros.len().saturating_sub(1));
                this.save_local_library(cx);
            }
        });

        macro_cards.push(
            div()
                .id(("macro-card", index))
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
                .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL }))
                .flex()
                .items_start()
                .gap_3()
                .cursor_pointer()
                .hover(move |s| {
                    if selected {
                        s.border_color(gpui::rgb(ACCENT))
                    } else {
                        s.border_color(gpui::rgb(BORDER_STRONG))
                            .bg(gpui::rgb(PANEL_2))
                    }
                })
                .on_click(select_card)
                .child(
                    div()
                        .mt(px(5.))
                        .w(px(8.))
                        .h(px(8.))
                        .rounded_full()
                        .flex_none()
                        .bg(gpui::rgb(if selected { ACCENT } else { BORDER_STRONG })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_sm()
                                        .font_weight(if selected {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(gpui::rgb(if selected { ACCENT } else { TEXT }))
                                        .child(name),
                                )
                                .child(Dashboard::status_chip(
                                    format!(
                                        "{step_count} step{}",
                                        if step_count == 1 { "" } else { "s" }
                                    ),
                                    if selected { ACCENT } else { MUTED },
                                    if selected { PANEL } else { PANEL_2 },
                                )),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.))
                                .truncate()
                                .text_xs()
                                .text_color(gpui::rgb(if summary.is_empty() || !selected {
                                    MUTED
                                } else {
                                    TEXT
                                }))
                                .child(if summary.is_empty() {
                                    "No steps yet — add key taps in the editor".into()
                                } else {
                                    summary
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(Dashboard::status_chip(
                                    format!("{delay_ms} ms tap delay"),
                                    MUTED,
                                    if selected { PANEL } else { PANEL_2 },
                                ))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .id(("macro-dup", index))
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(gpui::rgb(if selected {
                                                    ACCENT
                                                } else {
                                                    MUTED
                                                }))
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(gpui::rgb(PANEL_HOVER))
                                                        .text_color(gpui::rgb(TEXT))
                                                })
                                                .on_click(duplicate)
                                                .child("Duplicate"),
                                        )
                                        .child(
                                            div()
                                                .id(("macro-del", index))
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(gpui::rgb(RED))
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(gpui::rgb(RED_SURFACE))
                                                        .text_color(gpui::rgb(RED))
                                                })
                                                .on_click(remove)
                                                .child("Delete"),
                                        ),
                                ),
                        ),
                ),
        );
    }

    let add_macro = |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
        let mut n = this.library.macros.len() + 1;
        let mut name = format!("Macro {n}");
        while this.library.macros.iter().any(|m| m.name == name) {
            n += 1;
            name = format!("Macro {n}");
        }
        this.library.macros.push(LocalMacro {
            name,
            default_delay_ms: 50,
            steps: Vec::new(),
        });
        this.selected_macro = this.library.macros.len() - 1;
        this.save_local_library(cx);
    };

    let macro_count = this.library.macros.len();
    let has_macros = macro_count > 0;
    let library_hint = if has_macros {
        format!(
            "{macro_count} macro{}",
            if macro_count == 1 { "" } else { "s" }
        )
    } else {
        String::new()
    };

    let library_card = Dashboard::card()
        .flex_1()
        .min_w(px(300.))
        .child(Dashboard::card_header(
            "Macro library",
            library_hint,
            Some(Dashboard::secondary_button(
                ("macro-add", 0),
                "+ New Macro",
                add_macro,
                cx,
            )),
        ))
        .when(!has_macros, |col| {
            col.child(
                div()
                    .p_4()
                    .rounded_xl()
                    .bg(gpui::rgb(PANEL_2))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("No macros yet"),
                    )
                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                        "Click + New Macro to add key taps and waits, then assign it to a key.",
                    )),
            )
        })
        .when(has_macros, |col| {
            col.child(div().flex().flex_col().gap_2().children(macro_cards))
        });

    // ── Sequence editor ──────────────────────────────────────────────────
    let active_macro = this.library.macros.get(this.selected_macro);
    let active_step_count = active_macro.map(|m| m.steps.len()).unwrap_or(0);
    let active_delay = active_macro.map(|m| m.default_delay_ms).unwrap_or(50);

    let mut delay_presets = Vec::new();
    for (idx, ms) in [15u16, 25, 50, 100, 200].into_iter().enumerate() {
        let selected_idx = this.selected_macro;
        delay_presets.push(Dashboard::pill_button(
            ("macro-def-delay", idx),
            format!("{ms}ms"),
            active_delay == ms,
            move |this, cx| {
                if let Some(item) = this.library.macros.get_mut(selected_idx) {
                    item.default_delay_ms = ms;
                    this.save_local_library(cx);
                }
            },
            cx,
        ));
    }

    let mut step_rows = Vec::new();
    if let Some(item) = active_macro {
        let total_steps = item.steps.len();
        for (step_index, step) in item.steps.iter().enumerate() {
            let selected_idx = this.selected_macro;
            let remove = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index < item.steps.len()
                {
                    item.steps.remove(step_index);
                    this.save_local_library(cx);
                }
            };
            let move_up = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index > 0
                    && step_index < item.steps.len()
                {
                    item.steps.swap(step_index, step_index - 1);
                    this.save_local_library(cx);
                }
            };
            let move_down = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index + 1 < item.steps.len()
                {
                    item.steps.swap(step_index, step_index + 1);
                    this.save_local_library(cx);
                }
            };

            let (verb, value): (&'static str, gpui::AnyElement) = match step {
                MacroStep::Key(key) => (
                    "Tap key",
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(gpui::rgb(BORDER_STRONG))
                        .bg(gpui::rgb(PANEL))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(TEXT))
                        .truncate()
                        .child(key.clone())
                        .into_any_element(),
                ),
                MacroStep::Delay(ms) => (
                    "Wait",
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(TEXT))
                        .truncate()
                        .child(format!("{ms} ms"))
                        .into_any_element(),
                ),
            };

            step_rows.push(
                div()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(gpui::rgb(PANEL_2))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(24.))
                            .h(px(24.))
                            .rounded_full()
                            .bg(gpui::rgb(PANEL))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(MUTED))
                            .child(format!("{:02}", step_index + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child(verb),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .items_center()
                                    .child(value),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_none()
                            .child(step_action_button(
                                ("mstep-up", step_index),
                                "Up",
                                false,
                                step_index > 0,
                                move_up,
                                cx,
                            ))
                            .child(step_action_button(
                                ("mstep-dn", step_index),
                                "Down",
                                false,
                                step_index + 1 < total_steps,
                                move_down,
                                cx,
                            ))
                            .child(step_action_button(
                                ("mstep-rm", step_index),
                                "Remove",
                                true,
                                true,
                                remove,
                                cx,
                            )),
                    ),
            );
        }
    }

    let mut key_step_buttons = Vec::new();
    let mut delay_step_buttons = Vec::new();
    let mut clear_step_button: Option<gpui::AnyElement> = None;
    if this.selected_macro < this.library.macros.len() {
        let macro_idx = this.selected_macro;
        for (choice_index, label) in KEY_CHOICES.into_iter().enumerate() {
            key_step_buttons.push(key_choice_button(
                ("macro-kstep", choice_index),
                label,
                move |this, cx| {
                    if let Some(item) = this.library.macros.get_mut(macro_idx) {
                        item.steps.push(MacroStep::Key(label.into()));
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        for (choice_index, (delay, label)) in WAIT_PRESETS.into_iter().enumerate() {
            delay_step_buttons.push(step_chip_button(
                ("macro-dstep", choice_index),
                label,
                move |this, cx| {
                    if let Some(item) = this.library.macros.get_mut(macro_idx) {
                        item.steps.push(MacroStep::Delay(delay));
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        clear_step_button = Some(Dashboard::danger_button(
            ("macro-clear", macro_idx),
            "Clear Steps",
            move |this, cx| {
                if let Some(item) = this.library.macros.get_mut(macro_idx) {
                    item.steps.clear();
                    this.save_local_library(cx);
                }
            },
            cx,
        ));
    }

    let editor_card = active_macro.map(move |item| {
        let step_count = item.steps.len();
        let editor_hint = format!(
            "{step_count} step{}",
            if step_count == 1 { "" } else { "s" }
        );
        Dashboard::card()
            .flex_1()
            .min_w(px(380.))
            .child(Dashboard::card_header(item.name.clone(), editor_hint, None))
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
                            .min_w(px(170.))
                            .child(Dashboard::section_label("TAP DELAY"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child("Pause between key taps."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .children(delay_presets),
                    ),
            )
            .when(step_rows.is_empty(), |col| {
                col.child(
                    div()
                        .p_4()
                        .rounded_xl()
                        .bg(gpui::rgb(PANEL_2))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child("No steps yet"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child("Pick a key or add a wait. Steps play top to bottom."),
                        ),
                )
            })
            .when(!step_rows.is_empty(), |col| {
                col.child(div().flex().flex_col().gap_1().children(step_rows))
            })
            .child(Dashboard::hairline())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(Dashboard::section_label("ADD KEY TAP"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child("Click a key to add a tap step"),
                    ),
            )
            .child(div().flex().flex_wrap().gap_1().children(key_step_buttons))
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
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(Dashboard::section_label("ADD WAIT"))
                            .children(delay_step_buttons),
                    )
                    .when_some(clear_step_button, |row, button| row.child(button)),
            )
    });

    // ── Assignment ───────────────────────────────────────────────────────
    let mut layer_buttons = Vec::new();
    for (idx, label) in [(0u8, "Default"), (1, "Fn"), (2, "Fn2")] {
        layer_buttons.push(Dashboard::pill_button(
            ("macro-layer", usize::from(idx)),
            label,
            this.selected_layer == idx,
            move |this, cx| {
                this.selected_layer = idx;
                cx.notify();
            },
            cx,
        ));
    }

    let mut modes = Vec::new();
    for (idx, (mode, label)) in [
        (1u8, "Run once"),
        (2, "Repeat until stopped"),
        (4, "Repeat while held"),
    ]
    .into_iter()
    .enumerate()
    {
        modes.push(Dashboard::pill_button(
            ("macro-mode", idx),
            label,
            this.macro_mode == mode,
            move |this, cx| {
                this.macro_mode = mode;
                cx.notify();
            },
            cx,
        ));
    }

    let target_keyboard = this.render_physical_keyboard(
        "macro-kb",
        KeyboardViewMode::MacroTarget,
        this.selected_layer,
        |this, key, cx| {
            this.selected_key = key.slot;
            cx.notify();
        },
        cx,
    );

    let selected_macro_name = active_macro.map(|m| m.name.clone());
    let target_key_name = physical_key(this.selected_key)
        .map(|k| k.label)
        .unwrap_or("Slot");
    let target_layer_label = ["Default", "Fn", "Fn2"]
        .get(this.selected_layer as usize)
        .copied()
        .unwrap_or("Default");
    let mode_hint = match this.macro_mode {
        2 => "Repeats the sequence until another key is pressed.",
        4 => "Repeats the sequence while the key is held down.",
        _ => "Plays the sequence once each time the key is pressed.",
    };
    let target_summary = match active_macro {
        Some(_) if active_step_count == 0 => format!(
            "{} · no steps yet",
            selected_macro_name.as_deref().unwrap_or("Macro")
        ),
        Some(_) => format!(
            "{} · {} step{} ready to assign",
            selected_macro_name.as_deref().unwrap_or("Macro"),
            active_step_count,
            if active_step_count == 1 { "" } else { "s" }
        ),
        None => "No macro selected. Create or select one in the library first.".to_string(),
    };
    let needs_steps = active_macro.is_some() && active_step_count == 0;

    let drafts = this.library.macros.clone();
    let target_layer = this.selected_layer;
    let target_slot = this.selected_key;
    let execution_mode = this.macro_mode;
    let used_bytes = crate::services::KeyboardService::macro_drafts_byte_size(&drafts);
    let capacity_chip = if used_bytes > 512 {
        Dashboard::status_chip(
            format!("{used_bytes} / 512 B · Over limit"),
            RED,
            RED_SURFACE,
        )
    } else if used_bytes > 420 {
        Dashboard::status_chip(format!("{used_bytes} / 512 B"), AMBER, AMBER_SURFACE)
    } else {
        Dashboard::status_chip(format!("{used_bytes} / 512 B"), MUTED, PANEL_2)
    };
    let current_hw_macro = this
        .device_state
        .as_ref()
        .and_then(|s| s.raw_layers.get(usize::from(target_layer)))
        .and_then(|bytes| bytes.get(target_slot * 4..target_slot * 4 + 4))
        .filter(|code| code[0] == 3)
        .map(|code| {
            let slot = usize::from(code[3]);
            this.device_state
                .as_ref()
                .and_then(|s| s.device_macro_names.get(slot))
                .filter(|name| !name.is_empty())
                .map(|name| format!(" · Current: M{slot} ({name})"))
                .unwrap_or_else(|| format!(" · Current: Macro #{slot}"))
        })
        .unwrap_or_default();
    let target_summary = format!("{target_summary}{current_hw_macro}");
    let current_binding_is_macro = this
        .device_state
        .as_ref()
        .and_then(|s| s.raw_layers.get(usize::from(target_layer)))
        .and_then(|bytes| bytes.get(target_slot * 4..target_slot * 4 + 4))
        .is_some_and(|code| code[0] == 3);
    let reset_default_code = physical_key(target_slot)
        .map(|key| key.default_for_layer(target_layer))
        .unwrap_or([0, 0, 0, 0]);

    let reset_key_button = Dashboard::danger_button(
        ("macro-reset-key", target_slot),
        "Reset Key to Default",
        move |this, cx| {
            Dashboard::run_patched_action(
                this,
                cx,
                "Removing macro binding…",
                "Key binding reset to default.",
                move || {
                    crate::services::KeyboardService::set_key_mapping(
                        target_layer,
                        target_slot,
                        reset_default_code,
                    )
                },
            );
        },
        cx,
    );

    let assign_button = Dashboard::primary_button(
        ("macro-assign-cta", target_slot),
        "Save & Assign to Keyboard",
        move |this, cx| {
            let Some(name) = selected_macro_name.clone() else {
                this.control_message = "Create or select a macro first.".into();
                cx.notify();
                return;
            };
            if this
                .library
                .macros
                .get(this.selected_macro)
                .is_some_and(|m| m.steps.is_empty())
            {
                this.control_message =
                    "Add at least one key step before assigning the macro.".into();
                cx.notify();
                return;
            }
            let drafts = drafts.clone();
            Dashboard::run_control_action(
                this,
                cx,
                "Saving macro and assigning key…",
                "Macro saved and assigned to key.",
                move || {
                    crate::services::KeyboardService::write_macros_and_assign(
                        &drafts,
                        &name,
                        target_layer,
                        target_slot,
                        execution_mode,
                    )
                },
            );
        },
        cx,
    );

    let assign_card = Dashboard::card()
        .w_full()
        .child(Dashboard::card_header(
            "Assign to a key",
            "Pick the trigger key, then save to the keyboard.",
            Some(capacity_chip.into_any_element()),
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .min_w(px(300.))
                        .child(
                            div()
                                .flex_none()
                                .min_w(px(48.))
                                .h(px(48.))
                                .px_2()
                                .rounded_xl()
                                .border_1()
                                .border_color(gpui::rgb(ACCENT))
                                .bg(gpui::rgb(ACCENT_SURFACE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(ACCENT))
                                .child(target_key_name),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .min_w(px(0.))
                                .child(Dashboard::section_label("TARGET KEY"))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .child(format!(
                                            "Key '{target_key_name}' · Slot {target_slot:02} · {target_layer_label} layer"
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child(target_summary),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(Dashboard::section_label("TARGET LAYER"))
                        .child(div().flex().items_center().gap_2().children(layer_buttons)),
                ),
        )
        .child(div().w_full().flex().justify_center().child(target_keyboard))
        .when(used_bytes > 512, |col| {
            col.child(Dashboard::notice(
                "This macro set exceeds the keyboard's 512-byte limit. Shorten names or remove steps before saving.",
                RED,
                RED_SURFACE,
            ))
        })
        .when(active_macro.is_none() || needs_steps, |col| {
            col.child(Dashboard::notice(
                if active_macro.is_none() {
                    "Create or select a macro and add at least one key step before assigning."
                } else {
                    "This macro has no steps yet. Add a key tap above before assigning it to a key."
                },
                AMBER,
                AMBER_SURFACE,
            ))
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w(px(260.))
                        .child(Dashboard::section_label("PLAYBACK MODE"))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .children(modes),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child(mode_hint),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .when(this.action_busy, |row| {
                            row.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .rounded_full()
                                            .bg(gpui::rgb(ACCENT)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(gpui::rgb(ACCENT))
                                            .child("Writing macro to keyboard…"),
                                    ),
                            )
                        })
                        .when(current_binding_is_macro, |row| {
                            row.child(reset_key_button)
                        })
                        .child(assign_button),
                ),
        );

    div()
        .flex()
        .flex_col()
        .gap_5()
        .w_full()
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_4()
                .child(library_card)
                .when_some(editor_card, |row, card| row.child(card)),
        )
        .when(
            this.selected_layer == 0
                && this
                    .device_state
                    .as_ref()
                    .is_some_and(|state| state.mac_mode_active),
            |page| {
                page.child(Dashboard::notice(
                    "Mac mode pauses Default Layer macros. Saving a Default Layer macro switches to Windows / Custom mode; Fn and Fn2 assignments leave Mac mode unchanged.",
                    AMBER,
                    AMBER_SURFACE,
                ))
            },
        )
        .child(assign_card)
        .when(!this.library_message.is_empty(), |page| {
            page.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .flex_none()
                            .w(px(6.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(gpui::rgb(BORDER_STRONG)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child(this.library_message.clone()),
                    ),
            )
        })
}
