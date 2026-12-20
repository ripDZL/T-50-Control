//! Buttons page diagram: drawing of the T-50 (`res/t50-mouse.svg`, rendered to
//! `res/t50-mouse.png` at 2x) with one numbered marker per hardware position.
//! The drawing uses the official software's photo coordinates (311x447 frame, cropped by the
//! SVG view box to `VIEW`), so marker spots follow its button map (`skins/1_INI_EN/skin_main.ini` markers through `config.ini [KEYMAP]`).

use eframe::egui::{self, Color32, Rect, Sense, Stroke, Ui, Vec2};

use crate::theme::pal;

/// SVG view box: origin and size in photo coordinates.
const VIEW: (f32, f32) = (36.0, 14.0);
const W: f32 = 256.0;
const H: f32 = 428.0;

/// PNG of the drawing at 2x (512x856, RGBA8).
const PNG: &[u8] = include_bytes!("../res/t50-mouse.png");

/// Marker centre (photo coordinates) per hardware position 1-9 (official UI number in brackets):
/// 1 left button [1], 2 wheel [3], 3 right button [2], 4/5 thumb panel front/rear [4/5],
/// 6 below the wheel [8], 7 thumb upper [6], 8 thumb rocker [7], 9 the mode button under
/// the mouse (official marker sits on the outline; drawn at the base here).
const MARKERS: [(f32, f32); 9] = [
    (166.0, 134.0),
    (210.0, 172.0),
    (226.0, 112.0),
    (124.0, 224.0),
    (124.0, 282.0),
    (210.0, 230.0),
    (95.0, 212.0),
    (80.0, 268.0),
    (150.0, 428.0),
];

/// Marker radius in points.
const R: f32 = 10.0;

/// What the pointer did with the diagram this frame.
#[derive(Default)]
pub struct Event {
    pub hovered: Option<usize>,
    pub clicked: Option<usize>,
}

/// Draws the diagram. `active` = positions to highlight (hovered row, selected row);
/// `labels[pos-1]` = current function, shown as the marker tooltip.
pub fn show(ui: &mut Ui, size: Vec2, active: &[usize], labels: &[String]) -> Event {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let s = (rect.width() / W).min(rect.height() / H);
    let frame = Rect::from_center_size(rect.center(), Vec2::new(W, H) * s);
    let at = |x: f32, y: f32| frame.min + Vec2::new(x - VIEW.0, y - VIEW.1) * s;
    let p = pal();
    let painter = ui.painter_at(rect);

    crate::picture::paint(ui, "t50-mouse", PNG, frame);

    let mut ev = Event::default();
    for (i, (x, y)) in MARKERS.iter().enumerate() {
        let pos = i + 1;
        let c = at(*x, *y);
        let resp = ui
            .interact(Rect::from_center_size(c, Vec2::splat(2.0 * R + 4.0)), ui.id().with(("mousemap", pos)), Sense::click())
            .on_hover_text(format!(
                "Button {pos}{}: {}",
                if pos == 9 { " (mode button, under the mouse)" } else { "" },
                labels.get(i).map(String::as_str).unwrap_or("")
            ))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let lit = resp.hovered() || active.contains(&pos);
        if resp.hovered() {
            ev.hovered = Some(pos);
        }
        if resp.clicked() {
            ev.clicked = Some(pos);
        }
        // Dark glass bubble so the number reads on the black body; accent when lit.
        let (fill, text) = if lit { (p.accent, p.on_accent) } else { (Color32::from_black_alpha(190), Color32::WHITE) };
        painter.circle_filled(c + Vec2::new(0.0, 1.0), R + 1.0, Color32::from_black_alpha(90));
        painter.circle(c, R, fill, Stroke::new(1.5_f32, p.accent));
        painter.text(c, egui::Align2::CENTER_CENTER, pos.to_string(), egui::FontId::proportional(R * 1.2), text);
    }
    ev
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_decodes_and_scales() {
        let src = crate::picture::decode(PNG).expect("res/t50-mouse.png must be 8-bit RGBA");
        assert_eq!((src.0, src.1), (512, 856), "rendered at 2x the 256x428 view box");
        let img = crate::picture::scaled(&src, 224, 375);
        assert_eq!(img.size, [224, 375]);
        assert_eq!(img.pixels[0].a(), 0, "corner transparent");
        // Body (photo 100,330) is opaque and dark.
        let (x, y) = (((100.0 - VIEW.0) * 224.0 / W) as usize, ((330.0 - VIEW.1) * 375.0 / H) as usize);
        let c = img.pixels[y * 224 + x];
        assert!(c.a() == 255 && c.r() < 90, "{c:?}");
    }

    #[test]
    fn markers_inside_frame_and_apart() {
        for (i, &(x, y)) in MARKERS.iter().enumerate() {
            let (vx, vy) = (x - VIEW.0, y - VIEW.1);
            assert!((R..=W - R).contains(&vx) && (R..=H - R).contains(&vy), "marker {} clipped", i + 1);
            for &(x2, y2) in &MARKERS[i + 1..] {
                assert!(((x - x2).powi(2) + (y - y2).powi(2)).sqrt() >= 2.0 * R + 4.0, "markers overlap near ({x},{y})");
            }
        }
    }
}
