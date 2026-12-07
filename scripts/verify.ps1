<#
.SYNOPSIS
    Automated verification & regression test suite for Cranium Browser (Windows).
.DESCRIPTION
    Runs workspace unit tests, builds the release binary, executes the CEF smoke test,
    and checks the structured runtime log file for any ERROR or PANIC entries.
#>
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Manifest = Join-Path $RepoRoot "Cargo.toml"
$ReleaseExe = Join-Path $RepoRoot "target\release\cranium.exe"

Write-Host "=== [1/4] Stopping any running cranium.exe ===" -ForegroundColor Cyan
Stop-Process -Name "cranium","cra-app" -Force -ErrorAction SilentlyContinue

Write-Host "=== [2/4] Running Rust workspace unit tests ===" -ForegroundColor Cyan
cargo test --workspace --manifest-path $Manifest
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: cargo test failed!" -ForegroundColor Red
    exit 1
}

Write-Host "=== [3/4] Building release binary (cranium.exe) ===" -ForegroundColor Cyan
cargo build --release -p cranium-app --manifest-path $Manifest
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: release build failed!" -ForegroundColor Red
    exit 1
}

Write-Host "=== [4/4] Running CEF smoke test & verifying log file ===" -ForegroundColor Cyan
& $ReleaseExe --smoke-test
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: smoke test exited with code $LASTEXITCODE" -ForegroundColor Red
    exit 1
}

$LogPath = Join-Path $env:LOCALAPPDATA "cranium\Cranium\data\logs\cranium.log"
if (-not (Test-Path $LogPath)) {
    $LogPath = Join-Path $env:LOCALAPPDATA "cranium\Cranium\logs\cranium.log"
}
if (Test-Path $LogPath) {
    Write-Host "Log file: $LogPath" -ForegroundColor Green
    $tail = Get-Content $LogPath -Tail 20
    $tail | ForEach-Object { Write-Host "  $_" -ForegroundColor DarkGray }
    $bad = $tail | Select-String -Pattern "\[(ERROR|PANIC)\]"
    if ($bad) {
        Write-Host "WARNING: Recent ERROR/PANIC entries found in log!" -ForegroundColor Yellow
        exit 2
    }
} else {
    Write-Host "Note: Log file path will be created under data_dir\logs\cranium.log" -ForegroundColor Yellow
}

Write-Host "=== ALL CHECKS PASSED ===" -ForegroundColor Green
exit 0
