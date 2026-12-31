use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;

use crate::error::Result;
use crate::models::{AppSettings, DockerHubTag, DockerfileVariant, ImageMetadata};
use crate::ontology::Ontology;
use crate::storage::AppStorage;

const USER_AGENT: &str = "docknrun-rs/0.1 (https://github.com/PabloG02/docknrun-rs)";
const FALLBACK_TAGS_URL: &str =
    "http://evolution6.i3s.up.pt/static/pegi3s/dockerfiles/images-and-tags.txt";

/// Complete loaded BDIP catalog snapshot (metadata + ontology).
#[derive(Debug, Clone)]
pub struct CatalogSnapshot {
    pub images: Vec<ImageMetadata>,
    pub ontology: Ontology,
    pub from_cache: bool,
}

#[derive(Debug, Clone)]
pub struct CatalogClient {
    http: reqwest::Client,
}

impl Default for CatalogClient {
    fn default() -> Self {
        Self::new()
    }
}

impl CatalogClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .expect("failed to build reqwest client");
        Self { http }
    }

    /// Loads `metadata.json`, `dio.obo`, and `dio.diaf`.
    /// Falls back gracefully to the local disk cache if offline.
    pub async fn load_catalog(
        &self,
        settings: &AppSettings,
        storage: &AppStorage,
        force_refresh: bool,
    ) -> Result<CatalogSnapshot> {
        let base = settings.metadata_raw_base();
        let meta_url = format!("{base}/metadata.json");
        let obo_url = format!("{base}/dio.obo");
        let diaf_url = format!("{base}/dio.diaf");

        let fetch_result = async {
            let (meta_res, obo_res, diaf_res) = tokio::join!(
                self.fetch_text(&meta_url),
                self.fetch_text(&obo_url),
                self.fetch_text(&diaf_url),
            );
            Ok::<_, crate::error::DocknrunError>((meta_res?, obo_res?, diaf_res?))
        }
        .await;

        let (meta_raw, obo_raw, diaf_raw, from_cache) = match fetch_result {
            Ok((m, o, d)) => {
                let _ = storage.write_cache_file("metadata.json", &m);
                let _ = storage.write_cache_file("dio.obo", &o);
                let _ = storage.write_cache_file("dio.diaf", &d);
                (m, o, d, false)
            }
            Err(err) => {
                if force_refresh {
                    return Err(err);
                }
                if let (Some(m), Some(o), Some(d)) = (
                    storage.read_cache_file("metadata.json"),
                    storage.read_cache_file("dio.obo"),
                    storage.read_cache_file("dio.diaf"),
                ) {
                    tracing::warn!("using cached catalog after network error: {err}");
                    (m, o, d, true)
                } else {
                    return Err(err);
                }
            }
        };

        let mut images: Vec<ImageMetadata> = serde_json::from_str(&meta_raw)?;
        images.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });

        let ontology = Ontology::parse(&obo_raw, &diaf_raw);

        Ok(CatalogSnapshot {
            images,
            ontology,
            from_cache,
        })
    }

    /// Fetches live tags for a `pegi3s/<image_name>` repository from Docker Hub API v2,
    /// falling back to `images-and-tags.txt` if Docker Hub is unreachable or rate-limited.
    pub async fn fetch_tags(&self, image_name: &str) -> Result<Vec<DockerHubTag>> {
        let url = format!(
            "https://hub.docker.com/v2/namespaces/pegi3s/repositories/{image_name}/tags?page_size=100"
        );
        if let Ok(resp) = self.http.get(&url).send().await
            && resp.status().is_success()
            && let Ok(page) = resp.json::<DockerHubTagPage>().await
            && !page.results.is_empty()
        {
            return Ok(page.results);
        }

        // Fallback: legacy pegi3s images-and-tags.txt index
        if let Ok(text) = self.fetch_text(FALLBACK_TAGS_URL).await {
            let prefix = format!("pegi3s/{image_name}:");
            let mut tags = Vec::new();
            for line in text.lines() {
                let trimmed = line.trim();
                if let Some(tag) = trimmed.strip_prefix(&prefix) {
                    let tag = tag.trim();
                    if !tag.is_empty() {
                        tags.push(DockerHubTag {
                            name: tag.to_string(),
                            full_size: None,
                            last_updated: None,
                            tag_status: None,
                        });
                    }
                }
            }
            if !tags.is_empty() {
                return Ok(tags);
            }
        }

        Ok(Vec::new())
    }

    /// Fetches the container README.md from GitHub (`<name>/README.md` or `<name>/<latest>/README.md`).
    pub async fn fetch_readme(
        &self,
        settings: &AppSettings,
        meta: &ImageMetadata,
    ) -> Option<String> {
        let base = settings.repo_raw_base();
        let mut candidates = vec![format!("{base}/{}/README.md", meta.name)];
        if !meta.latest.trim().is_empty() {
            candidates.push(format!("{base}/{}/{}/README.md", meta.name, meta.latest.trim()));
        }
        for url in candidates {
            if let Ok(content) = self.fetch_text(&url).await
                && !content.trim().is_empty()
            {
                return Some(content);
            }
        }
        None
    }

    /// Discovers Dockerfile variants for a container from the GitHub repository directory.
    pub async fn fetch_dockerfile_variants(
        &self,
        settings: &AppSettings,
        meta: &ImageMetadata,
    ) -> Vec<DockerfileVariant> {
        let mut variants = Vec::new();
        let api_url = format!(
            "{}/contents/{}?ref={}",
            settings.repo_api_base(),
            meta.name,
            settings.metadata_branch
        );
        let raw_base = settings.repo_raw_base();
        let blob_base = format!(
            "https://github.com/{}/{}/blob/{}",
            settings.metadata_owner, settings.metadata_repo, settings.metadata_branch
        );

        if let Ok(resp) = self.http.get(&api_url).send().await
            && resp.status().is_success()
            && let Ok(entries) = resp.json::<Vec<GithubContentEntry>>().await
        {
            let mut has_root_dockerfile = false;
            let mut subdirs = Vec::new();
            for entry in entries {
                if entry.kind == "file" && entry.name.eq_ignore_ascii_case("Dockerfile") {
                    has_root_dockerfile = true;
                } else if entry.kind == "dir" {
                    subdirs.push(entry.name);
                }
            }
            if has_root_dockerfile {
                let path = format!("{}/Dockerfile", meta.name);
                variants.push(DockerfileVariant {
                    label: if meta.latest.is_empty() {
                        "default".to_string()
                    } else {
                        meta.latest.clone()
                    },
                    raw_url: format!("{raw_base}/{path}"),
                    blob_url: format!("{blob_base}/{path}"),
                    path,
                });
            }
            subdirs.sort();
            subdirs.reverse();
            for sub in subdirs.into_iter().take(12) {
                let path = format!("{}/{sub}/Dockerfile", meta.name);
                variants.push(DockerfileVariant {
                    label: sub,
                    raw_url: format!("{raw_base}/{path}"),
                    blob_url: format!("{blob_base}/{path}"),
                    path,
                });
            }
        }

        // Deterministic fallback if GitHub API is rate-limited
        if variants.is_empty() {
            let mut seen = HashSet::new();
            if !meta.latest.trim().is_empty() {
                let path = format!("{}/{}/Dockerfile", meta.name, meta.latest.trim());
                seen.insert(path.clone());
                variants.push(DockerfileVariant {
                    label: meta.latest.clone(),
                    raw_url: format!("{raw_base}/{path}"),
                    blob_url: format!("{blob_base}/{path}"),
                    path,
                });
            }
            let root_path = format!("{}/Dockerfile", meta.name);
            if seen.insert(root_path.clone()) {
                variants.push(DockerfileVariant {
                    label: "root".to_string(),
                    raw_url: format!("{raw_base}/{root_path}"),
                    blob_url: format!("{blob_base}/{root_path}"),
                    path: root_path,
                });
            }
        }

        variants
    }

    pub async fn fetch_text(&self, url: &str) -> Result<String> {
        let resp = self.http.get(url).send().await?.error_for_status()?;
        Ok(resp.text().await?)
    }
}

#[derive(Debug, Deserialize)]
struct DockerHubTagPage {
    #[serde(default)]
    results: Vec<DockerHubTag>,
}

#[derive(Debug, Deserialize)]
struct GithubContentEntry {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}
