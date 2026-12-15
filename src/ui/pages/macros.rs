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
        for (label, step) in [
            ("A", MacroStep::Key("A".into())),
            ("B", MacroStep::Key("B".into())),
            ("Enter", MacroStep::Key("Enter".into())),
            ("Space", MacroStep::Key("Space".into())),
            ("Wait 50 ms", MacroStep::Delay(50)),
            ("Wait 100 ms", MacroStep::Delay(100)),
        ] {
            let index = this.selected_macro;
            steps.push(macro_button(
                label,
                ("macro-step", steps.len()),
                move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                    if let Some(item) = this.library.macros.get_mut(index) {
                        item.steps.push(step.clone());
                        this.save_local_library(cx);
                    }
                },
                cx,
            ));
        }
        let index = this.selected_macro;
        steps.push(macro_button(
            "Undo last step",
            ("macro-undo", index),
            move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
                if let Some(item) = this.library.macros.get_mut(index) {
                    item.steps.pop();
                    this.save_local_library(cx);
                }
            },
            cx,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(div().flex().flex_col().gap_2()
            .child(Dashboard::section_label("MACROS · LOCAL LIBRARY"))
            .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Build reusable key sequences"))
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child("Create and save macro drafts on this computer. The official wired macro storage commands have not been validated for this keyboard, so these drafts are not sent to the device.")))
        .child(div().flex().items_center().justify_between()
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(format!("{} local macros", this.library.macros.len())))
            .child(div().id("macro-add").px_4().py_3().rounded_md().bg(gpui::rgb(0x20372f)).text_sm().text_color(gpui::rgb(GREEN)).cursor_pointer().on_click(add_macro).child("＋ New macro")))
        .children(macros)
        .when(!this.library.macros.is_empty(), |page| page.child(Dashboard::surface().p_5().flex().flex_col().gap_3()
            .child(Dashboard::section_label("ADD STEPS"))
            .child(div().flex().flex_wrap().gap_2().children(steps))))
        .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(this.library_message.clone()))
}
