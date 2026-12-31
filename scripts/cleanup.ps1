<#
.SYNOPSIS
    Removes all directories created by docknrun-rs on Windows.

.DESCRIPTION
    Deletes docknrun-rs config, data (notes & run history), metadata cache,
    and optionally the workspace directory (including any custom workspace_dir
    configured in settings.json). Also removes empty parent "i3s" folders.

.PARAMETER DryRun
    Preview which directories would be removed without deleting anything.

.PARAMETER KeepWorkspace
    Keep the workspace directory (output, test data, exported scripts) and
    only remove app config, data, and cache directories.

.PARAMETER Force
    Skip the interactive confirmation prompt.

.EXAMPLE
    .\scripts\cleanup.ps1 -DryRun
.EXAMPLE
    .\scripts\cleanup.ps1
.EXAMPLE
    .\scripts\cleanup.ps1 -KeepWorkspace -Force
#>

[CmdletBinding()]
param(
    [switch]$DryRun,
    [switch]$KeepWorkspace,
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Format-ByteSize {
    param([long]$Bytes)
    if ($Bytes -ge 1GB) { return "{0:N2} GB" -f ($Bytes / 1GB) }
    if ($Bytes -ge 1MB) { return "{0:N1} MB" -f ($Bytes / 1MB) }
    if ($Bytes -ge 1KB) { return "{0:N1} KB" -f ($Bytes / 1KB) }
    return "$Bytes B"
}

function Get-DirectorySize {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return 0L }
    [long]$total = 0
    foreach ($file in (Get-ChildItem -LiteralPath $Path -Recurse -Force -File -ErrorAction SilentlyContinue)) {
        $total += $file.Length
    }
    return $total
}

$roamingRoot = Join-Path $env:APPDATA "i3s\docknrun"
$localRoot   = Join-Path $env:LOCALAPPDATA "i3s\docknrun"
$settingsPath = Join-Path $roamingRoot "config\settings.json"

$targets = New-Object System.Collections.Generic.List[string]
$targets.Add($roamingRoot)
$targets.Add($localRoot)

if (-not $KeepWorkspace) {
    $defaultWorkspace = Join-Path $env:USERPROFILE "docknrun-workspace"
    $customWorkspace = $null

    if (Test-Path -LiteralPath $settingsPath) {
        try {
            $cfg = Get-Content -LiteralPath $settingsPath -Raw | ConvertFrom-Json
            if ($cfg.workspace_dir -and -not [string]::IsNullOrWhiteSpace($cfg.workspace_dir)) {
                $customWorkspace = [string]$cfg.workspace_dir
            }
        } catch {
            Write-Warning "Could not parse $settingsPath; falling back to default workspace path."
        }
    }

    if ($customWorkspace -and ($customWorkspace -ne $defaultWorkspace)) {
        $targets.Add($customWorkspace)
    }
    $targets.Add($defaultWorkspace)
}

$existing = @()
foreach ($dir in ($targets | Select-Object -Unique)) {
    if (Test-Path -LiteralPath $dir) {
        $size = Get-DirectorySize -Path $dir
        $existing += [PSCustomObject]@{
            Path = $dir
            Size = $size
        }
    }
}

if ($existing.Count -eq 0) {
    Write-Host "Nothing to clean up — no docknrun-rs directories exist." -ForegroundColor Green
    exit 0
}

Write-Host "Found the following docknrun-rs directories:" -ForegroundColor Cyan
$totalBytes = 0L
foreach ($item in $existing) {
    $totalBytes += $item.Size
    Write-Host ("  - {0} ({1})" -f $item.Path, (Format-ByteSize -Bytes $item.Size))
}
Write-Host ("Total: {0}" -f (Format-ByteSize -Bytes $totalBytes)) -ForegroundColor Yellow

if ($DryRun) {
    Write-Host "`n[DryRun] No files or folders were deleted." -ForegroundColor Magenta
    exit 0
}

if (-not $Force) {
    $reply = Read-Host "`nDelete these directories permanently? [y/N]"
    if ($reply -notin @("y", "Y", "yes", "YES")) {
        Write-Host "Aborted. Nothing was deleted." -ForegroundColor Yellow
        exit 0
    }
}

foreach ($item in $existing) {
    Remove-Item -LiteralPath $item.Path -Recurse -Force
    Write-Host ("Removed: {0}" -f $item.Path) -ForegroundColor Green
}

# Remove empty parent "i3s" directories if nothing else lives inside them
foreach ($parent in @(
    (Join-Path $env:APPDATA "i3s"),
    (Join-Path $env:LOCALAPPDATA "i3s")
)) {
    if (Test-Path -LiteralPath $parent) {
        $remaining = Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue
        if (-not $remaining) {
            Remove-Item -LiteralPath $parent -Force
            Write-Host ("Removed empty parent: {0}" -f $parent) -ForegroundColor DarkGreen
        }
    }
}

Write-Host "`nCleanup complete." -ForegroundColor Green
