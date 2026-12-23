//! Fresh-clone fallback (BUG-142): `src/Secrets.rs` is gitignored, so a
//! clean checkout has no source module to embed. Generate the credentials
//! module into `OUT_DIR` from `src/Secrets.rs` when present, or from the
//! tracked empty `Secrets.example.rs` otherwise. Real keys still come from
//! environment variables or DPAPI settings at runtime.

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let secrets = src_dir.join("Secrets.rs");
    let fallback = src_dir.join("Secrets.example.rs");
    println!("cargo:rerun-if-changed={}", secrets.display());
    println!("cargo:rerun-if-changed={}", fallback.display());
    println!("cargo:rerun-if-changed={}", src_dir.display());

    let source = if secrets.is_file() { secrets } else { fallback };
    let content = std::fs::read_to_string(&source).unwrap_or_else(|error| {
        panic!("media build: failed to read {}: {error}", source.display())
    });
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let generated = out_dir.join("secrets_generated.rs");
    if let Err(error) = std::fs::write(&generated, content) {
        panic!("media build: failed to write generated secrets module: {error}");
    }
}
