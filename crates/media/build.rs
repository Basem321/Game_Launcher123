//! Fresh-clone fallback (BUG-142): `src/Secrets.rs` is gitignored, so
//! a clean checkout has no file for `#[path = "Secrets.rs"]` to embed
//! and fails to compile. When (and only when) it is missing, write an
//! empty-constants placeholder so the crate builds; real keys still
//! come from environment variables or DPAPI settings at runtime.

use std::path::PathBuf;

fn main() {
    let secrets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/Secrets.rs");
    println!("cargo:rerun-if-missing={}", secrets.display());
    if !secrets.exists() {
        let template = "pub const DEFAULT_IGDB_CLIENT_ID: &str = \"\";\n\
                        pub const DEFAULT_IGDB_CLIENT_SECRET: &str = \"\";\n\
                        pub const DEFAULT_STEAMGRIDDB_API_KEY: &str = \"\";\n";
        if let Err(error) = std::fs::write(&secrets, template) {
            panic!("media build: failed to create placeholder Secrets.rs: {error}");
        }
        println!("cargo:warning=created empty placeholder Secrets.rs (gitignored); set real keys via env/DPAPI");
    }
}
