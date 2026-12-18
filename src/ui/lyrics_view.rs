use crate::fonts::font_family_for_genre;
use crate::lyrics::active_lyric_index;
use crate::media::MediaEngine;
use crate::state::{AppSettings, AudioFeatures, LyricStyle, UiAnimations};
use crate::ui::glass::{glass_frame, rgb_to_color32};
use egui::{Align2, Color32, Context, FontId, Pos2, Rect, Sense, Vec2};

pub fn draw_lyrics_stage(
    ctx: &Context,
    media: &MediaEngine,
    audio: &AudioFeatures,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    settings_dirty: &mut bool,
) {
    let split = anims.lyrics_split.value.clamp(0.0, 1.0);
    if split < 0.03 && !settings.clear_desk {
        return;
    }
    let stage_alpha = if settings.clear_desk { 1.0 } else { split };

    let lyrics = media.lyrics.lock().unwrap().clone();
    let screen = ctx.screen_rect();

    // Split Lyrics Stage: sits right BESIDE the tilted hero album card (matching the video!)
    let (stage_rect, align_left) = if settings.clear_desk {
        let w = (screen.width() * 0.62).clamp(480.0, 960.0);
        let h = (screen.height() * 0.52).clamp(300.0, 480.0);
        (
            Rect::from_min_size(
                Pos2::new(screen.center().x - w * 0.5, (screen.height() - h) * 0.46),
                Vec2::new(w, h),
            ),
            false,
        )
    } else {
        let w = (screen.width() * 0.44).clamp(420.0, 700.0);
        let h = (screen.height() * 0.40).clamp(240.0, 380.0);
        let left_x = screen.center().x - 16.0;
        let top_y = (screen.bottom() - 122.0 - h).max(screen.height() * 0.34);
        (Rect::from_min_size(Pos2::new(left_x, top_y), Vec2::new(w, h)), true)
    };

    let track_key = format!("{}::{}", media.active_track.artist, media.active_track.title);
    let offset_ms = *settings.timing_offsets_ms.get(&track_key).unwrap_or(&0);
    let active_idx = active_lyric_index(&lyrics.lines, media.active_track.position_ms, offset_ms);

    if let Some(idx) = active_idx {
        anims.lyric_scroll.target = idx as f32;
    } else {
        anims.lyric_scroll.target = 0.0;
    }

    let font_family = font_family_for_genre(&media.active_track.genre, settings.genre_font_mode);

    egui::Area::new(egui::Id::new("lyrics_stage"))
        .fixed_pos(stage_rect.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(stage_rect.size(), Sense::click());
            if resp.secondary_clicked() {
                anims.timing_popup_open = !anims.timing_popup_open;
            }

            let painter = ui.painter_at(rect);

            if lyrics.loading {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Syncing lyrics...",
                    FontId::new(20.0, font_family.clone()),
                    Color32::from_rgba_unmultiplied(210, 220, 240, 145),
                );
                return;
            }

            if lyrics.lines.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Instrumental",
                    FontId::new(22.0, font_family.clone()),
                    Color32::from_rgba_unmultiplied(210, 220, 240, 110),
                );
                return;
            }

            let scroll = anims.lyric_scroll.value;
            let center_y = rect.center().y;
            let line_spacing = 58.0;

            for (i, line) in lyrics.lines.iter().enumerate() {
                let rel = i as f32 - scroll;
                if rel.abs() > 2.4 {
                    continue;
                }

                let dist = rel.abs();
                let focus = (1.0 - (dist / 1.50).clamp(0.0, 1.0)).powf(1.65);

                let (y_off, x_off, size) = match settings.lyric_style {
                    LyricStyle::Rise => {
                        let rise = rel * line_spacing;
                        let sz = 21.0 + focus * 24.0 + focus * audio.beat_impulse * 2.5 * anims.activity;
                        (rise, 0.0, sz)
                    }
                    LyricStyle::Fisheye => {
                        let curved = rel * line_spacing * (1.0 - dist * 0.10);
                        let sz = 16.0 + focus * 30.0 + focus * audio.beat_impulse * 3.2 * anims.activity;
                        (curved, 0.0, sz)
                    }
                    LyricStyle::Wave => {
                        let wave_x = (anims.bob_phase * 2.0 + i as f32 * 0.9).sin() * 16.0 * (1.0 - focus * 0.4) * anims.activity;
                        let sz = 21.0 + focus * 23.0;
                        (rel * line_spacing, wave_x, sz)
                    }
                    LyricStyle::Karaoke => {
                        let sz = 22.0 + focus * 22.0;
                        (rel * line_spacing, 0.0, sz)
                    }
                };

                let y = center_y + y_off;
                if y < rect.top() + 8.0 || y > rect.bottom() - 8.0 {
                    continue;
                }

                let alpha = ((0.14 + focus * 0.86) * 255.0 * stage_alpha) as u8;
                let text_col = if focus > 0.65 {
                    if settings.lyric_style == LyricStyle::Karaoke {
                        rgb_to_color32(media.current_palette.glow, alpha)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
                    }
                } else {
                    Color32::from_rgba_unmultiplied(206, 214, 236, alpha)
                };

                let (pos, align) = if align_left {
                    (Pos2::new(rect.left() + 12.0 + x_off, y), Align2::LEFT_CENTER)
                } else {
                    (Pos2::new(rect.center().x + x_off, y), Align2::CENTER_CENTER)
                };
                // Fit font size cleanly to the available stage width so long lines never clip
                let chars = line.text.chars().count().max(1) as f32;
                let max_text_w = (rect.width() - 32.0).max(160.0);
                let max_sz_for_w = (max_text_w / (chars * 0.54)).clamp(14.0, 48.0);
                let fit_size = size.min(max_sz_for_w);

                // Single soft dark drop shadow for crisp contrast over video (no ghosting double-glow)
                if focus > 0.35 {
                    painter.text(
                        pos + Vec2::new(0.0, 2.0),
                        align,
                        &line.text,
                        FontId::new(fit_size, font_family.clone()),
                        Color32::from_rgba_unmultiplied(0, 0, 0, (140.0 * focus * stage_alpha) as u8),
                    );
                }

                let galley = painter.text(
                    pos,
                    align,
                    &line.text,
                    FontId::new(fit_size, font_family.clone()),
                    text_col,
                );

                // Quiet secondary parenthetical adlib beside main lyric line
                if let Some(ref adlib) = line.adlib {
                    let adlib_pos = Pos2::new(
                        galley.right() + 12.0,
                        y - 4.0,
                    );
                    if adlib_pos.x < rect.right() - 16.0 {
                        let ad_col = Color32::from_rgba_unmultiplied(
                            161,
                            161,
                            166,
                            ((0.30 + focus * 0.65) * 255.0 * stage_alpha) as u8,
                        );
                        painter.text(
                            adlib_pos,
                            Align2::LEFT_CENTER,
                            adlib,
                            FontId::new((fit_size * 0.46).max(12.0), font_family.clone()),
                            ad_col,
                        );
                    }
                }
            }
        });

    if anims.timing_popup_open && !settings.clear_desk {
        egui::Area::new(egui::Id::new("lyric_timing_nudge"))
            .fixed_pos(Pos2::new(stage_rect.center().x - 145.0, stage_rect.bottom() - 8.0))
            .show(ctx, |ui| {
                glass_frame(0.95, 14.0, 10.0, Some(media.current_palette)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Timing:").size(11.5).strong());
                        let mut changed = false;
                        let mut next_offset = offset_ms;
                        if ui.small_button("-250ms").clicked() {
                            next_offset -= 250;
                            changed = true;
                        }
                        if ui.small_button("-50ms").clicked() {
                            next_offset -= 50;
                            changed = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{next_offset:+}ms"))
                                .size(11.5)
                                .monospace(),
                        );
                        if ui.small_button("+50ms").clicked() {
                            next_offset += 50;
                            changed = true;
                        }
                        if ui.small_button("+250ms").clicked() {
                            next_offset += 250;
                            changed = true;
                        }
                        if ui.small_button("Reset").clicked() {
                            next_offset = 0;
                            changed = true;
                        }
                        if ui.small_button("×").clicked() {
                            anims.timing_popup_open = false;
                        }
                        if changed {
                            settings.timing_offsets_ms.insert(track_key, next_offset);
                            *settings_dirty = true;
                        }
                    });
                });
            });
    }
}
