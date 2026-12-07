<#
.SYNOPSIS
Builds the standalone single-file Windows x64 executable (`dist\PCHealthCheck.exe`) and Portable ZIP package.

.DESCRIPTION
Compiles `PCHealthCheck.exe` (`apps/pchc-native`) with statically linked MSVC CRT (`+crt-static`)
and built-in UAC SMART self-elevation (`--elevated-smart-probe`). The resulting `dist\PCHealthCheck.exe`
is a pure native Rust/egui Windows desktop application with zero WebView2, browser, localhost,
or VC++ Redistributable prerequisites.
#>
param(
    [switch]$BuildTauriInstallers,
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    Write-Host "[1/3] Compiling standalone release binary (PCHealthCheck.exe)..."
    cargo build --release -p pchc-native
    if ($LASTEXITCODE -ne 0) { throw "Cargo release build failed with exit code $LASTEXITCODE" }

    $NativeExe = Join-Path $RepoRoot "target\release\PCHealthCheck.exe"
    if (-not (Test-Path $NativeExe)) { throw "Missing binary: $NativeExe" }

    $DistRoot = Join-Path $RepoRoot "dist"
    New-Item -ItemType Directory -Force -Path $DistRoot | Out-Null

    $StandaloneDistExe = Join-Path $DistRoot "PCHealthCheck.exe"
    Copy-Item $NativeExe $StandaloneDistExe -Force

    Write-Host "[2/3] Staging portable archive with docs & SHA-256 checksums..."
    $StageRoot = Join-Path $DistRoot "portable\PCHealthCheck-v$Version-windows-x64"
    $DocsStage = Join-Path $StageRoot "docs"
    if (Test-Path $StageRoot) { Remove-Item -Recurse -Force $StageRoot }
    New-Item -ItemType Directory -Force -Path $DocsStage | Out-Null

    Copy-Item $NativeExe (Join-Path $StageRoot "PCHealthCheck.exe")

    foreach ($doc in @("User_Guide.md", "Troubleshooting_Guide.md", "Bootable_Edition_Porting_Guide.md", "Release_Notes_v0.1.0.md")) {
        $srcDoc = Join-Path $RepoRoot "docs\$doc"
        if (Test-Path $srcDoc) { Copy-Item $srcDoc (Join-Path $DocsStage $doc) }
    }

    $PortableNotes = @"
PC Health & Refurb Inspector v$Version (Standalone Portable Windows x64)
=======================================================================

1. Single-file standalone executable: copy `PCHealthCheck.exe` anywhere (Desktop or USB drive) and run it.
2. Zero prerequisites: pure native Windows GUI (no WebView2 Runtime, no browser, no localhost server, static CRT).
3. Elevated SMART probing is built into `PCHealthCheck.exe` via UAC self-relaunch (`--elevated-smart-probe`).
4. Data directory (`pchc_data\` containing SQLite WAL DB, evidence vault, logs, and reports) is created
   next to `PCHealthCheck.exe` when writable, or under `%LOCALAPPDATA%\PCHealthCheck` otherwise.
"@
    Set-Content -Path (Join-Path $StageRoot "README.txt") -Value $PortableNotes -Encoding UTF8

    $hash = (Get-FileHash -Path $NativeExe -Algorithm SHA256).Hash
    Set-Content -Path (Join-Path $StageRoot "SHA256SUMS.txt") -Value "$hash  PCHealthCheck.exe" -Encoding UTF8

    $ZipPath = Join-Path $DistRoot "PCHealthCheck-v$Version-windows-x64-portable.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Compress-Archive -Path "$StageRoot\*" -DestinationPath $ZipPath -CompressionLevel Optimal

    Write-Host "[3/3] Standalone executable ready: $StandaloneDistExe"
    Write-Host "      Portable ZIP ready:          $ZipPath"

    if ($BuildTauriInstallers) {
        Write-Host "[Optional] Building Tauri UI + NSIS/MSI installers..."
        npm --prefix ui run build
        if ($LASTEXITCODE -ne 0) { throw "Frontend build failed with exit code $LASTEXITCODE" }
        cargo tauri build --bundles nsis,msi
        if ($LASTEXITCODE -ne 0) { throw "Tauri installer build failed with exit code $LASTEXITCODE" }
    }
}
finally {
    Pop-Location
}
