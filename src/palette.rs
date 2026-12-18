use crate::state::Palette;

/// Extracts a vibrant 4-color ambient palette from raw RGBA pixels.
/// Downsamples strided pixels and buckets by hue so edge lighting always pops.
pub fn extract_palette_from_rgba(rgba: &[u8], width: u32, height: u32) -> Palette {
    if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
        return Palette::default();
    }

    // 12 hue buckets: (weight_sum, r_sum, g_sum, b_sum)
    let mut buckets = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
    let step_x = (width / 32).max(1) as usize;
    let step_y = (height / 32).max(1) as usize;

    for y in (0..height as usize).step_by(step_y) {
        for x in (0..width as usize).step_by(step_x) {
            let idx = (y * width as usize + x) * 4;
            let r = rgba[idx] as f32 / 255.0;
            let g = rgba[idx + 1] as f32 / 255.0;
            let b = rgba[idx + 2] as f32 / 255.0;
            let (h, s, l) = rgb_to_hsl(r, g, b);
            // Favor mid-lightness, saturated pixels for vivid ambient lighting
            if l < 0.08 || l > 0.94 {
                continue;
            }
            let vibrancy = (s * 1.4 + 0.15) * (1.0 - (l - 0.5).abs() * 1.2).max(0.1);
            let bucket = ((h * 12.0).floor() as usize) % 12;
            buckets[bucket].0 += vibrancy;
            buckets[bucket].1 += r * vibrancy;
            buckets[bucket].2 += g * vibrancy;
            buckets[bucket].3 += b * vibrancy;
        }
    }

    let mut ranked: Vec<(usize, f32, [f32; 3])> = buckets
        .iter()
        .enumerate()
        .filter(|(_, b)| b.0 > 0.01)
        .map(|(i, b)| (i, b.0, boost_vibrancy([b.1 / b.0, b.2 / b.0, b.3 / b.0])))
        .collect();

    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    if ranked.is_empty() {
        return Palette::default();
    }

    let primary = ranked[0].2;
    let secondary = ranked
        .iter()
        .find(|c| hue_dist(c.0, ranked[0].0) >= 2)
        .or_else(|| ranked.get(1))
        .map(|c| c.2)
        .unwrap_or_else(|| shift_hue(primary, 0.14));

    let accent = ranked
        .iter()
        .find(|c| hue_dist(c.0, ranked[0].0) >= 4)
        .or_else(|| ranked.get(2))
        .map(|c| c.2)
        .unwrap_or_else(|| shift_hue(primary, 0.33));

    let glow = [
        (primary[0] * 0.5 + accent[0] * 0.5).clamp(0.15, 1.0),
        (primary[1] * 0.5 + accent[1] * 0.5).clamp(0.15, 1.0),
        (primary[2] * 0.5 + accent[2] * 0.5).clamp(0.15, 1.0),
    ];

    Palette {
        primary,
        secondary,
        accent,
        glow,
    }
}

fn hue_dist(a: usize, b: usize) -> usize {
    let d = a.abs_diff(b);
    d.min(12 - d)
}

fn boost_vibrancy(rgb: [f32; 3]) -> [f32; 3] {
    let (h, s, l) = rgb_to_hsl(rgb[0], rgb[1], rgb[2]);
    let s2 = (s * 1.25).clamp(0.32, 0.95);
    let l2 = l.clamp(0.34, 0.68);
    hsl_to_rgb(h, s2, l2)
}

fn shift_hue(rgb: [f32; 3], delta: f32) -> [f32; 3] {
    let (h, s, l) = rgb_to_hsl(rgb[0], rgb[1], rgb[2]);
    hsl_to_rgb((h + delta).rem_euclid(1.0), s, l)
}

pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-5 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s < 1e-5 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [
        hue2rgb(h + 1.0 / 3.0),
        hue2rgb(h),
        hue2rgb(h - 1.0 / 3.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_dominant_color_from_solid_image() {
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 220;
            px[1] = 40;
            px[2] = 90;
            px[3] = 255;
        }
        let pal = extract_palette_from_rgba(&rgba, 16, 16);
        assert!(pal.primary[0] > pal.primary[1]);
        assert!(pal.primary[0] > 0.5);
    }
}
