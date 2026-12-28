use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dir = root.join("assets").join("characters").join("fj");
    let character = dir.join("character.toml");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed={}", character.display());

    // character.toml is optional at build time; an empty file falls back to defaults.
    let contents = fs::read(&character).unwrap_or_default();
    fs::write(out.join("character.toml"), contents).expect("write character.toml");
}
