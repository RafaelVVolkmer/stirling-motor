//! Identify the exact solver source and target even in an extracted source ZIP.
#[path = "src/checkpoint_format.rs"]
mod checkpoint_format;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::{env, fs, path::Path, process::Command};

fn hash_tree(path: &Path, hash: &mut DefaultHasher) {
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        let mut paths: Vec<_> = fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        for child in paths {
            if child.is_dir() || child.extension().is_some_and(|ext| ext == "rs") {
                hash_tree(&child, hash);
            }
        }
    } else {
        path.hash(hash);
        fs::read(path).unwrap().hash(hash);
    }
}
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
fn main() {
    let prepared = stirling_engine::Engine::preheated().checkpoint();
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let saved = serde_json::to_vec(&checkpoint_format::SavedEngine(prepared)).unwrap();
    fs::write(out.join("prepared.json"), &saved).unwrap();
    let mut hash = DefaultHasher::new();
    saved.hash(&mut hash);
    for path in [
        "../engine/src",
        "../engine/Cargo.toml",
        "src",
        "Cargo.toml",
        "build.rs",
        "../../Cargo.lock",
        "../../rust-toolchain.toml",
    ] {
        hash_tree(Path::new(path), &mut hash);
    }
    let target = env::var("TARGET").unwrap();
    let profile = env::var("PROFILE").unwrap();
    println!(
        "cargo:rustc-env=TRIAL_BUILD={target}-{profile}-{:016x}",
        hash.finish()
    );
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
        if let Some(path) = git(&["symbolic-ref", "-q", "HEAD"])
            .and_then(|name| git(&["rev-parse", "--git-path", &name]))
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let commit = env::var("GITHUB_SHA")
        .ok()
        .or_else(|| git(&["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unversioned".into());
    println!("cargo:rustc-env=TRIAL_COMMIT={commit}");
}
