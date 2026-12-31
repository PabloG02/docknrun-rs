use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{DocknrunError, Result};
use crate::models::{ImageMetadata, RunMode};

const DEFAULT_HOST_PLACEHOLDER: &str = "/your/data/dir";
const CONTAINER_DATA_ROOT: &str = "/data";

/// Inputs chosen by the user in the Run configurator for a specific image.
#[derive(Debug, Clone)]
pub struct RunSpec {
    pub image_name: String,
    pub tag: String,
    pub mode: RunMode,
    pub workspace_dir: PathBuf,
    pub output_dir: PathBuf,
    pub input_folder: Option<PathBuf>,
    /// Map from `input_data_type` key (e.g. `"fastq1"`, `"fasta"`) to chosen host file path.
    pub input_files: BTreeMap<String, PathBuf>,
    /// When `Some`, overrides the automatically generated container-side command arguments.
    pub manual_inner_command: Option<String>,
}

/// Fully assembled Docker invocation ready for both direct execution and shell export.
#[derive(Debug, Clone)]
pub struct BuiltCommand {
    /// Unique Docker container name passed to `--name` so cancellation cleanly stops the container.
    pub container_name: String,
    /// Arguments passed directly to the `docker` binary (without the leading `"docker"`).
    pub docker_args: Vec<String>,
    /// Container-side command string (displayed in the command box).
    pub inner_command: String,
    /// Pretty, copyable shell command (includes `docker ...`).
    pub display_command: String,
    /// Optional platform note (e.g., X11 server hint for GUI containers on Windows/macOS).
    pub platform_note: Option<String>,
}

/// Computes the default inner command for an image (before substituting custom paths).
pub fn default_inner_command(meta: &ImageMetadata, mode: RunMode) -> String {
    match mode {
        RunMode::Gui => meta
            .gui_command
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        RunMode::Cli => {
            let specific = meta.usual_invocation_specific.trim();
            if specific.is_empty() {
                if !meta.usual_invocation_specific_comments.is_empty() {
                    meta.usual_invocation_specific_comments
                        .iter()
                        .map(|c| format!("# {c}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    String::new()
                }
            } else {
                specific.to_string()
            }
        }
    }
}

/// Computes the inner command adapted for test data (matching `test_invocation_specific`).
pub fn test_inner_command(meta: &ImageMetadata) -> String {
    let raw = meta.test_invocation_specific.trim();
    if raw.is_empty() {
        return default_inner_command(meta, RunMode::Cli);
    }
    raw.replace(
        "/data/test/data",
        &format!("/data/test_data/{}", meta.name),
    )
    .replace(
        "/data/test/results",
        &format!("/data/test_results/{}", meta.name),
    )
}

/// Builds the complete Docker command from image metadata and user selections.
///
/// Key improvements over legacy docknrun:
/// - Works completely standalone without Docker-in-Docker or `/data/config`.
/// - If the user picks an input file or folder outside `workspace_dir`, an
///   additional `-v <host_parent>:/docknrun_ext/<n>:ro` bind mount is injected
///   automatically so files anywhere on disk just work.
/// - Attaches `--name docknrun-<short_id>` so Stop/Cancel kills the real container.
pub fn build_docker_command(meta: &ImageMetadata, spec: &RunSpec) -> Result<BuiltCommand> {
    let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let container_name = format!(
        "docknrun-{}-{}",
        sanitize_container_slug(&spec.image_name),
        short_id
    );

    let mut extra_mounts: Vec<(PathBuf, String, bool)> = Vec::new();

    // 1. Build the container-side inner command (either manual override or automatic substitution).
    let inner_command = if let Some(manual) = &spec.manual_inner_command {
        manual.trim().to_string()
    } else if spec.mode == RunMode::Gui {
        default_inner_command(meta, RunMode::Gui)
    } else {
        let mut cmd = default_inner_command(meta, RunMode::Cli);

        if let Some(in_folder) = &spec.input_folder {
            let container_path = map_host_dir_to_container(
                in_folder,
                &spec.workspace_dir,
                &mut extra_mounts,
                "in_dir",
                true,
            );
            cmd = cmd.replace("/data/inputFolder", &container_path);
        }

        for (idx, (data_type, host_file)) in spec.input_files.iter().enumerate() {
            let container_path = map_host_file_to_container(
                host_file,
                &spec.workspace_dir,
                &mut extra_mounts,
                idx,
            );
            let placeholder = format!("/data/{data_type}File");
            cmd = cmd.replace(&placeholder, &container_path);
        }

        let output_container_path = map_host_dir_to_container(
            &spec.output_dir,
            &spec.workspace_dir,
            &mut extra_mounts,
            "out",
            false,
        );
        cmd = cmd.replace("/data/output", &output_container_path);
        cmd
    };

    // 2. Build docker run prefix arguments.
    let mut docker_args: Vec<String> = Vec::new();
    let mut platform_note: Option<String> = None;

    let image_ref = format!("pegi3s/{}:{}", spec.image_name, spec.tag);

    match spec.mode {
        RunMode::Cli => {
            let parsed_general = parse_general_invocation(
                &meta.invocation_general,
                &spec.workspace_dir,
                &spec.image_name,
            );
            docker_args.push("run".to_string());
            docker_args.push("--name".to_string());
            docker_args.push(container_name.clone());

            // Strip any interactive TTY `-ti`/`-it`/`-t`/`-i` flags because we
            // capture piped stdout/stderr cleanly in the GUI log console.
            let mut has_rm = false;
            let mut has_data_mount = false;
            for arg in parsed_general {
                if arg == "--rm" {
                    has_rm = true;
                }
                if arg.ends_with(":/data") || arg.ends_with(":/data:rw") {
                    has_data_mount = true;
                }
                if matches!(arg.as_str(), "-ti" | "-it" | "-t" | "-i" | "--tty" | "--interactive") {
                    continue;
                }
                docker_args.push(arg);
            }
            if !has_rm {
                docker_args.insert(1, "--rm".to_string());
            }
            if !has_data_mount {
                docker_args.push("-v".to_string());
                docker_args.push(format!(
                    "{}:{}",
                    normalize_host_mount_path(&spec.workspace_dir),
                    CONTAINER_DATA_ROOT
                ));
            }
        }
        RunMode::Gui => {
            docker_args.extend([
                "run".to_string(),
                "--rm".to_string(),
                "--name".to_string(),
                container_name.clone(),
            ]);

            append_gui_platform_args(&mut docker_args, &mut platform_note);

            docker_args.push("-v".to_string());
            docker_args.push(format!(
                "{}:{}",
                normalize_host_mount_path(&spec.workspace_dir),
                CONTAINER_DATA_ROOT
            ));
        }
    }

    // 3. Append any extra mounts needed for files/folders outside `workspace_dir`.
    for (host_path, container_mount, read_only) in extra_mounts {
        docker_args.push("-v".to_string());
        let suffix = if read_only { ":ro" } else { "" };
        docker_args.push(format!(
            "{}:{}{}",
            normalize_host_mount_path(&host_path),
            container_mount,
            suffix
        ));
    }

    // 4. Append image reference.
    docker_args.push(image_ref);

    // 5. Append parsed container command tokens (ignoring comment-only lines).
    let effective_inner = strip_comment_lines(&inner_command);
    if !effective_inner.is_empty() {
        let tokens = shell_words::split(&effective_inner)
            .map_err(|e| DocknrunError::CommandParse(e.to_string()))?;
        docker_args.extend(tokens);
    }

    let display_command = format_display_command(&docker_args);

    Ok(BuiltCommand {
        container_name,
        docker_args,
        inner_command,
        display_command,
        platform_note,
    })
}

/// Generates a standalone runnable shell script (`.sh` for POSIX or `.ps1` for PowerShell).
pub fn export_script(built: &BuiltCommand, image_name: &str, tag: &str, powershell: bool) -> String {
    if powershell {
        let mut lines = vec![
            format!("# Generated by docknrun-rs for pegi3s/{image_name}:{tag}"),
            "$ErrorActionPreference = 'Stop'".to_string(),
            String::new(),
        ];
        // Exclude `--name` in exported scripts so users can re-run freely.
        let cleaned = strip_container_name_flag(&built.docker_args);
        lines.push(format_display_command(&cleaned));
        lines.join("\n") + "\n"
    } else {
        let mut lines = vec![
            "#!/usr/bin/env bash".to_string(),
            "set -euo pipefail".to_string(),
            format!("# Generated by docknrun-rs for pegi3s/{image_name}:{tag}"),
            String::new(),
        ];
        let cleaned = strip_container_name_flag(&built.docker_args);
        lines.push(format_display_command(&cleaned));
        lines.join("\n") + "\n"
    }
}

fn strip_container_name_flag(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--name" {
            skip_next = true;
            continue;
        }
        out.push(arg.clone());
    }
    out
}

fn parse_general_invocation(raw: &str, workspace_dir: &Path, image_name: &str) -> Vec<String> {
    let replaced = raw
        .trim()
        .replace(DEFAULT_HOST_PLACEHOLDER, &normalize_host_mount_path(workspace_dir));
    let Ok(tokens) = shell_words::split(&replaced) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    let mut iter = tokens.into_iter().peekable();

    // Skip leading `docker` and `run`
    if iter.peek().map(String::as_str) == Some("docker") {
        iter.next();
    }
    if iter.peek().map(String::as_str) == Some("run") {
        iter.next();
    }

    let image_prefix = format!("pegi3s/{image_name}");
    for tok in iter {
        // Stop when we reach the image name token (we append image:tag ourselves)
        if tok == image_prefix || tok.starts_with(&format!("{image_prefix}:")) {
            break;
        }
        args.push(tok);
    }
    args
}

fn append_gui_platform_args(args: &mut Vec<String>, note: &mut Option<String>) {
    #[cfg(target_os = "linux")]
    {
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        let user = std::env::var("USER").unwrap_or_else(|_| "developer".to_string());
        args.extend([
            "-e".to_string(),
            format!("DISPLAY={display}"),
            "-e".to_string(),
            format!("USER={user}"),
            "-v".to_string(),
            "/tmp/.X11-unix:/tmp/.X11-unix".to_string(),
        ]);
        if let Ok(home) = std::env::var("HOME") {
            let xauth = PathBuf::from(&home).join(".Xauthority");
            if xauth.exists() {
                args.push("-v".to_string());
                args.push(format!("{}:/home/developer/.Xauthority", xauth.display()));
            }
        }
        *note = Some(
            "Linux X11 forwarding enabled. If the GUI window is blocked, run `xhost +local:docker` once."
                .to_string(),
        );
    }

    #[cfg(target_os = "macos")]
    {
        args.extend([
            "-e".to_string(),
            "DISPLAY=host.docker.internal:0".to_string(),
        ]);
        *note = Some(
            "macOS GUI containers require XQuartz running with 'Allow connections from network clients' enabled."
                .to_string(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        args.extend([
            "-e".to_string(),
            "DISPLAY=host.docker.internal:0.0".to_string(),
        ]);
        *note = Some(
            "Windows GUI containers require an X11 server (e.g., VcXsrv or WSLg) accepting connections on host.docker.internal:0."
                .to_string(),
        );
    }
}

fn map_host_file_to_container(
    host_file: &Path,
    workspace_dir: &Path,
    extra_mounts: &mut Vec<(PathBuf, String, bool)>,
    idx: usize,
) -> String {
    if let Ok(rel) = host_file.strip_prefix(workspace_dir) {
        return format!("{CONTAINER_DATA_ROOT}/{}", path_to_posix(rel));
    }
    let parent = host_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let file_name = host_file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("input_{idx}"));

    if let Some((_, existing_mount, _)) = extra_mounts.iter().find(|(p, _, _)| *p == parent) {
        return format!("{existing_mount}/{file_name}");
    }
    let mount_point = format!("/docknrun_in_{idx}");
    extra_mounts.push((parent, mount_point.clone(), true));
    format!("{mount_point}/{file_name}")
}

fn map_host_dir_to_container(
    host_dir: &Path,
    workspace_dir: &Path,
    extra_mounts: &mut Vec<(PathBuf, String, bool)>,
    label: &str,
    read_only: bool,
) -> String {
    if host_dir == workspace_dir {
        return CONTAINER_DATA_ROOT.to_string();
    }
    if let Ok(rel) = host_dir.strip_prefix(workspace_dir) {
        return format!("{CONTAINER_DATA_ROOT}/{}", path_to_posix(rel));
    }
    let mount_point = format!("/docknrun_{label}");
    extra_mounts.push((host_dir.to_path_buf(), mount_point.clone(), read_only));
    mount_point
}

fn normalize_host_mount_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn path_to_posix(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn strip_comment_lines(input: &str) -> String {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn sanitize_container_slug(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "job".to_string()
    } else {
        slug
    }
}

fn format_display_command(docker_args: &[String]) -> String {
    let mut parts = Vec::with_capacity(docker_args.len() + 1);
    parts.push("docker".to_string());
    for arg in docker_args {
        parts.push(shell_words::quote(arg).into_owned());
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_abyss_meta() -> ImageMetadata {
        ImageMetadata {
            name: "abyss".to_string(),
            description: "de novo sequence assembler".to_string(),
            latest: "2.3.10".to_string(),
            invocation_general: "docker run --rm -v /your/data/dir:/data pegi3s/abyss".to_string(),
            usual_invocation_specific: "abyss-pe k=25 B=2G name=test in='/data/fastq1File /data/fastq2File' --directory=/data/output".to_string(),
            test_invocation_specific: "abyss-pe k=25 B=2G name=test in='/data/test/data/reads1.fastq /data/test/data/reads2.fastq' --directory=/data/test/results".to_string(),
            input_data_type: vec!["fastq1".to_string(), "fastq2".to_string()],
            ..Default::default()
        }
    }

    #[test]
    fn builds_cli_command_with_workspace_and_external_input_mounts() {
        let meta = sample_abyss_meta();
        let workspace = PathBuf::from("/home/bio/workspace");
        let mut input_files = BTreeMap::new();
        input_files.insert("fastq1".to_string(), workspace.join("reads/r1.fastq"));
        input_files.insert("fastq2".to_string(), PathBuf::from("/mnt/external/r2.fastq"));

        let spec = RunSpec {
            image_name: "abyss".to_string(),
            tag: "2.3.10".to_string(),
            mode: RunMode::Cli,
            workspace_dir: workspace.clone(),
            output_dir: workspace.join("output"),
            input_folder: None,
            input_files,
            manual_inner_command: None,
        };

        let built = build_docker_command(&meta, &spec).unwrap();
        assert!(built.docker_args.contains(&"pegi3s/abyss:2.3.10".to_string()));
        assert!(built.docker_args.contains(&"/home/bio/workspace:/data".to_string()));
        assert!(built.docker_args.contains(&"/mnt/external:/docknrun_in_1:ro".to_string()));
        assert!(built.inner_command.contains("/data/reads/r1.fastq"));
        assert!(built.inner_command.contains("/docknrun_in_1/r2.fastq"));
        assert!(built.inner_command.contains("--directory=/data/output"));
        assert!(built.display_command.starts_with("docker run "));
    }

    #[test]
    fn adapts_test_invocation_paths() {
        let meta = sample_abyss_meta();
        let cmd = test_inner_command(&meta);
        assert!(cmd.contains("/data/test_data/abyss/reads1.fastq"));
        assert!(cmd.contains("/data/test_results/abyss"));
    }

    #[test]
    fn exports_clean_script_without_ephemeral_container_name() {
        let meta = sample_abyss_meta();
        let workspace = PathBuf::from("/tmp/ws");
        let spec = RunSpec {
            image_name: "abyss".to_string(),
            tag: "2.3.10".to_string(),
            mode: RunMode::Cli,
            workspace_dir: workspace.clone(),
            output_dir: workspace.join("output"),
            input_folder: None,
            input_files: BTreeMap::new(),
            manual_inner_command: None,
        };
        let built = build_docker_command(&meta, &spec).unwrap();
        let script = export_script(&built, "abyss", "2.3.10", false);
        assert!(script.starts_with("#!/usr/bin/env bash"));
        assert!(!script.contains("--name"));
        assert!(script.contains("pegi3s/abyss:2.3.10"));
    }
}
