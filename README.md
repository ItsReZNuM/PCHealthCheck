# PC Health & Refurb Inspector (Provisional Name)

A local-first desktop hardware inspection, diagnostics, and reporting suite written in Stable Rust for evaluating used, refurbished, and second-hand laptops and desktops on Windows 10 and Windows 11.

The core diagnostic, scoring, persistence, and reporting crates are strictly decoupled from Windows APIs and Tauri to allow porting to a future Linux Bootable Edition.

## Key Capabilities

- **Full Hardware Discovery:** SMBIOS, CPUID, DXGI, SetupAPI/PnP, WASAPI, IP Helper, and WMI inventory with optional advertised-vs-actual spec comparison.
- **Non-Blocking Diagnostics:** Dedicated worker execution with explicit 8-state outcomes (`PASS`, `FAIL`, `WARNING`, `SKIPPED`, `NOT_TESTED`, `NOT_AVAILABLE`, `USER_VERIFICATION_REQUIRED`, `NOT_SUPPORTED`).
- **Interactive Peripheral Guides:** Step-by-step instructions and safe temporary-file verification for user-assisted and peripheral-dependent tests.
- **Offline-First & Local Persistence:** Local SQLite storage (WAL mode), session crash recovery, portable JSON session export/import, and strict CSP (`connect-src 'none'`).

## Architecture Overview

- `crates/pchc-core` — Platform-independent domain models, status contracts, and workflow definitions.
- `crates/pchc-hal` — OS-agnostic Hardware Abstraction Layer traits.
- `crates/pchc-platform-windows` — Windows 10/11 user-mode HAL implementation.
- `crates/pchc-storage` — Local SQLite repository, migrations, recovery, and backups.
- `crates/pchc-app-core` — Session management, logging, and application facade.
- `apps/pchc-desktop` & `ui/` — Tauri 2 desktop host and dark-theme TypeScript UI with bundled Inter font.

## Prerequisites & Build

- Rust Stable (`x86_64-pc-windows-msvc`)
- Node.js 20+ and npm
- Visual Studio 2022 C++ Build Tools & Windows WebView2 Runtime

```powershell
# Frontend dependencies, unit test, and production bundle
npm --prefix ui install
npm --prefix ui run test
npm --prefix ui run build

# Backend checks, workspace tests, and desktop build
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p pchc-desktop
```

## Screenshots

Screenshots for each module will be placed under `docs/screenshots/` as development progresses.

### Dashboard
<!-- Replace with: ![Dashboard](docs/screenshots/01-dashboard.png) -->
_Screenshot slot: `docs/screenshots/01-dashboard.png`_

### New Inspection & Workflow
<!-- Replace with: ![New Inspection](docs/screenshots/02-new-inspection.png) -->
_Screenshot slot: `docs/screenshots/02-new-inspection.png`_

### Hardware Overview
<!-- Replace with: ![Hardware Overview](docs/screenshots/03-hardware-overview.png) -->
_Screenshot slot: `docs/screenshots/03-hardware-overview.png`_

### Diagnostics
<!-- Replace with: ![Diagnostics](docs/screenshots/04-diagnostics.png) -->
_Screenshot slot: `docs/screenshots/04-diagnostics.png`_

### Stress Testing & Thermal Monitoring
<!-- Replace with: ![Stress Testing](docs/screenshots/05-stress-thermal.png) -->
_Screenshot slot: `docs/screenshots/05-stress-thermal.png`_

### Physical Inspection
<!-- Replace with: ![Physical Inspection](docs/screenshots/06-physical-inspection.png) -->
_Screenshot slot: `docs/screenshots/06-physical-inspection.png`_

### Reports & Export
<!-- Replace with: ![Reports](docs/screenshots/07-reports.png) -->
_Screenshot slot: `docs/screenshots/07-reports.png`_

## Documentation

- [Technical Research](Technical%20Research.md)
- [Feature Matrix](Feature%20Matrix.md)
- [Architecture](Architecture.md)
- [Development Roadmap](Development%20Roadmap.md)

## Commit Convention

This repository follows Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
