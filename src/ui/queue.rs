use crate::media::MediaEngine;
use crate::state::{AudioFeatures, UiAnimations};
use crate::ui::glass::{ArtworkTextures, GlassCollector};
use egui::{Align2, Color32, Context, FontId, Pos2, Rect, Rounding, Sense, Vec2};

/// Quiet floating queue rail: inactive tracks sit cleanly over the dark backdrop,
/// while the active track rests on a smoked graphite Liquid Glass card (4px grid, no aimless bobbing).
pub fn draw_queue_rail(
    ctx: &Context,
    media: &mut MediaEngine,
    audio: &AudioFeatures,
    anims: &mut UiAnimations,
    textures: &mut ArtworkTextures,
    glass: &mut GlassCollector,
    opacity: f32,
) {
    if opacity < 0.03 {
        return;
    }

    let screen = ctx.screen_rect();
    let par = crate::ui::spatial_parallax(ctx);
    let rail_w = 256.0_f32.min(screen.width() * 0.22);
    let left_x = 32.0_f32 + par.x * 7.0;
    let top_y = (screen.height() * 0.34).clamp(200.0, 320.0) + par.y * 5.0;

    egui::Area::new(egui::Id::new("queue_rail"))
        .fixed_pos(Pos2::new(left_x, top_y))
        .show(ctx, |ui| {
            ui.set_width(rail_w);

            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Continue playing")
                            .size(14.0)
                            .color(Color32::from_rgba_unmultiplied(237, 237, 237, (238.0 * opacity) as u8)),
                    );
                    ui.label(
                        egui::RichText::new(format!("Up next on {}", media.active_track.source))
                            .size(12.0)
                            .color(Color32::from_rgba_unmultiplied(122, 122, 130, (215.0 * opacity) as u8)),
                    );
                });
            });

            ui.add_space(12.0);

            let queue_snapshot = media.queue.clone();
            let active_idx = media.active_queue_idx;
            let mut clicked_idx: Option<usize> = None;

            for (idx, track) in queue_snapshot.iter().take(7).enumerate() {
                let is_active = idx == active_idx;
                let row_h = if is_active { 56.0 } else { 48.0 };
                let (base_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(rail_w, row_h), Sense::click());
                if resp.clicked() {
                    clicked_idx = Some(idx);
                }

                // Curved spatial wing: active card steps forward in Z, trailing items curve softly inward
                let dist = (idx as i32 - active_idx as i32).abs() as f32;
                let x_curve = if is_active { 8.0 } else { -dist.powf(1.15) * 2.5 };
                let rect = base_rect.translate(Vec2::new(x_curve, 0.0));

                let painter = ui.painter();

                if is_active {
                    // Darker, more translucent spatial smoked glass floating forward in Z
                    glass.push(rect, 16.0, opacity * 0.84, [0.0, 0.0, 0.0], 0.0, 24.0, 1.0);
                } else if resp.hovered() {
                    painter.rect_filled(
                        rect,
                        Rounding::same(12.0),
                        Color32::from_rgba_unmultiplied(255, 255, 255, (12.0 * opacity) as u8),
                    );
                }

                let thumb_size = 36.0;
                let thumb_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + 8.0, rect.center().y - thumb_size * 0.5),
                    Vec2::splat(thumb_size),
                );
                let art_key = track
                    .artwork_url
                    .as_deref()
                    .unwrap_or(track.id.as_str());
                if let Some(tex) = textures.get_or_upload(ctx, media, art_key) {
                    painter.image(
                        tex.id(),
                        thumb_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha(
                            ((if is_active { 255.0 } else { 215.0 }) * opacity) as u8,
                        ),
                    );
                } else {
                    painter.rect_filled(
                        thumb_rect,
                        Rounding::same(8.0),
                        Color32::from_rgba_unmultiplied(36, 36, 40, (220.0 * opacity) as u8),
                    );
                }

                let text_x = thumb_rect.right() + 12.0;
                let title_col = if is_active {
                    Color32::from_rgba_unmultiplied(237, 237, 237, (255.0 * opacity) as u8)
                } else {
                    Color32::from_rgba_unmultiplied(208, 208, 212, (215.0 * opacity) as u8)
                };
                let artist_col = if is_active {
                    Color32::from_rgba_unmultiplied(161, 161, 166, (235.0 * opacity) as u8)
                } else {
                    Color32::from_rgba_unmultiplied(122, 122, 130, (190.0 * opacity) as u8)
                };

                painter.text(
                    Pos2::new(text_x, rect.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    truncate_chars(&track.title, 20),
                    FontId::proportional(if is_active { 13.0 } else { 12.5 }),
                    title_col,
                );
                painter.text(
                    Pos2::new(text_x, rect.center().y + 8.0),
                    Align2::LEFT_CENTER,
                    truncate_chars(&track.artist, 22),
                    FontId::proportional(12.0),
                    artist_col,
                );

                // Quiet neutral 3-bar live audio indicator on active row
                if is_active {
                    let eq_x = rect.right() - 20.0;
                    let eq_base = rect.center().y + 6.0;
                    for b in 0..3 {
                        let band_v = audio.bands[b * 6 + 2];
                        let h = (3.0 + band_v * 11.0 * anims.activity).clamp(3.0, 14.0);
                        let bx = eq_x + b as f32 * 4.0;
                        let bar = Rect::from_min_max(
                            Pos2::new(bx, eq_base - h),
                            Pos2::new(bx + 2.0, eq_base),
                        );
                        painter.rect_filled(
                            bar,
                            Rounding::same(1.0),
                            Color32::from_rgba_unmultiplied(237, 237, 237, (200.0 * opacity) as u8),
                        );
                    }
                }

                ui.add_space(4.0);
            }

            if let Some(i) = clicked_idx {
                media.select_queue_index(i);
            }
        });
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
