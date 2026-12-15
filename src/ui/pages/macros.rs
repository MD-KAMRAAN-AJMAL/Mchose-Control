use super::super::*;
use crate::services::local_library::{LocalMacro, MacroStep};

fn macro_button(
    label: &'static str,
    id: (&'static str, usize),
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> gpui::AnyElement {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(PANEL_2))
        .text_xs()
        .text_color(gpui::rgb(TEXT))
        .cursor_pointer()
        .hover(|style| style.bg(gpui::rgb(0x222a35)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
        .into_any_element()
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut macros = Vec::new();
    for (index, item) in this.library.macros.iter().enumerate() {
        let selected = index == this.selected_macro;
        let name = item.name.clone();
        let summary = item
            .steps
            .iter()
            .map(|step| match step {
                MacroStep::Key(key) => key.clone(),
                MacroStep::Delay(ms) => format!("Wait {ms} ms"),
            })
            .collect::<Vec<_>>()
            .join("  →  ");
        let select = cx.listener(move |this, _, _, cx| {
            this.selected_macro = index;
            cx.notify();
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
        macros.push(
            Dashboard::surface()
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .border_1()
                .border_color(gpui::rgb(if selected { GREEN } else { BORDER }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(name),
                        )
                        .child(
                            div().flex().gap_2().child(
                                div()
                                    .id(("macro-remove", index))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(gpui::rgb(0x382329))
                                    .text_xs()
                                    .text_color(gpui::rgb(0xffa2a2))
                                    .cursor_pointer()
                                    .on_click(remove)
                                    .child("Delete"),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(MUTED))
                        .child(if summary.is_empty() {
                            "No steps yet".into()
                        } else {
                            summary
                        }),
                )
                .child(
                    div()
                        .id(("macro-select", index))
                        .on_click(select)
                        .child("Select macro"),
                ),
        );
    }

    let add_macro = cx.listener(|this, _, _, cx| {
        let index = this.library.macros.len() + 1;
        this.library.macros.push(LocalMacro {
            name: format!("Macro {index}"),
            default_delay_ms: 50,
            steps: Vec::new(),
        });
        this.selected_macro = index - 1;
        this.save_local_library(cx);
    });

    let mut steps = Vec::new();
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
            "0",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "9",
            "Escape",
            "Tab",
            "Caps Lock",
            "Shift",
            "Control",
            "Alt",
            "Enter",
            "Space",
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
            let index = this.selected_macro;
            steps.push(macro_button(
                label,
                ("macro-key-choice", choice_index),
                move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                    if let Some(item) = this.library.macros.get_mut(index) {
                        item.steps.push(MacroStep::Key(label.into()));
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        for (choice_index, delay) in [25u16, 50, 100, 250, 500, 1000].into_iter().enumerate() {
            let index = this.selected_macro;
            steps.push(macro_button(
                match delay {
                    25 => "Wait 25 ms",
                    50 => "Wait 50 ms",
                    100 => "Wait 100 ms",
                    250 => "Wait 250 ms",
                    500 => "Wait 500 ms",
                    _ => "Wait 1 s",
                },
                ("macro-delay-choice", choice_index),
                move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                    if let Some(item) = this.library.macros.get_mut(index) {
                        item.steps.push(MacroStep::Delay(delay));
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        let index = this.selected_macro;
        steps.push(macro_button(
            "Clear sequence",
            ("macro-clear", index),
            move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                if let Some(item) = this.library.macros.get_mut(index) {
                    item.steps.clear();
                    this.save_local_library(cx);
                }
            },
            cx,
        ));
    }

    let mut step_rows = Vec::new();
    if let Some(item) = this.library.macros.get(this.selected_macro) {
        for (step_index, step) in item.steps.iter().enumerate() {
            let text = match step {
                MacroStep::Key(key) => format!("{step_index:02}  Press {key}"),
                MacroStep::Delay(ms) => format!("{step_index:02}  Wait {ms} ms"),
            };
            let remove = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(this.selected_macro) {
                    if step_index < item.steps.len() {
                        item.steps.remove(step_index);
                        this.save_local_library(cx);
                    }
                }
            });
            let move_up = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(this.selected_macro) {
                    if step_index > 0 && step_index < item.steps.len() {
                        item.steps.swap(step_index, step_index - 1);
                        this.save_local_library(cx);
                    }
                }
            });
            let move_down = cx.listener(move |this, _, _, cx| {
                if let Some(item) = this.library.macros.get_mut(this.selected_macro) {
                    if step_index + 1 < item.steps.len() {
                        item.steps.swap(step_index, step_index + 1);
                        this.save_local_library(cx);
                    }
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
                    .bg(gpui::rgb(PANEL_2))
                    .child(div().text_sm().text_color(gpui::rgb(TEXT)).child(text))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .id(("macro-step-up", step_index))
                                    .px_2()
                                    .cursor_pointer()
                                    .on_click(move_up)
                                    .child("↑"),
                            )
                            .child(
                                div()
                                    .id(("macro-step-down", step_index))
                                    .px_2()
                                    .cursor_pointer()
                                    .on_click(move_down)
                                    .child("↓"),
                            )
                            .child(
                                div()
                                    .id(("macro-step-delete", step_index))
                                    .px_2()
                                    .text_color(gpui::rgb(0xffa2a2))
                                    .cursor_pointer()
                                    .on_click(remove)
                                    .child("Remove"),
                            ),
                    ),
            );
        }
    }

    let mut modes = Vec::new();
    for (index, mode) in [1, 2, 4].into_iter().enumerate() {
        let selected = this.macro_mode == mode;
        let label = match (mode, selected) {
            (1, true) => "✓ Run once",
            (1, false) => "Run once",
            (2, true) => "✓ Repeat until another key",
            (2, false) => "Repeat until another key",
            (4, true) => "✓ Repeat while held",
            _ => "Repeat while held",
        };
        modes.push(macro_button(
            label,
            ("macro-mode", index),
            move |this, cx| {
                this.macro_mode = mode;
                cx.notify();
            },
            cx,
        ));
    }

    let selected_name = this
        .library
        .macros
        .get(this.selected_macro)
        .map(|item| item.name.clone());
    let macro_drafts = this.library.macros.clone();
    let target_layer = this.selected_layer;
    let target_slot = this.selected_key;
    let execution_mode = this.macro_mode;
    let upload_assign = cx.listener(move |this, _, _, cx| {
        let Some(name) = selected_name.clone() else {
            this.control_message = "Create or select a local macro first.".into();
            cx.notify();
            return;
        };
        let drafts = macro_drafts.clone();
        let layer = target_layer;
        let slot = target_slot;
        let mode = execution_mode;
        Dashboard::run_control_action(
            this,
            cx,
            "Writing macro and key assignment to the 2.4 GHz receiver…",
            "Macro storage and key assignment both passed receiver readback.",
            move || {
                crate::services::write_receiver_macros_and_assign(&drafts, &name, layer, slot, mode)
            },
        );
    });

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(div().flex().flex_col().gap_2()
            .child(Dashboard::section_label("MACROS · LOCAL LIBRARY"))
            .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Build reusable key sequences"))
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child("Create a macro, then upload it and assign a receiver raw key slot. Storage and raw assignment read back correctly; G75 Pro physical slot mapping and macro playback are still unverified.")))
        .child(div().flex().items_center().justify_between()
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(format!("{} local macros", this.library.macros.len())))
            .child(div().id("macro-add").px_4().py_3().rounded_md().bg(gpui::rgb(0x20372f)).text_sm().text_color(gpui::rgb(GREEN)).cursor_pointer().on_click(add_macro).child("＋ New macro")))
        .children(macros)
        .child(Dashboard::surface().p_5().flex().flex_col().gap_3()
            .child(Dashboard::section_label("ASSIGNMENT TARGET"))
            .child(div().text_sm().text_color(gpui::rgb(TEXT)).child(match this.selected_key { 1 => format!("Layer {} · raw slot 1 · ` (observed)", this.selected_layer), 7 => format!("Layer {} · raw slot 7 · 1 (observed)", this.selected_layer), 8 => format!("Layer {} · raw slot 8 · Q (observed)", this.selected_layer), 9 => format!("Layer {} · raw slot 9 · A (observed)", this.selected_layer), 10 => format!("Layer {} · raw slot 10 · Z (observed)", this.selected_layer), 13 => format!("Layer {} · raw slot 13 · 2 (observed)", this.selected_layer), 14 => format!("Layer {} · raw slot 14 · W (observed)", this.selected_layer), 15 => format!("Layer {} · raw slot 15 · S (observed)", this.selected_layer), 16 => format!("Layer {} · raw slot 16 · X (observed)", this.selected_layer), 19 => format!("Layer {} · raw slot 19 · 3 (observed)", this.selected_layer), 20 => format!("Layer {} · raw slot 20 · E (observed)", this.selected_layer), 21 => format!("Layer {} · raw slot 21 · D (observed)", this.selected_layer), 22 => format!("Layer {} · raw slot 22 · C (observed)", this.selected_layer), 25 => format!("Layer {} · raw slot 25 · 4 (observed)", this.selected_layer), 26 => format!("Layer {} · raw slot 26 · R (observed)", this.selected_layer), 27 => format!("Layer {} · raw slot 27 · F (observed)", this.selected_layer), 28 => format!("Layer {} · raw slot 28 · V (observed)", this.selected_layer), 31 => format!("Layer {} · raw slot 31 · 5 (observed)", this.selected_layer), 32 => format!("Layer {} · raw slot 32 · T (observed)", this.selected_layer), 33 => format!("Layer {} · raw slot 33 · G (observed)", this.selected_layer), 34 => format!("Layer {} · raw slot 34 · B (observed)", this.selected_layer), 35 => format!("Layer {} · raw slot 35 · Space (observed)", this.selected_layer), 37 => format!("Layer {} · raw slot 37 · 6 (observed)", this.selected_layer), 38 => format!("Layer {} · raw slot 38 · Y (observed)", this.selected_layer), 39 => format!("Layer {} · raw slot 39 · H (observed)", this.selected_layer), 40 => format!("Layer {} · raw slot 40 · N (observed)", this.selected_layer), 43 => format!("Layer {} · raw slot 43 · 7 (observed)", this.selected_layer), 44 => format!("Layer {} · raw slot 44 · U (observed)", this.selected_layer), 45 => format!("Layer {} · raw slot 45 · J (observed)", this.selected_layer), 46 => format!("Layer {} · raw slot 46 · M (observed)", this.selected_layer), 49 => format!("Layer {} · raw slot 49 · 8 (observed)", this.selected_layer), 50 => format!("Layer {} · raw slot 50 · I (observed)", this.selected_layer), 51 => format!("Layer {} · raw slot 51 · K (observed)", this.selected_layer), 52 => format!("Layer {} · raw slot 52 · , (observed)", this.selected_layer), 55 => format!("Layer {} · raw slot 55 · 9 (observed)", this.selected_layer), 56 => format!("Layer {} · raw slot 56 · O (observed)", this.selected_layer), 57 => format!("Layer {} · raw slot 57 · L (observed)", this.selected_layer), 58 => format!("Layer {} · raw slot 58 · . (observed)", this.selected_layer), 61 => format!("Layer {} · raw slot 61 · 0 (observed)", this.selected_layer), 62 => format!("Layer {} · raw slot 62 · P (observed)", this.selected_layer), 63 => format!("Layer {} · raw slot 63 · ; (observed)", this.selected_layer), 64 => format!("Layer {} · raw slot 64 · / (observed)", this.selected_layer), 67 => format!("Layer {} · raw slot 67 · - (observed)", this.selected_layer), 68 => format!("Layer {} · raw slot 68 · [ (observed)", this.selected_layer), 69 => format!("Layer {} · raw slot 69 · ' (observed)", this.selected_layer), 73 => format!("Layer {} · raw slot 73 · = (observed)", this.selected_layer), 74 => format!("Layer {} · raw slot 74 · ] (observed)", this.selected_layer), 80 => format!("Layer {} · raw slot 80 · \\ (observed)", this.selected_layer), 90 => format!("Layer {} · raw slot 90 · Delete (observed)", this.selected_layer), slot => format!("Layer {} · raw key slot {}", this.selected_layer, slot) }))
            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("Observed keys: 1→7, 2→13, 3→19, 4→25, 5→31, 6→37, 7→43, 8→49, 9→55, 0→61, -→67, =→73; [→68, ]→74, \\→80, ;→63, '→69, `→1, ,→52, .→58, /→64, Delete→90. A→Z and Space are labeled by their observed receiver slots. A→B write read back but did not change physical A, so live key assignment still needs verification."))
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(MUTED)).child("PLAYBACK"))
            .child(div().flex().flex_wrap().gap_2().children(modes))
            .child(div().id("macro-upload-assign").px_4().py_3().rounded_md().bg(gpui::rgb(0x20372f)).text_sm().text_color(gpui::rgb(GREEN)).cursor_pointer().on_click(upload_assign).child("Save macros and assign raw slot")))
        .when(this.selected_macro < this.library.macros.len(), |page| page.child(Dashboard::surface().p_5().flex().flex_col().gap_3()
            .child(Dashboard::section_label("SEQUENCE"))
            .children(step_rows)))
        .when(!this.library.macros.is_empty(), |page| page.child(Dashboard::surface().p_5().flex().flex_col().gap_3()
            .child(Dashboard::section_label("ADD STEPS"))
            .child(div().flex().flex_wrap().gap_2().children(steps))))
        .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(this.control_message.clone()))
        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(this.library_message.clone()))
}
