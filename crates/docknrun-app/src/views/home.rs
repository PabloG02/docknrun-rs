use docknrun_core::models::ImageStatus;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::ScrollableElement as _,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::AppPage;
use crate::views::app::DocknrunApp;
use crate::views::{open_external_url, stat_card, surface_card};

impl DocknrunApp {
    pub fn render_home_page(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total_images = self.images.len();
        let usable_images = self
            .images
            .iter()
            .filter(|i| i.status == ImageStatus::Usable)
            .count();
        let gui_images = self.images.iter().filter(|i| i.gui).count();
        let pegi3s_local = self.local_images.iter().filter(|i| i.is_pegi3s).count();
        let running_jobs = self.running_jobs_count();

        let top_categories: Vec<(String, String, usize)> = self
            .category_tree
            .iter()
            .take(8)
            .map(|c| (c.id.clone(), c.name.clone(), c.image_count))
            .collect();

        let recent_history = self.history.iter().take(6).cloned().collect::<Vec<_>>();

        v_flex()
            .id("home-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .p_6()
            .gap_6()
            // Hero Banner
            .child(
                v_flex()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .p_6()
                    .gap_4()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_start()
                            .gap_4()
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Tag::primary().small().child("Standalone Native"))
                                            .child(Tag::secondary().outline().small().child("pegi3s Bioinformatics")),
                                    )
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(cx.theme().foreground)
                                            .child("Run Bioinformatics Containers Effortlessly"),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(
                                                "Browse the pegi3s DIO ontology, configure inputs visually, stream live logs, and manage local Docker images from one fast native workspace.",
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("home-browse-catalog")
                                    .primary()
                                    .icon(IconName::Search)
                                    .label("Browse Catalog")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.page = AppPage::Catalog;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .child(
                                        Input::new(&self.home_search_input)
                                            .prefix(Icon::new(IconName::Search).small())
                                            .cleanable(true),
                                    ),
                            )
                            .child(
                                Button::new("home-search-go")
                                    .outline()
                                    .label("Search")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let q = this.home_search_input.read(cx).value().to_string();
                                        this.search_query = q.clone();
                                        this.search_input.update(cx, |s, cx| {
                                            s.set_value(q, window, cx);
                                        });
                                        this.selected_category = None;
                                        this.page = AppPage::Catalog;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Metrics Row
            .child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .flex_wrap()
                    .child(stat_card(
                        IconName::Search,
                        "CATALOG IMAGES",
                        if self.catalog_loading {
                            "...".to_string()
                        } else {
                            total_images.to_string()
                        },
                        format!("{usable_images} usable · {gui_images} with GUI"),
                        cx.theme().primary,
                        cx,
                    ))
                    .child(stat_card(
                        IconName::Cpu,
                        "DOCKER ENGINE",
                        if self.docker_info.connected {
                            format!("v{}", self.docker_info.server_version)
                        } else {
                            "Offline".to_string()
                        },
                        if self.docker_info.connected {
                            format!(
                                "{} running · {} containers",
                                self.docker_info.containers_running,
                                self.docker_info.containers_total
                            )
                        } else {
                            "Start Docker Desktop or Engine".to_string()
                        },
                        if self.docker_info.connected {
                            cx.theme().success
                        } else {
                            cx.theme().danger
                        },
                        cx,
                    ))
                    .child(stat_card(
                        IconName::HardDrive,
                        "LOCAL IMAGES",
                        self.local_images.len().to_string(),
                        format!("{pegi3s_local} from pegi3s registry"),
                        cx.theme().info,
                        cx,
                    ))
                    .child(stat_card(
                        IconName::SquareTerminal,
                        "EXECUTION HISTORY",
                        self.history.len().to_string(),
                        if running_jobs > 0 {
                            format!("{running_jobs} active right now")
                        } else {
                            "No jobs currently running".to_string()
                        },
                        if running_jobs > 0 {
                            cx.theme().warning
                        } else {
                            cx.theme().primary
                        },
                        cx,
                    )),
            )
            // Lower Two-Column Workspace
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap_4()
                    // Left Column: Recent Invocations
                    .child(
                        surface_card(cx)
                            .flex_1()
                            .min_w(px(340.))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .child("Recent Runs"),
                                    )
                                    .child(
                                        Button::new("home-view-jobs")
                                            .ghost()
                                            .xsmall()
                                            .label("Open Job Console")
                                            .icon(IconName::ArrowRight)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.page = AppPage::Jobs;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .when(recent_history.is_empty(), |this| {
                                this.child(
                                    v_flex()
                                        .py_6()
                                        .items_center()
                                        .gap_2()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(Icon::new(IconName::Inbox).large())
                                        .child(div().text_sm().child("No runs recorded yet"))
                                        .child(
                                            div().text_xs().child(
                                                "Select any bioinformatics image from the Catalog to configure and run it.",
                                            ),
                                        ),
                                )
                            })
                            .when(!recent_history.is_empty(), |this| {
                                this.child(v_flex().gap_2().children(
                                    recent_history.into_iter().enumerate().map(|(ix, inv)| {
                                        let inv_for_load = inv.clone();
                                        let status_badge = match inv.exit_code {
                                            Some(0) => Tag::success().small().child("OK"),
                                            Some(code) => Tag::danger().small().child(format!("Exit {code}")),
                                            None => Tag::secondary().small().child("Ran"),
                                        };
                                        let time_str = inv.timestamp.format("%Y-%m-%d %H:%M").to_string();

                                        h_flex()
                                            .id(("recent-run", ix))
                                            .w_full()
                                            .p_2p5()
                                            .gap_3()
                                            .items_center()
                                            .justify_between()
                                            .rounded(cx.theme().radius)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .hover(|s| s.bg(cx.theme().accent.opacity(0.45)))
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
                                                                    .child(format!("{}:{}", inv.image_name, inv.tag)),
                                                            )
                                                            .child(Tag::secondary().outline().small().child(inv.mode.label()))
                                                            .child(status_badge),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground)
                                                            .truncate()
                                                            .child(if inv.inner_command.is_empty() {
                                                                time_str
                                                            } else {
                                                                format!("{time_str} · {}", inv.inner_command)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                Button::new(("recent-load", ix))
                                                    .outline()
                                                    .xsmall()
                                                    .label("Load")
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.load_past_invocation(inv_for_load.clone(), window, cx);
                                                    })),
                                            )
                                    }),
                                ))
                            }),
                    )
                    // Right Column: Ontology Categories + Resources
                    .child(
                        v_flex()
                            .w(px(360.))
                            .flex_shrink_0()
                            .gap_4()
                            .child(
                                surface_card(cx)
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .child("Browse by DIO Ontology"),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_wrap()
                                            .gap_2()
                                            .children(top_categories.into_iter().enumerate().map(
                                                |(ix, (cat_id, name, count))| {
                                                    Button::new(("home-cat", ix))
                                                        .outline()
                                                        .small()
                                                        .label(format!("{name} ({count})"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.selected_category = Some(cat_id.clone());
                                                            this.page = AppPage::Catalog;
                                                            cx.notify();
                                                        }))
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                surface_card(cx)
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .child("pegi3s Ecosystem & Support"),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(
                                                Button::new("home-link-bdip")
                                                    .outline()
                                                    .small()
                                                    .icon(IconName::Globe)
                                                    .label("Open BDIP Web Portal")
                                                    .on_click(|_, _, _| {
                                                        open_external_url("https://bdip.i3s.up.pt/");
                                                    }),
                                            )
                                            .child(
                                                Button::new("home-link-github")
                                                    .outline()
                                                    .small()
                                                    .icon(IconName::Github)
                                                    .label("pegi3s/dockerfiles on GitHub")
                                                    .on_click(|_, _, _| {
                                                        open_external_url("https://github.com/pegi3s/dockerfiles");
                                                    }),
                                            )
                                            .child(
                                                Button::new("home-link-youtube")
                                                    .outline()
                                                    .small()
                                                    .icon(IconName::ExternalLink)
                                                    .label("pegi3s Video Tutorials")
                                                    .on_click(|_, _, _| {
                                                        open_external_url("https://www.youtube.com/@pegi3s");
                                                    }),
                                            )
                                            .child(
                                                Button::new("home-copy-email")
                                                    .ghost()
                                                    .small()
                                                    .icon(IconName::Copy)
                                                    .label("Copy pegi3sdocker@gmail.com")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.copy_to_clipboard(
                                                            "pegi3sdocker@gmail.com",
                                                            "contact email",
                                                            window,
                                                            cx,
                                                        );
                                                    })),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}
