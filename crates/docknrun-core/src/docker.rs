use std::collections::HashSet;
use std::process::Stdio;
use std::sync::Arc;

use bollard::Docker;
use bollard::query_parameters::{
    CreateImageOptionsBuilder, ListContainersOptionsBuilder, ListImagesOptionsBuilder,
    PruneImagesOptionsBuilder, RemoveContainerOptionsBuilder, RemoveImageOptionsBuilder,
    StopContainerOptionsBuilder,
};
use futures_util::StreamExt;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::error::{DocknrunError, Result};
use crate::models::{DockerDaemonInfo, LocalContainerInfo, LocalImageInfo};

/// Native Docker Engine API client built on `bollard`.
#[derive(Clone)]
pub struct DockerClient {
    docker: Docker,
}

impl DockerClient {
    pub fn connect_local() -> Result<Self> {
        let docker = Docker::connect_with_local_defaults()?;
        Ok(Self { docker })
    }

    /// Probes the local Docker daemon and returns rich status info.
    pub async fn daemon_info(&self) -> DockerDaemonInfo {
        match self.docker.info().await {
            Ok(info) => DockerDaemonInfo {
                connected: true,
                server_version: info.server_version.unwrap_or_else(|| "unknown".to_string()),
                os: info.operating_system.unwrap_or_default(),
                architecture: info.architecture.unwrap_or_default(),
                containers_running: info.containers_running.unwrap_or(0),
                containers_total: info.containers.unwrap_or(0),
                images_count: info.images.unwrap_or(0),
                error: None,
            },
            Err(err) => DockerDaemonInfo {
                connected: false,
                error: Some(err.to_string()),
                ..Default::default()
            },
        }
    }

    /// Lists all local Docker images, cross-referenced against existing containers
    /// to accurately report whether each image is currently in use.
    pub async fn list_images(&self) -> Result<Vec<LocalImageInfo>> {
        let containers = self
            .docker
            .list_containers(Some(ListContainersOptionsBuilder::new().all(true).build()))
            .await
            .unwrap_or_default();

        let used_image_ids: HashSet<String> = containers
            .iter()
            .filter_map(|c| c.image_id.clone())
            .collect();
        let used_image_names: HashSet<String> = containers
            .iter()
            .filter_map(|c| c.image.clone())
            .collect();

        let summaries = self
            .docker
            .list_images(Some(ListImagesOptionsBuilder::new().all(false).build()))
            .await?;

        let mut images = Vec::new();
        for img in summaries {
            let full_id = img.id.clone();
            let short_id = full_id
                .strip_prefix("sha256:")
                .unwrap_or(&full_id)
                .chars()
                .take(12)
                .collect::<String>();

            let tags = if img.repo_tags.is_empty() {
                vec!["<none>:<none>".to_string()]
            } else {
                img.repo_tags.clone()
            };

            for full_ref in tags {
                let (repo, tag) = match full_ref.rsplit_once(':') {
                    Some((r, t)) => (r.to_string(), t.to_string()),
                    None => (full_ref.clone(), "<none>".to_string()),
                };
                let in_use = used_image_ids.contains(&full_id)
                    || used_image_names.contains(&full_ref)
                    || used_image_names.contains(&short_id);
                let is_pegi3s = repo.starts_with("pegi3s/");

                images.push(LocalImageInfo {
                    id: full_id.clone(),
                    short_id: short_id.clone(),
                    repository: repo,
                    tag,
                    full_ref,
                    size_bytes: img.size,
                    created: img.created,
                    in_use,
                    is_pegi3s,
                });
            }
        }

        // Put pegi3s images first, then sort alphabetically by repository/tag.
        images.sort_by(|a, b| {
            b.is_pegi3s
                .cmp(&a.is_pegi3s)
                .then_with(|| a.repository.cmp(&b.repository))
                .then_with(|| a.tag.cmp(&b.tag))
        });

        Ok(images)
    }

    /// Lists all local Docker containers (running and stopped).
    pub async fn list_containers(&self) -> Result<Vec<LocalContainerInfo>> {
        let containers = self
            .docker
            .list_containers(Some(ListContainersOptionsBuilder::new().all(true).build()))
            .await?;

        let mut list: Vec<LocalContainerInfo> = containers
            .into_iter()
            .map(|c| {
                let id = c.id.unwrap_or_default();
                let short_id: String = id.chars().take(12).collect();
                let name = c
                    .names
                    .and_then(|mut n| if n.is_empty() { None } else { Some(n.remove(0)) })
                    .unwrap_or_else(|| short_id.clone())
                    .trim_start_matches('/')
                    .to_string();
                let state = c
                    .state
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                let is_running = state.eq_ignore_ascii_case("running");

                LocalContainerInfo {
                    id,
                    short_id,
                    name,
                    image: c.image.unwrap_or_default(),
                    state,
                    status: c.status.unwrap_or_default(),
                    created: c.created.unwrap_or(0),
                    is_running,
                }
            })
            .collect();

        list.sort_by(|a, b| {
            b.is_running
                .cmp(&a.is_running)
                .then_with(|| b.created.cmp(&a.created))
        });

        Ok(list)
    }

    /// Pulls a Docker image (e.g., `pegi3s/clustalomega:1.2.4`) while streaming
    /// human-readable progress lines to `progress_tx`.
    pub async fn pull_image(
        &self,
        image_ref: &str,
        progress_tx: smol::channel::Sender<String>,
    ) -> Result<()> {
        let (from_image, tag) = match image_ref.rsplit_once(':') {
            Some((repo, tag)) if !tag.contains('/') => (repo.to_string(), tag.to_string()),
            _ => (image_ref.to_string(), "latest".to_string()),
        };

        let opts = CreateImageOptionsBuilder::new()
            .from_image(&from_image)
            .tag(&tag)
            .build();

        let mut stream = self.docker.create_image(Some(opts), None, None);
        while let Some(item) = stream.next().await {
            let info = item?;
            let status = info.status.unwrap_or_default();
            let id = info.id.unwrap_or_default();
            let progress = info
                .progress_detail
                .and_then(|d| match (d.current, d.total) {
                    (Some(cur), Some(tot)) if tot > 0 => {
                        let pct = ((cur as f64 / tot as f64) * 100.0).clamp(0.0, 100.0);
                        Some(format!("{pct:.0}%"))
                    }
                    _ => None,
                })
                .unwrap_or_default();
            let line = match (id.is_empty(), progress.is_empty()) {
                (false, false) => format!("{id}: {status} {progress}"),
                (false, true) => format!("{id}: {status}"),
                (true, false) => format!("{status} {progress}"),
                (true, true) => status,
            };
            if !line.trim().is_empty() {
                let _ = progress_tx.send(line).await;
            }
        }
        Ok(())
    }

    pub async fn remove_image(&self, image_ref: &str, force: bool) -> Result<()> {
        let opts = RemoveImageOptionsBuilder::new().force(force).build();
        self.docker.remove_image(image_ref, Some(opts), None).await?;
        Ok(())
    }

    /// Prunes unused Docker images and returns `(deleted_count, reclaimed_bytes)`.
    pub async fn prune_unused_images(&self) -> Result<(usize, u64)> {
        let mut filters = std::collections::HashMap::new();
        filters.insert("dangling".to_string(), vec!["false".to_string()]);
        let opts = PruneImagesOptionsBuilder::new().filters(&filters).build();
        let res = self.docker.prune_images(Some(opts)).await?;
        let deleted = res.images_deleted.map(|v| v.len()).unwrap_or(0);
        let reclaimed = res.space_reclaimed.unwrap_or(0).max(0) as u64;
        Ok((deleted, reclaimed))
    }

    pub async fn stop_container(&self, id: &str) -> Result<()> {
        let opts = StopContainerOptionsBuilder::new().t(5).build();
        self.docker.stop_container(id, Some(opts)).await?;
        Ok(())
    }

    pub async fn remove_container(&self, id: &str, force: bool) -> Result<()> {
        let opts = RemoveContainerOptionsBuilder::new().force(force).build();
        self.docker.remove_container(id, Some(opts)).await?;
        Ok(())
    }
}

/// Live events emitted by a running container job.
#[derive(Debug, Clone)]
pub enum JobEvent {
    Output(String),
    Finished { exit_code: i32 },
    Cancelled,
    Failed(String),
}

/// Handle to cancel a running container job cleanly.
#[derive(Clone)]
pub struct JobCancelHandle {
    cancel_tx: Arc<std::sync::Mutex<Option<oneshot::Sender<()>>>>,
    container_name: String,
}

impl JobCancelHandle {
    pub fn cancel(&self) {
        if let Ok(mut guard) = self.cancel_tx.lock()
            && let Some(tx) = guard.take()
        {
            let _ = tx.send(());
        }
        let name = self.container_name.clone();
        crate::runtime().spawn(async move {
            if let Ok(client) = DockerClient::connect_local() {
                let _ = client.stop_container(&name).await;
                let _ = client.remove_container(&name, true).await;
            }
        });
    }
}

/// Spawns `docker <docker_args>` on the shared Tokio runtime, streaming both
/// stdout and stderr line-by-line to `events_rx` and returning a cancel handle.
pub fn spawn_docker_job(
    container_name: String,
    docker_args: Vec<String>,
) -> (smol::channel::Receiver<JobEvent>, JobCancelHandle) {
    let (event_tx, event_rx) = smol::channel::unbounded();
    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

    let cancel_handle = JobCancelHandle {
        cancel_tx: Arc::new(std::sync::Mutex::new(Some(cancel_tx))),
        container_name: container_name.clone(),
    };

    crate::runtime().spawn(async move {
        let mut cmd = Command::new("docker");
        cmd.args(&docker_args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(target_os = "windows")]
        {
            // Prevent a blank console window flashing on Windows.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let msg = if err.kind() == std::io::ErrorKind::NotFound {
                    "Docker CLI (`docker`) was not found in PATH. Please install Docker Desktop or Docker Engine."
                        .to_string()
                } else {
                    format!("Failed to launch docker: {err}")
                };
                let _ = event_tx.send(JobEvent::Failed(msg)).await;
                return;
            }
        };

        let stdout_task = child.stdout.take().map(|stdout| {
            let tx = event_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = tx.send(JobEvent::Output(line)).await;
                }
            })
        });

        let stderr_task = child.stderr.take().map(|stderr| {
            let tx = event_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = tx.send(JobEvent::Output(line)).await;
                }
            })
        });

        tokio::select! {
            status = child.wait() => {
                if let Some(t) = stdout_task { let _ = t.await; }
                if let Some(t) = stderr_task { let _ = t.await; }
                match status {
                    Ok(exit) => {
                        let code = exit.code().unwrap_or(-1);
                        let _ = event_tx.send(JobEvent::Finished { exit_code: code }).await;
                    }
                    Err(err) => {
                        let _ = event_tx.send(JobEvent::Failed(err.to_string())).await;
                    }
                }
            }
            _ = &mut cancel_rx => {
                let _ = child.kill().await;
                if let Ok(client) = DockerClient::connect_local() {
                    let _ = client.stop_container(&container_name).await;
                    let _ = client.remove_container(&container_name, true).await;
                }
                let _ = event_tx.send(JobEvent::Output("─── Job cancelled by user ───".to_string())).await;
                let _ = event_tx.send(JobEvent::Cancelled).await;
            }
        }
    });

    (event_rx, cancel_handle)
}

/// Helper to probe Docker availability without propagating connection errors.
pub async fn probe_docker_daemon() -> DockerDaemonInfo {
    match DockerClient::connect_local() {
        Ok(client) => client.daemon_info().await,
        Err(err) => DockerDaemonInfo {
            connected: false,
            error: Some(err.to_string()),
            ..Default::default()
        },
    }
}

pub fn ensure_docker_error_hint(err: &DocknrunError) -> String {
    let raw = err.to_string();
    if raw.contains("No such file or directory") || raw.contains("cannot find the file") {
        "Cannot connect to Docker daemon. Make sure Docker Desktop / Docker Engine is running."
            .to_string()
    } else {
        raw
    }
}
