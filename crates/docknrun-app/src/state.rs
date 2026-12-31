use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use docknrun_core::docker::JobCancelHandle;
use docknrun_core::models::{
    DockerHubTag, DockerfileVariant, EditMode, ImageMetadata, RunMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPage {
    Home,
    Catalog,
    DockerManager,
    Jobs,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Run,
    Overview,
    Readme,
    Dockerfile,
    Tags,
}

impl DetailTab {
    pub const ALL: [Self; 5] = [
        Self::Run,
        Self::Overview,
        Self::Readme,
        Self::Dockerfile,
        Self::Tags,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Run => 0,
            Self::Overview => 1,
            Self::Readme => 2,
            Self::Dockerfile => 3,
            Self::Tags => 4,
        }
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or(Self::Run)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Run => "Run",
            Self::Overview => "Overview & Notes",
            Self::Readme => "README",
            Self::Dockerfile => "Dockerfile",
            Self::Tags => "Tags & History",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogFilter {
    All,
    Cli,
    Gui,
    Usable,
}

impl CatalogFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Cli => "CLI",
            Self::Gui => "GUI",
            Self::Usable => "Usable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockerManagerTab {
    Images,
    Containers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Succeeded(i32),
    Failed(i32),
    Cancelled,
    Error(String),
}

impl JobStatus {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn label(&self) -> String {
        match self {
            Self::Running => "Running".to_string(),
            Self::Succeeded(_) => "Completed".to_string(),
            Self::Failed(code) => format!("Exit {code}"),
            Self::Cancelled => "Cancelled".to_string(),
            Self::Error(_) => "Error".to_string(),
        }
    }
}

/// Live or finished container execution tracked in the Multi-Run Job Console.
pub struct JobRecord {
    pub id: String,
    pub image_name: String,
    pub tag: String,
    pub mode: RunMode,
    pub container_name: String,
    pub inner_command: String,
    pub display_command: String,
    pub docker_args: Vec<String>,
    pub status: JobStatus,
    pub started_at: Instant,
    pub started_utc: DateTime<Utc>,
    pub finished_at: Option<Instant>,
    pub logs: Vec<String>,
    pub cancel_handle: Option<JobCancelHandle>,
}

impl JobRecord {
    pub fn elapsed(&self) -> Duration {
        let end = self.finished_at.unwrap_or_else(Instant::now);
        end.saturating_duration_since(self.started_at)
    }

    pub fn formatted_elapsed(&self) -> String {
        let secs = self.elapsed().as_secs_f64();
        if secs >= 60.0 {
            let mins = (secs / 60.0).floor() as u64;
            let rem = secs - (mins as f64 * 60.0);
            format!("{mins}m {rem:04.1}s")
        } else {
            format!("{secs:.1}s")
        }
    }
}

/// Per-image runner configuration and asynchronously loaded detail data.
#[derive(Debug, Clone)]
pub struct SelectedImageState {
    pub image_name: String,
    pub active_tab: DetailTab,
    pub run_mode: RunMode,
    pub edit_mode: EditMode,
    pub selected_tag: String,
    pub output_dir: PathBuf,
    pub input_folder: Option<PathBuf>,
    pub input_files: BTreeMap<String, PathBuf>,

    // Live Docker Hub tags
    pub tags_loading: bool,
    pub tags: Vec<DockerHubTag>,

    // README markdown
    pub readme_loading: bool,
    pub readme_content: Option<String>,

    // Dockerfile variants + active content
    pub dockerfiles_loading: bool,
    pub dockerfile_variants: Vec<DockerfileVariant>,
    pub selected_dockerfile_idx: usize,
    pub dockerfile_content: Option<String>,

    // Active download indicator
    pub downloading_label: Option<String>,
    pub note_saved_indicator: bool,
}

impl SelectedImageState {
    pub fn for_image(meta: &ImageMetadata, workspace_dir: &std::path::Path) -> Self {
        let run_mode = if meta.has_cli() {
            RunMode::Cli
        } else {
            RunMode::Gui
        };
        let fallback_tags = meta
            .fallback_tags()
            .into_iter()
            .map(|name| DockerHubTag {
                name,
                full_size: None,
                last_updated: None,
                tag_status: None,
            })
            .collect();

        Self {
            image_name: meta.name.clone(),
            active_tab: DetailTab::Run,
            run_mode,
            edit_mode: EditMode::Automatic,
            selected_tag: meta.preferred_tag(),
            output_dir: workspace_dir.join("output").join(&meta.name),
            input_folder: None,
            input_files: BTreeMap::new(),
            tags_loading: true,
            tags: fallback_tags,
            readme_loading: true,
            readme_content: None,
            dockerfiles_loading: true,
            dockerfile_variants: Vec::new(),
            selected_dockerfile_idx: 0,
            dockerfile_content: None,
            downloading_label: None,
            note_saved_indicator: false,
        }
    }
}

/// Helper to score and filter catalog images against search query + ontology + filter pill.
pub fn filter_catalog_images<'a>(
    images: &'a [ImageMetadata],
    query: &str,
    selected_category: Option<&str>,
    category_members: Option<&std::collections::BTreeSet<String>>,
    filter: CatalogFilter,
    image_categories_cache: &HashMap<String, Vec<String>>,
) -> Vec<&'a ImageMetadata> {
    let q = query.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();

    let mut matched: Vec<(i32, &'a ImageMetadata)> = images
        .iter()
        .filter(|img| match filter {
            CatalogFilter::All => true,
            CatalogFilter::Cli => img.has_cli(),
            CatalogFilter::Gui => img.has_gui(),
            CatalogFilter::Usable => img.status == docknrun_core::models::ImageStatus::Usable,
        })
        .filter(|img| {
            if selected_category.is_some() {
                category_members
                    .map(|set| set.contains(&img.name.to_ascii_lowercase()))
                    .unwrap_or(false)
            } else {
                true
            }
        })
        .filter_map(|img| {
            if tokens.is_empty() {
                return Some((0, img));
            }
            let name_l = img.name.to_ascii_lowercase();
            let desc_l = img.description.to_ascii_lowercase();
            let cats_joined = image_categories_cache
                .get(&name_l)
                .map(|v| v.join(" ").to_ascii_lowercase())
                .unwrap_or_default();

            let mut score = 0;
            for tok in &tokens {
                if name_l == *tok {
                    score += 100;
                } else if name_l.starts_with(tok) {
                    score += 60;
                } else if name_l.contains(tok) {
                    score += 40;
                } else if desc_l.contains(tok) {
                    score += 20;
                } else if cats_joined.contains(tok) {
                    score += 15;
                } else {
                    return None;
                }
            }
            Some((score, img))
        })
        .collect();

    if !tokens.is_empty() {
        matched.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.name.to_ascii_lowercase().cmp(&b.1.name.to_ascii_lowercase()))
        });
    }

    matched.into_iter().map(|(_, img)| img).collect()
}

pub fn build_local_pegi3s_set(
    local_images: &[docknrun_core::models::LocalImageInfo],
) -> HashSet<String> {
    local_images
        .iter()
        .filter_map(|img| img.repository.strip_prefix("pegi3s/"))
        .map(|s| s.to_ascii_lowercase())
        .collect()
}
