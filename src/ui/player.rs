use crate::media::mpris::pretty_player_name;
use crate::media::MediaEngine;
use crate::state::{AppSettings, AudioFeatures, PlayerStyle, UiAnimations};
use crate::ui::glass::{
    bilerp_quad, paint_textured_quad, rgb_to_color32, rounded_perspective_poly, transparent_frame,
    ArtworkTextures, GlassCollector,
};
use crate::ui::icons::{icon_button, Icon};
use egui::{Align2, Color32, Context, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

#[allow(clippy::too_many_arguments)]
pub fn draw_player_widget(
    ctx: &Context,
    media: &mut MediaEngine,
    audio: &AudioFeatures,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    textures: &mut ArtworkTextures,
    glass: &mut GlassCollector,
    opacity: f32,
    settings_dirty: &mut bool,
) {
    if opacity < 0.03 {
        return;
    }

    let screen = ctx.screen_rect();
    anims.cover_index.target = media.active_queue_idx as f32;

    match settings.player_style {
        PlayerStyle::Albums => {
            draw_cover_flow(ctx, screen, media, audio, anims, textures, opacity);
            draw_transport_pill(ctx, screen, media, audio, settings, anims, textures, glass, opacity, settings_dirty);
        }
        PlayerStyle::Arc => {
            draw_arc_player(ctx, screen, media, audio, anims, textures, glass, opacity);
            draw_transport_pill(ctx, screen, media, audio, settings, anims, textures, glass, opacity, settings_dirty);
        }
        PlayerStyle::Spotlight => {
            draw_spotlight_player(ctx, screen, media, audio, anims, textures, opacity);
            draw_transport_pill(ctx, screen, media, audio, settings, anims, textures, glass, opacity, settings_dirty);
        }
        PlayerStyle::Pocket => {
            draw_transport_pill(ctx, screen, media, audio, settings, anims, textures, glass, opacity, settings_dirty);
        }
    }
}

/// True 3D Perspective 5-card Cover Flow with circular wrap-around, integrated dark-glass caption
/// footers, subtle specular rims, and pagination dots.
fn draw_cover_flow(
    ctx: &Context,
    screen: Rect,
    media: &mut MediaEngine,
    _audio: &AudioFeatures,
    anims: &UiAnimations,
    textures: &mut ArtworkTextures,
    opacity: f32,
) {
    let stage_w = (screen.width() * 0.56).clamp(520.0, 860.0);
    let stage_h = (screen.height() * 0.38).clamp(248.0, 356.0);
    let par = crate::ui::spatial_parallax(ctx);
    // Shift Cover Flow cleanly left when the Settings drawer is open so they never collide
    let settings_shift = if anims.settings_open { -112.0 } else { 0.0 };
    let center_x = screen.center().x + 24.0 + settings_shift + par.x * 10.0;
    let base_y = (screen.bottom() - 120.0 - stage_h).max(screen.height() * 0.35) + par.y * 6.0;

    let area_rect = Rect::from_min_size(
        Pos2::new(center_x - stage_w * 0.5, base_y),
        Vec2::new(stage_w, stage_h),
    );

    egui::Area::new(egui::Id::new("cover_flow_stage"))
        .fixed_pos(area_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(area_rect.size(), Sense::hover());
            let painter = ui.painter();

            let queue = media.queue.clone();
            let n = queue.len();
            if n == 0 {
                return;
            }

            let active = media.active_queue_idx;
            let split = anims.lyrics_split.value.clamp(0.0, 1.0);
            let slots: [i32; 5] = [-2, 2, -1, 1, 0];
            let mut clicked: Option<usize> = None;

            let hero_w = (stage_h * 0.78).clamp(184.0, 250.0);
            let hero_h = hero_w * 1.15;

            for rel_i in slots {
                let card_vis = if rel_i == 0 {
                    opacity
                } else {
                    opacity * (1.0 - split * 1.15).clamp(0.0, 1.0)
                };
                if card_vis < 0.02 {
                    continue;
                }

                let idx = ((active as i32 + rel_i).rem_euclid(n as i32)) as usize;
                let rel = rel_i as f32;
                let abs_d = rel.abs();
                let focus = (1.0 - abs_d * 0.34).clamp(0.32, 1.0);

                let scale = match rel_i.abs() {
                    0 => 1.02 - split * 0.04,
                    1 => 0.80,
                    _ => 0.62,
                };

                let card_w = hero_w * scale * (1.0 - abs_d * 0.16);
                let card_h = hero_h * scale;

                let x_off = match rel_i {
                    0 => -split * hero_w * 0.98,
                    -1 => -hero_w * (0.78 + split * 0.45),
                    1 => hero_w * (0.78 + split * 0.45),
                    -2 => -hero_w * (1.32 + split * 0.55),
                    _ => hero_w * (1.32 + split * 0.55),
                };

                let cx = rect.center().x + x_off;
                // Subtle curved spatial Z-arc (outer cards recede slightly lower and smaller)
                let cy = rect.center().y - 10.0 + abs_d * 8.0 + abs_d * abs_d * 3.0;

                // Deeper 3D perspective wing taper (hero tilts gently in split-lyrics mode)
                let taper = abs_d * 20.0;
                let hero_tilt = if rel_i == 0 { split * 12.0 } else { 0.0 };
                let (tl_y, tr_y, br_y, bl_y) = if rel_i < 0 {
                    (cy - card_h * 0.5 + taper, cy - card_h * 0.5, cy + card_h * 0.5, cy + card_h * 0.5 - taper)
                } else if rel_i > 0 {
                    (cy - card_h * 0.5, cy - card_h * 0.5 + taper, cy + card_h * 0.5 - taper, cy + card_h * 0.5)
                } else {
                    (
                        cy - card_h * 0.5,
                        cy - card_h * 0.5 + hero_tilt,
                        cy + card_h * 0.5 - hero_tilt,
                        cy + card_h * 0.5,
                    )
                };

                let x0 = cx - card_w * 0.5;
                let x1 = cx + card_w * 0.5;
                let corners = [
                    Pos2::new(x0, tl_y),
                    Pos2::new(x1, tr_y),
                    Pos2::new(x1, br_y),
                    Pos2::new(x0, bl_y),
                ];

                let hit_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(card_w, card_h));
                let card_resp = ui.interact(
                    hit_rect,
                    egui::Id::new(("cover_slot", rel_i, idx)),
                    Sense::click(),
                );
                if card_resp.clicked() {
                    clicked = Some(idx);
                }

                // True rounded-corner 3D perspective card shell!
                let card_poly = rounded_perspective_poly(corners, 0.085, 0.075, 5);
                let shadow_poly: Vec<Pos2> = card_poly
                    .iter()
                    .map(|p| Pos2::new(p.x, p.y + 13.0))
                    .collect();
                painter.add(egui::Shape::convex_polygon(
                    shadow_poly,
                    Color32::from_rgba_unmultiplied(0, 0, 0, ((115.0 * focus + 30.0) * card_vis) as u8),
                    Stroke::NONE,
                ));

                // Darker, more translucent smoked-glass card shell with deeper spatial drop shadow
                let bg_c = Color32::from_rgba_unmultiplied(6, 7, 10, ((196.0 * focus) * card_vis) as u8);
                painter.add(egui::Shape::convex_polygon(card_poly.clone(), bg_c, Stroke::NONE));

                // Full-bleed album artwork filling cleanly to the card's rounded edges
                let art_corners = [
                    bilerp_quad(corners, 0.012, 0.012),
                    bilerp_quad(corners, 0.988, 0.012),
                    bilerp_quad(corners, 0.988, 0.805),
                    bilerp_quad(corners, 0.012, 0.805),
                ];
                let uvs = [
                    Pos2::new(0.0, 0.0),
                    Pos2::new(1.0, 0.0),
                    Pos2::new(1.0, 1.0),
                    Pos2::new(0.0, 1.0),
                ];

                let art_bright = ((0.52 + 0.48 * focus) * 255.0) as u8;
                let tint = Color32::from_rgba_unmultiplied(
                    art_bright,
                    art_bright,
                    art_bright,
                    (255.0 * card_vis) as u8,
                );

                let art_key = queue[idx]
                    .artwork_url
                    .as_deref()
                    .unwrap_or(queue[idx].id.as_str());
                if let Some(tex) = textures.get_or_upload(ctx, media, art_key) {
                    paint_textured_quad(painter, tex.id(), art_corners, uvs, tint);
                }

                // Smooth dark bottom scrim melting artwork into the smoked glass footer
                let scrim_poly = vec![
                    bilerp_quad(corners, 0.012, 0.72),
                    bilerp_quad(corners, 0.988, 0.72),
                    bilerp_quad(corners, 0.988, 0.82),
                    bilerp_quad(corners, 0.012, 0.82),
                ];
                painter.add(egui::Shape::convex_polygon(
                    scrim_poly,
                    Color32::from_rgba_unmultiplied(10, 12, 18, ((185.0 * focus) * card_vis) as u8),
                    Stroke::NONE,
                ));

                // Title & Artist neatly seated in the bottom glass lip
                let foot_center = bilerp_quad(corners, 0.5, 0.895);
                let title_sz = if rel_i == 0 { 14.0 } else if rel_i.abs() == 1 { 11.2 } else { 9.5 };
                let artist_sz = if rel_i == 0 { 11.0 } else { 9.2 };
                let max_ch = if rel_i == 0 { 22 } else { 15 };

                painter.text(
                    Pos2::new(foot_center.x, foot_center.y - title_sz * 0.46),
                    Align2::CENTER_CENTER,
                    truncate_chars(&queue[idx].title, max_ch),
                    FontId::proportional(title_sz),
                    Color32::from_rgba_unmultiplied(252, 253, 255, ((255.0 * focus) * card_vis) as u8),
                );
                painter.text(
                    Pos2::new(foot_center.x, foot_center.y + artist_sz * 0.70),
                    Align2::CENTER_CENTER,
                    truncate_chars(&queue[idx].artist, max_ch + 2),
                    FontId::proportional(artist_sz),
                    Color32::from_rgba_unmultiplied(166, 174, 196, ((215.0 * focus) * card_vis) as u8),
                );

                // Razor-thin 1.1px iOS Liquid Glass specular rim
                let rim_alpha = if rel_i == 0 { 155.0 } else { 58.0 * focus };
                let rim_col = Color32::from_rgba_unmultiplied(255, 255, 255, (rim_alpha * card_vis) as u8);
                let mut closed = card_poly;
                if let Some(&first) = closed.first() {
                    closed.push(first);
                }
                painter.add(egui::Shape::line(closed, Stroke::new(1.1_f32, rim_col)));
            }

            // Pagination dots centered cleanly beneath the hero card
            let dots_alpha = opacity * (1.0 - split * 1.2).clamp(0.0, 1.0);
            if dots_alpha > 0.03 {
                let count = n.min(8);
                let dot_y = rect.bottom() - 4.0;
                let total_w = (count.saturating_sub(1) as f32) * 12.0;
                let dot_start_x = rect.center().x - total_w * 0.5;
                for i in 0..count {
                    let is_cur = i == active;
                    let r = if is_cur { 3.0 } else { 2.0 };
                    let c = if is_cur {
                        Color32::from_rgba_unmultiplied(237, 237, 237, (235.0 * dots_alpha) as u8)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, (72.0 * dots_alpha) as u8)
                    };
                    painter.circle_filled(Pos2::new(dot_start_x + i as f32 * 12.0, dot_y), r, c);
                }
            }

            if let Some(i) = clicked {
                media.select_queue_index(i);
            }
        });
}

/// Sleek Arc liquid-glass card with true circular-masked vinyl art, pulsing aura ring,
/// clean metadata (zero dangling dashes), and luminous audio spectrum wave.
#[allow(clippy::too_many_arguments)]
fn draw_arc_player(
    ctx: &Context,
    screen: Rect,
    media: &MediaEngine,
    audio: &AudioFeatures,
    anims: &UiAnimations,
    textures: &mut ArtworkTextures,
    glass: &mut GlassCollector,
    opacity: f32,
) {
    let w = 480.0;
    let h = 112.0;
    let bob = (anims.bob_phase * 2.0).sin() * 2.2 * anims.activity;
    let card_rect = Rect::from_min_size(
        Pos2::new(screen.center().x - w * 0.5, screen.bottom() - 222.0 + bob),
        Vec2::new(w, h),
    );

    // Register real GPU Kawase-blurred liquid glass panel!
    glass.push(
        card_rect,
        28.0,
        opacity,
        media.current_palette.glow,
        0.24,
        22.0,
        1.15,
    );

    egui::Area::new(egui::Id::new("arc_player"))
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            transparent_frame(16.0).show(ui, |ui| {
                ui.set_width(w - 32.0);
                ui.set_height(h - 32.0);
                ui.horizontal_centered(|ui| {
                    let disc_sz = 76.0;
                    let (disc_rect, _) = ui.allocate_exact_size(Vec2::splat(disc_sz), Sense::hover());
                    let painter = ui.painter();

                    // Soft pulsing aura behind circular vinyl
                    painter.circle_filled(
                        disc_rect.center(),
                        disc_sz * 0.5 + 5.0 + audio.beat_impulse * 5.0 * anims.activity,
                        rgb_to_color32(
                            media.current_palette.glow,
                            ((32.0 + audio.beat_impulse * 42.0) * opacity) as u8,
                        ),
                    );
                    // Crisp glowing ring snugly framing the circular disc
                    painter.circle_stroke(
                        disc_rect.center(),
                        disc_sz * 0.5 + 1.5,
                        Stroke::new(
                            1.8_f32,
                            rgb_to_color32(media.current_palette.glow, (195.0 * opacity) as u8),
                        ),
                    );

                    // TRUE circular-masked artwork (zero square corners!)
                    let art_key = media
                        .active_track
                        .artwork_url
                        .as_deref()
                        .unwrap_or(media.active_track.id.as_str());
                    if let Some(tex) = textures.get_or_upload_circle(ctx, media, art_key) {
                        painter.image(
                            tex.id(),
                            disc_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::from_white_alpha((255.0 * opacity) as u8),
                        );
                    }
                    // Tiny vinyl center spindle dot
                    painter.circle_filled(
                        disc_rect.center(),
                        4.2,
                        Color32::from_rgba_unmultiplied(12, 14, 20, (220.0 * opacity) as u8),
                    );
                    painter.circle_stroke(
                        disc_rect.center(),
                        4.2,
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, (75.0 * opacity) as u8)),
                    );

                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(truncate_chars(&media.active_track.title, 30))
                                .size(16.5)
                                .strong()
                                .color(Color32::from_white_alpha((252.0 * opacity) as u8)),
                        );
                        // Clean subtitle — NEVER a dangling em-dash when album is empty!
                        let sub = format_artist_album(&media.active_track.artist, &media.active_track.album);
                        ui.label(
                            RichText::new(truncate_chars(&sub, 38))
                                .size(12.0)
                                .color(Color32::from_rgba_unmultiplied(186, 196, 222, (210.0 * opacity) as u8)),
                        );
                        ui.add_space(10.0);

                        // Luminous live audio spectrum wave
                        let (wave_rect, _) = ui.allocate_exact_size(Vec2::new(330.0, 24.0), Sense::hover());
                        let wp = ui.painter();
                        let bars = 40;
                        let step = wave_rect.width() / bars as f32;
                        for b in 0..bars {
                            let norm = b as f32 / (bars - 1) as f32;
                            // Symmetric frequency envelope so peak energy sits gracefully near center
                            let band_idx = (((norm - 0.5).abs() * 2.0) * 48.0) as usize;
                            let amp = (audio.bands[band_idx.min(63)] * 1.45).min(1.0) * anims.activity;
                            let env = (1.0 - (norm - 0.5).abs() * 1.05).max(0.30);
                            let bh = (4.0 + amp * 22.0 * env).clamp(4.0, 23.0);
                            let r = Rect::from_center_size(
                                Pos2::new(wave_rect.left() + b as f32 * step + step * 0.5, wave_rect.center().y),
                                Vec2::new((step * 0.48).max(2.2), bh),
                            );
                            // Blend primary -> accent -> glow across the wave
                            let c = [
                                media.current_palette.primary[0] * (1.0 - norm) + media.current_palette.glow[0] * norm,
                                media.current_palette.primary[1] * (1.0 - norm) + media.current_palette.glow[1] * norm,
                                media.current_palette.primary[2] * (1.0 - norm) + media.current_palette.glow[2] * norm,
                            ];
                            let alpha = ((130.0 + amp * 125.0) * opacity).min(255.0) as u8;
                            wp.rect_filled(r, Rounding::same(2.0), rgb_to_color32(c, alpha));
                        }
                    });
                });
            });
        });
}

/// Spotlight hero album showcase with glowing ambient aura.
fn draw_spotlight_player(
    ctx: &Context,
    screen: Rect,
    media: &MediaEngine,
    audio: &AudioFeatures,
    anims: &UiAnimations,
    textures: &mut ArtworkTextures,
    opacity: f32,
) {
    let sz = 216.0;
    let bob = (anims.bob_phase * 2.0).sin() * 3.0 * anims.activity;
    let pos = Pos2::new(screen.center().x - sz * 0.5, screen.bottom() - 122.0 - sz + bob);

    egui::Area::new(egui::Id::new("spotlight_player"))
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(sz), Sense::hover());
            let painter = ui.painter();
            for (expand, a) in [(24.0f32, 8.0f32), (14.0, 14.0), (6.0, 22.0)] {
                painter.rect_filled(
                    rect.expand(expand + audio.beat_impulse * 4.0 * anims.activity),
                    Rounding::same(26.0 + expand * 0.5),
                    rgb_to_color32(media.current_palette.glow, (a * opacity) as u8),
                );
            }
            let art_key = media
                .active_track
                .artwork_url
                .as_deref()
                .unwrap_or(media.active_track.id.as_str());
            if let Some(tex) = textures.get_or_upload(ctx, media, art_key) {
                painter.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::from_white_alpha((255.0 * opacity) as u8),
                );
            }
            painter.rect_stroke(
                rect,
                Rounding::same(26.0),
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, (95.0 * opacity) as u8)),
            );
        });
}

/// Ultra-sleek single-row GPU liquid-glass transport pill with balanced layout and crisp vector icons.
#[allow(clippy::too_many_arguments)]
fn draw_transport_pill(
    ctx: &Context,
    screen: Rect,
    media: &mut MediaEngine,
    audio: &AudioFeatures,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    textures: &mut ArtworkTextures,
    glass: &mut GlassCollector,
    opacity: f32,
    settings_dirty: &mut bool,
) {
    let pill_w = (screen.width() * 0.44).clamp(608.0, 720.0);
    let pill_h = 56.0;
    let par = crate::ui::spatial_parallax(ctx);
    let center_x = screen.center().x + par.x * 14.0;
    let pill_rect = Rect::from_min_size(
        Pos2::new(center_x - pill_w * 0.5, screen.bottom() - 80.0 + par.y * 8.0),
        Vec2::new(pill_w, pill_h),
    );

    // Darker, more translucent smoked GPU Liquid Glass transport pill floating in foreground Z
    glass.push(
        pill_rect,
        pill_h * 0.5,
        opacity * 0.82,
        [0.0, 0.0, 0.0],
        0.0,
        28.0,
        1.0,
    );

    let icon_col = Color32::from_rgba_unmultiplied(237, 237, 237, (238.0 * opacity) as u8);
    let muted_col = Color32::from_rgba_unmultiplied(161, 161, 166, (215.0 * opacity) as u8);
    let accent_col = Color32::from_rgba_unmultiplied(10, 132, 255, (248.0 * opacity) as u8);

    egui::Area::new(egui::Id::new("transport_pill"))
        .fixed_pos(pill_rect.min)
        .show(ctx, |ui| {
            transparent_frame(8.0).show(ui, |ui| {
                ui.set_width(pill_w - 16.0);
                ui.set_height(pill_h - 16.0);

                ui.horizontal_centered(|ui| {
                    ui.add_space(4.0);

                    // Signature: quiet smoked source button with a single 8px service status dot
                    let src_btn = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    let sp = ui.painter();
                    let ring_bg = if src_btn.1.hovered() || anims.source_popup_open {
                        Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * opacity) as u8)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * opacity) as u8)
                    };
                    let dot_col = match media.active_bridge_source.as_deref() {
                        Some("Spotify") => Color32::from_rgba_unmultiplied(76, 195, 138, (245.0 * opacity) as u8),
                        Some("LastWave") => Color32::from_rgba_unmultiplied(94, 162, 255, (245.0 * opacity) as u8),
                        _ => Color32::from_rgba_unmultiplied(161, 161, 166, (235.0 * opacity) as u8),
                    };
                    sp.circle_filled(src_btn.0.center(), 12.0, ring_bg);
                    sp.circle_filled(src_btn.0.center(), 4.0, dot_col);
                    src_btn.1.clone().on_hover_text(format!(
                        "Source: {}",
                        media.active_track.source
                    ));
                    if src_btn.1.clicked() {
                        anims.source_popup_open = !anims.source_popup_open;
                    }

                    ui.add_space(4.0);

                    // Transport vector buttons: uniform 14px icons
                    if icon_button(ui, Icon::Prev, 14.0, icon_col, None, "Previous").clicked() {
                        media.previous();
                    }
                    let play_icon = if media.is_playing { Icon::Pause } else { Icon::Play };
                    if icon_button(
                        ui,
                        play_icon,
                        14.0,
                        Color32::from_rgba_unmultiplied(237, 237, 237, (255.0 * opacity) as u8),
                        Some(Color32::from_rgba_unmultiplied(255, 255, 255, (24.0 * opacity) as u8)),
                        "Play / Pause",
                    )
                    .clicked()
                    {
                        media.toggle_play_pause();
                    }
                    if icon_button(ui, Icon::Next, 14.0, icon_col, None, "Next").clicked() {
                        media.next();
                    }
                    let rep_c = if media.repeat { accent_col } else { muted_col };
                    if icon_button(ui, Icon::Repeat, 14.0, rep_c, None, "Repeat").clicked() {
                        media.toggle_repeat();
                    }

                    ui.add_space(12.0);

                    // Center: Rounded album thumbnail + Title/Artist + integrated hairline scrubber
                    let (thumb_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    let art_key = media
                        .active_track
                        .artwork_url
                        .as_deref()
                        .unwrap_or(media.active_track.id.as_str());
                    if let Some(tex) = textures.get_or_upload(ctx, media, art_key) {
                        ui.painter().image(
                            tex.id(),
                            thumb_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::from_white_alpha((255.0 * opacity) as u8),
                        );
                    }

                    ui.add_space(8.0);

                    let dur = media.active_track.duration_ms.max(1);
                    let pos_ms = media.active_track.position_ms.min(dur);
                    let frac = (pos_ms as f32 / dur as f32).clamp(0.0, 1.0);
                    let center_w = (pill_w - 418.0).clamp(185.0, 290.0);

                    ui.vertical(|ui| {
                        ui.set_width(center_w);
                        ui.add_space(1.0);
                        ui.label(
                            RichText::new(truncate_chars(&media.active_track.title, 28))
                                .size(12.5)
                                .strong()
                                .color(Color32::from_white_alpha((252.0 * opacity) as u8)),
                        );
                        let sub = format_artist_album(&media.active_track.artist, &media.active_track.album);
                        ui.label(
                            RichText::new(truncate_chars(&sub, 32))
                                .size(10.5)
                                .color(Color32::from_rgba_unmultiplied(172, 182, 208, (205.0 * opacity) as u8)),
                        );

                        ui.add_space(3.0);
                        let (bar_rect, resp) = ui.allocate_exact_size(
                            Vec2::new(center_w, 6.0),
                            Sense::click_and_drag(),
                        );
                        if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
                            let px = resp.interact_pointer_pos().unwrap().x;
                            let new_frac = ((px - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
                            media.seek_fraction(new_frac);
                        }
                        let bp = ui.painter();
                        let track_r = Rect::from_center_size(bar_rect.center(), Vec2::new(bar_rect.width(), 3.0));
                        bp.rect_filled(
                            track_r,
                            Rounding::same(2.0),
                            Color32::from_rgba_unmultiplied(255, 255, 255, (42.0 * opacity) as u8),
                        );
                        let fw = track_r.width() * frac;
                        bp.rect_filled(
                            Rect::from_min_size(track_r.min, Vec2::new(fw, 3.0)),
                            Rounding::same(2.0),
                            Color32::from_white_alpha((240.0 * opacity) as u8),
                        );
                        if resp.hovered() {
                            bp.circle_filled(
                                Pos2::new(track_r.left() + fw, track_r.center().y),
                                4.5 + audio.beat_impulse * 1.2,
                                accent_col,
                            );
                        }
                    });

                    // Right cluster: Heart, Lyrics, Style, Settings, Moon, Volume
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(4.0);

                        let vol_resp = icon_button(
                            ui,
                            Icon::Volume,
                            13.0,
                            muted_col,
                            None,
                            &format!("Volume: {}% (click to mute)", (media.volume * 100.0) as u32),
                        );
                        if vol_resp.clicked() {
                            if media.volume > 0.05 {
                                media.set_volume(0.0);
                            } else {
                                media.set_volume(0.85);
                            }
                        }

                        if icon_button(ui, Icon::Moon, 13.0, muted_col, None, "Clear Desk (M)").clicked() {
                            settings.clear_desk = !settings.clear_desk;
                            *settings_dirty = true;
                        }

                        let set_c = if anims.settings_open { accent_col } else { muted_col };
                        if icon_button(ui, Icon::Sliders, 13.0, set_c, None, "Settings (S)").clicked() {
                            anims.settings_open = !anims.settings_open;
                        }

                        if icon_button(
                            ui,
                            Icon::Layers,
                            13.0,
                            muted_col,
                            None,
                            &format!("Style: {} (click to cycle)", settings.player_style.label()),
                        )
                        .clicked()
                        {
                            let idx = PlayerStyle::ALL
                                .iter()
                                .position(|&s| s == settings.player_style)
                                .unwrap_or(0);
                            settings.player_style = PlayerStyle::ALL[(idx + 1) % PlayerStyle::ALL.len()];
                            *settings_dirty = true;
                        }

                        let lyr_c = if settings.show_lyrics { accent_col } else { muted_col };
                        if icon_button(ui, Icon::Lyrics, 13.0, lyr_c, None, "Lyrics (L)").clicked() {
                            settings.show_lyrics = !settings.show_lyrics;
                            *settings_dirty = true;
                        }

                        let track_id = media.active_track.id.clone();
                        let liked = settings.liked_tracks.contains(&track_id);
                        let hc = if liked {
                            Color32::from_rgb(255, 96, 132)
                        } else {
                            muted_col
                        };
                        if icon_button(ui, Icon::Heart(liked), 13.0, hc, None, "Like track").clicked() {
                            if liked {
                                settings.liked_tracks.remove(&track_id);
                            } else {
                                settings.liked_tracks.insert(track_id);
                            }
                            *settings_dirty = true;
                        }
                    });
                });
            });
        });

    // Source Switcher Popover right above the left edge of the transport pill (matches showcase 0:16)
    if anims.source_popup_open && opacity > 0.2 {
        let pop_w = 216.0;
        let pop_pos = Pos2::new(pill_rect.left(), pill_rect.top() - 188.0);
        let pop_resp = egui::Area::new(egui::Id::new("source_switcher_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(pop_pos)
            .show(ctx, |ui| {
                transparent_frame(12.0).show(ui, |ui| {
                    ui.set_width(pop_w - 24.0);
                    ui.label(
                        RichText::new("Music Source")
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(164, 178, 206)),
                    );
                    ui.add_space(4.0);
                    draw_source_menu(ui, media, settings, anims, settings_dirty);
                });
            });
        glass.push(
            pop_resp.response.rect,
            16.0,
            0.84 * opacity,
            [0.0, 0.0, 0.0],
            0.0,
            24.0,
            1.0,
        );
    }
}

fn format_artist_album(artist: &str, album: &str) -> String {
    let a = artist.trim();
    let al = album.trim();
    if al.is_empty() {
        a.to_string()
    } else if a.is_empty() {
        al.to_string()
    } else {
        format!("{a}  —  {al}")
    }
}

fn draw_source_menu(
    ui: &mut egui::Ui,
    media: &mut MediaEngine,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    settings_dirty: &mut bool,
) {
    let active_bridge = media.active_bridge_source.clone();
    let mpris_list = media.available_mpris.clone();

    let mut pick = |key: &str, label: &str, dot: Color32| {
        let selected = settings.preferred_source == key;
        let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(
                row,
                Rounding::same(8.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            );
        }
        p.circle_filled(Pos2::new(row.left() + 12.0, row.center().y), 6.0, dot);
        p.text(
            Pos2::new(row.left() + 26.0, row.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.2),
            if selected { Color32::WHITE } else { Color32::from_rgb(218, 224, 238) },
        );
        if selected {
            // Crisp iOS vector checkmark on the right
            let cx = row.right() - 12.0;
            let cy = row.center().y;
            let st = Stroke::new(1.7_f32, Color32::WHITE);
            p.line_segment([Pos2::new(cx - 4.0, cy), Pos2::new(cx - 1.0, cy + 3.2)], st);
            p.line_segment([Pos2::new(cx - 1.0, cy + 3.2), Pos2::new(cx + 4.5, cy - 3.2)], st);
        }
        if resp.clicked() {
            settings.preferred_source = key.into();
            media.set_preferred_source(key.into());
            *settings_dirty = true;
            anims.source_popup_open = false;
        }
    };

    let sp_label = if active_bridge.as_deref() == Some("Spotify") {
        "Spotify (Live Queue)"
    } else {
        "Spotify (Bridge / App)"
    };
    pick("auto", "Automatic", Color32::from_rgb(138, 168, 255));
    pick("spotify", sp_label, Color32::from_rgb(30, 215, 96));
    let lw_label = if active_bridge.as_deref() == Some("LastWave") {
        "LastWave (Live Queue)"
    } else {
        "LastWave (Bridge)"
    };
    pick("lastwave", lw_label, Color32::from_rgb(112, 148, 255));

    for bus in mpris_list {
        let name = pretty_player_name(&bus);
        if name.eq_ignore_ascii_case("spotify") {
            continue;
        }
        pick(&bus, &name, Color32::from_rgb(248, 124, 152));
    }
    pick("local", "Local Library", Color32::from_rgb(246, 196, 98));
    pick("demo", "Demo Showcase", Color32::from_rgb(184, 134, 255));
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
