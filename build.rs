//! Sets the `ASSET_VERSION` env var (read by `crate::util::ASSET_VERSION`): a
//! short SHA-256 of every file under `public/assets`, names included. Templates
//! append it to asset URLs (`?v=…`) so those can be cached as immutable, and
//! any change to an asset changes every URL.

use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

const ASSETS: &str = "public/assets";

fn main() {
    println!("cargo:rerun-if-changed={ASSETS}");

    let mut files = Vec::new();
    collect(PathBuf::from(ASSETS), &mut files);
    files.sort();

    let mut hasher = Sha256::new();
    for file in &files {
        let contents = fs::read(file).unwrap_or_else(|e| panic!("reading {file:?}: {e}"));
        hasher.update(file.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update((contents.len() as u64).to_le_bytes());
        hasher.update(&contents);
    }
    let digest = hasher.finalize();
    println!(
        "cargo:rustc-env=ASSET_VERSION={}",
        hex::encode(&digest[..6])
    );
}

/// Every file below `dir`, skipping dotfiles such as `.DS_Store`.
fn collect(dir: PathBuf, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(&dir).unwrap_or_else(|e| panic!("reading {dir:?}: {e}"));
    for entry in entries {
        let entry = entry.expect("reading a directory entry");
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect(path, files);
        } else {
            files.push(path);
        }
    }
}
