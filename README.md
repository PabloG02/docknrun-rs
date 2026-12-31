# docknrun-rs

A modern, standalone, GPU-accelerated desktop companion for the **pegi3s Bioinformatics Docker Images Project (BDIP)**, written in Rust with **[GPUI](https://gpui.rs)** and **`gpui-kit`**.

Replaces the legacy containerized Python/Tkinter `docknrun` app with a fast native binary for **Linux**, **Windows**, and **macOS** — no Docker-in-Docker socket hacks, no mandatory `/data/config` file, and no bundled browser container.

## Highlights

- **Full BDIP Catalog Experience**
  - Instant fuzzy search across 200+ bioinformatics tools, descriptions, and DIO ontology terms.
  - Hierarchical **DIO Ontology** tree sidebar with live image counts and `CLI` / `GUI` / `Usable` filters.
  - Rendered **README.md**, **Dockerfile** variant viewer, developer compatibility notes (Recommended versions, Known Bugs, Podman/Singularity status), and live **Docker Hub** tags.
- **Reimagined Container Runner**
  - Native OS file/folder pickers for typed inputs (`fasta`, `fastq1`, `inputFolder`, etc.) and output directories.
  - Automatic read-only bind-mounting when you pick files outside your default workspace directory.
  - Automatic & Manual command editing modes, Test Data / Test Results downloading & safe extraction, 1-click Test Invocation loading, and `.sh` / `.ps1` script export.
  - Auto-saved personal notes per tool and full run history.
- **Multi-Run Job Console**
  - Launch and monitor multiple containers concurrently with live streaming stdout/stderr logs, live elapsed timers, clean Docker container stop/cancellation, and 1-click re-run.
- **Built-In Native Docker Manager**
  - Powered directly by the Docker Engine API (`bollard`) — list local images (highlighting `pegi3s/*` and `In Use` status), pull images with live progress, remove images, prune unused images, and manage local containers natively.
- **BDIP-Inspired Light & Dark Themes**
  - Clean desktop-first UI styled to match the BDIP web portal, powered by native DX11 (Windows), Metal (macOS), and Vulkan (Linux).

## Architecture

```text
docknrun-rs/
├── crates/
│   ├── docknrun-core/     # Pure Rust domain logic (OBO/DIAF ontology, catalog API + cache,
│   │                      # Docker command builder, bollard client, streaming runner, storage)
│   └── docknrun-app/      # Standalone GPUI desktop frontend
└── .github/workflows/
    ├── ci.yml             # Unit tests, clippy, and cross-platform builds (Linux, Windows, macOS)
    └── release.yml        # Automated GitHub Release binaries on v* tags
```

## Installing

Download the latest prebuilt binary for your OS from the **[Releases](https://github.com/PabloG02/docknrun-rs/releases)** page.

### Requirements

- **Docker Engine** or **Docker Desktop** running locally (for running containers and using the Docker Manager).
- **Linux**: Vulkan-capable driver (`libvulkan1`) and X11/Wayland session.

## Building from Source

```bash
# Run core unit tests
cargo test -p docknrun-core

# Run the desktop application
cargo run -p docknrun-app --release
```

On Ubuntu/Debian, install the GPUI system libraries first:

```bash
sudo apt-get install -y \
  gcc g++ clang pkg-config libfontconfig-dev libwayland-dev \
  libxkbcommon-x11-dev libx11-xcb-dev libssl-dev libzstd-dev \
  libasound2-dev libvulkan1
```

## Uninstall / Clean Up

To remove all config, notes, history, cache, and workspace folders created by `docknrun-rs`:

```powershell
# Windows (PowerShell)
.\scripts\cleanup.ps1          # interactive confirmation
.\scripts\cleanup.ps1 -DryRun  # preview only
.\scripts\cleanup.ps1 -KeepWorkspace
```

```bash
# Linux / macOS
./scripts/cleanup.sh           # interactive confirmation
./scripts/cleanup.sh --dry-run
./scripts/cleanup.sh --keep-workspace
```

## License

See [LICENSE](LICENSE).
