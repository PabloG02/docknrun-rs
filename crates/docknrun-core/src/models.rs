use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Overall usability status of a pegi3s Docker image as reported in `metadata.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ImageStatus {
    #[default]
    Usable,
    Unusable,
    #[serde(rename = "Not_recommended")]
    NotRecommended,
    #[serde(other)]
    Unknown,
}

impl ImageStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Usable => "Usable",
            Self::Unusable => "Unusable",
            Self::NotRecommended => "Not recommended",
            Self::Unknown => "Unknown",
        }
    }
}

/// Compatibility level for alternative container runtimes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompatStatus {
    Tested,
    Untested,
    NotWorking,
    Other(String),
}

impl CompatStatus {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tested" => Self::Tested,
            "untested" | "" => Self::Untested,
            "not_working" | "not working" | "no" | "false" => Self::NotWorking,
            other => Self::Other(other.to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Tested => "Tested",
            Self::Untested => "Untested",
            Self::NotWorking => "Not working",
            Self::Other(s) => s.as_str(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecommendedVersion {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BugFound {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoTest {
    #[serde(default)]
    pub docker_image: String,
    #[serde(default)]
    pub input_files: Vec<String>,
    #[serde(default)]
    pub output_dir: String,
    #[serde(default)]
    pub output_file: String,
    #[serde(default)]
    pub add_config: String,
    #[serde(default)]
    pub commands: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomSearches {
    #[serde(default)]
    pub pubmed: String,
    #[serde(default)]
    pub scholar: String,
    #[serde(default)]
    pub bioprotocol: String,
    #[serde(default)]
    pub bioprotocol_exchange: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Alternatives {
    #[serde(default)]
    pub dockerfiles: HashMap<String, String>,
}

/// Complete metadata record for a bioinformatics Docker image from `pegi3s/dockerfiles`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImageMetadata {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub project_active: bool,
    #[serde(default)]
    pub status: ImageStatus,
    #[serde(default)]
    pub recommended: Vec<RecommendedVersion>,
    #[serde(default)]
    pub latest: String,
    #[serde(default)]
    pub bug_found: Vec<BugFound>,
    #[serde(default)]
    pub not_working: Vec<String>,
    #[serde(default)]
    pub no_longer_tested: Vec<String>,
    #[serde(default)]
    pub manual_url: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub comments: Vec<String>,
    #[serde(default)]
    pub gui: bool,
    #[serde(default)]
    pub gui_command: Option<String>,
    #[serde(default)]
    pub podman: String,
    #[serde(default)]
    pub singularity: String,
    #[serde(default)]
    pub invocation_general: String,
    #[serde(default)]
    pub usual_invocation_specific: String,
    #[serde(default)]
    pub usual_invocation_specific_comments: Vec<String>,
    #[serde(default)]
    pub test_invocation_specific: String,
    #[serde(default)]
    pub test_data_url: String,
    #[serde(default)]
    pub test_results_url: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub input_data_type: Vec<String>,
    #[serde(default)]
    pub auto_tests: Vec<AutoTest>,
    #[serde(default)]
    pub custom_searches: Option<CustomSearches>,
    #[serde(default)]
    pub alternatives: Option<Alternatives>,
}

impl ImageMetadata {
    pub fn has_cli(&self) -> bool {
        !self.usual_invocation_specific.trim().is_empty()
            || !self.invocation_general.trim().is_empty()
    }

    pub fn has_gui(&self) -> bool {
        self.gui
    }

    pub fn requires_input_folder(&self) -> bool {
        self.usual_invocation_specific.contains("inputFolder")
    }

    pub fn has_test_data(&self) -> bool {
        let url = self.test_data_url.trim();
        !url.is_empty() && !url.ends_with("/empty")
    }

    pub fn has_test_results(&self) -> bool {
        let url = self.test_results_url.trim();
        !url.is_empty() && !url.ends_with("/empty")
    }

    pub fn has_test_invocation(&self) -> bool {
        !self.test_invocation_specific.trim().is_empty()
    }

    pub fn docker_hub_url(&self) -> String {
        format!("https://hub.docker.com/r/pegi3s/{}/", self.name)
    }

    pub fn bdip_url(&self) -> String {
        format!("https://bdip.i3s.up.pt/container/{}", self.name)
    }

    pub fn github_url(&self, owner: &str, repo: &str, branch: &str) -> String {
        format!("https://github.com/{owner}/{repo}/tree/{branch}/{}", self.name)
    }

    pub fn non_empty_manual_url(&self) -> Option<&str> {
        let s = self.manual_url.trim();
        (!s.is_empty()).then_some(s)
    }

    pub fn non_empty_source_url(&self) -> Option<&str> {
        self.source_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Returns a sensible default tag list derived from metadata before live
    /// Docker Hub tags are fetched.
    pub fn fallback_tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        for rec in &self.recommended {
            if !rec.version.is_empty() && !tags.contains(&rec.version) {
                tags.push(rec.version.clone());
            }
        }
        if !self.latest.is_empty() && !tags.contains(&self.latest) {
            tags.push(self.latest.clone());
        }
        for ver in &self.no_longer_tested {
            if !ver.is_empty() && !tags.contains(ver) {
                tags.push(ver.clone());
            }
        }
        if tags.is_empty() {
            tags.push("latest".to_string());
        }
        tags
    }

    pub fn preferred_tag(&self) -> String {
        if let Some(first) = self.recommended.first()
            && !first.version.trim().is_empty()
        {
            return first.version.clone();
        }
        if !self.latest.trim().is_empty() {
            return self.latest.clone();
        }
        "latest".to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockerHubTag {
    pub name: String,
    #[serde(default)]
    pub full_size: Option<u64>,
    #[serde(default)]
    pub last_updated: Option<String>,
    #[serde(default)]
    pub tag_status: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunMode {
    Cli,
    Gui,
}

impl RunMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Cli => "CLI",
            Self::Gui => "GUI",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EditMode {
    Automatic,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PastInvocation {
    pub id: String,
    pub image_name: String,
    pub tag: String,
    pub mode: RunMode,
    pub inner_command: String,
    pub full_command: String,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalImageInfo {
    pub id: String,
    pub short_id: String,
    pub repository: String,
    pub tag: String,
    pub full_ref: String,
    pub size_bytes: i64,
    pub created: i64,
    pub in_use: bool,
    pub is_pegi3s: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalContainerInfo {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub created: i64,
    pub is_running: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DockerDaemonInfo {
    pub connected: bool,
    pub server_version: String,
    pub os: String,
    pub architecture: String,
    pub containers_running: i64,
    pub containers_total: i64,
    pub images_count: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockerfileVariant {
    pub label: String,
    pub path: String,
    pub raw_url: String,
    pub blob_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    Light,
    #[default]
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default = "default_workspace_dir")]
    pub workspace_dir: PathBuf,
    #[serde(default = "default_repo_owner")]
    pub metadata_owner: String,
    #[serde(default = "default_repo_name")]
    pub metadata_repo: String,
    #[serde(default = "default_repo_branch")]
    pub metadata_branch: String,
}

fn default_workspace_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| u.home_dir().join("docknrun-workspace"))
        .unwrap_or_else(|| PathBuf::from("docknrun-workspace"))
}

fn default_repo_owner() -> String {
    "pegi3s".to_string()
}

fn default_repo_name() -> String {
    "dockerfiles".to_string()
}

fn default_repo_branch() -> String {
    "master".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            workspace_dir: default_workspace_dir(),
            metadata_owner: default_repo_owner(),
            metadata_repo: default_repo_name(),
            metadata_branch: default_repo_branch(),
        }
    }
}

impl AppSettings {
    pub fn metadata_raw_base(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/{}/{}/{}/metadata",
            self.metadata_owner.trim(),
            self.metadata_repo.trim(),
            self.metadata_branch.trim()
        )
    }

    pub fn repo_raw_base(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/{}/{}/{}",
            self.metadata_owner.trim(),
            self.metadata_repo.trim(),
            self.metadata_branch.trim()
        )
    }

    pub fn repo_api_base(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/{}",
            self.metadata_owner.trim(),
            self.metadata_repo.trim()
        )
    }
}

/// Formats a byte count in human-readable form (e.g., `1.42 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
