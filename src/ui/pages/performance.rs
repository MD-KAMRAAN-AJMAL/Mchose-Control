pub(in crate::ui) fn render() -> gpui::Div {
    super::locked_feature_page(
        "PERFORMANCE",
        "Tune the response",
        "Performance values read stably. Steady brightness is the only write verified; polling and sleep writes remain locked.",
        "◷",
    )
}
