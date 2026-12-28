//! Character packs and outfit skins.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;

include!(concat!(env!("OUT_DIR"), "/characters.rs"));

pub const DEFAULT_CHARACTER: &str = "fj";
const MAX_LAYER_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skin {
    #[default]
    Original,
    Charcoal,
    Cream,
    Gold,
    Crimson,
    Ocean,
    Forest,
    Violet,
    Rose,
}

impl Skin {
    pub const ALL: [Skin; 9] = [
        Skin::Original,
        Skin::Charcoal,
        Skin::Cream,
        Skin::Gold,
        Skin::Crimson,
        Skin::Ocean,
        Skin::Forest,
        Skin::Violet,
        Skin::Rose,
    ];

    pub fn color(self) -> Option<[u8; 3]> {
        Some(match self {
            Skin::Original => return None,
            Skin::Charcoal => [62, 62, 68],
            Skin::Cream => [236, 226, 210],
            Skin::Gold => [212, 175, 55],
            Skin::Crimson => [170, 48, 52],
            Skin::Ocean => [52, 104, 176],
            Skin::Forest => [58, 120, 78],
            Skin::Violet => [122, 86, 180],
            Skin::Rose => [222, 120, 150],
        })
    }

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            Skin::Original => s.skin_original,
            Skin::Charcoal => s.skin_charcoal,
            Skin::Cream => s.skin_cream,
            Skin::Gold => s.skin_gold,
            Skin::Crimson => s.skin_crimson,
            Skin::Ocean => s.skin_ocean,
            Skin::Forest => s.skin_forest,
            Skin::Violet => s.skin_violet,
            Skin::Rose => s.skin_rose,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
enum Source {
    Default,
    Builtin(usize),
    Folder(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub skin: Option<[u8; 3]>,
    pub outfit: Option<[u8; 3]>,
    pub mouse_range: f32,
    source: Source,
}

pub fn packs_dir() -> PathBuf {
    crate::config::config_dir().join("characters")
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([c(0)?, c(2)?, c(4)?])
}

fn parse(text: &str) -> Option<toml::Value> {
    toml::from_str::<toml::Value>(text.trim_start_matches('\u{feff}')).ok()
}

fn field<'a>(v: Option<&'a toml::Value>, k: &str) -> Option<&'a str> {
    v.and_then(|v| v.get(k)).and_then(|x| x.as_str())
}

fn meta(v: Option<&toml::Value>, fallback: &str) -> (String, Option<[u8; 3]>, Option<[u8; 3]>) {
    let name = field(v, "name").filter(|n| !n.trim().is_empty()).unwrap_or(fallback);
    (name.chars().take(40).collect(), field(v, "skin").and_then(parse_hex), field(v, "outfit").and_then(parse_hex))
}

fn default_pack() -> Pack {
    Pack {
        id: DEFAULT_CHARACTER.into(),
        name: "FJ_Dev".into(),
        skin: None,
        outfit: None,
        mouse_range: crate::render::mouse_range(),
        source: Source::Default,
    }
}

fn builtin(i: usize) -> Pack {
    let (id, text, _) = BUILTIN_CHARACTERS[i];
    let doc = parse(text);
    let (name, skin, outfit) = meta(doc.as_ref(), id);
    let mouse_range = crate::render::mouse_range_in(text, doc.as_ref());
    Pack { id: id.into(), name, skin, outfit, mouse_range, source: Source::Builtin(i) }
}

fn folder(dir: &Path) -> Option<Pack> {
    let key = dir.file_name()?.to_str()?;
    if !dir.join("body.png").is_file() {
        return None;
    }
    let text = std::fs::read_to_string(dir.join("character.toml")).unwrap_or_default();
    let doc = parse(&text);
    let (name, skin, outfit) = meta(doc.as_ref(), key);
    Some(Pack {
        id: format!("user:{key}"),
        name,
        skin,
        outfit,
        mouse_range: crate::render::mouse_range_in(&text, doc.as_ref()),
        source: Source::Folder(dir.to_path_buf()),
    })
}

fn user_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
                .map(|e| e.path())
                .filter(|p| p.join("body.png").is_file())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs.truncate(64);
    dirs
}

/// All available characters: the default, built-ins, then user packs.
pub fn list() -> Vec<CharacterInfo> {
    list_in(&packs_dir())
}

fn list_in(root: &Path) -> Vec<CharacterInfo> {
    let info = |p: Pack| CharacterInfo { id: p.id, name: p.name };
    let mut out = Vec::with_capacity(1 + BUILTIN_CHARACTERS.len());
    out.push(info(default_pack()));
    out.extend((0..BUILTIN_CHARACTERS.len()).map(|i| info(builtin(i))));
    out.extend(user_dirs(root).iter().filter_map(|d| folder(d)).map(info));
    out
}

pub fn load(id: &str) -> Pack {
    load_in(&packs_dir(), id)
}

fn load_in(root: &Path, id: &str) -> Pack {
    if let Some(key) = id.strip_prefix("user:") {
        if !key.is_empty() && !key.contains(['/', '\\', ':']) && key != ".." && key != "." {
            if let Some(p) = folder(&root.join(key)) {
                return p;
            }
        }
    } else if let Some(i) = BUILTIN_CHARACTERS.iter().position(|(k, _, _)| *k == id) {
        return builtin(i);
    }
    default_pack()
}

impl Pack {
    pub fn is_default(&self) -> bool {
        matches!(self.source, Source::Default)
    }

    pub fn layer(&self, name: &str) -> Option<Cow<'static, [u8]>> {
        match &self.source {
            Source::Default => None,
            Source::Builtin(i) => BUILTIN_CHARACTERS[*i].2.iter().find(|(n, _)| *n == name).map(|(_, b)| Cow::Borrowed(*b)),
            Source::Folder(dir) => {
                use std::io::Read;
                let f = std::fs::File::open(dir.join(format!("{name}.png"))).ok()?;
                let len = f.metadata().ok()?.len();
                if len == 0 || len > MAX_LAYER_BYTES {
                    return None;
                }
                let mut bytes = Vec::with_capacity(len as usize);
                f.take(MAX_LAYER_BYTES + 1).read_to_end(&mut bytes).ok()?;
                (!bytes.is_empty() && bytes.len() as u64 <= MAX_LAYER_BYTES).then_some(Cow::Owned(bytes))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_characters_load() {
        let all = list_in(Path::new("Z:\\missing-boop-dir"));
        assert_eq!(all[0].id, DEFAULT_CHARACTER);
        assert!(all.len() >= 5);
        for c in &all[1..] {
            let p = load_in(Path::new("Z:\\missing-boop-dir"), &c.id);
            assert_eq!(p.id, c.id);
            assert!(p.layer("body").is_some());
            assert!(p.skin.is_some() && p.outfit.is_some());
        }
        assert!(load_in(Path::new("Z:\\missing-boop-dir"), "nope").is_default());
    }

    #[test]
    fn user_packs_are_discovered() {
        let root = std::env::temp_dir().join(format!("boop-packs-{}", std::process::id()));
        let dir = root.join("custom");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("body.png"), [1u8, 2, 3]).unwrap();
        std::fs::write(dir.join("character.toml"), "name = \"Custom\"\nskin = \"#102030\"\n").unwrap();
        let all = list_in(&root);
        assert!(all.iter().any(|c| c.id == "user:custom" && c.name == "Custom"));
        let p = load_in(&root, "user:custom");
        assert_eq!(p.skin, Some([16, 32, 48]));
        assert_eq!(p.layer("body").as_deref(), Some(&[1u8, 2, 3][..]));
        assert!(load_in(&root, "user:../custom").is_default());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("bad"), None);
    }
}
