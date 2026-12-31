use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Utc;
use docknrun_core::catalog::CatalogClient;
use docknrun_core::command::{RunSpec, build_docker_command, default_inner_command, export_script, test_inner_command};
use docknrun_core::docker::{DockerClient, JobEvent, ensure_docker_error_hint, probe_docker_daemon, spawn_docker_job};
use docknrun_core::downloads::download_and_extract;
use docknrun_core::models::{
    AppSettings, DockerDaemonInfo, EditMode, ImageMetadata, LocalContainerInfo, LocalImageInfo,
    PastInvocation, RunMode, ThemePreference, format_bytes,
};
use docknrun_core::ontology::{CategoryNode, Ontology};
use docknrun_core::storage::AppStorage;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, IndexPath, Selectable as _, Sizable as _, TitleBar,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, InputState, TextareaState},
    notification::Notification,
    select::{SearchableVec, SelectEvent, SelectState},
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};

use crate::state::{
    AppPage, CatalogFilter, DetailTab, DockerManagerTab, JobRecord, JobStatus, SelectedImageState,
    build_local_pegi3s_set,
};
use crate::theme::apply_bdip_theme;

/// Root GPUI view entity for docknrun-rs.
///
/// Owns all application state, background tasks, and input entities, delegating
/// each page's presentation to focused modules under `views::*`.
pub struct DocknrunApp {
    pub storage: AppStorage,
    pub catalog_client: CatalogClient,
    pub settings: AppSettings,

    // Navigation
    pub page: AppPage,
    pub show_job_drawer: bool,

    // Catalog data
    pub catalog_loading: bool,
    pub catalog_from_cache: bool,
    pub catalog_error: Option<String>,
    pub images: Vec<ImageMetadata>,
    pub ontology: Ontology,
    pub category_tree: Vec<CategoryNode>,
    pub expanded_categories: HashSet<String>,
    pub image_categories_cache: HashMap<String, Vec<String>>,

    // Catalog UI state
    pub search_input: Entity<InputState>,
    pub home_search_input: Entity<InputState>,
    pub search_query: String,
    pub selected_category: Option<String>,
    pub catalog_filter: CatalogFilter,
    pub selected_image: Option<SelectedImageState>,

    // Runner & notes retained controls (bound to the currently selected image)
    pub tag_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub command_editor: Entity<TextareaState>,
    pub notes_editor: Entity<TextareaState>,

    // Docker daemon & local resources
    pub docker_info: DockerDaemonInfo,
    pub docker_loading: bool,
    pub local_images: Vec<LocalImageInfo>,
    pub local_containers: Vec<LocalContainerInfo>,
    pub local_pegi3s_names: HashSet<String>,
    pub docker_tab: DockerManagerTab,
    pub docker_pegi3s_only: bool,
    pub docker_filter_input: Entity<InputState>,
    pub docker_filter_query: String,
    pub pull_input: Entity<InputState>,
    pub pull_in_progress: Option<String>,
    pub pull_progress_lines: Vec<String>,

    // Jobs & history
    pub jobs: Vec<JobRecord>,
    pub selected_job_id: Option<String>,
    pub history: Vec<PastInvocation>,
    pub ticker_active: bool,

    // Settings inputs
    pub settings_owner_input: Entity<InputState>,
    pub settings_repo_input: Entity<InputState>,
    pub settings_branch_input: Entity<InputState>,

    _subscriptions: Vec<Subscription>,
}

impl DocknrunApp {
    pub fn new(
        storage: AppStorage,
        settings: AppSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let history = storage.load_history();

        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search 200+ bioinformatics tools...")
                .clean_on_escape()
        });
        let home_search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Jump to any tool (e.g., clustalomega, blast, abyss, fastqc)...")
        });
        let tag_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![SharedString::from("latest")]),
                Some(IndexPath::default()),
                window,
                cx,
            )
            .searchable(true)
        });
        let command_editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(5)
                .placeholder("Container command arguments...")
        });
        let notes_editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .placeholder("Write personal notes, parameter choices, or reminders for this tool...")
        });
        let docker_filter_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter local images or containers...")
                .clean_on_escape()
        });
        let pull_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Pull image (e.g., pegi3s/clustalomega:1.2.4)")
        });
        let settings_owner_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.metadata_owner.clone())
        });
        let settings_repo_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.metadata_repo.clone())
        });
        let settings_branch_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.metadata_branch.clone())
        });

        let mut subscriptions = Vec::new();

        // Catalog search subscription
        subscriptions.push(cx.subscribe_in(
            &search_input,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search_query = state.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));

        // Home quick-search: pressing Enter navigates straight into Catalog with query applied
        subscriptions.push(cx.subscribe_in(
            &home_search_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let q = state.read(cx).value().to_string();
                    this.search_query = q.clone();
                    this.search_input.update(cx, |s, cx| {
                        s.set_value(q, window, cx);
                    });
                    this.selected_category = None;
                    this.page = AppPage::Catalog;
                    cx.notify();
                }
            },
        ));

        // Version tag selection subscription
        subscriptions.push(cx.subscribe_in(
            &tag_select,
            window,
            |this, _state, event: &SelectEvent<SearchableVec<SharedString>>, _window, cx| {
                if let SelectEvent::Confirm(Some(tag)) = event
                    && let Some(sel) = this.selected_image.as_mut()
                {
                    sel.selected_tag = tag.to_string();
                    cx.notify();
                }
            },
        ));

        // User notes auto-save subscription
        subscriptions.push(cx.subscribe_in(
            &notes_editor,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(sel) = this.selected_image.as_mut()
                {
                    let content = state.read(cx).value().to_string();
                    if this.storage.save_user_note(&sel.image_name, &content).is_ok() {
                        sel.note_saved_indicator = true;
                    }
                    cx.notify();
                }
            },
        ));

        // Docker filter input subscription
        subscriptions.push(cx.subscribe_in(
            &docker_filter_input,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.docker_filter_query = state.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));

        // Pull input Enter key subscription
        subscriptions.push(cx.subscribe_in(
            &pull_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let image_ref = state.read(cx).value().trim().to_string();
                    if !image_ref.is_empty() {
                        this.pull_docker_image(image_ref, window, cx);
                    }
                }
            },
        ));

        let mut app = Self {
            storage,
            catalog_client: CatalogClient::new(),
            settings,
            page: AppPage::Home,
            show_job_drawer: false,
            catalog_loading: true,
            catalog_from_cache: false,
            catalog_error: None,
            images: Vec::new(),
            ontology: Ontology::default(),
            category_tree: Vec::new(),
            expanded_categories: HashSet::new(),
            image_categories_cache: HashMap::new(),
            search_input,
            home_search_input,
            search_query: String::new(),
            selected_category: None,
            catalog_filter: CatalogFilter::All,
            selected_image: None,
            tag_select,
            command_editor,
            notes_editor,
            docker_info: DockerDaemonInfo::default(),
            docker_loading: true,
            local_images: Vec::new(),
            local_containers: Vec::new(),
            local_pegi3s_names: HashSet::new(),
            docker_tab: DockerManagerTab::Images,
            docker_pegi3s_only: false,
            docker_filter_input,
            docker_filter_query: String::new(),
            pull_input,
            pull_in_progress: None,
            pull_progress_lines: Vec::new(),
            jobs: Vec::new(),
            selected_job_id: None,
            history,
            ticker_active: false,
            settings_owner_input,
            settings_repo_input,
            settings_branch_input,
            _subscriptions: subscriptions,
        };

        app.load_catalog(false, window, cx);
        app.refresh_docker_state(cx);
        app
    }

    // -----------------------------------------------------------------------
    // Catalog & Image Detail Actions
    // -----------------------------------------------------------------------

    pub fn load_catalog(
        &mut self,
        force_refresh: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.catalog_loading = true;
        self.catalog_error = None;
        cx.notify();

        let client = self.catalog_client.clone();
        let settings = self.settings.clone();
        let storage = self.storage.clone();

        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let res = client.load_catalog(&settings, &storage, force_refresh).await;
            let _ = tx.send(res).await;
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.catalog_loading = false;
                    match result {
                        Ok(snapshot) => {
                            let avail: HashSet<String> = snapshot
                                .images
                                .iter()
                                .map(|i| i.name.to_ascii_lowercase())
                                .collect();
                            let tree = snapshot.ontology.build_category_tree(Some(&avail));
                            let mut cats_cache = HashMap::with_capacity(snapshot.images.len());
                            for img in &snapshot.images {
                                let key = img.name.to_ascii_lowercase();
                                cats_cache.insert(key, snapshot.ontology.categories_for_image(&img.name));
                            }
                            this.catalog_from_cache = snapshot.from_cache;
                            this.images = snapshot.images;
                            this.ontology = snapshot.ontology;
                            this.category_tree = tree;
                            this.image_categories_cache = cats_cache;
                            this.catalog_error = None;

                            // If no image is selected yet and we have images, preselect nothing until user opens Catalog or picks one.
                            if force_refresh {
                                window.push_notification(
                                    Notification::success(format!(
                                        "Loaded {} bioinformatics images",
                                        this.images.len()
                                    )),
                                    cx,
                                );
                            }
                        }
                        Err(err) => {
                            this.catalog_error = Some(err.to_string());
                            window.push_notification(
                                Notification::error(format!("Catalog load failed: {err}")),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn current_image_meta(&self) -> Option<&ImageMetadata> {
        let name = &self.selected_image.as_ref()?.image_name;
        self.images.iter().find(|i| i.name == *name)
    }

    pub fn select_image(
        &mut self,
        image_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(meta) = self.images.iter().find(|i| i.name == image_name).cloned() else {
            return;
        };

        let sel = SelectedImageState::for_image(&meta, &self.settings.workspace_dir);
        let initial_tag = sel.selected_tag.clone();
        let initial_tags: Vec<SharedString> = sel
            .tags
            .iter()
            .map(|t| SharedString::from(t.name.clone()))
            .collect();
        let initial_cmd = default_inner_command(&meta, sel.run_mode);
        let saved_note = self.storage.load_user_note(&meta.name);

        self.selected_image = Some(sel);

        // Sync tag SelectState
        let selected_idx = initial_tags
            .iter()
            .position(|t| t.as_ref() == initial_tag)
            .map(|row| IndexPath::new(row));
        self.tag_select.update(cx, |s, cx| {
            s.set_items(SearchableVec::new(initial_tags), window, cx);
            s.set_selected_index(selected_idx.or_else(|| Some(IndexPath::default())), window, cx);
        });

        // Sync command editor & notes editor
        self.command_editor.update(cx, |ed, cx| {
            ed.set_value(initial_cmd, window, cx);
        });
        self.notes_editor.update(cx, |ed, cx| {
            ed.set_value(saved_note, window, cx);
        });

        self.sync_auto_command(window, cx);
        cx.notify();

        // Fetch live Docker Hub tags, README, and Dockerfiles concurrently on Tokio.
        let target_name = meta.name.clone();
        let client = self.catalog_client.clone();
        let settings = self.settings.clone();

        // 1. Live tags
        {
            let client = client.clone();
            let name = target_name.clone();
            let (tx, rx) = smol::channel::bounded(1);
            docknrun_core::runtime().spawn(async move {
                let tags = client.fetch_tags(&name).await.unwrap_or_default();
                let _ = tx.send(tags).await;
            });
            let name_check = target_name.clone();
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(tags) = rx.recv().await {
                    let _ = this.update_in(cx, |this, window, cx| {
                        let Some(sel) = this.selected_image.as_mut() else {
                            return;
                        };
                        if sel.image_name != name_check {
                            return;
                        }
                        sel.tags_loading = false;
                        if !tags.is_empty() {
                            sel.tags = tags;
                            let items: Vec<SharedString> = sel
                                .tags
                                .iter()
                                .map(|t| SharedString::from(t.name.clone()))
                                .collect();
                            let preferred = sel.selected_tag.clone();
                            let idx = items
                                .iter()
                                .position(|t| t.as_ref() == preferred)
                                .unwrap_or(0);
                            if let Some(first) = items.get(idx) {
                                sel.selected_tag = first.to_string();
                            }
                            this.tag_select.update(cx, |s, cx| {
                                s.set_items(SearchableVec::new(items), window, cx);
                                s.set_selected_index(Some(IndexPath::new(idx)), window, cx);
                            });
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        }

        // 2. README
        {
            let client = client.clone();
            let settings = settings.clone();
            let meta_clone = meta.clone();
            let (tx, rx) = smol::channel::bounded(1);
            docknrun_core::runtime().spawn(async move {
                let readme = client.fetch_readme(&settings, &meta_clone).await;
                let _ = tx.send(readme).await;
            });
            let name_check = target_name.clone();
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(readme) = rx.recv().await {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(sel) = this.selected_image.as_mut()
                            && sel.image_name == name_check
                        {
                            sel.readme_loading = false;
                            sel.readme_content = readme;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }

        // 3. Dockerfile variants + initial content
        {
            let client = client.clone();
            let settings = settings.clone();
            let meta_clone = meta.clone();
            let (tx, rx) = smol::channel::bounded(1);
            docknrun_core::runtime().spawn(async move {
                let variants = client.fetch_dockerfile_variants(&settings, &meta_clone).await;
                let first_content = if let Some(first) = variants.first() {
                    client.fetch_text(&first.raw_url).await.ok()
                } else {
                    None
                };
                let _ = tx.send((variants, first_content)).await;
            });
            let name_check = target_name;
            cx.spawn_in(window, async move |this, cx| {
                if let Ok((variants, content)) = rx.recv().await {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(sel) = this.selected_image.as_mut()
                            && sel.image_name == name_check
                        {
                            sel.dockerfiles_loading = false;
                            sel.dockerfile_variants = variants;
                            sel.selected_dockerfile_idx = 0;
                            sel.dockerfile_content = content;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }

    pub fn select_dockerfile_variant(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sel) = self.selected_image.as_mut() else {
            return;
        };
        let Some(variant) = sel.dockerfile_variants.get(idx).cloned() else {
            return;
        };
        sel.selected_dockerfile_idx = idx;
        sel.dockerfiles_loading = true;
        let name_check = sel.image_name.clone();
        cx.notify();

        let client = self.catalog_client.clone();
        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let content = client.fetch_text(&variant.raw_url).await.ok();
            let _ = tx.send(content).await;
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(content) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(sel) = this.selected_image.as_mut()
                        && sel.image_name == name_check
                    {
                        sel.dockerfiles_loading = false;
                        sel.dockerfile_content = content;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Recomputes the automatic inner command from current file/folder selections.
    pub fn sync_auto_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(meta) = self.current_image_meta().cloned() else {
            return;
        };
        let Some(sel) = self.selected_image.as_ref() else {
            return;
        };
        if sel.edit_mode != EditMode::Automatic {
            return;
        }
        let spec = RunSpec {
            image_name: sel.image_name.clone(),
            tag: sel.selected_tag.clone(),
            mode: sel.run_mode,
            workspace_dir: self.settings.workspace_dir.clone(),
            output_dir: sel.output_dir.clone(),
            input_folder: sel.input_folder.clone(),
            input_files: sel.input_files.clone(),
            manual_inner_command: None,
        };
        if let Ok(built) = build_docker_command(&meta, &spec) {
            self.command_editor.update(cx, |ed, cx| {
                ed.set_value(built.inner_command, window, cx);
            });
        }
    }

    pub fn build_current_command(
        &self,
        cx: &Context<Self>,
    ) -> Option<docknrun_core::Result<docknrun_core::command::BuiltCommand>> {
        let meta = self.current_image_meta()?;
        let sel = self.selected_image.as_ref()?;
        let manual = if sel.edit_mode == EditMode::Manual {
            Some(self.command_editor.read(cx).value().to_string())
        } else {
            None
        };
        let spec = RunSpec {
            image_name: sel.image_name.clone(),
            tag: sel.selected_tag.clone(),
            mode: sel.run_mode,
            workspace_dir: self.settings.workspace_dir.clone(),
            output_dir: sel.output_dir.clone(),
            input_folder: sel.input_folder.clone(),
            input_files: sel.input_files.clone(),
            manual_inner_command: manual,
        };
        Some(build_docker_command(meta, &spec))
    }

    pub fn set_run_mode(&mut self, mode: RunMode, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sel) = self.selected_image.as_mut() {
            sel.run_mode = mode;
            sel.edit_mode = EditMode::Automatic;
        }
        self.sync_auto_command(window, cx);
        cx.notify();
    }

    pub fn set_edit_mode(&mut self, mode: EditMode, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sel) = self.selected_image.as_mut() {
            sel.edit_mode = mode;
        }
        if mode == EditMode::Automatic {
            self.sync_auto_command(window, cx);
        }
        cx.notify();
    }

    pub fn load_test_invocation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(meta) = self.current_image_meta().cloned() else {
            return;
        };
        let cmd = test_inner_command(&meta);
        if let Some(sel) = self.selected_image.as_mut() {
            sel.run_mode = RunMode::Cli;
            sel.edit_mode = EditMode::Manual;
        }
        self.command_editor.update(cx, |ed, cx| {
            ed.set_value(cmd, window, cx);
        });
        window.push_notification(
            Notification::info("Loaded test data invocation in Manual mode"),
            cx,
        );
        cx.notify();
    }

    pub fn load_past_invocation(
        &mut self,
        inv: PastInvocation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_image.as_ref().map(|s| s.image_name.as_str()) != Some(inv.image_name.as_str()) {
            self.select_image(&inv.image_name, window, cx);
        }
        if let Some(sel) = self.selected_image.as_mut() {
            sel.active_tab = DetailTab::Run;
            sel.run_mode = inv.mode;
            sel.edit_mode = EditMode::Manual;
            sel.selected_tag = inv.tag.clone();
        }
        self.command_editor.update(cx, |ed, cx| {
            ed.set_value(inv.inner_command, window, cx);
        });
        self.page = AppPage::Catalog;
        window.push_notification(
            Notification::info(format!("Loaded past invocation for {}:{}", inv.image_name, inv.tag)),
            cx,
        );
        cx.notify();
    }

    pub fn pick_input_file(
        &mut self,
        data_type: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.settings.workspace_dir.clone();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            starting_directory: Some(start),
            prompt: Some(SharedString::from(format!("Select {data_type} file"))),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(sel) = this.selected_image.as_mut() {
                        sel.input_files.insert(data_type, path);
                    }
                    this.sync_auto_command(window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn pick_input_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.settings.workspace_dir.clone();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            starting_directory: Some(start),
            prompt: Some(SharedString::from("Select input folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(sel) = this.selected_image.as_mut() {
                        sel.input_folder = Some(path);
                    }
                    this.sync_auto_command(window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn pick_output_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = self
            .selected_image
            .as_ref()
            .map(|s| s.output_dir.clone())
            .unwrap_or_else(|| self.settings.workspace_dir.clone());
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            starting_directory: Some(start),
            prompt: Some(SharedString::from("Select output directory")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(sel) = this.selected_image.as_mut() {
                        sel.output_dir = path;
                    }
                    this.sync_auto_command(window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn export_current_script(
        &mut self,
        powershell: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sel) = self.selected_image.as_ref() else {
            return;
        };
        let Some(built_res) = self.build_current_command(cx) else {
            return;
        };
        let built = match built_res {
            Ok(b) => b,
            Err(err) => {
                window.push_notification(Notification::error(err.to_string()), cx);
                return;
            }
        };

        let scripts_dir = self.settings.workspace_dir.join("scripts");
        let _ = std::fs::create_dir_all(&scripts_dir);
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let ext = if powershell { "ps1" } else { "sh" };
        let file_name = format!("{}_{}_{stamp}.{ext}", sel.image_name, sel.run_mode.label());
        let full_path = scripts_dir.join(&file_name);
        let content = export_script(&built, &sel.image_name, &sel.selected_tag, powershell);

        match std::fs::write(&full_path, content) {
            Ok(()) => {
                #[cfg(unix)]
                if !powershell {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&full_path, std::fs::Permissions::from_mode(0o755));
                }
                window.push_notification(
                    Notification::success(format!("Exported script to {}", full_path.display())),
                    cx,
                );
            }
            Err(err) => {
                window.push_notification(
                    Notification::error(format!("Failed to export script: {err}")),
                    cx,
                );
            }
        }
    }

    pub fn download_test_asset(
        &mut self,
        is_results: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(meta) = self.current_image_meta().cloned() else {
            return;
        };
        let (url, subdir, label) = if is_results {
            (meta.test_results_url.clone(), "test_results", "test results")
        } else {
            (meta.test_data_url.clone(), "test_data", "test data")
        };
        if url.trim().is_empty() || url.trim().ends_with("/empty") {
            window.push_notification(
                Notification::warning(format!("No {label} URL is registered for {}", meta.name)),
                cx,
            );
            return;
        }

        let dest = self.settings.workspace_dir.join(subdir).join(&meta.name);
        if let Some(sel) = self.selected_image.as_mut() {
            sel.downloading_label = Some(format!("Downloading {label}..."));
        }
        cx.notify();

        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let res = download_and_extract(&url, &dest).await;
            let _ = tx.send(res).await;
        });

        let image_name = meta.name.clone();
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(sel) = this.selected_image.as_mut()
                        && sel.image_name == image_name
                    {
                        sel.downloading_label = None;
                    }
                    match res {
                        Ok(out) => {
                            window.push_notification(
                                Notification::success(format!(
                                    "Downloaded {} ({} files) to {}",
                                    format_bytes(out.bytes_downloaded),
                                    out.extracted_files,
                                    out.destination.display()
                                )),
                                cx,
                            );
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(format!("Download failed: {err}")),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // -----------------------------------------------------------------------
    // Multi-Run Job Engine
    // -----------------------------------------------------------------------

    pub fn launch_current_container(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sel) = self.selected_image.as_ref().cloned() else {
            return;
        };
        let Some(built_res) = self.build_current_command(cx) else {
            return;
        };
        let built = match built_res {
            Ok(b) => b,
            Err(err) => {
                window.push_notification(Notification::error(err.to_string()), cx);
                return;
            }
        };

        // Ensure output & workspace dirs exist before Docker bind-mounts them
        let _ = self.storage.ensure_workspace_dirs(&self.settings.workspace_dir);
        let _ = std::fs::create_dir_all(&sel.output_dir);

        self.spawn_job_record(
            sel.image_name,
            sel.selected_tag,
            sel.run_mode,
            built.container_name,
            built.inner_command,
            built.display_command,
            built.docker_args,
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_job_record(
        &mut self,
        image_name: String,
        tag: String,
        mode: RunMode,
        container_name: String,
        inner_command: String,
        display_command: String,
        docker_args: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let job_id = uuid::Uuid::new_v4().to_string();
        let now_utc = Utc::now();

        let (events_rx, cancel_handle) =
            spawn_docker_job(container_name.clone(), docker_args.clone());

        let initial_logs = vec![
            format!("$ {display_command}"),
            String::new(),
        ];

        let job = JobRecord {
            id: job_id.clone(),
            image_name: image_name.clone(),
            tag: tag.clone(),
            mode,
            container_name,
            inner_command: inner_command.clone(),
            display_command: display_command.clone(),
            docker_args,
            status: JobStatus::Running,
            started_at: Instant::now(),
            started_utc: now_utc,
            finished_at: None,
            logs: initial_logs,
            cancel_handle: Some(cancel_handle),
        };

        self.jobs.insert(0, job);
        self.selected_job_id = Some(job_id.clone());
        self.show_job_drawer = true;

        // Record in persistent history
        if let Ok(updated_history) = self.storage.record_invocation(PastInvocation {
            id: job_id.clone(),
            image_name: image_name.clone(),
            tag: tag.clone(),
            mode,
            inner_command,
            full_command: display_command,
            timestamp: now_utc,
            exit_code: None,
        }) {
            self.history = updated_history;
        }

        window.push_notification(
            Notification::info(format!("Started pegi3s/{image_name}:{tag}")),
            cx,
        );

        self.ensure_elapsed_ticker(cx);
        cx.notify();

        let storage = self.storage.clone();
        let tracked_id = job_id.clone();

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events_rx.recv().await {
                let is_terminal = !matches!(event, JobEvent::Output(_));
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(job) = this.jobs.iter_mut().find(|j| j.id == tracked_id) {
                        match event {
                            JobEvent::Output(line) => {
                                job.logs.push(line);
                                if job.logs.len() > 8000 {
                                    job.logs.drain(0..1000);
                                }
                            }
                            JobEvent::Finished { exit_code } => {
                                job.finished_at = Some(Instant::now());
                                job.cancel_handle = None;
                                if exit_code == 0 {
                                    job.status = JobStatus::Succeeded(0);
                                    window.push_notification(
                                        Notification::success(format!(
                                            "{}:{} finished in {}",
                                            job.image_name,
                                            job.tag,
                                            job.formatted_elapsed()
                                        )),
                                        cx,
                                    );
                                } else {
                                    job.status = JobStatus::Failed(exit_code);
                                    window.push_notification(
                                        Notification::warning(format!(
                                            "{}:{} exited with status {exit_code}",
                                            job.image_name, job.tag
                                        )),
                                        cx,
                                    );
                                }
                                let _ = storage.update_invocation_exit_code(&tracked_id, exit_code);
                                this.history = storage.load_history();
                                this.refresh_docker_state(cx);
                            }
                            JobEvent::Cancelled => {
                                job.finished_at = Some(Instant::now());
                                job.cancel_handle = None;
                                job.status = JobStatus::Cancelled;
                                this.refresh_docker_state(cx);
                            }
                            JobEvent::Failed(msg) => {
                                job.finished_at = Some(Instant::now());
                                job.cancel_handle = None;
                                job.logs.push(format!("ERROR: {msg}"));
                                job.status = JobStatus::Error(msg.clone());
                                window.push_notification(Notification::error(msg), cx);
                            }
                        }
                    }
                    cx.notify();
                });
                if is_terminal {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn rerun_job(&mut self, job_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.iter().find(|j| j.id == job_id) else {
            return;
        };
        let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let new_container_name = format!("docknrun-{}-{short_id}", job.image_name);
        let mut new_args = job.docker_args.clone();
        if let Some(pos) = new_args.iter().position(|a| a == "--name")
            && pos + 1 < new_args.len()
        {
            new_args[pos + 1] = new_container_name.clone();
        }
        let image_name = job.image_name.clone();
        let tag = job.tag.clone();
        let mode = job.mode;
        let inner = job.inner_command.clone();
        let display = job.display_command.clone();

        self.spawn_job_record(
            image_name,
            tag,
            mode,
            new_container_name,
            inner,
            display,
            new_args,
            window,
            cx,
        );
    }

    pub fn stop_job(&mut self, job_id: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id)
            && let Some(handle) = job.cancel_handle.take()
        {
            handle.cancel();
            cx.notify();
        }
    }

    pub fn clear_finished_jobs(&mut self, cx: &mut Context<Self>) {
        self.jobs.retain(|j| j.status.is_running());
        if let Some(sel) = &self.selected_job_id
            && !self.jobs.iter().any(|j| j.id == *sel)
        {
            self.selected_job_id = self.jobs.first().map(|j| j.id.clone());
        }
        cx.notify();
    }

    pub fn running_jobs_count(&self) -> usize {
        self.jobs.iter().filter(|j| j.status.is_running()).count()
    }

    fn ensure_elapsed_ticker(&mut self, cx: &mut Context<Self>) {
        if self.ticker_active {
            return;
        }
        self.ticker_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                smol::Timer::after(Duration::from_millis(250)).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let any_running = this.running_jobs_count() > 0;
                        if any_running {
                            cx.notify();
                        } else {
                            this.ticker_active = false;
                        }
                        any_running
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    // -----------------------------------------------------------------------
    // Native Docker Manager Actions (bollard)
    // -----------------------------------------------------------------------

    pub fn refresh_docker_state(&mut self, cx: &mut Context<Self>) {
        self.docker_loading = true;
        cx.notify();

        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let info = probe_docker_daemon().await;
            let (images, containers) = if info.connected {
                match DockerClient::connect_local() {
                    Ok(client) => {
                        let imgs = client.list_images().await.unwrap_or_default();
                        let cnts = client.list_containers().await.unwrap_or_default();
                        (imgs, cnts)
                    }
                    Err(_) => (Vec::new(), Vec::new()),
                }
            } else {
                (Vec::new(), Vec::new())
            };
            let _ = tx.send((info, images, containers)).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok((info, images, containers)) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.docker_loading = false;
                    this.local_pegi3s_names = build_local_pegi3s_set(&images);
                    this.docker_info = info;
                    this.local_images = images;
                    this.local_containers = containers;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn pull_docker_image(
        &mut self,
        image_ref: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pull_in_progress.is_some() {
            window.push_notification(
                Notification::warning("Another image pull is already in progress"),
                cx,
            );
            return;
        }
        self.pull_in_progress = Some(image_ref.clone());
        self.pull_progress_lines = vec![format!("Pulling {image_ref}...")];
        cx.notify();

        let (progress_tx, progress_rx) = smol::channel::unbounded();
        let (done_tx, done_rx) = smol::channel::bounded(1);
        let target = image_ref.clone();

        docknrun_core::runtime().spawn(async move {
            let res = match DockerClient::connect_local() {
                Ok(client) => client.pull_image(&target, progress_tx).await,
                Err(e) => Err(e),
            };
            let _ = done_tx.send(res).await;
        });

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(line) = progress_rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.pull_progress_lines.push(line);
                    if this.pull_progress_lines.len() > 80 {
                        this.pull_progress_lines.drain(0..20);
                    }
                    cx.notify();
                });
            }
            if let Ok(res) = done_rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.pull_in_progress = None;
                    match res {
                        Ok(()) => {
                            window.push_notification(
                                Notification::success(format!("Pulled {image_ref}")),
                                cx,
                            );
                            this.refresh_docker_state(cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(ensure_docker_error_hint(&err)),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_local_image(
        &mut self,
        image_ref: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = smol::channel::bounded(1);
        let target = image_ref.clone();
        docknrun_core::runtime().spawn(async move {
            let res = match DockerClient::connect_local() {
                Ok(client) => client.remove_image(&target, true).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(res).await;
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    match res {
                        Ok(()) => {
                            window.push_notification(
                                Notification::success(format!("Removed image {image_ref}")),
                                cx,
                            );
                            this.refresh_docker_state(cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(ensure_docker_error_hint(&err)),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn prune_unused_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let res = match DockerClient::connect_local() {
                Ok(client) => client.prune_unused_images().await,
                Err(e) => Err(e),
            };
            let _ = tx.send(res).await;
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    match res {
                        Ok((deleted, bytes)) => {
                            window.push_notification(
                                Notification::success(format!(
                                    "Pruned {deleted} unused images, reclaimed {}",
                                    format_bytes(bytes)
                                )),
                                cx,
                            );
                            this.refresh_docker_state(cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(ensure_docker_error_hint(&err)),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn stop_local_container(
        &mut self,
        id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let res = match DockerClient::connect_local() {
                Ok(client) => client.stop_container(&id).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(res).await;
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    match res {
                        Ok(()) => {
                            window.push_notification(
                                Notification::success(format!("Stopped container {name}")),
                                cx,
                            );
                            this.refresh_docker_state(cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(ensure_docker_error_hint(&err)),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_local_container(
        &mut self,
        id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = smol::channel::bounded(1);
        docknrun_core::runtime().spawn(async move {
            let res = match DockerClient::connect_local() {
                Ok(client) => client.remove_container(&id, true).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(res).await;
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    match res {
                        Ok(()) => {
                            window.push_notification(
                                Notification::success(format!("Removed container {name}")),
                                cx,
                            );
                            this.refresh_docker_state(cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                Notification::error(ensure_docker_error_hint(&err)),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // -----------------------------------------------------------------------
    // Settings & Theme Actions
    // -----------------------------------------------------------------------

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.settings.theme {
            ThemePreference::Dark => ThemePreference::Light,
            ThemePreference::Light => ThemePreference::Dark,
        };
        self.set_theme(next, window, cx);
    }

    pub fn set_theme(
        &mut self,
        pref: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.theme = pref;
        let _ = self.storage.save_settings(&self.settings);
        apply_bdip_theme(pref, Some(window), cx);
        cx.notify();
    }

    pub fn pick_workspace_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.settings.workspace_dir.clone();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            starting_directory: Some(start),
            prompt: Some(SharedString::from("Select default workspace directory")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.settings.workspace_dir = path.clone();
                    let _ = this.storage.ensure_workspace_dirs(&path);
                    let _ = this.storage.save_settings(&this.settings);
                    window.push_notification(
                        Notification::success(format!("Workspace set to {}", path.display())),
                        cx,
                    );
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn save_metadata_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.settings_owner_input.read(cx).value().trim().to_string();
        let repo = self.settings_repo_input.read(cx).value().trim().to_string();
        let branch = self.settings_branch_input.read(cx).value().trim().to_string();
        if owner.is_empty() || repo.is_empty() || branch.is_empty() {
            window.push_notification(
                Notification::warning("Owner, repository, and branch cannot be empty"),
                cx,
            );
            return;
        }
        self.settings.metadata_owner = owner;
        self.settings.metadata_repo = repo;
        self.settings.metadata_branch = branch;
        let _ = self.storage.save_settings(&self.settings);
        self.load_catalog(true, window, cx);
    }

    pub fn copy_to_clipboard(
        &self,
        text: impl Into<String>,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        window.push_notification(Notification::info(format!("Copied {label}")), cx);
    }

    pub fn open_path_in_file_manager(&self, path: &PathBuf) {
        let _ = std::fs::create_dir_all(path);
        let _ = open::that(path);
    }

    // -----------------------------------------------------------------------
    // Shell Layout Rendering
    // -----------------------------------------------------------------------

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.running_jobs_count();
        let docker_ok = self.docker_info.connected;
        let is_dark = self.settings.theme == ThemePreference::Dark;

        TitleBar::new().child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .pr_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size_5()
                                .rounded(px(5.))
                                .bg(cx.theme().primary)
                                .text_color(cx.theme().primary_foreground)
                                .child(Icon::new(IconName::SquareTerminal).xsmall()),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child("docknrun"),
                        )
                        .child(
                            Tag::secondary()
                                .outline()
                                .small()
                                .child("pegi3s BDIP"),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .when(running > 0, |this| {
                            this.child(
                                Button::new("titlebar-running-jobs")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::SquareTerminal)
                                    .label(format!("{running} running"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_job_drawer = !this.show_job_drawer;
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(
                            Button::new("titlebar-docker-status")
                                .ghost()
                                .xsmall()
                                .icon(if docker_ok {
                                    IconName::CircleCheck
                                } else {
                                    IconName::CircleAlert
                                })
                                .label(if docker_ok {
                                    format!("Docker {}", self.docker_info.server_version)
                                } else {
                                    "Docker offline".to_string()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.page = AppPage::DockerManager;
                                    this.refresh_docker_state(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("titlebar-toggle-drawer")
                                .ghost()
                                .xsmall()
                                .icon(if self.show_job_drawer {
                                    IconName::PanelBottom
                                } else {
                                    IconName::PanelBottomOpen
                                })
                                .tooltip("Toggle job console drawer")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_job_drawer = !this.show_job_drawer;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("titlebar-theme-toggle")
                                .ghost()
                                .xsmall()
                                .icon(if is_dark { IconName::Sun } else { IconName::Moon })
                                .tooltip(if is_dark {
                                    "Switch to Light theme"
                                } else {
                                    "Switch to Dark theme"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_theme(window, cx);
                                })),
                        ),
                ),
        )
    }

    fn render_nav_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.running_jobs_count();
        let catalog_count = self.images.len();
        let local_count = self.local_images.len();

        let nav_item = |id: &'static str,
                        target: AppPage,
                        icon: IconName,
                        label: &'static str,
                        badge: Option<String>,
                        highlight_badge: bool,
                        cx: &mut Context<Self>| {
            let active = self.page == target;
            h_flex()
                .id(id)
                .w_full()
                .px_2p5()
                .py_2()
                .gap_2p5()
                .items_center()
                .justify_between()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .when(active, |this| {
                    this.bg(cx.theme().sidebar_accent)
                        .text_color(cx.theme().sidebar_accent_foreground)
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                })
                .when(!active, |this| {
                    this.text_color(cx.theme().muted_foreground)
                        .hover(|s| s.bg(cx.theme().sidebar_accent.opacity(0.6)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.page = target;
                    if target == AppPage::DockerManager {
                        this.refresh_docker_state(cx);
                    }
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2p5()
                        .items_center()
                        .child(
                            Icon::new(icon)
                                .small()
                                .text_color(if active {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                }),
                        )
                        .child(div().text_sm().child(label)),
                )
                .when_some(badge, |this, b| {
                    this.child(if highlight_badge {
                        Tag::primary().small().child(b)
                    } else {
                        Tag::secondary().small().child(b)
                    })
                })
        };

        v_flex()
            .w(px(214.))
            .flex_shrink_0()
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .p_2p5()
            .justify_between()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .px_2p5()
                            .py_1()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground)
                            .child("WORKSPACE"),
                    )
                    .child(nav_item(
                        "nav-home",
                        AppPage::Home,
                        IconName::LayoutDashboard,
                        "Home",
                        None,
                        false,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-catalog",
                        AppPage::Catalog,
                        IconName::Search,
                        "Catalog",
                        (catalog_count > 0).then(|| catalog_count.to_string()),
                        false,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-docker",
                        AppPage::DockerManager,
                        IconName::HardDrive,
                        "Docker Manager",
                        (local_count > 0).then(|| local_count.to_string()),
                        false,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-jobs",
                        AppPage::Jobs,
                        IconName::SquareTerminal,
                        "Jobs",
                        if running > 0 {
                            Some(running.to_string())
                        } else if !self.jobs.is_empty() {
                            Some(self.jobs.len().to_string())
                        } else {
                            None
                        },
                        running > 0,
                        cx,
                    ))
                    .child(
                        div()
                            .mt_3()
                            .px_2p5()
                            .py_1()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground)
                            .child("SYSTEM"),
                    )
                    .child(nav_item(
                        "nav-settings",
                        AppPage::Settings,
                        IconName::Settings,
                        "Settings",
                        None,
                        false,
                        cx,
                    )),
            )
            .child(
                v_flex()
                    .gap_1p5()
                    .pt_2()
                    .border_t_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        Button::new("rail-open-workspace")
                            .ghost()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label("Open Workspace")
                            .on_click(cx.listener(|this, _, _, _| {
                                this.open_path_in_file_manager(&this.settings.workspace_dir);
                            })),
                    )
                    .child(
                        Button::new("rail-open-bdip")
                            .ghost()
                            .small()
                            .icon(IconName::Globe)
                            .label("BDIP Portal")
                            .on_click(|_, _, _| {
                                crate::views::open_external_url("https://bdip.i3s.up.pt/");
                            }),
                    ),
            )
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let catalog_summary = if self.catalog_loading {
            "Syncing catalog...".to_string()
        } else if self.catalog_from_cache {
            format!("{} images (offline cache)", self.images.len())
        } else {
            format!("{} images synced", self.images.len())
        };

        h_flex()
            .h(px(28.))
            .w_full()
            .px_3()
            .items_center()
            .justify_between()
            .bg(cx.theme().status_bar)
            .border_t_1()
            .border_color(cx.theme().status_bar_border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .when(self.catalog_loading || self.docker_loading, |this| {
                        this.child(Spinner::new().xsmall())
                    })
                    .child(catalog_summary)
                    .child(format!("Workspace: {}", self.settings.workspace_dir.display())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("statusbar-refresh")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .label("Sync")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.load_catalog(true, window, cx);
                                this.refresh_docker_state(cx);
                            })),
                    ),
            )
    }
}

impl Render for DocknrunApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_drawer = self.show_job_drawer && self.page != AppPage::Jobs && !self.jobs.is_empty();

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_nav_rail(cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_hidden()
                                    .child(match self.page {
                                        AppPage::Home => self.render_home_page(window, cx).into_any_element(),
                                        AppPage::Catalog => self.render_catalog_page(window, cx).into_any_element(),
                                        AppPage::DockerManager => self.render_docker_manager_page(window, cx).into_any_element(),
                                        AppPage::Jobs => self.render_jobs_page(window, cx).into_any_element(),
                                        AppPage::Settings => self.render_settings_page(window, cx).into_any_element(),
                                    }),
                            )
                            .when(show_drawer, |this| {
                                this.child(self.render_job_drawer(window, cx))
                            }),
                    ),
            )
            .child(self.render_status_bar(cx))
    }
}
