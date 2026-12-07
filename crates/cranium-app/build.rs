use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn find_cef_bin_dir() -> Option<PathBuf> {
    if let Ok(cef_path) = env::var("CEF_PATH") {
        let p = PathBuf::from(&cef_path);
        if p.join("libcef.dll").exists() {
            return Some(p);
        }
        if p.join("Release").join("libcef.dll").exists() {
            return Some(p.join("Release"));
        }
    }

    // Look under target/<profile>/build/cef-dll-sys-*/out/
    let out_dir = PathBuf::from(env::var("OUT_DIR").ok()?);
    let build_root = out_dir.parent()?.parent()?;
    let entries = fs::read_dir(build_root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("cef-dll-sys-") {
            let out = entry.path().join("out");
            if out.join("libcef.dll").exists() {
                return Some(out);
            }
            if let Ok(sub) = fs::read_dir(&out) {
                for s in sub.flatten() {
                    let p = s.path();
                    if p.join("libcef.dll").exists() {
                        return Some(p);
                    }
                    if p.join("Release").join("libcef.dll").exists() {
                        return Some(p.join("Release"));
                    }
                }
            }
        }
    }
    None
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    let _ = fs::create_dir_all(dst);
    if let Ok(entries) = fs::read_dir(src) {
        for entry in entries.flatten() {
            let p = entry.path();
            let target = dst.join(entry.file_name());
            if p.is_dir() {
                copy_dir_recursive(&p, &target);
            } else {
                let should_copy = match fs::metadata(&target) {
                    Ok(dst_meta) => fs::metadata(&p)
                        .map(|src_meta| src_meta.len() != dst_meta.len())
                        .unwrap_or(true),
                    Err(_) => true,
                };
                if should_copy {
                    let _ = fs::copy(&p, &target);
                }
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=CEF_PATH");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=cranium.manifest");

    if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
        let manifest_path = PathBuf::from(manifest_dir).join("cranium.manifest");
        if manifest_path.exists() {
            println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
                manifest_path.display()
            );
        }
    }

    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let out_path = PathBuf::from(out_dir);
    // OUT_DIR is target/<profile>/build/<pkg>-<hash>/out -> parent 3x is target/<profile>
    let Some(target_dir) = out_path.ancestors().nth(3) else {
        return;
    };

    if let Some(cef_dir) = find_cef_bin_dir() {
        if let Ok(entries) = fs::read_dir(&cef_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if p.is_dir() && name == "locales" {
                    copy_dir_recursive(&p, &target_dir.join("locales"));
                } else if p.is_file() {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if matches!(ext, "dll" | "bin" | "dat" | "pak" | "json") {
                        let dst = target_dir.join(&name);
                        let should_copy = match fs::metadata(&dst) {
                            Ok(dm) => fs::metadata(&p)
                                .map(|sm| sm.len() != dm.len())
                                .unwrap_or(true),
                            Err(_) => true,
                        };
                        if should_copy {
                            let _ = fs::copy(&p, &dst);
                        }
                    }
                }
            }
        }
    }
}
