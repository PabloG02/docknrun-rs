use docknrun_core::models::format_bytes;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::DockerManagerTab;
use crate::views::app::DocknrunApp;
use crate::views::surface_card;

impl DocknrunApp {
    pub fn render_docker_manager_page(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.docker_filter_query.trim().to_ascii_lowercase();
        let filtered_images: Vec<_> = self
            .local_images
            .iter()
            .filter(|img| !self.docker_pegi3s_only || img.is_pegi3s)
            .filter(|img| {
                query.is_empty()
                    || img.full_ref.to_ascii_lowercase().contains(&query)
                    || img.short_id.to_ascii_lowercase().contains(&query)
            })
            .cloned()
            .collect();

        let filtered_containers: Vec<_> = self
            .local_containers
            .iter()
            .filter(|c| {
                query.is_empty()
                    || c.name.to_ascii_lowercase().contains(&query)
                    || c.image.to_ascii_lowercase().contains(&query)
                    || c.short_id.to_ascii_lowercase().contains(&query)
            })
            .cloned()
            .collect();

        let total_size: u64 = self
            .local_images
            .iter()
            .map(|i| i.size_bytes.max(0) as u64)
            .sum();

        let weak_self_prune = cx.entity().downgrade();

        v_flex()
            .size_full()
            .overflow_hidden()
            .p_5()
            .gap_4()
            // Top Header
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .child("Docker Manager"),
                                    )
                                    .child(if self.docker_info.connected {
                                        Tag::success()
                                            .small()
                                            .child(format!("Engine {}", self.docker_info.server_version))
                                    } else {
                                        Tag::danger().small().child("Daemon Offline")
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "{} local images ({}) · {} containers ({} running)",
                                        self.local_images.len(),
                                        format_bytes(total_size),
                                        self.local_containers.len(),
                                        self.docker_info.containers_running
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("dm-refresh")
                                    .outline()
                                    .small()
                                    .icon(IconName::RefreshCw)
                                    .label("Refresh")
                                    .loading(self.docker_loading)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_docker_state(cx);
                                    })),
                            )
                            .child(
                                Button::new("dm-prune")
                                    .danger()
                                    .small()
                                    .icon(IconName::Delete)
                                    .label("Prune Unused")
                                    .disabled(!self.docker_info.connected)
                                    .on_click(move |_, window, cx| {
                                        let weak = weak_self_prune.clone();
                                        window.open_alert_dialog(cx, move |alert, _, _| {
                                            let weak = weak.clone();
                                            alert
                                                .title("Prune unused Docker images?")
                                                .description(
                                                    "Removes all local Docker images not currently referenced by any container. You can pull them again anytime.",
                                                )
                                                .confirm()
                                                .ok_text("Prune Images")
                                                .ok_variant(ButtonVariant::Danger)
                                                .on_ok(move |_, window, cx| {
                                                    let _ = weak.update(cx, |this, cx| {
                                                        this.prune_unused_images(window, cx);
                                                    });
                                                    true
                                                })
                                        });
                                    }),
                            ),
                    ),
            )
            // Offline banner when Docker isn't running
            .when(!self.docker_info.connected, |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .p_3()
                        .gap_2()
                        .items_center()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().danger.opacity(0.4))
                        .bg(cx.theme().danger.opacity(0.08))
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(Icon::new(IconName::CircleAlert).small())
                        .child(
                            self.docker_info
                                .error
                                .clone()
                                .unwrap_or_else(|| "Could not reach local Docker daemon.".to_string()),
                        ),
                )
            })
            // Quick Pull Bar
            .child(
                surface_card(cx)
                    .p_3()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .child(
                                        Input::new(&self.pull_input)
                                            .small()
                                            .prefix(Icon::new(IconName::ArrowDown).xsmall())
                                            .cleanable(true),
                                    ),
                            )
                            .child(
                                Button::new("dm-pull-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::ArrowDown)
                                    .label("Pull Image")
                                    .disabled(!self.docker_info.connected)
                                    .loading(self.pull_in_progress.is_some())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let target = this.pull_input.read(cx).value().trim().to_string();
                                        if !target.is_empty() {
                                            this.pull_docker_image(target, window, cx);
                                        }
                                    })),
                            ),
                    )
                    .when(
                        self.pull_in_progress.is_some() || !self.pull_progress_lines.is_empty(),
                        |this| {
                            let tail: Vec<String> = self
                                .pull_progress_lines
                                .iter()
                                .rev()
                                .take(5)
                                .rev()
                                .cloned()
                                .collect();
                            this.child(
                                v_flex()
                                    .p_2p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().sidebar)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .gap_0p5()
                                    .when_some(self.pull_in_progress.clone(), |this, img| {
                                        this.child(
                                            h_flex()
                                                .gap_2()
                                                .items_center()
                                                .text_xs()
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().primary)
                                                .child(Spinner::new().xsmall())
                                                .child(format!("Pulling {img}...")),
                                        )
                                    })
                                    .children(tail.into_iter().map(|l| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(l)
                                    })),
                            )
                        },
                    ),
            )
            // Tabs + Filter Row
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        TabBar::new("dm-tabs")
                            .segmented()
                            .selected_index(match self.docker_tab {
                                DockerManagerTab::Images => 0,
                                DockerManagerTab::Containers => 1,
                            })
                            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                this.docker_tab = if *ix == 0 {
                                    DockerManagerTab::Images
                                } else {
                                    DockerManagerTab::Containers
                                };
                                cx.notify();
                            }))
                            .child(Tab::new().label(format!("Images ({})", filtered_images.len())))
                            .child(Tab::new().label(format!("Containers ({})", filtered_containers.len()))),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .when(self.docker_tab == DockerManagerTab::Images, |this| {
                                this.child(
                                    Button::new("dm-pegi3s-only")
                                        .xsmall()
                                        .outline()
                                        .selected(self.docker_pegi3s_only)
                                        .label("pegi3s only")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.docker_pegi3s_only = !this.docker_pegi3s_only;
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .w(px(240.))
                                    .child(
                                        Input::new(&self.docker_filter_input)
                                            .small()
                                            .prefix(Icon::new(IconName::Search).xsmall())
                                            .cleanable(true),
                                    ),
                            ),
                    ),
            )
            // Main List Body
            .child(
                v_flex()
                    .id("dm-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .gap_1p5()
                    .child(match self.docker_tab {
                        DockerManagerTab::Images => {
                            if filtered_images.is_empty() {
                                v_flex()
                                    .py_10()
                                    .items_center()
                                    .gap_2()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(Icon::new(IconName::HardDrive).large())
                                    .child(div().text_sm().child("No local images match this view."))
                                    .into_any_element()
                            } else {
                                v_flex()
                                    .gap_1p5()
                                    .children(filtered_images.into_iter().enumerate().map(|(ix, img)| {
                                        let remove_ref = if img.repository == "<none>" {
                                            img.id.clone()
                                        } else {
                                            img.full_ref.clone()
                                        };
                                        let label_ref = img.full_ref.clone();
                                        let weak = cx.entity().downgrade();

                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_2p5()
                                            .justify_between()
                                            .items_center()
                                            .gap_3()
                                            .rounded(cx.theme().radius)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().background)
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_0p5()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                                    .truncate()
                                                                    .child(format!("{}:{}", img.repository, img.tag)),
                                                            )
                                                            .when(img.is_pegi3s, |this| {
                                                                this.child(Tag::primary().outline().small().child("pegi3s"))
                                                            })
                                                            .child(if img.in_use {
                                                                Tag::success().small().child("In Use")
                                                            } else {
                                                                Tag::secondary().small().child("Unused")
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(format!(
                                                                "ID {} · {}",
                                                                img.short_id,
                                                                format_bytes(img.size_bytes.max(0) as u64)
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                Button::new(("dm-rm-img", ix))
                                                    .ghost()
                                                    .danger()
                                                    .xsmall()
                                                    .icon(IconName::Delete)
                                                    .label("Remove")
                                                    .on_click(move |_, window, cx| {
                                                        let weak = weak.clone();
                                                        let rref = remove_ref.clone();
                                                        let lref = label_ref.clone();
                                                        window.open_alert_dialog(cx, move |alert, _, _| {
                                                            let weak = weak.clone();
                                                            let rref = rref.clone();
                                                            alert
                                                                .title(format!("Remove \"{lref}\"?"))
                                                                .description(
                                                                    "The image will be removed from local Docker storage. Your data files will not be affected.",
                                                                )
                                                                .confirm()
                                                                .ok_text("Remove")
                                                                .ok_variant(ButtonVariant::Danger)
                                                                .on_ok(move |_, window, cx| {
                                                                    let _ = weak.update(cx, |this, cx| {
                                                                        this.remove_local_image(rref.clone(), window, cx);
                                                                    });
                                                                    true
                                                                })
                                                        });
                                                    }),
                                            )
                                    }))
                                    .into_any_element()
                            }
                        }
                        DockerManagerTab::Containers => {
                            if filtered_containers.is_empty() {
                                v_flex()
                                    .py_10()
                                    .items_center()
                                    .gap_2()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(Icon::new(IconName::SquareTerminal).large())
                                    .child(div().text_sm().child("No local containers found."))
                                    .into_any_element()
                            } else {
                                v_flex()
                                    .gap_1p5()
                                    .children(filtered_containers.into_iter().enumerate().map(|(ix, c)| {
                                        let id_stop = c.id.clone();
                                        let name_stop = c.name.clone();
                                        let id_rm = c.id.clone();
                                        let name_rm = c.name.clone();

                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_2p5()
                                            .justify_between()
                                            .items_center()
                                            .gap_3()
                                            .rounded(cx.theme().radius)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().background)
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_0p5()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                                    .truncate()
                                                                    .child(c.name.clone()),
                                                            )
                                                            .child(if c.is_running {
                                                                Tag::success().small().child("Running")
                                                            } else {
                                                                Tag::secondary().small().child(c.state.clone())
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground)
                                                            .truncate()
                                                            .child(format!("{} · {} · {}", c.image, c.short_id, c.status)),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .gap_1p5()
                                                    .when(c.is_running, |this| {
                                                        this.child(
                                                            Button::new(("dm-stop-c", ix))
                                                                .outline()
                                                                .xsmall()
                                                                .icon(IconName::Square)
                                                                .label("Stop")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.stop_local_container(
                                                                        id_stop.clone(),
                                                                        name_stop.clone(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })),
                                                        )
                                                    })
                                                    .child(
                                                        Button::new(("dm-rm-c", ix))
                                                            .ghost()
                                                            .danger()
                                                            .xsmall()
                                                            .icon(IconName::Delete)
                                                            .label("Remove")
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                this.remove_local_container(
                                                                    id_rm.clone(),
                                                                    name_rm.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            })),
                                                    ),
                                            )
                                    }))
                                    .into_any_element()
                            }
                        }
                    }),
            )
    }
}
