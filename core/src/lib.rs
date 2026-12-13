use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

pub struct Asset {
    pub path: &'static str,
    pub mime: &'static str,
    pub etag: &'static str,
    pub mtime: u64,

    pub raw: &'static [u8],
    pub br:   Option<&'static [u8]>,
    pub zstd: Option<&'static [u8]>,
    pub gzip: Option<&'static [u8]>,
}

pub type Dir = fn(&str) -> Option<Asset>;

fn state_path() -> PathBuf {
    let mf = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut h = DefaultHasher::new();
    mf.hash(&mut h);
    std::env::temp_dir().join(format!("dirclude_{:016x}", h.finish()))
}

pub fn register_dir(dir: &Path) {
    let p = state_path();
    let s = dir.to_str().unwrap();
    let mut content = fs::read_to_string(&p).unwrap_or_default();
    if !content.lines().any(|l| l == s) {
        content.push_str(s);
        content.push('\n');
        fs::write(&p, content).unwrap();
    }
}

/// Use in build.rs
pub fn track_dirs() {
    let p = state_path();
    if !p.exists() { fs::write(&p, "").unwrap(); }
    println!("cargo::rerun-if-changed={}", p.display());
    if let Ok(content) = fs::read_to_string(&p) {
        for line in content.lines().filter(|l| !l.is_empty()) {
            for e in walkdir::WalkDir::new(line).into_iter().filter_map(|e| e.ok()) {
                println!("cargo::rerun-if-changed={}", e.path().display());
            }
        }
    }
}