//! Embedded PNG pictures (the mouse drawing, the logo) drawn crisp at any UI scale:
//! decoded once, then box-filtered to the exact pixel size they are shown at, so both
//! the software renderer and the GPU path sample them 1:1.

use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{self, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Ui};

/// Width, height, premultiplied RGBA.
pub(crate) type Decoded = (usize, usize, Vec<[u16; 4]>);

/// Decodes an 8-bit RGBA PNG (the only kind the app embeds).
pub(crate) fn decode(png: &[u8]) -> Option<Decoded> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let px = buf[..info.buffer_size()]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let a = p[3] as u16;
            [p[0] as u16 * a / 255, p[1] as u16 * a / 255, p[2] as u16 * a / 255, a]
        })
        .collect();
    Some((info.width as usize, info.height as usize, px))
}

/// Box-filter downscale to `tw` x `th` (area average, premultiplied).
pub(crate) fn scaled(src: &Decoded, tw: usize, th: usize) -> ColorImage {
    let (sw, sh, px) = (src.0, src.1, &src.2);
    let mut out = Vec::with_capacity(tw * th * 4);
    for ty in 0..th {
        let (y0, y1) = (ty * sh / th, ((ty + 1) * sh / th).max(ty * sh / th + 1).min(sh));
        for tx in 0..tw {
            let (x0, x1) = (tx * sw / tw, ((tx + 1) * sw / tw).max(tx * sw / tw + 1).min(sw));
            let mut acc = [0u32; 4];
            for row in px[y0 * sw..y1 * sw].chunks_exact(sw) {
                for p in &row[x0..x1] {
                    for c in 0..4 {
                        acc[c] += p[c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(acc.map(|v| (v / n) as u8));
        }
    }
    ColorImage::from_rgba_premultiplied([tw, th], &out)
}

thread_local! {
    static SOURCES: RefCell<HashMap<&'static str, Option<Decoded>>> = RefCell::new(HashMap::new());
}

/// Texture of picture `name` sized for `px` pixels, rebuilt only when that size changes.
fn texture(ui: &Ui, name: &'static str, png: &'static [u8], px: [usize; 2]) -> Option<TextureHandle> {
    #[derive(Clone)]
    struct Cache(TextureHandle, [usize; 2]);
    let id = egui::Id::new(("picture", name));
    if let Some(Cache(t, size)) = ui.ctx().data(|d| d.get_temp::<Cache>(id)) {
        if size == px {
            return Some(t);
        }
    }
    let img = SOURCES.with(|s| {
        let mut s = s.borrow_mut();
        let src = s.entry(name).or_insert_with(|| decode(png)).as_ref()?;
        Some(scaled(src, px[0].clamp(1, src.0), px[1].clamp(1, src.1)))
    })?;
    let t = ui.ctx().load_texture(name, img, TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, Cache(t.clone(), px)));
    Some(t)
}

/// Paints picture `name` (an embedded PNG) filling `rect`.
pub fn paint(ui: &Ui, name: &'static str, png: &'static [u8], rect: Rect) {
    let ppp = ui.ctx().pixels_per_point();
    let px = [(rect.width() * ppp).round() as usize, (rect.height() * ppp).round() as usize];
    if let Some(t) = texture(ui, name, png, px) {
        ui.painter().image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_scales() {
        let src = decode(include_bytes!("../res/t50-mouse.png")).expect("8-bit RGBA");
        assert_eq!((src.0, src.1), (512, 856));
        let img = scaled(&src, 224, 375);
        assert_eq!(img.size, [224, 375]);
        assert_eq!(img.pixels[0].a(), 0, "corner transparent");
        let logo = decode(include_bytes!("../res/t50-logo.png")).expect("logo is 8-bit RGBA");
        assert_eq!((logo.0, logo.1), (800, 800));
        assert_eq!(scaled(&logo, 176, 176).size, [176, 176]);
    }
}
