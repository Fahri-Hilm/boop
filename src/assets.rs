//! Embedded character and icon assets.

use std::io::Cursor;

macro_rules! fj {
    ($name:literal) => {
        include_bytes!(concat!("../assets/characters/fj/", $name))
    };
}

pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
pub const CHARACTER_TOML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/character.toml"));

pub const DEFAULT_MOUSE_RANGE: f32 = 24.0;
pub const CHARACTER_NAME: &str = "FJ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Sprite {
    Body,
    EyesOpen,
    EyesHalf,
    EyesClosed,
    Mouth0,
    Mouth1,
    Mouth2,
    Mouth3,
    Sleep,
    Desk,
    Keyboard,
    HandKeyboard,
    HandKeyboardPress,
    Mouse,
    HandMouse,
}

impl Sprite {
    pub const COUNT: usize = 15;
    pub const ALL: [Sprite; Self::COUNT] = [
        Sprite::Body,
        Sprite::EyesOpen,
        Sprite::EyesHalf,
        Sprite::EyesClosed,
        Sprite::Mouth0,
        Sprite::Mouth1,
        Sprite::Mouth2,
        Sprite::Mouth3,
        Sprite::Sleep,
        Sprite::Desk,
        Sprite::Keyboard,
        Sprite::HandKeyboard,
        Sprite::HandKeyboardPress,
        Sprite::Mouse,
        Sprite::HandMouse,
    ];

    pub fn bytes(self) -> &'static [u8] {
        match self {
            Sprite::Body => fj!("body.png"),
            Sprite::EyesOpen => fj!("eyes_open.png"),
            Sprite::EyesHalf => fj!("eyes_half.png"),
            Sprite::EyesClosed => fj!("eyes_closed.png"),
            Sprite::Mouth0 => fj!("mouth_0.png"),
            Sprite::Mouth1 => fj!("mouth_1.png"),
            Sprite::Mouth2 => fj!("mouth_2.png"),
            Sprite::Mouth3 => fj!("mouth_3.png"),
            Sprite::Sleep => fj!("sleep.png"),
            Sprite::Desk => fj!("desk.png"),
            Sprite::Keyboard => fj!("keyboard.png"),
            Sprite::HandKeyboard => fj!("hand_keyboard.png"),
            Sprite::HandKeyboardPress => fj!("hand_keyboard_press.png"),
            Sprite::Mouse => fj!("mouse.png"),
            Sprite::HandMouse => fj!("hand_mouse.png"),
        }
    }

    pub fn mouth(level: u8) -> Sprite {
        match level {
            0 => Sprite::Mouth0,
            1 => Sprite::Mouth1,
            2 => Sprite::Mouth2,
            _ => Sprite::Mouth3,
        }
    }
}

/// Straight (non-premultiplied) RGBA8 image.
#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder.set_limits(png::Limits {
        bytes: 128 * 1024 * 1024,
    });
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (width, height) = (info.width, info.height);
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!("unsupported image size {width}x{height}"));
    }
    let count = (width * height) as usize;
    let pixels = match info.color_type {
        png::ColorType::Rgba => {
            buf.truncate(count * 4);
            buf
        }
        png::ColorType::Rgb => buf[..count * 3]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf[..count * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf[..count].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("unsupported indexed PNG".into()),
    };
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

pub fn icon() -> Result<RgbaImage, String> {
    decode_png(ICON_PNG)
}

pub fn mouse_range() -> f32 {
    parse_mouse_range(&String::from_utf8_lossy(CHARACTER_TOML))
}

fn is_mouse_range_key(key: &str) -> bool {
    let norm: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    norm == "mouserange" || norm == "mousemoverange" || norm == "mousemovementrange"
}

fn sanitize_range(v: f64) -> Option<f32> {
    if v.is_finite() && v >= 0.0 {
        Some((v as f32).min(512.0))
    } else {
        None
    }
}

fn leading_number(s: &str) -> Option<f64> {
    let s = s
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == '[' || c == '{');
    let s = s.trim();
    let end = s
        .char_indices()
        .find(|&(i, c)| {
            !(c.is_ascii_digit() || c == '.' || c == '_' || (i == 0 && (c == '-' || c == '+')))
        })
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    s[..end].replace('_', "").parse().ok()
}

fn value_number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Integer(i) => Some(*i as f64),
        toml::Value::Float(f) => Some(*f),
        toml::Value::String(s) => leading_number(s),
        toml::Value::Array(a) => a.iter().filter_map(value_number).reduce(f64::max),
        toml::Value::Table(t) => {
            for k in ["value", "range", "max", "px", "pixels", "x", "y"] {
                if let Some(n) = t.get(k).and_then(value_number) {
                    return Some(n);
                }
            }
            None
        }
        _ => None,
    }
}

fn find_in_table(t: &toml::Table) -> Option<f64> {
    for (k, v) in t {
        if is_mouse_range_key(k) {
            if let Some(n) = value_number(v) {
                return Some(n);
            }
        }
    }
    for (k, v) in t {
        if let toml::Value::Table(inner) = v {
            if k.eq_ignore_ascii_case("mouse") {
                if let Some(n) = inner.get("range").and_then(value_number) {
                    return Some(n);
                }
            }
            if let Some(n) = find_in_table(inner) {
                return Some(n);
            }
        }
    }
    None
}

/// Leniently read `mouse_range` from character.toml contents.
pub fn parse_mouse_range(text: &str) -> f32 {
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(table) = text.parse::<toml::Table>() {
        if let Some(v) = find_in_table(&table).and_then(sanitize_range) {
            return v;
        }
    }
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=').or_else(|| line.split_once(':')) else {
            continue;
        };
        let key = key.trim().trim_matches(|c| c == '"' || c == '\'');
        let key = key.rsplit('.').next().unwrap_or(key);
        if is_mouse_range_key(key) {
            if let Some(v) = leading_number(value).and_then(sanitize_range) {
                return v;
            }
        }
    }
    DEFAULT_MOUSE_RANGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_range_parsing_is_lenient() {
        assert_eq!(parse_mouse_range(""), 24.0);
        assert_eq!(parse_mouse_range("name = 'fj'"), 24.0);
        assert_eq!(parse_mouse_range("mouse_range = 30"), 30.0);
        assert_eq!(parse_mouse_range("mouse_range = 12.5"), 12.5);
        assert_eq!(parse_mouse_range("mouse_range = \"18px\""), 18.0);
        assert_eq!(parse_mouse_range("[animation]\nmouseRange = 40"), 40.0);
        assert_eq!(parse_mouse_range("[mouse]\nrange = 16"), 16.0);
        assert_eq!(parse_mouse_range("mouse_range = [20, 10]"), 20.0);
        assert_eq!(
            parse_mouse_range("broken = = \nmouse_range = 22px # c"),
            22.0
        );
        assert_eq!(parse_mouse_range("mouse_range = -5"), 24.0);
        assert_eq!(parse_mouse_range("mouse_range = 99999"), 512.0);
    }

    #[test]
    fn embedded_assets_decode() {
        let icon = icon().unwrap();
        assert!(icon.width > 0 && icon.height > 0);
        let body = decode_png(Sprite::Body.bytes()).unwrap();
        assert_eq!(body.pixels.len(), (body.width * body.height * 4) as usize);
        for s in Sprite::ALL {
            assert!(s.bytes().starts_with(b"\x89PNG"));
        }
    }
}
