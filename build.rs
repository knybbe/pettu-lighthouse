use std::process::Command;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_audio)");
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch == "wasm32" || std::env::var("CARGO_FEATURE_NATIVE_AUDIO").is_ok() {
        println!("cargo:rustc-cfg=has_audio");
    }
    let sha = std::env::var("PETTU_GIT_SHA").ok().filter(|s| !s.is_empty()).or_else(|| {
        Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    });
    println!("cargo:rustc-env=PETTU_GIT_SHA={}", sha.unwrap_or_else(|| "dev".into()));
    println!("cargo:rerun-if-env-changed=PETTU_GIT_SHA");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads");
}
