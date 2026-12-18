use egui::{Color32, Painter, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Repeat,
    Heart(bool),
    Lyrics,
    Sliders,
    Moon,
    Volume,
    Layers,
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    active_bg: Option<Color32>,
    tooltip: &str,
) -> egui::Response {
    let hit = Vec2::splat(size + 14.0);
    let (rect, resp) = ui.allocate_exact_size(hit, Sense::click());
    let painter = ui.painter();

    if let Some(bg) = active_bg {
        painter.circle_filled(rect.center(), hit.x * 0.48, bg);
    } else if resp.hovered() {
        painter.circle_filled(
            rect.center(),
            hit.x * 0.48,
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
    }

    let c = if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, color.a().max(240))
    } else {
        color
    };

    paint_icon(
        painter,
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(size)),
        c,
    );
    resp.on_hover_text(tooltip)
}

pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let r = rect.width().min(rect.height()) * 0.5;
    let sw = (r * 0.21).clamp(1.4, 2.1);
    let stroke = Stroke::new(sw, color);

    match icon {
        Icon::Play => {
            // Optically centered right-pointing triangle
            let pts = vec![
                Pos2::new(cx - r * 0.42, cy - r * 0.68),
                Pos2::new(cx - r * 0.42, cy + r * 0.68),
                Pos2::new(cx + r * 0.72, cy),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bw = r * 0.34;
            let bh = r * 1.26;
            let gap = r * 0.24;
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(cx - gap - bw * 0.5, cy), Vec2::new(bw, bh)),
                Rounding::same(2.0),
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(cx + gap + bw * 0.5, cy), Vec2::new(bw, bh)),
                Rounding::same(2.0),
                color,
            );
        }
        Icon::Prev => {
            let tri1 = vec![
                Pos2::new(cx + r * 0.05, cy - r * 0.54),
                Pos2::new(cx + r * 0.05, cy + r * 0.54),
                Pos2::new(cx - r * 0.66, cy),
            ];
            let tri2 = vec![
                Pos2::new(cx + r * 0.72, cy - r * 0.54),
                Pos2::new(cx + r * 0.72, cy + r * 0.54),
                Pos2::new(cx + r * 0.02, cy),
            ];
            painter.add(egui::Shape::convex_polygon(tri1, color, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(tri2, color, Stroke::NONE));
        }
        Icon::Next => {
            let tri1 = vec![
                Pos2::new(cx - r * 0.72, cy - r * 0.54),
                Pos2::new(cx - r * 0.72, cy + r * 0.54),
                Pos2::new(cx - r * 0.02, cy),
            ];
            let tri2 = vec![
                Pos2::new(cx - r * 0.05, cy - r * 0.54),
                Pos2::new(cx - r * 0.05, cy + r * 0.54),
                Pos2::new(cx + r * 0.66, cy),
            ];
            painter.add(egui::Shape::convex_polygon(tri1, color, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(tri2, color, Stroke::NONE));
        }
        Icon::Repeat => {
            // Proper Apple-style two-part loop with opposing arrowheads
            let w = r * 0.72;
            let h = r * 0.44;
            // Top path going right
            let top = vec![
                Pos2::new(cx - w, cy - h * 0.15),
                Pos2::new(cx - w, cy - h),
                Pos2::new(cx + w * 0.85, cy - h),
            ];
            painter.add(egui::Shape::line(top, stroke));
            let arr_top = vec![
                Pos2::new(cx + w * 0.55, cy - h - r * 0.28),
                Pos2::new(cx + w * 1.05, cy - h),
                Pos2::new(cx + w * 0.55, cy - h + r * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(arr_top, color, Stroke::NONE));

            // Bottom path going left
            let bot = vec![
                Pos2::new(cx + w, cy + h * 0.15),
                Pos2::new(cx + w, cy + h),
                Pos2::new(cx - w * 0.85, cy + h),
            ];
            painter.add(egui::Shape::line(bot, stroke));
            let arr_bot = vec![
                Pos2::new(cx - w * 0.55, cy + h - r * 0.28),
                Pos2::new(cx - w * 1.05, cy + h),
                Pos2::new(cx - w * 0.55, cy + h + r * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(arr_bot, color, Stroke::NONE));
        }
        Icon::Heart(filled) => {
            let top_y = cy - r * 0.22;
            let lobe_r = r * 0.36;
            let left_c = Pos2::new(cx - r * 0.32, top_y);
            let right_c = Pos2::new(cx + r * 0.32, top_y);
            let tip = Pos2::new(cx, cy + r * 0.68);
            if filled {
                painter.circle_filled(left_c, lobe_r, color);
                painter.circle_filled(right_c, lobe_r, color);
                let tri = vec![
                    Pos2::new(cx - r * 0.66, top_y + r * 0.08),
                    Pos2::new(cx + r * 0.66, top_y + r * 0.08),
                    tip,
                ];
                painter.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
            } else {
                let pts = vec![
                    tip,
                    Pos2::new(cx - r * 0.66, top_y + r * 0.08),
                    Pos2::new(cx - r * 0.66, top_y - r * 0.18),
                    Pos2::new(cx - r * 0.44, top_y - r * 0.38),
                    Pos2::new(cx - r * 0.14, top_y - r * 0.34),
                    Pos2::new(cx, top_y - r * 0.08),
                    Pos2::new(cx + r * 0.14, top_y - r * 0.34),
                    Pos2::new(cx + r * 0.44, top_y - r * 0.38),
                    Pos2::new(cx + r * 0.66, top_y - r * 0.18),
                    Pos2::new(cx + r * 0.66, top_y + r * 0.08),
                    tip,
                ];
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
        Icon::Lyrics => {
            let bubble = Rect::from_center_size(
                Pos2::new(cx, cy - r * 0.06),
                Vec2::new(r * 1.44, r * 1.12),
            );
            painter.rect_stroke(bubble, Rounding::same(r * 0.32), stroke);
            painter.line_segment(
                [
                    Pos2::new(cx - r * 0.36, cy - r * 0.22),
                    Pos2::new(cx + r * 0.36, cy - r * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(cx - r * 0.36, cy + r * 0.10),
                    Pos2::new(cx + r * 0.14, cy + r * 0.10),
                ],
                stroke,
            );
        }
        Icon::Sliders => {
            for (x_off, knob_y) in [(-0.48, 0.22), (0.0, -0.28), (0.48, 0.14)] {
                let x = cx + r * x_off;
                painter.line_segment(
                    [Pos2::new(x, cy - r * 0.62), Pos2::new(x, cy + r * 0.62)],
                    stroke,
                );
                painter.circle_filled(Pos2::new(x, cy + r * knob_y), r * 0.20, color);
            }
        }
        Icon::Moon => {
            // Exact non-self-intersecting crescent moon strip
            let outer_r = r * 0.78;
            let steps = 20;
            let mut mesh = egui::epaint::Mesh::default();
            let a_start = -0.32 * PI;
            let a_end = 1.18 * PI;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let a = a_start + (a_end - a_start) * t;
                let p_out = Pos2::new(cx + a.cos() * outer_r, cy + a.sin() * outer_r);
                // Smooth crescent thickness peaking at the belly (t=0.5) and tapering cleanly to 0 at both tips
                let thickness = (t * PI).sin().powf(0.85) * (r * 0.44);
                let nx = -a.cos();
                let ny = -a.sin();
                let p_in = Pos2::new(p_out.x + nx * thickness, p_out.y + ny * thickness);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: p_out,
                    uv: egui::epaint::WHITE_UV,
                    color,
                });
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: p_in,
                    uv: egui::epaint::WHITE_UV,
                    color,
                });
            }
            for i in 0..steps as u32 {
                let v = i * 2;
                mesh.indices.extend_from_slice(&[v, v + 1, v + 2, v + 1, v + 3, v + 2]);
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        Icon::Volume => {
            let spk = vec![
                Pos2::new(cx - r * 0.68, cy - r * 0.24),
                Pos2::new(cx - r * 0.28, cy - r * 0.24),
                Pos2::new(cx + r * 0.08, cy - r * 0.58),
                Pos2::new(cx + r * 0.08, cy + r * 0.58),
                Pos2::new(cx - r * 0.28, cy + r * 0.24),
                Pos2::new(cx - r * 0.68, cy + r * 0.24),
            ];
            painter.add(egui::Shape::convex_polygon(spk, color, Stroke::NONE));
            for wr in [0.40, 0.68] {
                let mut arc = Vec::with_capacity(7);
                for i in 0..=6 {
                    let a = -0.62 + (i as f32 / 6.0) * 1.24;
                    arc.push(Pos2::new(
                        cx + r * 0.08 + a.cos() * r * wr,
                        cy + a.sin() * r * wr,
                    ));
                }
                painter.add(egui::Shape::line(arc, stroke));
            }
        }
        Icon::Layers => {
            let r1 = Rect::from_center_size(Pos2::new(cx - r * 0.16, cy - r * 0.14), Vec2::splat(r * 0.92));
            let r2 = Rect::from_center_size(Pos2::new(cx + r * 0.16, cy + r * 0.14), Vec2::splat(r * 0.92));
            painter.rect_stroke(
                r2,
                Rounding::same(2.6),
                Stroke::new(
                    1.3_f32,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), color.a() / 2),
                ),
            );
            painter.rect_stroke(r1, Rounding::same(2.6), stroke);
        }
    }
}
