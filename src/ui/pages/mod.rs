pub(super) mod keys;
mod lighting;
pub(super) mod macros;
mod overview;
pub(super) mod performance;
pub(super) mod profiles;

use super::*;

pub(super) fn locked_feature_page(
    eyebrow: &'static str,
    headline: &'static str,
    explanation: &'static str,
    icon: &'static str,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label(eyebrow))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child(headline),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(gpui::rgb(MUTED))
                        .child(explanation),
                ),
        )
        .child(
            Dashboard::surface()
                .p_8()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .child(
                    div()
                        .w(px(64.))
                        .h(px(64.))
                        .rounded_lg()
                        .bg(gpui::rgb(PANEL_2))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_3xl()
                        .text_color(gpui::rgb(GREEN))
                        .child(icon),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("This module is not enabled yet"),
                )
                .child(
                    div()
                        .max_w(px(480.))
                        .text_center()
                        .text_sm()
                        .text_color(gpui::rgb(MUTED))
                        .child(explanation),
                )
                .child(Dashboard::status_chip("MODULE LOCKED", GREEN, 0x193027)),
        )
        .child(Dashboard::quick_card(
            "DEVICE",
            "BY Tech · Gaming Keyboard",
            "USB 258A:010C is shared by multiple products, so the product name alone can’t establish the model.",
            "MODEL UNKNOWN",
        ))
}
