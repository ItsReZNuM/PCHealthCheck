//! Targeted single-purpose elevated probe launched on demand via UAC
//! only for Windows APIs that strictly require Administrator privileges
//! (e.g. raw PhysicalDrive SMART/NVMe IOCTLs).

use std::path::PathBuf;
use std::process::ExitCode;

use pchc_platform_windows::read_storage_smart_sync;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut out_path: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--out" {
            out_path = args.next().map(PathBuf::from);
        }
    }

    let Some(dest) = out_path else {
        eprintln!("Usage: pchc-elevated-probe --out <output.json>");
        return ExitCode::from(2);
    };

    let smart = read_storage_smart_sync();
    match serde_json::to_string_pretty(&smart) {
        Ok(json) => {
            if let Err(err) = std::fs::write(&dest, json) {
                eprintln!("Failed to write probe output: {err}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Failed to serialize probe output: {err}");
            ExitCode::from(1)
        }
    }
}
