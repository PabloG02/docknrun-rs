pub mod app;
pub mod catalog;
pub mod docker_manager;
pub mod home;
pub mod image_detail;
pub mod jobs;
pub mod settings;

use docknrun_core::models::{CompatStatus, ImageStatus};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, tag::Tag, v_flex};
use gpui_kit::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

/// Renders a crisp status tag for an image (`Usable`, `Not recommended`, `Unusable`).
pub fn status_tag(status: &ImageStatus) -> Tag {
    match status {
        ImageStatus::Usable => Tag::success().small().child("Usable"),
        ImageStatus::NotRecommended => Tag::warning().small().child("Not recommended"),
        ImageStatus::Unusable => Tag::danger().small().child("Unusable"),
        ImageStatus::Unknown => Tag::secondary().small().child("Unknown"),
    }
}

/// Renders a runtime compatibility pill (Podman / Singularity).
pub fn compat_tag(runtime_name: &str, raw: &str) -> Tag {
    let status = CompatStatus::parse(raw);
    let text = format!("{runtime_name}: {}", status.label());
    match status {
        CompatStatus::Tested => Tag::success().outline().small().child(text),
        CompatStatus::Untested => Tag::secondary().outline().small().child(text),
        CompatStatus::NotWorking => Tag::danger().outline().small().child(text),
        CompatStatus::Other(_) => Tag::info().outline().small().child(text),
    }
}

/// Reusable elevated surface card with consistent border, padding, and radius.
pub fn surface_card(cx: &App) -> Div {
    v_flex()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .p_4()
        .gap_3()
}

/// Reusable dashboard metric tile.
pub fn stat_card(
    icon: IconName,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    accent_color: gpui_kit::Hsla,
    cx: &App,
) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(180.))
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .p_4()
        .gap_2()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(title.into()),
                )
                .child(
                    div()
                        .p_1p5()
                        .rounded(cx.theme().radius)
                        .bg(accent_color.opacity(0.12))
                        .child(Icon::new(icon).small().text_color(accent_color)),
                ),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(value.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(subtitle.into()),
        )
}

pub fn open_external_url(url: &str) {
    let _ = open::that(url);
}
