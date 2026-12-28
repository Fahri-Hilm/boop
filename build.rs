use std::{env, fs, path::PathBuf};

fn main() {
    let src = PathBuf::from("assets/characters/fj/character.toml");
    println!("cargo:rerun-if-changed=assets/characters/fj/character.toml");
    println!("cargo:rerun-if-changed=assets/characters/fj");
    println!("cargo:rerun-if-changed=build.rs");

    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("character.toml");
    let bytes = fs::read(&src).unwrap_or_default();
    fs::write(out, bytes).expect("write embedded character.toml");
}
