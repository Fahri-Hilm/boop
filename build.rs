use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    let src = PathBuf::from("assets/characters/fj/character.toml");
    println!("cargo:rerun-if-changed=assets/characters/fj/character.toml");
    println!("cargo:rerun-if-changed=assets/characters/fj");
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let out = out_dir.join("character.toml");
    let bytes = fs::read(&src).unwrap_or_default();
    fs::write(out, bytes).expect("write embedded character.toml");

    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=assets/characters");
    let characters = generate_characters(&root.join("assets").join("characters"));
    fs::write(out_dir.join("characters.rs"), characters).expect("write characters.rs");

    println!("cargo:rerun-if-changed=src/animation.rs");
    let animation = fs::read_to_string(root.join("src").join("animation.rs")).unwrap_or_default();
    let extra_modes = animation.contains("pub const EXTRA_MODES_ENABLED: bool = true;");
    let optional = generate_optional_layers(&root.join("assets").join("characters").join("fj"), extra_modes);
    fs::write(out_dir.join("optional_layers.rs"), optional).expect("write optional_layers.rs");

    // Reuse a small PNG frame from the .ico instead of embedding the full-size icon.
    let ico = fs::read(root.join("assets").join("icon.ico")).unwrap_or_default();
    let app_icon = match small_png_frame(&ico) {
        Some(png) => png.to_vec(),
        None => fs::read(root.join("assets").join("icon.png")).expect("read assets/icon.png"),
    };
    fs::write(out_dir.join("app_icon.png"), app_icon).expect("write app_icon.png");

    embed_resources(&root, &out_dir);
}

fn rust_path(path: &Path) -> String {
    let s = path.to_str().expect("asset path is not valid UTF-8");
    let s = s.strip_prefix(r"\\?\").unwrap_or(s).replace('\\', "/");
    format!("{s:?}")
}

/// Layers for the in-development desk modes may be absent from the assets.
const OPTIONAL_LAYERS: &[&str] = &[
    "desk_clean",
    "wrist_cover",
    "wheel_base",
    "wheel",
    "drive_arms",
    "drive_hands",
    "pad_arms",
    "pad",
    "pad_sticks",
    "pad_lit",
    "pad_hands",
];

/// The smallest PNG frame of at least 64 px inside an .ico file.
fn small_png_frame(ico: &[u8]) -> Option<&[u8]> {
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    let u32_at = |o: usize| Some(u32::from_le_bytes(ico.get(o..o + 4)?.try_into().ok()?) as usize);
    (0..count)
        .filter_map(|i| {
            let e = 6 + 16 * i;
            let w = match *ico.get(e)? { 0 => 256, w => w as usize };
            let (size, off) = (u32_at(e + 8)?, u32_at(e + 12)?);
            let data = ico.get(off..off.checked_add(size)?)?;
            (w >= 64 && data.starts_with(b"\x89PNG")).then_some((w, data))
        })
        .min_by_key(|(w, _)| *w)
        .map(|(_, data)| data)
}

fn generate_optional_layers(dir: &Path, enabled: bool) -> String {
    let mut code = String::from("macro_rules! optional_layer {\n");
    for name in OPTIONAL_LAYERS {
        let path = dir.join(format!("{name}.png"));
        let bytes = if enabled && path.is_file() {
            format!("include_bytes!({}) as &'static [u8]", rust_path(&path))
        } else {
            "&[] as &'static [u8]".to_owned()
        };
        writeln!(code, "    ({name}) => {{ {bytes} }};").unwrap();
    }
    code.push_str("}\n");
    code
}

fn generate_characters(dir: &Path) -> String {
    let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().is_dir())
                .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                .filter(|(name, _)| name != "fj")
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();

    let mut code =
        String::from("pub static BUILTIN_CHARACTERS: &[(&str, &str, &[(&str, &[u8])])] = &[\n");
    for (name, path) in dirs {
        let toml = path.join("character.toml");
        assert!(toml.is_file(), "missing {}", toml.display());

        let mut layers: Vec<(String, PathBuf)> = fs::read_dir(&path)
            .expect("read character directory")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("png"))
            })
            .filter_map(|p| {
                let stem = p.file_stem()?.to_str()?.to_owned();
                Some((stem, p))
            })
            .collect();
        layers.sort();

        let layers: Vec<String> = layers
            .iter()
            .map(|(stem, p)| format!("({stem:?}, include_bytes!({}))", rust_path(p)))
            .collect();
        writeln!(
            code,
            "    ({name:?}, include_str!({}), &[{}]),",
            rust_path(&toml),
            layers.join(", ")
        )
        .unwrap();
    }
    code.push_str("];\n");
    code
}

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANG_EN_US: u16 = 0x0409;

fn embed_resources(root: &Path, out_dir: &Path) {
    let icon_path = root.join("assets").join("icon.ico");
    let Ok(icon) = fs::read(&icon_path) else {
        // Watching the parent directory picks the icon up once it is added.
        println!("cargo:rerun-if-changed=assets");
        println!("cargo:warning=assets/icon.ico not found; skipping executable resources");
        return;
    };
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }

    let mut res = Vec::new();
    // The mandatory empty leading resource entry.
    write_resource(&mut res, 0, 0, 0, 0, &[]);

    if let Err(e) = write_icon(&mut res, &icon) {
        println!("cargo:warning=invalid assets/icon.ico ({e}); skipping executable resources");
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    write_resource(
        &mut res,
        RT_VERSION,
        1,
        0x0030,
        LANG_EN_US,
        &version_info(&version),
    );

    let res_path = out_dir.join("boop.res");
    fs::write(&res_path, res).expect("write boop.res");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn pad4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn put16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_resource(res: &mut Vec<u8>, kind: u16, id: u16, flags: u16, lang: u16, data: &[u8]) {
    put32(res, data.len() as u32); // DataSize
    put32(res, 32); // HeaderSize
    put16(res, 0xFFFF);
    put16(res, kind);
    put16(res, 0xFFFF);
    put16(res, id);
    put32(res, 0); // DataVersion
    put16(res, flags);
    put16(res, lang);
    put32(res, 0); // Version
    put32(res, 0); // Characteristics
    res.extend_from_slice(data);
    pad4(res);
}

fn write_icon(res: &mut Vec<u8>, ico: &[u8]) -> Result<(), &'static str> {
    let u16_at = |o: usize| u16::from_le_bytes([ico[o], ico[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([ico[o], ico[o + 1], ico[o + 2], ico[o + 3]]);

    if ico.len() < 6 || u16_at(0) != 0 || u16_at(2) != 1 {
        return Err("bad header");
    }
    let count = u16_at(4);
    if count == 0 || ico.len() < 6 + 16 * count as usize {
        return Err("bad directory");
    }

    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let entry = 6 + 16 * i as usize;
        let size = u32_at(entry + 8) as usize;
        let offset = u32_at(entry + 12) as usize;
        let data = offset
            .checked_add(size)
            .and_then(|end| ico.get(offset..end))
            .filter(|d| !d.is_empty())
            .ok_or("image out of bounds")?;
        let id = i + 1;
        write_resource(res, RT_ICON, id, 0x1010, LANG_EN_US, data);
        group.extend_from_slice(&ico[entry..entry + 12]);
        put16(&mut group, id);
    }
    write_resource(res, RT_GROUP_ICON, 1, 0x1030, LANG_EN_US, &group);
    Ok(())
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Builds one VS_VERSIONINFO-style node.
fn version_node(
    key: &str,
    text: bool,
    value_len: u16,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut node = Vec::new();
    put16(&mut node, 0);
    put16(&mut node, value_len);
    put16(&mut node, text as u16);
    node.extend_from_slice(&utf16z(key));
    pad4(&mut node);
    node.extend_from_slice(value);
    for child in children {
        pad4(&mut node);
        node.extend_from_slice(child);
    }
    let len = node.len() as u16;
    node[..2].copy_from_slice(&len.to_le_bytes());
    node
}

fn version_info(version: &str) -> Vec<u8> {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core
        .split('.')
        .map(|p| p.parse::<u16>().unwrap_or(0) as u32);
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    let ms = (major << 16) | minor;
    let ls = patch << 16;

    let mut fixed = Vec::with_capacity(52);
    for v in [
        0xFEEF04BD,  // dwSignature
        0x0001_0000, // dwStrucVersion
        ms,
        ls,
        ms,
        ls,
        0x3F, // dwFileFlagsMask
        0,
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ] {
        put32(&mut fixed, v);
    }

    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "FJ_Dev"),
        ("FileDescription", "boop — by FJ_Dev"),
        ("FileVersion", version),
        ("InternalName", "boop"),
        ("OriginalFilename", "boop.exe"),
        ("ProductName", "boop"),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(k, v)| {
        let value = utf16z(v);
        version_node(k, true, (value.len() / 2) as u16, &value, &[])
    })
    .collect();

    let table = version_node("040904B0", true, 0, &[], &strings);
    let string_info = version_node("StringFileInfo", true, 0, &[], &[table]);

    let mut translation = Vec::new();
    put16(&mut translation, LANG_EN_US);
    put16(&mut translation, 0x04B0);
    let var = version_node("Translation", false, 4, &translation, &[]);
    let var_info = version_node("VarFileInfo", true, 0, &[], &[var]);

    version_node(
        "VS_VERSION_INFO",
        false,
        52,
        &fixed,
        &[string_info, var_info],
    )
}
