use docknrun_core::models::{EditMode, ImageMetadata, RunMode, format_bytes};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Textarea,
    scroll::ScrollableElement as _,
    select::Select,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    text::TextView,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::{DetailTab, SelectedImageState};
use crate::views::app::DocknrunApp;
use crate::views::{compat_tag, open_external_url, status_tag, surface_card};

impl DocknrunApp {
    pub fn render_image_detail_pane(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(sel) = self.selected_image.clone() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p_8()
                .gap_3()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(IconName::SquareTerminal).large())
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child("Select a Bioinformatics Tool"),
                )
                .child(
                    div()
                        .max_w(px(420.))
                        .text_sm()
                        .text_center()
                        .child(
                            "Pick any image from the catalog to inspect documentation, Dockerfiles, live Docker Hub tags, and run containers with native file pickers.",
                        ),
                )
                .into_any_element();
        };

        let Some(meta) = self.current_image_meta().cloned() else {
            return div().into_any_element();
        };

        let categories = self
            .image_categories_cache
            .get(&meta.name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();

        let owner = self.settings.metadata_owner.clone();
        let repo = self.settings.metadata_repo.clone();
        let branch = self.settings.metadata_branch.clone();
        let github_url = meta.github_url(&owner, &repo, &branch);
        let bdip_url = meta.bdip_url();
        let manual_url = meta.non_empty_manual_url().map(str::to_string);
        let source_url = meta.non_empty_source_url().map(str::to_string);
        let pull_ref = format!("pegi3s/{}:{}", meta.name, sel.selected_tag);

        v_flex()
            .size_full()
            .overflow_hidden()
            // Top Header Banner
            .child(
                v_flex()
                    .px_5()
                    .pt_4()
                    .pb_3()
                    .gap_2p5()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_start()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                                    .child(meta.name.clone()),
                                            )
                                            .child(status_tag(&meta.status))
                                            .when(meta.has_cli(), |this| {
                                                this.child(Tag::secondary().outline().small().child("CLI"))
                                            })
                                            .when(meta.has_gui(), |this| {
                                                this.child(Tag::info().outline().small().child("GUI"))
                                            })
                                            .when(meta.project_active, |this| {
                                                this.child(Tag::primary().outline().small().child("Active"))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(meta.description.clone()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .flex_shrink_0()
                                    .child(
                                        Button::new("detail-pull")
                                            .outline()
                                            .small()
                                            .icon(IconName::ArrowDown)
                                            .label("Pull")
                                            .loading(self.pull_in_progress.as_deref() == Some(pull_ref.as_str()))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.pull_docker_image(pull_ref.clone(), window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("detail-bdip")
                                            .ghost()
                                            .small()
                                            .icon(IconName::Globe)
                                            .tooltip("Open on BDIP")
                                            .on_click(move |_, _, _| open_external_url(&bdip_url)),
                                    )
                                    .when_some(manual_url, |this, url| {
                                        this.child(
                                            Button::new("detail-docs")
                                                .ghost()
                                                .small()
                                                .icon(IconName::BookOpen)
                                                .tooltip("Open software documentation")
                                                .on_click(move |_, _, _| open_external_url(&url)),
                                        )
                                    })
                                    .child(
                                        Button::new("detail-github")
                                            .ghost()
                                            .small()
                                            .icon(IconName::Github)
                                            .tooltip("Open Dockerfile repo on GitHub")
                                            .on_click(move |_, _, _| open_external_url(&github_url)),
                                    )
                                    .when_some(source_url, |this, url| {
                                        this.child(
                                            Button::new("detail-source")
                                                .ghost()
                                                .small()
                                                .icon(IconName::ExternalLink)
                                                .tooltip("Open upstream source code")
                                                .on_click(move |_, _, _| open_external_url(&url)),
                                        )
                                    }),
                            ),
                    )
                    .when(!categories.is_empty(), |this| {
                        this.child(
                            h_flex()
                                .gap_1()
                                .flex_wrap()
                                .children(categories.into_iter().take(6).map(|cat| {
                                    Tag::secondary().small().child(cat)
                                })),
                        )
                    }),
            )
            // Tab Bar
            .child(
                div()
                    .px_5()
                    .pt_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        TabBar::new("image-detail-tabs")
                            .underline()
                            .selected_index(sel.active_tab.index())
                            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                if let Some(s) = this.selected_image.as_mut() {
                                    s.active_tab = DetailTab::from_index(*ix);
                                    cx.notify();
                                }
                            }))
                            .children(DetailTab::ALL.into_iter().map(|tab| {
                                Tab::new().label(tab.label())
                            })),
                    ),
            )
            // Tab Body
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(match sel.active_tab {
                        DetailTab::Run => self.render_run_tab(&meta, &sel, cx).into_any_element(),
                        DetailTab::Overview => self.render_overview_tab(&meta, &sel, cx).into_any_element(),
                        DetailTab::Readme => self.render_readme_tab(&meta, &sel, cx).into_any_element(),
                        DetailTab::Dockerfile => self.render_dockerfile_tab(&sel, cx).into_any_element(),
                        DetailTab::Tags => self.render_tags_history_tab(&meta, &sel, cx).into_any_element(),
                    }),
            )
            .into_any_element()
    }

    fn render_run_tab(
        &self,
        meta: &ImageMetadata,
        sel: &SelectedImageState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let built_preview = self.build_current_command(cx);
        let both_modes = meta.has_cli() && meta.has_gui();
        let is_auto = sel.edit_mode == EditMode::Automatic;
        let is_cli = sel.run_mode == RunMode::Cli;

        v_flex()
            .id("run-tab-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .p_5()
            .gap_4()
            // Top Controls Bar: Mode + Version + Edit Mode
            .child(
                surface_card(cx)
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .flex_wrap()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_3()
                                    .items_center()
                                    .when(both_modes, |this| {
                                        this.child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new("mode-cli")
                                                        .small()
                                                        .outline()
                                                        .selected(is_cli)
                                                        .label("CLI")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.set_run_mode(RunMode::Cli, window, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("mode-gui")
                                                        .small()
                                                        .outline()
                                                        .selected(!is_cli)
                                                        .label("GUI")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.set_run_mode(RunMode::Gui, window, cx);
                                                        })),
                                                ),
                                        )
                                    })
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child("Tag"),
                                            )
                                            .child(
                                                div()
                                                    .w(px(190.))
                                                    .child(Select::new(&self.tag_select).small()),
                                            )
                                            .when(sel.tags_loading, |this| {
                                                this.child(Spinner::new().xsmall())
                                            }),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .mr_1()
                                            .child("Editor:"),
                                    )
                                    .child(
                                        Button::new("edit-auto")
                                            .xsmall()
                                            .outline()
                                            .selected(is_auto)
                                            .label("Automatic")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_edit_mode(EditMode::Automatic, window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("edit-manual")
                                            .xsmall()
                                            .outline()
                                            .selected(!is_auto)
                                            .label("Manual")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_edit_mode(EditMode::Manual, window, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
            // Inputs & Output Configuration (CLI mode)
            .when(is_cli, |this| {
                this.child(
                    surface_card(cx)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .child("Inputs & Output"),
                                )
                                .when(!is_auto, |this| {
                                    this.child(
                                        Tag::warning()
                                            .outline()
                                            .small()
                                            .child("Manual mode active — edit command directly below"),
                                    )
                                }),
                        )
                        .when(meta.requires_input_folder(), |this| {
                            let display = sel
                                .input_folder
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "Not selected (uses /data/inputFolder)".to_string());
                            let is_external = sel
                                .input_folder
                                .as_ref()
                                .map(|p| !p.starts_with(&self.settings.workspace_dir))
                                .unwrap_or(false);

                            this.child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .w(px(120.))
                                            .text_xs()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .child("Input folder"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .px_2p5()
                                            .py_1p5()
                                            .rounded(cx.theme().radius)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().muted.opacity(0.4))
                                            .text_xs()
                                            .truncate()
                                            .child(display),
                                    )
                                    .when(is_external, |this| {
                                        this.child(Tag::info().outline().small().child("Auto-mount :ro"))
                                    })
                                    .child(
                                        Button::new("pick-input-folder")
                                            .outline()
                                            .small()
                                            .disabled(!is_auto)
                                            .icon(IconName::FolderOpen)
                                            .label("Browse")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.pick_input_folder(window, cx);
                                            })),
                                    ),
                            )
                        })
                        .children(meta.input_data_type.iter().enumerate().map(|(ix, dtype)| {
                            let dtype_clone = dtype.clone();
                            let chosen = sel.input_files.get(dtype);
                            let display = chosen
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| format!("Select a {dtype} file..."));
                            let is_external = chosen
                                .map(|p| !p.starts_with(&self.settings.workspace_dir))
                                .unwrap_or(false);

                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(120.))
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .truncate()
                                        .child(format!("{dtype} file")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(cx.theme().radius)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().muted.opacity(0.4))
                                        .text_xs()
                                        .truncate()
                                        .child(display),
                                )
                                .when(is_external, |this| {
                                    this.child(Tag::info().outline().small().child("Auto-mount :ro"))
                                })
                                .child(
                                    Button::new(("pick-in-file", ix))
                                        .outline()
                                        .small()
                                        .disabled(!is_auto)
                                        .icon(IconName::File)
                                        .label("Choose")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pick_input_file(dtype_clone.clone(), window, cx);
                                        })),
                                )
                        }))
                        .when(
                            !meta.requires_input_folder() && meta.input_data_type.is_empty(),
                            |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("This image does not require typed input files."),
                                )
                            },
                        )
                        // Output directory row
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .pt_1()
                                .child(
                                    div()
                                        .w(px(120.))
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child("Output folder"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(cx.theme().radius)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().muted.opacity(0.4))
                                        .text_xs()
                                        .truncate()
                                        .child(sel.output_dir.display().to_string()),
                                )
                                .child(
                                    Button::new("pick-output-dir")
                                        .outline()
                                        .small()
                                        .disabled(!is_auto)
                                        .icon(IconName::FolderOpen)
                                        .label("Browse")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.pick_output_folder(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("open-output-dir")
                                        .ghost()
                                        .small()
                                        .icon(IconName::ExternalLink)
                                        .tooltip("Open output folder")
                                        .on_click(cx.listener(|this, _, _, _| {
                                            if let Some(s) = this.selected_image.as_ref() {
                                                this.open_path_in_file_manager(&s.output_dir);
                                            }
                                        })),
                                ),
                        ),
                )
            })
            // Command Editor & Test Data Actions
            .child(
                surface_card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child("Container Command"),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .flex_wrap()
                                    .when(meta.has_test_data(), |this| {
                                        this.child(
                                            Button::new("btn-dl-test-data")
                                                .outline()
                                                .xsmall()
                                                .icon(IconName::ArrowDown)
                                                .label("Download Test Data")
                                                .disabled(sel.downloading_label.is_some())
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.download_test_asset(false, window, cx);
                                                })),
                                        )
                                    })
                                    .when(meta.has_test_results(), |this| {
                                        this.child(
                                            Button::new("btn-dl-test-results")
                                                .outline()
                                                .xsmall()
                                                .icon(IconName::ArrowDown)
                                                .label("Test Results")
                                                .disabled(sel.downloading_label.is_some())
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.download_test_asset(true, window, cx);
                                                })),
                                        )
                                    })
                                    .when(meta.has_test_invocation(), |this| {
                                        this.child(
                                            Button::new("btn-load-test")
                                                .outline()
                                                .xsmall()
                                                .label("Load Test Invocation")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.load_test_invocation(window, cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("btn-reset-cmd")
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::RotateCw)
                                            .label("Reset")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_edit_mode(EditMode::Automatic, window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .when_some(sel.downloading_label.clone(), |this, label| {
                        this.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .text_xs()
                                .text_color(cx.theme().primary)
                                .child(Spinner::new().xsmall())
                                .child(label),
                        )
                    })
                    .child(
                        Textarea::new(&self.command_editor)
                            .h(px(120.))
                            .readonly(is_auto),
                    )
                    .when(!meta.usual_invocation_specific_comments.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_1()
                                .p_2p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().muted.opacity(0.45))
                                .children(meta.usual_invocation_specific_comments.iter().map(|c| {
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("• {c}"))
                                })),
                        )
                    }),
            )
            // Full Docker Preview + Primary Run Bar
            .child(
                surface_card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().muted_foreground)
                                    .child("FULL DOCKER COMMAND PREVIEW"),
                            )
                            .when_some(
                                built_preview.as_ref().and_then(|r| r.as_ref().ok()),
                                |this, built| {
                                    let cmd = built.display_command.clone();
                                    this.child(
                                        Button::new("copy-full-cmd")
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Copy)
                                            .label("Copy")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.copy_to_clipboard(
                                                    cmd.clone(),
                                                    "Docker command",
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                },
                            ),
                    )
                    .child(match &built_preview {
                        Some(Ok(built)) => v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .w_full()
                                    .p_3()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().sidebar)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .text_xs()
                                    .child(built.display_command.clone()),
                            )
                            .when_some(built.platform_note.clone(), |this, note| {
                                this.child(
                                    h_flex()
                                        .gap_2()
                                        .p_2()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().info.opacity(0.10))
                                        .text_xs()
                                        .text_color(cx.theme().info)
                                        .child(Icon::new(IconName::Info).small())
                                        .child(note),
                                )
                            })
                            .into_any_element(),
                        Some(Err(err)) => div()
                            .text_xs()
                            .text_color(cx.theme().danger)
                            .child(format!("Command parse error: {err}"))
                            .into_any_element(),
                        None => div().into_any_element(),
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("export-sh")
                                            .outline()
                                            .small()
                                            .icon(IconName::FileText)
                                            .label("Export .sh")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.export_current_script(false, window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("export-ps1")
                                            .outline()
                                            .small()
                                            .icon(IconName::FileText)
                                            .label("Export .ps1")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.export_current_script(true, window, cx);
                                            })),
                                    ),
                            )
                            .child(
                                Button::new("run-container-btn")
                                    .primary()
                                    .icon(IconName::Play)
                                    .label("Run Container")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.launch_current_container(window, cx);
                                    })),
                            ),
                    ),
            )
    }

    fn render_overview_tab(
        &self,
        meta: &ImageMetadata,
        sel: &SelectedImageState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .id("overview-tab-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .p_5()
            .gap_4()
            // Developer Notes & Compatibility
            .child(
                surface_card(cx)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Developer Notes & Compatibility"),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(compat_tag("Podman", &meta.podman))
                            .child(compat_tag("Singularity", &meta.singularity))
                            .when(!meta.latest.is_empty(), |this| {
                                this.child(
                                    Tag::primary()
                                        .outline()
                                        .small()
                                        .child(format!("Latest: {}", meta.latest)),
                                )
                            }),
                    )
                    .when(!meta.recommended.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().muted_foreground)
                                        .child("RECOMMENDED VERSIONS"),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .flex_wrap()
                                        .children(meta.recommended.iter().map(|r| {
                                            let label = if r.date.trim().is_empty() {
                                                r.version.clone()
                                            } else {
                                                format!("{} (tested {})", r.version, r.date)
                                            };
                                            Tag::success().small().child(label)
                                        })),
                                ),
                        )
                    })
                    .when(!meta.comments.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().muted_foreground)
                                        .child("COMMENTS"),
                                )
                                .children(meta.comments.iter().map(|c| {
                                    div().text_sm().child(format!("• {c}"))
                                })),
                        )
                    })
                    .when(!meta.bug_found.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_1()
                                .p_3()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().warning.opacity(0.10))
                                .border_1()
                                .border_color(cx.theme().warning.opacity(0.35))
                                .child(
                                    h_flex()
                                        .gap_1p5()
                                        .items_center()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().warning)
                                        .child(Icon::new(IconName::TriangleAlert).small())
                                        .child("KNOWN BUGS"),
                                )
                                .children(meta.bug_found.iter().map(|b| {
                                    let line = if b.description.trim().is_empty() {
                                        format!("• {}", b.version)
                                    } else {
                                        format!("• {}: {}", b.version, b.description)
                                    };
                                    div().text_xs().child(line)
                                })),
                        )
                    })
                    .when(!meta.not_working.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(format!(
                                    "Not working versions: {}",
                                    meta.not_working.join(", ")
                                )),
                        )
                    })
                    .when(!meta.no_longer_tested.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "No longer tested: {}",
                                    meta.no_longer_tested.join(", ")
                                )),
                        )
                    }),
            )
            // User Notes (auto-saved)
            .child(
                surface_card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child("Personal Notes"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if sel.note_saved_indicator {
                                        cx.theme().success
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .child(if sel.note_saved_indicator {
                                        "Saved automatically"
                                    } else {
                                        "Auto-saved locally per tool"
                                    }),
                            ),
                    )
                    .child(Textarea::new(&self.notes_editor).h(px(170.))),
            )
    }

    fn render_readme_tab(
        &self,
        meta: &ImageMetadata,
        sel: &SelectedImageState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if sel.readme_loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Fetching README.md from GitHub..."),
                )
                .into_any_element();
        }

        match &sel.readme_content {
            Some(md) => v_flex()
                .id("readme-scroll")
                .size_full()
                .overflow_y_scrollbar()
                .p_5()
                .child(
                    TextView::markdown(
                        SharedString::from(format!("readme-md-{}", meta.name)),
                        md.clone(),
                    )
                    .selectable(true),
                )
                .into_any_element(),
            None => {
                let bdip_url = meta.bdip_url();
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_6()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(IconName::BookOpen).large())
                    .child(div().text_sm().child("No README.md found for this image."))
                    .child(
                        Button::new("readme-fallback-bdip")
                            .outline()
                            .small()
                            .icon(IconName::ExternalLink)
                            .label("View on BDIP Portal")
                            .on_click(move |_, _, _| open_external_url(&bdip_url)),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_dockerfile_tab(
        &self,
        sel: &SelectedImageState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_variant = sel.dockerfile_variants.get(sel.selected_dockerfile_idx).cloned();

        v_flex()
            .size_full()
            .p_5()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .flex_wrap()
                            .children(sel.dockerfile_variants.iter().enumerate().map(|(ix, v)| {
                                Button::new(("df-var", ix))
                                    .xsmall()
                                    .outline()
                                    .selected(ix == sel.selected_dockerfile_idx)
                                    .label(v.label.clone())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.select_dockerfile_variant(ix, window, cx);
                                    }))
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .when_some(sel.dockerfile_content.clone(), |this, content| {
                                this.child(
                                    Button::new("df-copy")
                                        .outline()
                                        .xsmall()
                                        .icon(IconName::Copy)
                                        .label("Copy")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.copy_to_clipboard(
                                                content.clone(),
                                                "Dockerfile",
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .when_some(active_variant, |this, v| {
                                this.child(
                                    Button::new("df-open-gh")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::ExternalLink)
                                        .label("GitHub")
                                        .on_click(move |_, _, _| open_external_url(&v.blob_url)),
                                )
                            }),
                    ),
            )
            .child(if sel.dockerfiles_loading {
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
                            .child("Loading Dockerfile..."),
                    )
                    .into_any_element()
            } else if let Some(content) = &sel.dockerfile_content {
                v_flex()
                    .id("dockerfile-code-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_4()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .child(
                        div()
                            .text_xs()
                            .child(content.clone()),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .text_color(cx.theme().muted_foreground)
                    .child("Dockerfile not found in repository.")
                    .into_any_element()
            })
    }

    fn render_tags_history_tab(
        &self,
        meta: &ImageMetadata,
        sel: &SelectedImageState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let image_history: Vec<_> = self
            .history
            .iter()
            .filter(|h| h.image_name == meta.name)
            .cloned()
            .collect();

        let recommended_versions: Vec<&str> = meta
            .recommended
            .iter()
            .map(|r| r.version.as_str())
            .collect();

        v_flex()
            .id("tags-history-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .p_5()
            .gap_4()
            // Live Docker Hub Tags
            .child(
                surface_card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(format!("Available Tags ({})", sel.tags.len())),
                            )
                            .when(sel.tags_loading, |this| this.child(Spinner::new().xsmall())),
                    )
                    .child(v_flex().gap_1p5().children(sel.tags.iter().enumerate().map(
                        |(ix, tag)| {
                            let is_rec = recommended_versions.contains(&tag.name.as_str());
                            let is_current = sel.selected_tag == tag.name;
                            let tag_name_use = tag.name.clone();
                            let pull_ref = format!("pegi3s/{}:{}", meta.name, tag.name);

                            h_flex()
                                .w_full()
                                .px_3()
                                .py_2()
                                .justify_between()
                                .items_center()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(if is_current {
                                    cx.theme().primary.opacity(0.6)
                                } else {
                                    cx.theme().border
                                })
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .child(tag.name.clone()),
                                        )
                                        .when(is_rec, |this| {
                                            this.child(Tag::success().small().child("Recommended"))
                                        })
                                        .when_some(tag.full_size, |this, sz| {
                                            this.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(format_bytes(sz)),
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .gap_1p5()
                                        .child(
                                            Button::new(("use-tag", ix))
                                                .outline()
                                                .xsmall()
                                                .selected(is_current)
                                                .label(if is_current { "Selected" } else { "Use" })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Some(s) = this.selected_image.as_mut() {
                                                        s.selected_tag = tag_name_use.clone();
                                                        s.active_tab = DetailTab::Run;
                                                    }
                                                    this.sync_auto_command(window, cx);
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new(("pull-tag", ix))
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::ArrowDown)
                                                .label("Pull")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.pull_docker_image(pull_ref.clone(), window, cx);
                                                })),
                                        ),
                                )
                        },
                    ))),
            )
            // Past Invocations for this image
            .child(
                surface_card(cx)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(format!("Past Invocations ({})", image_history.len())),
                    )
                    .when(image_history.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("No past runs recorded for this image yet."),
                        )
                    })
                    .children(image_history.into_iter().enumerate().map(|(ix, inv)| {
                        let inv_load = inv.clone();
                        h_flex()
                            .w_full()
                            .p_2p5()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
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
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .child(format!(
                                                        "{} · {} · {}",
                                                        inv.tag,
                                                        inv.mode.label(),
                                                        inv.timestamp.format("%Y-%m-%d %H:%M")
                                                    )),
                                            )
                                            .when_some(inv.exit_code, |this, code| {
                                                this.child(if code == 0 {
                                                    Tag::success().small().child("OK")
                                                } else {
                                                    Tag::danger().small().child(format!("Exit {code}"))
                                                })
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(inv.inner_command.clone()),
                                    ),
                            )
                            .child(
                                Button::new(("load-hist", ix))
                                    .outline()
                                    .xsmall()
                                    .label("Load")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.load_past_invocation(inv_load.clone(), window, cx);
                                    })),
                            )
                    })),
            )
    }
}
