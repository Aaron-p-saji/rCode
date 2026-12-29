#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Builds a stripped, LTO-optimized single-binary OxideCode release archive with SHA-256 checksums.
#>
$ErrorActionPreference = "Stop"

Write-Host "==> Building OxideCode release binary (thin LTO, stripped symbols)..." -ForegroundColor Cyan
cargo build --release -p oxide-cli
if ($LASTEXITCODE -ne 0) { throw "Release build failed" }

$binPath = Join-Path "target\release" "oxide.exe"
if (-not (Test-Path $binPath)) { throw "Missing $binPath" }

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
$zipPath = "dist\oxide-windows-x64.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Compress-Archive -Path $binPath, "README.md", "SECURITY.md" -DestinationPath $zipPath

$binHash = (Get-FileHash -Algorithm SHA256 $binPath).Hash.ToLower()
$zipHash = (Get-FileHash -Algorithm SHA256 $zipPath).Hash.ToLower()
$sizeMb = [math]::Round((Get-Item $binPath).Length / 1MB, 2)

@(
    "$binHash  oxide.exe"
    "$zipHash  oxide-windows-x64.zip"
) | Set-Content -Path "dist\SHA256SUMS.txt" -Encoding UTF8

Write-Host "==> Packaged $zipPath (oxide.exe = $sizeMb MB)" -ForegroundColor Green
Write-Host "==> Checksums written to dist\SHA256SUMS.txt" -ForegroundColor Green
