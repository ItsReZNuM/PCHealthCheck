<#
.SYNOPSIS
Builds release binaries and creates the Windows x64 Portable ZIP package for PC Health & Refurb Inspector.

.DESCRIPTION
Runs frontend production build, compiles release Rust binaries (`pchc-desktop` and `pchc-elevated-probe`),
generates SHA-256 checksums, stages user/technical documentation, and compresses a portable archive under `dist/`.
Pass `-BuildInstallers` on a machine with `cargo-tauri`, NSIS, and WiX Toolset installed to build MSI/NSIS installers.
#>
param(
    [switch]$BuildInstallers,
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    Write-Host "[1/4] Building production frontend (ui/dist)..."
    npm --prefix ui run build
    if ($LASTEXITCODE -ne 0) { throw "Frontend build failed with exit code $LASTEXITCODE" }

    Write-Host "[2/4] Compiling release binaries (pchc-desktop, pchc-elevated-probe)..."
    cargo build --release -p pchc-desktop -p pchc-elevated-probe
    if ($LASTEXITCODE -ne 0) { throw "Cargo release build failed with exit code $LASTEXITCODE" }

    $DesktopExe = Join-Path $RepoRoot "target\release\pchc-desktop.exe"
    $ProbeExe = Join-Path $RepoRoot "target\release\pchc-elevated-probe.exe"
    if (-not (Test-Path $DesktopExe)) { throw "Missing binary: $DesktopExe" }
    if (-not (Test-Path $ProbeExe)) { throw "Missing binary: $ProbeExe" }

    Write-Host "[3/4] Staging portable package..."
    $StageRoot = Join-Path $RepoRoot "dist\portable\PCHealthCheck-v$Version-windows-x64"
    $DocsStage = Join-Path $StageRoot "docs"
    if (Test-Path $StageRoot) { Remove-Item -Recurse -Force $StageRoot }
    New-Item -ItemType Directory -Force -Path $DocsStage | Out-Null

    Copy-Item $DesktopExe (Join-Path $StageRoot "pchc-desktop.exe")
    Copy-Item $ProbeExe (Join-Path $StageRoot "pchc-elevated-probe.exe")

    foreach ($doc in @("User_Guide.md", "Troubleshooting_Guide.md", "Bootable_Edition_Porting_Guide.md", "Release_Notes_v0.1.0.md")) {
        $srcDoc = Join-Path $RepoRoot "docs\$doc"
        if (Test-Path $srcDoc) { Copy-Item $srcDoc (Join-Path $DocsStage $doc) }
    }

    $PortableNotes = @"
PC Health & Refurb Inspector v$Version (Portable Windows x64)
============================================================

1. Run `pchc-desktop.exe` directly from any local folder or USB flash drive.
2. Keep `pchc-elevated-probe.exe` in the same folder if you use elevated SATA/NVMe SMART diagnostics.
3. All inspection data, SQLite WAL databases, evidence photos, and PDF/HTML/JSON/CSV reports are stored locally.
4. Network Policy: Strict offline operation (CSP connect-src 'none').
5. Requirement: Microsoft Edge WebView2 Runtime (built into Windows 11 and updated Windows 10).
   For completely offline legacy Windows 10 machines, place Microsoft's Evergreen WebView2 Standalone Installer
   next to this folder and install it before first launch.
"@
    Set-Content -Path (Join-Path $StageRoot "README.txt") -Value $PortableNotes -Encoding UTF8

    $Checksums = @($DesktopExe, $ProbeExe) | ForEach-Object {
        $name = Split-Path $_ -Leaf
        $hash = (Get-FileHash -Path $_ -Algorithm SHA256).Hash
        "$hash  $name"
    }
    Set-Content -Path (Join-Path $StageRoot "SHA256SUMS.txt") -Value $Checksums -Encoding UTF8

    $ZipPath = Join-Path $RepoRoot "dist\PCHealthCheck-v$Version-windows-x64-portable.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Compress-Archive -Path "$StageRoot\*" -DestinationPath $ZipPath -CompressionLevel Optimal
    Write-Host "Portable package created: $ZipPath"

    if ($BuildInstallers) {
        Write-Host "[4/4] Building NSIS / MSI installers via Tauri CLI..."
        cargo tauri build --bundles nsis,msi
        if ($LASTEXITCODE -ne 0) { throw "Tauri installer build failed with exit code $LASTEXITCODE" }
    } else {
        Write-Host "[4/4] Skipping NSIS/MSI installer build (pass -BuildInstallers when cargo-tauri, NSIS, and WiX are installed)."
    }
}
finally {
    Pop-Location
}
