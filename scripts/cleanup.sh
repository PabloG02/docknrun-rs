#!/usr/bin/env bash
set -euo pipefail

# Removes all directories created by docknrun-rs on Linux and macOS.
#
# Usage:
#   ./scripts/cleanup.sh [--dry-run] [--keep-workspace] [--force]

DRY_RUN=false
KEEP_WORKSPACE=false
FORCE=false

for arg in "$@"; do
  case "$arg" in
    --dry-run)        DRY_RUN=true ;;
    --keep-workspace) KEEP_WORKSPACE=true ;;
    --force|-f)       FORCE=true ;;
    --help|-h)
      echo "Usage: $0 [--dry-run] [--keep-workspace] [--force]"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

TARGETS=()

if [[ "$(uname -s)" == "Darwin" ]]; then
  APP_SUPPORT="$HOME/Library/Application Support/pt.i3s.docknrun"
  APP_CACHE="$HOME/Library/Caches/pt.i3s.docknrun"
  SETTINGS_FILE="$APP_SUPPORT/settings.json"
  TARGETS+=("$APP_SUPPORT" "$APP_CACHE")
else
  CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/docknrun"
  DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/docknrun"
  CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/docknrun"
  SETTINGS_FILE="$CFG_DIR/settings.json"
  TARGETS+=("$CFG_DIR" "$DATA_DIR" "$CACHE_DIR")
fi

if [[ "$KEEP_WORKSPACE" == "false" ]]; then
  DEFAULT_WS="$HOME/docknrun-workspace"
  if [[ -f "$SETTINGS_FILE" ]] && command -v python3 >/dev/null 2>&1; then
    CUSTOM_WS="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d.get("workspace_dir",""))' "$SETTINGS_FILE" 2>/dev/null || true)"
    if [[ -n "$CUSTOM_WS" && "$CUSTOM_WS" != "$DEFAULT_WS" ]]; then
      TARGETS+=("$CUSTOM_WS")
    fi
  fi
  TARGETS+=("$DEFAULT_WS")
fi

EXISTING=()
for dir in "${TARGETS[@]}"; do
  if [[ -d "$dir" ]]; then
    EXISTING+=("$dir")
  fi
done

if [[ ${#EXISTING[@]} -eq 0 ]]; then
  echo "Nothing to clean up — no docknrun-rs directories exist."
  exit 0
fi

echo "Found the following docknrun-rs directories:"
for dir in "${EXISTING[@]}"; do
  size="$(du -sh "$dir" 2>/dev/null | cut -f1 || echo "?")"
  echo "  - $dir ($size)"
done

if [[ "$DRY_RUN" == "true" ]]; then
  echo ""
  echo "[DryRun] No files or folders were deleted."
  exit 0
fi

if [[ "$FORCE" == "false" ]]; then
  echo ""
  read -r -p "Delete these directories permanently? [y/N] " reply
  case "$reply" in
    y|Y|yes|YES) ;;
    *)
      echo "Aborted. Nothing was deleted."
      exit 0
      ;;
  esac
fi

for dir in "${EXISTING[@]}"; do
  rm -rf "$dir"
  echo "Removed: $dir"
done

echo ""
echo "Cleanup complete."
