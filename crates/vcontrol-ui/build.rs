use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=vcontrol-ui.manifest");
    println!("cargo:rerun-if-changed=vcontrol-ui.rc");
    println!("cargo:rerun-if-changed=assets/vcontrol.ico");
    println!("cargo:rerun-if-changed=assets/logo-64.bgra");
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_os == "windows" && target_env == "msvc" {
        let manifest_dir =
            PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let manifest_path = manifest_dir.join("vcontrol-ui.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );

        let rc_path = manifest_dir.join("vcontrol-ui.rc");
        let res_path = out_dir.join("vcontrol-ui.res");
        let rc_exe = find_rc_exe().expect("Windows SDK rc.exe not found to embed vcontrol.ico");
        let status = Command::new(&rc_exe)
            .args([
                "/nologo",
                "/fo",
                &res_path.to_string_lossy(),
                &rc_path.to_string_lossy(),
            ])
            .current_dir(&manifest_dir)
            .status()
            .expect("failed to execute rc.exe");
        assert!(
            status.success(),
            "rc.exe failed while compiling vcontrol-ui.rc (status={status})"
        );
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let kits_root = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut candidates = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&kits_root) {
        for entry in entries.flatten() {
            let p = entry.path().join("x64").join("rc.exe");
            if p.is_file() {
                candidates.push(p);
            }
        }
    }
    candidates.sort();
    candidates.pop()
}
