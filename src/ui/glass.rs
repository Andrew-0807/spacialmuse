use crate::media::MediaEngine;
use crate::render::GlassPanelUniform;
use crate::state::Palette;
use egui::epaint::{Mesh, Vertex};
use egui::{
    Color32, ColorImage, Context, Frame, Margin, Painter, Pos2, Rect, TextureHandle, TextureId,
    TextureOptions,
};
use std::collections::HashMap;

pub struct ArtworkTextures {
    rounded: HashMap<String, TextureHandle>,
    circular: HashMap<String, TextureHandle>,
}

impl ArtworkTextures {
    pub fn new() -> Self {
        Self {
            rounded: HashMap::new(),
            circular: HashMap::new(),
        }
    }

    pub fn get_or_upload(
        &mut self,
        ctx: &Context,
        media: &MediaEngine,
        key: &str,
    ) -> Option<&TextureHandle> {
        if !self.rounded.contains_key(key) {
            if let Some((w, h, mut rgba)) = media.get_artwork_rgba(key) {
                apply_rounded_corner_alpha(&mut rgba, w, h, (w.min(h) as f32 * 0.14).max(8.0));
                let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let handle = ctx.load_texture(format!("rnd:{key}"), img, TextureOptions::LINEAR);
                self.rounded.insert(key.to_string(), handle);
            }
        }
        self.rounded.get(key)
    }

    /// Circular-masked album artwork for Arc vinyl mode (zero square corners sticking out!).
    pub fn get_or_upload_circle(
        &mut self,
        ctx: &Context,
        media: &MediaEngine,
        key: &str,
    ) -> Option<&TextureHandle> {
        if !self.circular.contains_key(key) {
            if let Some((w, h, mut rgba)) = media.get_artwork_rgba(key) {
                apply_circle_alpha(&mut rgba, w, h);
                let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let handle = ctx.load_texture(format!("cir:{key}"), img, TextureOptions::LINEAR);
                self.circular.insert(key.to_string(), handle);
            }
        }
        self.circular.get(key)
    }
}

/// Collects frosted liquid-glass panel rects during egui layout so WGSL renders real Kawase-blurred glass underneath.
#[derive(Default)]
pub struct GlassCollector {
    pub panels: Vec<GlassPanelUniform>,
    pub scale_factor: f32,
}

impl GlassCollector {
    pub fn new(scale_factor: f32) -> Self {
        Self {
            panels: Vec::with_capacity(8),
            scale_factor: scale_factor.max(1.0),
        }
    }

    pub fn push(
        &mut self,
        rect: Rect,
        radius: f32,
        opacity: f32,
        tint: [f32; 3],
        tint_strength: f32,
        elevation: f32,
        specular: f32,
    ) {
        if opacity < 0.01 || self.panels.len() >= 8 {
            return;
        }
        let s = self.scale_factor;
        let c = rect.center();
        let hs = rect.size() * 0.5;
        self.panels.push(GlassPanelUniform {
            rect: [c.x * s, c.y * s, hs.x * s, hs.y * s],
            params: [radius * s, opacity.clamp(0.0, 1.0), tint_strength, elevation * s],
            tint: [tint[0], tint[1], tint[2], specular],
        });
    }
}

/// Applies smooth anti-aliased SDF rounded-corner alpha mask to an RGBA image buffer.
pub fn apply_rounded_corner_alpha(rgba: &mut [u8], w: u32, h: u32, radius: f32) {
    let wf = w as f32;
    let hf = h as f32;
    let half_w = wf * 0.5;
    let half_h = hf * 0.5;
    let r = radius.min(half_w).min(half_h);
    let inner_x = half_w - r;
    let inner_y = half_h - r;

    for y in 0..h {
        let py = (y as f32 + 0.5 - half_h).abs();
        if py <= inner_y {
            continue;
        }
        for x in 0..w {
            let px = (x as f32 + 0.5 - half_w).abs();
            if px <= inner_x {
                continue;
            }
            let dx = (px - inner_x).max(0.0);
            let dy = (py - inner_y).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() - r;
            if dist > -0.75 {
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                let idx = (y * w + x) as usize * 4 + 3;
                rgba[idx] = (rgba[idx] as f32 * cov) as u8;
            }
        }
    }
}

/// Applies smooth anti-aliased circular alpha mask (inscribed circle).
pub fn apply_circle_alpha(rgba: &mut [u8], w: u32, h: u32) {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let r = cx.min(cy) - 0.5;
    for y in 0..h {
        let dy = y as f32 + 0.5 - cy;
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt() - r;
            if dist > -0.85 {
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                let idx = (y * w + x) as usize * 4 + 3;
                rgba[idx] = (rgba[idx] as f32 * cov) as u8;
            }
        }
    }
}

/// Projects a normalized point `(u, v)` in `[0,1]x[0,1]` onto a 3D perspective trapezoid `[tl, tr, br, bl]`.
pub fn bilerp_quad(corners: [Pos2; 4], u: f32, v: f32) -> Pos2 {
    let top = Pos2::new(
        corners[0].x + (corners[1].x - corners[0].x) * u,
        corners[0].y + (corners[1].y - corners[0].y) * u,
    );
    let bot = Pos2::new(
        corners[3].x + (corners[2].x - corners[3].x) * u,
        corners[3].y + (corners[2].y - corners[3].y) * u,
    );
    Pos2::new(top.x + (bot.x - top.x) * v, top.y + (bot.y - top.y) * v)
}

/// Builds a smooth rounded-rectangle polygon mapped onto a 3D perspective trapezoid.
pub fn rounded_perspective_poly(corners: [Pos2; 4], rx: f32, ry: f32, segs: usize) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity((segs + 1) * 4);
    let corner_defs = [
        (rx, ry, std::f32::consts::PI, 1.5 * std::f32::consts::PI),
        (1.0 - rx, ry, 1.5 * std::f32::consts::PI, 2.0 * std::f32::consts::PI),
        (1.0 - rx, 1.0 - ry, 0.0, 0.5 * std::f32::consts::PI),
        (rx, 1.0 - ry, 0.5 * std::f32::consts::PI, std::f32::consts::PI),
    ];
    for (cx, cy, a0, a1) in corner_defs {
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            let u = (cx + a.cos() * rx).clamp(0.0, 1.0);
            let v = (cy + a.sin() * ry).clamp(0.0, 1.0);
            pts.push(bilerp_quad(corners, u, v));
        }
    }
    pts
}

pub fn paint_textured_quad(
    painter: &Painter,
    tex_id: TextureId,
    corners: [Pos2; 4],
    uvs: [Pos2; 4],
    tint: Color32,
) {
    let mut mesh = Mesh::with_texture(tex_id);
    for i in 0..4 {
        mesh.vertices.push(Vertex {
            pos: corners[i],
            uv: uvs[i],
            color: tint,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn rgb_to_color32(rgb: [f32; 3], alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
        alpha,
    )
}

/// Transparent layout container — actual frosted glass blur & specular bevel are rendered in WGSL!
pub fn transparent_frame(pad: f32) -> Frame {
    Frame {
        inner_margin: Margin::same(pad),
        fill: Color32::TRANSPARENT,
        ..Default::default()
    }
}

/// Fallback opaque glass frame only for transient popovers (e.g., lyric timing nudge).
pub fn glass_frame(opacity: f32, rounding: f32, pad: f32, accent: Option<Palette>) -> Frame {
    let a = opacity.clamp(0.0, 1.0);
    let fill = Color32::from_rgba_unmultiplied(14, 17, 25, (205.0 * a) as u8);
    let rim = match accent {
        Some(p) => rgb_to_color32(p.glow, (84.0 * a) as u8),
        None => Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * a) as u8),
    };
    Frame {
        inner_margin: Margin::same(pad),
        rounding: egui::Rounding::same(rounding),
        fill,
        stroke: egui::Stroke::new(1.0_f32, rim),
        ..Default::default()
    }
}
