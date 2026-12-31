use docknrun_core::models::ImageStatus;
use docknrun_core::ontology::CategoryNode;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::{CatalogFilter, filter_catalog_images};
use crate::views::app::DocknrunApp;

impl DocknrunApp {
    pub fn render_catalog_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let category_members = self
            .selected_category
            .as_deref()
            .map(|id| self.ontology.images_for_term_recursive(id));

        let filtered: Vec<_> = filter_catalog_images(
            &self.images,
            &self.search_query,
            self.selected_category.as_deref(),
            category_members.as_ref(),
            self.catalog_filter,
            &self.image_categories_cache,
        )
        .into_iter()
        .cloned()
        .collect();

        let selected_name = self
            .selected_image
            .as_ref()
            .map(|s| s.image_name.clone());

        h_flex()
            .size_full()
            .overflow_hidden()
            // 1. Left Ontology & Filter Sidebar
            .child(self.render_ontology_pane(cx))
            // 2. Middle Scrollable Image List
            .child(self.render_image_list_pane(&filtered, selected_name.as_deref(), cx))
            // 3. Right Image Detail & Runner Workspace
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(self.render_image_detail_pane(window, cx)),
            )
    }

    fn render_ontology_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_cat = self.selected_category.clone();
        let mut flat_nodes = Vec::new();
        for node in &self.category_tree {
            self.collect_visible_categories(node, &mut flat_nodes);
        }

        v_flex()
            .w(px(236.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar.opacity(0.4))
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Input::new(&self.search_input)
                            .small()
                            .prefix(Icon::new(IconName::Search).xsmall())
                            .cleanable(true),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .children([
                                CatalogFilter::All,
                                CatalogFilter::Cli,
                                CatalogFilter::Gui,
                                CatalogFilter::Usable,
                            ]
                            .into_iter()
                            .map(|f| {
                                let active = self.catalog_filter == f;
                                Button::new(SharedString::from(format!("filter-{}", f.label())))
                                    .xsmall()
                                    .outline()
                                    .selected(active)
                                    .label(f.label())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.catalog_filter = f;
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("ontology-tree-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_2()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .id("cat-all")
                            .px_2()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .justify_between()
                            .items_center()
                            .cursor_pointer()
                            .when(selected_cat.is_none(), |this| {
                                this.bg(cx.theme().sidebar_accent)
                                    .text_color(cx.theme().sidebar_accent_foreground)
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            })
                            .when(selected_cat.is_some(), |this| {
                                this.text_color(cx.theme().foreground)
                                    .hover(|s| s.bg(cx.theme().accent.opacity(0.5)))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selected_category = None;
                                cx.notify();
                            }))
                            .child(div().text_xs().child("All Categories"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(self.images.len().to_string()),
                            ),
                    )
                    .children(flat_nodes.into_iter().enumerate().map(|(ix, node)| {
                        self.render_category_row(ix, node, cx)
                    })),
            )
    }

    fn collect_visible_categories<'a>(
        &self,
        node: &'a CategoryNode,
        out: &mut Vec<&'a CategoryNode>,
    ) {
        out.push(node);
        if self.expanded_categories.contains(&node.id) {
            for child in &node.children {
                self.collect_visible_categories(child, out);
            }
        }
    }

    fn render_category_row(
        &self,
        ix: usize,
        node: &CategoryNode,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = self.selected_category.as_deref() == Some(node.id.as_str());
        let is_expanded = self.expanded_categories.contains(&node.id);
        let indent = px((node.depth as f32) * 12.0 + 4.0);
        let cat_id_expand = node.id.clone();
        let cat_id_select = node.id.clone();

        h_flex()
            .id(("onto-row", ix))
            .w_full()
            .pl(indent)
            .pr_2()
            .py_1()
            .gap_1()
            .items_center()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(is_selected, |this| {
                this.bg(cx.theme().sidebar_accent)
                    .text_color(cx.theme().sidebar_accent_foreground)
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            })
            .when(!is_selected, |this| {
                this.text_color(cx.theme().foreground)
                    .hover(|s| s.bg(cx.theme().accent.opacity(0.5)))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_category = Some(cat_id_select.clone());
                cx.notify();
            }))
            .child(if node.has_children {
                div()
                    .id(("onto-toggle", ix))
                    .flex_shrink_0()
                    .p_0p5()
                    .rounded(px(4.))
                    .hover(|s| s.bg(cx.theme().border))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.expanded_categories.remove(&cat_id_expand) {
                            this.expanded_categories.insert(cat_id_expand.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        Icon::new(if is_expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .into_any_element()
            } else {
                div().w(px(16.)).flex_shrink_0().into_any_element()
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .truncate()
                    .child(node.name.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(node.image_count.to_string()),
            )
            .into_any_element()
    }

    fn render_image_list_pane(
        &self,
        filtered: &[docknrun_core::models::ImageMetadata],
        selected_name: Option<&str>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_cat_label = self
            .selected_category
            .as_deref()
            .and_then(|id| self.ontology.terms.get(id))
            .map(|t| t.name.clone());

        v_flex()
            .w(px(292.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .px_3()
                    .py_2p5()
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(format!("{} tools", filtered.len())),
                            )
                            .when_some(active_cat_label, |this, cat| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().primary)
                                        .truncate()
                                        .child(cat),
                                )
                            }),
                    )
                    .when(
                        self.selected_category.is_some()
                            || !self.search_query.is_empty()
                            || self.catalog_filter != CatalogFilter::All,
                        |this| {
                            this.child(
                                Button::new("catalog-reset-filters")
                                    .ghost()
                                    .xsmall()
                                    .label("Reset")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.selected_category = None;
                                        this.catalog_filter = CatalogFilter::All;
                                        this.search_query.clear();
                                        this.search_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        cx.notify();
                                    })),
                            )
                        },
                    ),
            )
            .child(if self.catalog_loading && self.images.is_empty() {
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Spinner::new())
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Loading pegi3s catalog..."),
                    )
                    .into_any_element()
            } else if filtered.is_empty() {
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .gap_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(IconName::Search).large())
                    .child(div().text_sm().child("No matching tools"))
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .child("Try broadening your search query or clearing the ontology filter."),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .id("catalog-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_2()
                    .gap_1()
                    .children(filtered.iter().enumerate().map(|(ix, img)| {
                        let is_selected = selected_name == Some(img.name.as_str());
                        let is_local = self
                            .local_pegi3s_names
                            .contains(&img.name.to_ascii_lowercase());
                        let img_name = img.name.clone();
                        let status_dot = match img.status {
                            ImageStatus::Usable => cx.theme().success,
                            ImageStatus::NotRecommended => cx.theme().warning,
                            ImageStatus::Unusable => cx.theme().danger,
                            ImageStatus::Unknown => cx.theme().muted_foreground,
                        };

                        v_flex()
                            .id(("cat-img", ix))
                            .w_full()
                            .p_2p5()
                            .gap_1()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .cursor_pointer()
                            .when(is_selected, |this| {
                                this.bg(cx.theme().list_active)
                                    .border_color(cx.theme().primary.opacity(0.6))
                            })
                            .when(!is_selected, |this| {
                                this.border_color(gpui_kit::transparent_black())
                                    .hover(|s| s.bg(cx.theme().list_hover))
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_image(&img_name, window, cx);
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .size_2()
                                                    .rounded_full()
                                                    .flex_shrink_0()
                                                    .bg(status_dot),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .truncate()
                                                    .child(img.name.clone()),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .flex_shrink_0()
                                            .when(img.gui, |this| {
                                                this.child(Tag::info().outline().small().child("GUI"))
                                            })
                                            .when(is_local, |this| {
                                                this.child(Tag::success().outline().small().child("Local"))
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .line_clamp(2)
                                    .child(if img.description.is_empty() {
                                        "No description provided".to_string()
                                    } else {
                                        img.description.clone()
                                    }),
                            )
                    }))
                    .into_any_element()
            })
    }
}
