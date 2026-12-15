mod components;
mod observed_keys;
mod pages;
mod theme;

pub(super) use observed_keys::{OBSERVED_KEY_SUMMARY, observed_key_label};

use crate::device::{DeviceSummary, scan_devices};
use gpui::{
    App, Application, Bounds, Context, FontWeight, Render, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, size,
};
use theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    Lighting,
    Keys,
    Macros,
    Performance,
    Profiles,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Lighting => "Lighting",
            Self::Keys => "Key mapping",
            Self::Macros => "Macros",
            Self::Performance => "Performance",
            Self::Profiles => "Profiles",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Overview => "Device status and protocol readiness",
            Self::Lighting => "Effects, brightness, speed, and color",
            Self::Keys => "Review and change your keyboard layout",
            Self::Macros => "Device macro storage is not confirmed",
            Self::Performance => "Polling rate, sleep, and connection behavior",
            Self::Profiles => "Onboard profile storage is not confirmed",
        }
    }
}

struct Dashboard {
    page: Page,
    devices: Vec<DeviceSummary>,
    brightness: Option<u8>,
    lighting_message: String,
    device_state: Option<crate::services::KeyboardSnapshot>,
    state_message: String,
    reading_state: bool,
    control_message: String,
    selected_layer: u8,
    selected_key: usize,
    selected_led: usize,
    library: crate::services::local_library::LocalLibrary,
    library_message: String,
    selected_macro: usize,
    macro_mode: u8,
}

impl Dashboard {
    fn new(devices: Vec<DeviceSummary>) -> Self {
        let (library, library_message) = match crate::services::local_library::LocalLibrary::load()
        {
            Ok(library) => (
                library,
                "Macros and profiles are stored locally on this computer.".into(),
            ),
            Err(error) => (
                crate::services::local_library::LocalLibrary::default(),
                format!("Local library could not be loaded: {error}"),
            ),
        };
        Self {
            page: Page::Overview,
            devices,
            brightness: None,
            lighting_message: "Read the current value before adjusting.".into(),
            device_state: None,
            state_message: "Read the keyboard to inspect its current settings.".into(),
            reading_state: false,
            control_message: "Changes are written as full-block updates with readback.".into(),
            selected_layer: 0,
            selected_key: 0,
            selected_led: 0,
            library,
            library_message,
            selected_macro: 0,
            macro_mode: 1,
        }
    }

    fn nav_item(
        current: Page,
        page: Page,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + 'static {
        let active = current == page;
        div()
            .id(page.title())
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_3()
            .rounded_lg()
            .bg(if active {
                gpui::rgb(PANEL_2)
            } else {
                gpui::rgb(BG)
            })
            .text_color(if active {
                gpui::rgb(TEXT)
            } else {
                gpui::rgb(MUTED)
            })
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgb(PANEL_2)).text_color(gpui::rgb(TEXT)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(24.))
                    .text_center()
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(page.title()),
            )
    }
}

impl Render for Dashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_spec = [
            (Page::Overview, "◫"),
            (Page::Lighting, "✦"),
            (Page::Keys, "⌘"),
            (Page::Macros, "⌁"),
            (Page::Performance, "◷"),
            (Page::Profiles, "▤"),
        ];
        let mut nav = Vec::new();
        for (page, icon) in nav_spec {
            nav.push(Self::nav_item(self.page, page, icon, cx));
        }
        let refresh = cx.listener(|this, _, _, cx| {
            this.devices = scan_devices();
            cx.notify();
        });
        let read_state = cx.listener(|this, _, _, cx| {
            if this.reading_state {
                return;
            }
            this.reading_state = true;
            this.state_message = "Reading device blocks…".into();
            let task = cx
                .background_executor()
                .spawn(async { crate::services::KeyboardService::read_control_state() });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.reading_state = false;
                    match result {
                        Ok(state) => {
                            this.device_state = Some(state);
                            this.state_message =
                                "All documented read blocks returned stable data.".into();
                        }
                        Err(error) => this.state_message = error,
                    }
                    cx.notify();
                });
            })
            .detach();
            cx.notify();
        });
        let page_content = match self.page {
            Page::Overview => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(Self::device_state_panel(
                    self.device_state.as_ref(),
                    &self.state_message,
                ))
                .child(self.overview()),
            Page::Lighting => self.lighting_page(cx),
            Page::Keys => pages::keys::render(self, cx),
            Page::Macros => pages::macros::render(self, cx),
            Page::Performance => pages::performance::render(self, cx),
            Page::Profiles => pages::profiles::render(self, cx),
        };
        div()
            .size_full()
            .flex()
            .bg(gpui::rgb(BG))
            .text_color(gpui::rgb(TEXT))
            .child(
                div()
                    .w(px(236.))
                    .h_full()
                    .bg(gpui::rgb(0x10141b))
                    .border_r_1()
                    .border_color(gpui::rgb(BORDER))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_2()
                            .py_2()
                            .child(
                                div()
                                    .w(px(38.))
                                    .h(px(38.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(0x20372f))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(GREEN))
                                    .child("M"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child("MCHOSE Control"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("DESKTOP · GPUI"),
                                    ),
                            ),
                    )
                    .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
                    .child(div().flex().flex_col().gap_1().children(nav))
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                Self::surface()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(GREEN))
                                            .child("BOUNDED CONTROLS"),
                                    )
                                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                                        "Only steady brightness has been verified on this device. Other hardware writes are still being matched against the G75 Pro protocol.",
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0x5f6b7a))
                                    .child("Version 0.1 · Protocol research"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(74.))
                            .px_7()
                            .border_b_1()
                            .border_color(gpui::rgb(BORDER))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child(self.page.title()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child(self.page.description()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(Self::status_chip(
                                        if self.devices.is_empty() {
                                            "NO DEVICE"
                                        } else {
                                            "USB DEVICE FOUND"
                                        },
                                        if self.devices.is_empty() {
                                            MUTED
                                        } else {
                                            GREEN
                                        },
                                        if self.devices.is_empty() {
                                            PANEL_2
                                        } else {
                                            0x193027
                                        },
                                    ))
                                    .child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(gpui::rgb(BORDER))
                                            .bg(gpui::rgb(PANEL))
                                            .text_xs()
                                            .text_color(gpui::rgb(TEXT))
                                            .id("refresh-button")
                                            .cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgb(PANEL_2)))
                                            .on_click(refresh)
                                            .child("Refresh"),
                                    )
                                    .child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_md()
                                            .bg(gpui::rgb(0x20372f))
                                            .text_xs()
                                            .text_color(gpui::rgb(GREEN))
                                            .id("read-device-state")
                                            .cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgb(0x29483d)))
                                            .on_click(read_state)
                                            .child(if self.reading_state {
                                                "Reading…"
                                            } else {
                                                "Read settings"
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("page-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p_7()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .child(page_content),
                    ),
            )
    }
}

pub(crate) fn launch(devices: Vec<DeviceSummary>) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        cx.activate(true);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| Dashboard::new(devices.clone())),
        )
        .expect("open MCHOSE Control window");
    });
}
