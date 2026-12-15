use super::*;

impl Dashboard {
    pub(super) fn section_label(label: &'static str) -> gpui::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(label)
    }

    pub(super) fn status_chip(
        label: impl Into<gpui::SharedString>,
        color: u32,
        background: u32,
    ) -> gpui::Div {
        div()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(gpui::rgb(background))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::rgb(color))
            .child(label.into())
    }

    pub(super) fn surface() -> gpui::Div {
        div()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(PANEL))
    }

    pub(super) fn capability_card(
        index: &'static str,
        title: &'static str,
        status: &'static str,
        detail: &'static str,
        color: u32,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(210.))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .w(px(30.))
                            .h(px(30.))
                            .rounded_md()
                            .bg(gpui::rgb(PANEL_2))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(MUTED))
                            .child(index),
                    )
                    .child(Self::status_chip(
                        status,
                        color,
                        if color == AMBER { 0x33291d } else { 0x193027 },
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(detail))
    }

    pub(super) fn quick_card(
        eyebrow: &'static str,
        title: &'static str,
        body: &'static str,
        tag: &'static str,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(280.))
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(Self::section_label(eyebrow))
                    .child(Self::status_chip(tag, AMBER, 0x33291d)),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(body))
    }
}
