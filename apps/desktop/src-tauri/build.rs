//! Build script for the SlothSpace Tauri desktop host.

use std::env;
use std::process::Command;

const UNAVAILABLE: &str = "unavailable";

fn rust_compiler_version() -> String {
    let Some(rustc) = env::var_os("RUSTC") else {
        return UNAVAILABLE.to_owned();
    };
    let Ok(output) = Command::new(rustc).arg("--version").output() else {
        return UNAVAILABLE.to_owned();
    };
    if !output.status.success() {
        return UNAVAILABLE.to_owned();
    }
    String::from_utf8(output.stdout)
        .ok()
        .and_then(|version| {
            version
                .lines()
                .next()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| UNAVAILABLE.to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTC");
    println!(
        "cargo:rustc-env=SLOTHSPACE_BUILD_RUSTC_VERSION={}",
        rust_compiler_version()
    );
    tauri_build::build();
}
