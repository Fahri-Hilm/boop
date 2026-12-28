//! Developer previews. Run with `BOOP_PREVIEW=dir cargo test --release dump_previews -- --ignored`.

use std::path::Path;

pub fn save(dir: &Path, name: &str, w: u32, h: u32, px: &[u32]) {
    let mut rgba = Vec::with_capacity(px.len() * 4);
    for &p in px {
        let a = p >> 24;
        let un = |c: u32| if a == 0 { 0 } else { ((c * 255 + a / 2) / a).min(255) as u8 };
        rgba.extend_from_slice(&[un((p >> 16) & 0xFF), un((p >> 8) & 0xFF), un(p & 0xFF), a as u8]);
    }
    let f = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

pub fn dir() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var_os("BOOP_PREVIEW")?);
    std::fs::create_dir_all(&d).unwrap();
    Some(d)
}

#[test]
#[ignore]
fn dump_previews() {
    use crate::animation::{Eyes, Pose, GLOW_STEPS};
    use crate::backdrop::{Backdrop, BackgroundKind, BorderStyle};
    use crate::characters::{self, Skin};
    use crate::input::Button;
    use crate::render::{Frame, Renderer};

    let Some(d) = dir() else { return };
    let size = 400;
    let frame = |pose: Pose| Frame { pose, backdrop: crate::config::Backdrop::Transparent, mic_indicator: false };
    for c in characters::list() {
        let mut r = Renderer::with_pack(size, characters::load(&c.id), Skin::Original);
        r.render(&frame(Pose::default()));
        save(&d, &format!("char_{}", c.id.replace(':', "_")), size, size, r.pixels());
    }

    let mut focus = Pose { eyes: Eyes::Focus, sweat: true, key_pressed: true, ..Pose::default() };
    for b in [Button::W, Button::D, Button::MouseLeft] {
        focus.buttons |= b.bit();
        focus.glow[b as usize] = GLOW_STEPS;
    }
    for (name, id, skin, pose) in [
        ("react_focus", "fj", Skin::Original, focus),
        ("react_yawn", "amara", Skin::Original, Pose { eyes: Eyes::Closed, yawn: true, ..Pose::default() }),
        ("react_look", "kenji", Skin::Original, Pose { eyes: Eyes::Left, ..Pose::default() }),
        ("skin_ocean", "marcus", Skin::Ocean, Pose::default()),
        ("skin_crimson", "mei", Skin::Crimson, Pose::default()),
        ("skin_violet", "sari", Skin::Violet, Pose::default()),
        ("sleep_marcus", "marcus", Skin::Ocean, Pose { sleeping: true, ..Pose::default() }),
    ] {
        let mut r = Renderer::with_pack(size, characters::load(id), skin);
        r.render(&frame(pose));
        save(&d, name, size, size, r.pixels());
    }

    let mut r = Renderer::new(size);
    let mut bg = Backdrop::new();
    for (name, kind, border) in [
        ("bg_aurora", BackgroundKind::Aurora, BorderStyle::Classic),
        ("bg_embers", BackgroundKind::Embers, BorderStyle::Glow),
        ("bg_grid", BackgroundKind::Grid, BorderStyle::Classic),
    ] {
        bg.configure(kind, "", 0.15, border, size);
        for _ in 0..20 {
            bg.tick(0.1);
        }
        r.invalidate();
        r.render_with(&frame(Pose::default()), Some(&bg));
        save(&d, name, size, size, r.pixels());
    }
}
