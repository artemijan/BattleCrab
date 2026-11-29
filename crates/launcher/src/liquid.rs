//! "Liquid glass" slabs: panels and buttons drawn as thick, lit pieces of glass in
//! the style of macOS 26.
//!
//! What makes that material read as glass is lighting at the edges, not
//! translucency: a crisp specular rim where light catches the edge (bright facing
//! the light, fainter on the far side, as if refracted through), a soft glow just
//! inside the edge where the glass "lenses" what is behind it, and a gloss across
//! the top. None of that can be drawn with egui's primitives — strokes are a single
//! colour, and a gradient mesh is a sharp-cornered quad that spills past rounded
//! corners — so each slab is rendered per pixel from a rounded-rectangle signed
//! distance field into a texture, at the screen's real resolution.
//!
//! Textures are cached by pixel size and style, so a slab is rendered once. An
//! animating button (the hover pop) draws its rest-size texture scaled, rather than
//! re-rendering every frame.

use std::collections::HashMap;

use egui::{Color32, Rect, Vec2};

/// How a slab is lit and tinted. All amounts are opacities in `0.0..=1.0`.
#[derive(Clone, Copy, PartialEq)]
pub struct Slab {
    /// Colour of the glass body.
    pub tint: Color32,
    /// Body opacity at the top and the bottom; a little denser at the top reads as
    /// light falling on it from above.
    pub body_top: f32,
    pub body_bottom: f32,
    /// The white gloss across the upper part.
    pub sheen: f32,
    /// The soft lensing glow just inside the edge.
    pub edge_glow: f32,
    /// The crisp specular rim.
    pub rim: f32,
}

impl Slab {
    /// Clear glass for panels: barely-there body, defined by its edges.
    pub const PANEL: Slab = Slab {
        tint: Color32::from_rgb(0xCF, 0xE2, 0xF5),
        body_top: 0.11,
        body_bottom: 0.05,
        sheen: 0.07,
        edge_glow: 0.10,
        rim: 0.55,
    };

    /// Clear glass for secondary buttons — a touch denser than the panel it sits
    /// on, so it reads as a separate, raised piece.
    pub const CLEAR_BUTTON: Slab = Slab {
        tint: Color32::from_rgb(0xD8, 0xE8, 0xF8),
        body_top: 0.17,
        body_bottom: 0.09,
        sheen: 0.14,
        edge_glow: 0.12,
        rim: 0.60,
    };

    /// Gold tinted glass for the primary action: dense enough that the gold carries,
    /// but still see-through, like the rest of the window.
    pub fn tinted_button(tint: Color32) -> Slab {
        Slab {
            tint,
            body_top: 0.80,
            body_bottom: 0.64,
            sheen: 0.30,
            edge_glow: 0.18,
            rim: 0.75,
        }
    }

    fn key(&self) -> u64 {
        let q = |v: f32| (v * 255.0).round() as u64 & 0xFF;
        let [r, g, b, _] = self.tint.to_array();
        (r as u64)
            | (g as u64) << 8
            | (b as u64) << 16
            | q(self.body_top) << 24
            | q(self.body_bottom) << 32
            | q(self.sheen) << 40
            | q(self.edge_glow) << 48
            | q(self.rim) << 56
    }
}

/// `slab` filling `rect`, as a shape to paint. `rest_size` is the size the texture
/// is rendered at; pass `rect.size()` unless the rect is mid-animation. `multiply`
/// dims the whole slab (e.g. a disabled button); white leaves it as rendered.
pub fn shape(
    ctx: &egui::Context,
    rect: Rect,
    rest_size: Vec2,
    radius: f32,
    slab: &Slab,
    multiply: Color32,
) -> egui::Shape {
    let ppp = ctx.pixels_per_point();
    let w = (rest_size.x * ppp).round().max(1.0) as usize;
    let h = (rest_size.y * ppp).round().max(1.0) as usize;
    let r = (radius * ppp).min(w.min(h) as f32 / 2.0);

    let key =
        (w as u64) << 40 ^ (h as u64) << 20 ^ (r.to_bits() as u64) ^ slab.key().rotate_left(7);
    let cache_id = egui::Id::new("liquid-slab-cache");
    let texture = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<HashMap<u64, egui::TextureHandle>>(cache_id)
            .get(&key)
            .cloned()
    });
    let texture = texture.unwrap_or_else(|| {
        let handle = ctx.load_texture(
            format!("liquid-{key:x}"),
            render(w, h, r, ppp, slab),
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<HashMap<u64, egui::TextureHandle>>(cache_id)
                .insert(key, handle.clone());
        });
        handle
    });

    egui::Shape::image(
        texture.id(),
        rect,
        Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
        multiply,
    )
}

/// Renders one slab, premultiplied, `w`×`h` pixels with corner radius `r` pixels.
fn render(w: usize, h: usize, r: f32, ppp: f32, s: &Slab) -> egui::ColorImage {
    let half = Vec2::new(w as f32 / 2.0, h as f32 / 2.0);
    // Light from above and a little to the left, as in macOS.
    let light = Vec2::new(-0.42, -0.91).normalized();
    let rim_width = 1.3 * ppp;
    let glow_width = 6.0 * ppp;
    let [tr, tg, tb, _] = s.tint.to_array();
    let tint = [tr as f32 / 255.0, tg as f32 / 255.0, tb as f32 / 255.0];

    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            // Position relative to the centre, and the rounded-rect SDF there.
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - half;
            let q = p.abs() - (half - Vec2::splat(r));
            let outside = Vec2::new(q.x.max(0.0), q.y.max(0.0));
            let d = outside.length() + q.x.max(q.y).min(0.0) - r;

            let coverage = (0.5 - d).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                pixels.push(Color32::TRANSPARENT);
                continue;
            }
            let depth = (-d).max(0.0);

            // Outward surface normal: round in the corners, axis-aligned on the
            // straight edges.
            let normal = if outside.x > 0.0 && outside.y > 0.0 {
                Vec2::new(outside.x * p.x.signum(), outside.y * p.y.signum()).normalized()
            } else if q.x > q.y {
                Vec2::new(p.x.signum(), 0.0)
            } else {
                Vec2::new(0.0, p.y.signum())
            };
            let facing = normal.dot(light);
            // The near edge catches the light; the far edge glows more faintly,
            // as light refracted through the slab exits there.
            let lit = facing.max(0.0).powf(1.5) + 0.45 * (-facing).max(0.0).powf(1.5);

            // Layers, bottom to top, composited premultiplied with "over".
            let mut out = [0.0_f32; 4];
            let mut over = |rgb: [f32; 3], a: f32| {
                let a = a.clamp(0.0, 1.0);
                for i in 0..3 {
                    out[i] = rgb[i] * a + out[i] * (1.0 - a);
                }
                out[3] = a + out[3] * (1.0 - a);
            };
            const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

            over(tint, s.body_top + (s.body_bottom - s.body_top) * v);
            // Gloss: strongest at the top, gone by the middle.
            let sheen = (1.0 - v / 0.55).max(0.0).powi(2);
            over(WHITE, s.sheen * sheen);
            // Lensing glow, brighter along the lit edges.
            let glow = (-depth / glow_width).exp() * (0.35 + 0.65 * lit);
            over(WHITE, s.edge_glow * glow);
            // The specular rim: a hairline band right at the edge.
            let band = (1.0 - depth / rim_width).clamp(0.0, 1.0);
            over(WHITE, s.rim * band * (0.18 + 0.82 * lit));

            let c = |v: f32| (v * coverage * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels.push(Color32::from_rgba_premultiplied(
                c(out[0]),
                c(out[1]),
                c(out[2]),
                c(out[3]),
            ));
        }
    }
    egui::ColorImage::new([w, h], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(img: &egui::ColorImage, x: usize, y: usize) -> u8 {
        img.pixels[y * img.size[0] + x].a()
    }

    /// Corners outside the rounding must be fully clear, or the slab shows as a
    /// square smudge behind its own curve.
    #[test]
    fn corners_outside_the_rounding_are_transparent() {
        let img = render(120, 40, 20.0, 1.0, &Slab::CLEAR_BUTTON);
        assert_eq!(alpha_at(&img, 0, 0), 0);
        assert_eq!(alpha_at(&img, 119, 39), 0);
        assert!(alpha_at(&img, 60, 20) > 0, "the middle must be glass");
    }

    /// The rim facing the light must be clearly brighter than the body — that
    /// edge highlight is the whole effect.
    #[test]
    fn the_lit_top_edge_is_brighter_than_the_body() {
        let img = render(200, 80, 16.0, 1.0, &Slab::PANEL);
        let top_edge = img.pixels[100].r();
        let middle = img.pixels[40 * 200 + 100].r();
        assert!(
            top_edge > middle.saturating_add(40),
            "top edge {top_edge} vs middle {middle}"
        );
    }
}
