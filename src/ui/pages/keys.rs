pub(in crate::ui) fn render() -> gpui::Div {
    super::locked_feature_page(
        "KEY MAPPING",
        "Every key, your way",
        "Default, Fn, and Fn2 layouts read stably. Key remapping writes still need a verified backup and readback test.",
        "⌘",
    )
}
