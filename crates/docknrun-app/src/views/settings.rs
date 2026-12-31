use docknrun_core::models::ThemePreference;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    notification::Notification,
    scroll::ScrollableElement as _,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window, div,
    px,
};

use crate::views::app::DocknrunApp;
use crate::views::{open_external_url, surface_card};

impl DocknrunApp {
    pub fn render_settings_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = self.settings.theme == ThemePreference::Dark;

        v_flex()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .p_6()
            .gap_5()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Configure appearance, default workspace folder, catalog repository, and Docker engine diagnostics."),
                    ),
            )
            // Appearance
            .child(
                surface_card(cx)
                    .max_w(px(760.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Appearance"),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(div().text_sm().child("Theme"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("BDIP ocean-blue accent in Light or Dark mode."),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("set-theme-light")
                                            .outline()
                                            .small()
                                            .selected(!is_dark)
                                            .icon(IconName::Sun)
                                            .label("Light")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_theme(ThemePreference::Light, window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("set-theme-dark")
                                            .outline()
                                            .small()
                                            .selected(is_dark)
                                            .icon(IconName::Moon)
                                            .label("Dark")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_theme(ThemePreference::Dark, window, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
            // Workspace Folder
            .child(
                surface_card(cx)
                    .max_w(px(760.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Workspace & Data Directory"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                "Default host directory mounted as /data inside containers. Files chosen outside this directory are automatically bind-mounted read-only.",
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .px_3()
                                    .py_2()
                                    .rounded(cx.theme().radius)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().muted.opacity(0.4))
                                    .text_xs()
                                    .truncate()
                                    .child(self.settings.workspace_dir.display().to_string()),
                            )
                            .child(
                                Button::new("set-pick-ws")
                                    .outline()
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label("Change Folder")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_workspace_dir(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("set-open-ws")
                                    .ghost()
                                    .small()
                                    .icon(IconName::ExternalLink)
                                    .label("Open")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_path_in_file_manager(&this.settings.workspace_dir);
                                    })),
                            ),
                    ),
            )
            // Metadata Repository
            .child(
                surface_card(cx)
                    .max_w(px(760.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("BDIP Catalog Source (GitHub)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                "Point to the upstream pegi3s/dockerfiles repository or a custom fork to preview metadata changes.",
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(div().text_xs().child("Owner"))
                                    .child(Input::new(&self.settings_owner_input).small()),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(div().text_xs().child("Repository"))
                                    .child(Input::new(&self.settings_repo_input).small()),
                            )
                            .child(
                                v_flex()
                                    .w(px(140.))
                                    .gap_1()
                                    .child(div().text_xs().child("Branch"))
                                    .child(Input::new(&self.settings_branch_input).small()),
                            ),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .child(
                                Button::new("set-clear-cache")
                                    .outline()
                                    .small()
                                    .icon(IconName::Delete)
                                    .label("Clear Metadata Cache")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        match this.storage.clear_cache() {
                                            Ok(()) => window.push_notification(
                                                Notification::success("Cleared local metadata cache"),
                                                cx,
                                            ),
                                            Err(e) => window.push_notification(
                                                Notification::error(format!("Failed to clear cache: {e}")),
                                                cx,
                                            ),
                                        }
                                    })),
                            )
                            .child(
                                Button::new("set-save-source")
                                    .primary()
                                    .small()
                                    .icon(IconName::RefreshCw)
                                    .label("Save & Reload Catalog")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_metadata_source(window, cx);
                                    })),
                            ),
                    ),
            )
            // Docker Engine Diagnostics
            .child(
                surface_card(cx)
                    .max_w(px(760.))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child("Docker Engine Diagnostics"),
                            )
                            .child(
                                Button::new("set-test-docker")
                                    .outline()
                                    .small()
                                    .icon(IconName::RefreshCw)
                                    .label("Test Connection")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_docker_state(cx);
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(if self.docker_info.connected {
                                Tag::success().small().child("Connected")
                            } else {
                                Tag::danger().small().child("Disconnected")
                            })
                            .when(self.docker_info.connected, |this| {
                                this.child(
                                    Tag::secondary()
                                        .outline()
                                        .small()
                                        .child(format!("Version {}", self.docker_info.server_version)),
                                )
                                .child(
                                    Tag::secondary()
                                        .outline()
                                        .small()
                                        .child(format!(
                                            "{} ({})",
                                            self.docker_info.os, self.docker_info.architecture
                                        )),
                                )
                            }),
                    )
                    .when_some(self.docker_info.error.clone(), |this, err| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(err),
                        )
                    }),
            )
            // About
            .child(
                surface_card(cx)
                    .max_w(px(760.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("About docknrun-rs"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                "docknrun-rs v0.1.0 — Standalone GPU-accelerated Rust desktop companion for the pegi3s Bioinformatics Docker Images Project (BDIP), built with GPUI.",
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                Button::new("about-repo")
                                    .outline()
                                    .small()
                                    .icon(IconName::Github)
                                    .label("GitHub Repository")
                                    .on_click(|_, _, _| {
                                        open_external_url("https://github.com/PabloG02/docknrun-rs");
                                    }),
                            )
                            .child(
                                Button::new("about-bdip")
                                    .outline()
                                    .small()
                                    .icon(IconName::Globe)
                                    .label("BDIP Website")
                                    .on_click(|_, _, _| {
                                        open_external_url("https://bdip.i3s.up.pt/");
                                    }),
                            )
                            .child(
                                Button::new("about-email")
                                    .ghost()
                                    .small()
                                    .icon(IconName::Copy)
                                    .label("pegi3sdocker@gmail.com")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_to_clipboard(
                                            "pegi3sdocker@gmail.com",
                                            "contact email",
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(Icon::new(IconName::Info).xsmall())
                                    .child(format!("Config: {}", self.storage.settings_path().display())),
                            ),
                    ),
            )
    }
}
