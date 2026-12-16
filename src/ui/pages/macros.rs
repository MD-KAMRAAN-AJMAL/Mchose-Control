use super::super::components::KeyboardViewMode;
use super::super::keyboard_layout::physical_key;
use super::super::*;
use crate::services::local_library::{LocalMacro, MacroStep};

fn step_chip_button(
    id: (&'static str, usize),
    label: &'static str,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> gpui::AnyElement {
    Dashboard::pill_button(id, label, false, on_click, cx)
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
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
                MacroStep::Delay(ms) => format!("Wait {ms}ms"),
            })
            .collect::<Vec<_>>()
            .join(" → ");

        let select_card = cx.listener(move |this, _, _, cx| {
            this.selected_macro = index;
            cx.notify();
        });
        let duplicate = cx.listener(move |this, _, _, cx| {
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
                .px_1()
                .py_3()
                .border_b_1()
                .border_color(gpui::rgb(if selected { ACCENT_BRIGHT } else { BORDER }))
                .bg(gpui::rgb(BG))
                .flex()
                .flex_col()
                .gap_2()
                .cursor_pointer()
                .hover(|s| s.border_color(gpui::rgb(ACCENT_BRIGHT)))
                .on_click(select_card)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .child(name),
                                )
                                .child(Dashboard::status_chip(
                                    format!("{step_count} steps · {delay_ms}ms"),
                                    if selected { ACCENT_BRIGHT } else { MUTED },
                                    if selected { PANEL } else { PANEL_2 },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    div()
                                        .id(("macro-dup", index))
                                        .px_2()
                                        .py_2()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(gpui::rgb(BORDER))
                                        .bg(gpui::rgb(PANEL_2))
                                        .text_xs()
                                        .text_color(gpui::rgb(TEXT))
                                        .cursor_pointer()
                                        .on_click(duplicate)
                                        .child("Copy"),
                                )
                                .child(
                                    div()
                                        .id(("macro-del", index))
                                        .px_2()
                                        .py_2()
                                        .rounded_md()
                                        .bg(gpui::rgb(RED_SURFACE))
                                        .text_xs()
                                        .text_color(gpui::rgb(RED))
                                        .cursor_pointer()
                                        .on_click(remove)
                                        .child("Remove"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(if summary.is_empty() { MUTED } else { TEXT }))
                        .child(if summary.is_empty() {
                            "Empty sequence — add key steps below".into()
                        } else {
                            summary
                        }),
                ),
        );
    }

    let add_macro = cx.listener(|this, _, _, cx| {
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
    });

    let active_macro = this.library.macros.get(this.selected_macro);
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
        for (step_index, step) in item.steps.iter().enumerate() {
            let text = match step {
                MacroStep::Key(key) => format!("{:02}  Tap  {key}", step_index + 1),
                MacroStep::Delay(ms) => format!("{:02}  Wait {ms} ms", step_index + 1),
            };
            let selected_idx = this.selected_macro;
            let remove = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index < item.steps.len()
                {
                    item.steps.remove(step_index);
                    this.save_local_library(cx);
                }
            });
            let move_up = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index > 0
                    && step_index < item.steps.len()
                {
                    item.steps.swap(step_index, step_index - 1);
                    this.save_local_library(cx);
                }
            });
            let move_down = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(selected_idx)
                    && step_index + 1 < item.steps.len()
                {
                    item.steps.swap(step_index, step_index + 1);
                    this.save_local_library(cx);
                }
            });
            step_rows.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(gpui::rgb(PANEL))
                    .child(div().text_xs().text_color(gpui::rgb(TEXT)).child(text))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .id(("mstep-up", step_index))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(gpui::rgb(PANEL_2))
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(gpui::rgb(TEXT)))
                                    .on_click(move_up)
                                    .child("Move up"),
                            )
                            .child(
                                div()
                                    .id(("mstep-dn", step_index))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(gpui::rgb(PANEL_2))
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(gpui::rgb(TEXT)))
                                    .on_click(move_down)
                                    .child("Move down"),
                            )
                            .child(
                                div()
                                    .id(("mstep-rm", step_index))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(gpui::rgb(RED_SURFACE))
                                    .text_xs()
                                    .text_color(gpui::rgb(RED))
                                    .cursor_pointer()
                                    .on_click(remove)
                                    .child("Remove"),
                            ),
                    ),
            );
        }
    }

    let mut key_step_buttons = Vec::new();
    let mut delay_step_buttons = Vec::new();
    if this.selected_macro < this.library.macros.len() {
        let key_choices = [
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
            "Command",
            "Control",
            "Alt",
            "Shift",
            "Enter",
            "Space",
            "Tab",
            "Escape",
            "Backspace",
            "Delete",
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
        for (choice_index, label) in key_choices.into_iter().enumerate() {
            let macro_idx = this.selected_macro;
            key_step_buttons.push(step_chip_button(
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
        for (choice_index, delay) in [25u16, 50, 100, 250, 500, 1000].into_iter().enumerate() {
            let macro_idx = this.selected_macro;
            delay_step_buttons.push(step_chip_button(
                ("macro-dstep", choice_index),
                match delay {
                    25 => "+ 25ms",
                    50 => "+ 50ms",
                    100 => "+ 100ms",
                    250 => "+ 250ms",
                    500 => "+ 500ms",
                    _ => "+ 1000ms",
                },
                move |this, cx| {
                    if let Some(item) = this.library.macros.get_mut(macro_idx) {
                        item.steps.push(MacroStep::Delay(delay));
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        let macro_idx = this.selected_macro;
        delay_step_buttons.push(Dashboard::pill_button(
            ("macro-clear", macro_idx),
            "Clear Steps",
            false,
            move |this, cx| {
                if let Some(item) = this.library.macros.get_mut(macro_idx) {
                    item.steps.clear();
                    this.save_local_library(cx);
                }
            },
            cx,
        ));
    }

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
        (2, "Repeat until another key"),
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
    let drafts = this.library.macros.clone();
    let target_layer = this.selected_layer;
    let target_slot = this.selected_key;
    let execution_mode = this.macro_mode;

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
                "Writing macro table & key binding (auto-enables Win/Custom mode)…",
                "Macro saved, bound to target key, and verified by readback.",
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

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .p_2()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                    .child(Dashboard::section_label("ASSIGN TO A KEY"))
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child(format!(
                                    "Target Trigger: Key '{}' (Slot {:02}) · {} Layer",
                                    target_key_name,
                                    this.selected_key,
                                    ["Default", "Fn", "Fn2"][this.selected_layer as usize]
                                ))),
                        )
                    .child(div().flex().gap_2().children(layer_buttons)),
                )
                .child(target_keyboard)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(div().flex().flex_wrap().gap_2().children(modes))
                        .child(assign_button),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(340.))
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(Dashboard::section_label("MACRO LIBRARY"))
                                .child(
                                    div()
                                        .id("macro-add")
                                        .px_3()
                                        .py_2()
                                        .rounded_lg()
                                        .bg(gpui::rgb(ACCENT))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui::rgb(0xffffff))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(gpui::rgb(ACCENT_BRIGHT)))
                                        .on_click(add_macro)
                                        .child("+ New Macro"),
                                ),
                        )
                        .when(this.library.macros.is_empty(), |col| {
                            col.child(
                                div()
                                    .p_4()
                                    .rounded_lg()
                                    .bg(gpui::rgb(PANEL_2))
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child("No macros yet. Click '+ New Macro' to create your first sequence."),
                            )
                        })
                        .children(macro_cards),
                )
                .when(active_macro.is_some(), |row| {
                    row.child(
                        div()
                            .flex_1()
                            .min_w(px(380.))
                            .py_2()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(Dashboard::section_label("BUILD SEQUENCE"))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(gpui::rgb(MUTED))
                                                    .child("Tap delay:"),
                                            )
                                            .children(delay_presets),
                                    ),
                            )
                            .when(step_rows.is_empty(), |col| {
                                col.child(
                                    div()
                                        .p_3()
                                        .rounded_lg()
                                        .bg(gpui::rgb(PANEL_2))
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child("Click keys or delays below to build steps."),
                                )
                            })
                            .children(step_rows)
                            .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
                            .child(Dashboard::section_label("ADD KEY TAP"))
                            .child(div().flex().flex_wrap().gap_1().children(key_step_buttons))
                            .child(Dashboard::section_label("ADD WAIT / CLEAR"))
                            .child(div().flex().flex_wrap().gap_2().children(delay_step_buttons)),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(MUTED))
                .child(this.library_message.clone()),
        )
}
