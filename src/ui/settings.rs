use crate::media::MediaEngine;
use crate::state::{
    AppSettings, AudioFeatures, BackgroundMode, GenreFontMode, LyricStyle, PlayerStyle,
    UiAnimations,
};
use crate::ui::glass::{transparent_frame, GlassCollector};
use egui::{
    Color32, ColorImage, Context, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

const IOS_BLUE: Color32 = Color32::from_rgb(10, 132, 255);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(237, 237, 237);
const TEXT_MUTED: Color32 = Color32::from_rgb(161, 161, 166);
const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);

pub fn draw_settings_drawer(
    ctx: &Context,
    media: &mut MediaEngine,
    audio: &AudioFeatures,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    glass: &mut GlassCollector,
    settings_dirty: &mut bool,
) {
    if !anims.settings_open || settings.clear_desk {
        return;
    }

    let screen = ctx.screen_rect();
    let par = crate::ui::spatial_parallax(ctx);
    let drawer_w = 288.0f32.min(screen.width() * 0.30);

    let area_resp = egui::Area::new(egui::Id::new("settings_drawer"))
        .fixed_pos(Pos2::new(screen.right() - drawer_w - 24.0 + par.x * 12.0, 32.0 + par.y * 7.0))
        .show(ctx, |ui| {
            transparent_frame(16.0).show(ui, |ui| {
                ui.set_width(drawer_w - 32.0);
                ui.set_max_height((screen.height() - 112.0).max(360.0));

                // Top header: title + master edge light toggle + subtle close circle
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SpacialMuse")
                            .size(16.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        let bg = if cresp.hovered() {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                        };
                        ui.painter().circle_filled(cr.center(), 10.5, bg);
                        let p = ui.painter();
                        let s = 3.5;
                        let st = Stroke::new(1.4_f32, Color32::from_white_alpha(210));
                        p.line_segment([cr.center() - Vec2::splat(s), cr.center() + Vec2::splat(s)], st);
                        p.line_segment(
                            [cr.center() + Vec2::new(-s, s), cr.center() + Vec2::new(s, -s)],
                            st,
                        );
                        if cresp.clicked() {
                            anims.settings_open = false;
                        }
                        ui.add_space(6.0);
                        if ios_toggle(ui, &mut settings.edge_light_enabled) {
                            *settings_dirty = true;
                        }
                    });
                });

                ui.add_space(10.0);
                hairline_divider(ui);
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // === COLORS & LIGHT (matches showcase 0:10 & 0:23) ===
                        if ios_row_toggle(ui, "Side Visualizers", &mut settings.side_visualizer) {
                            *settings_dirty = true;
                        }
                        ui.add_space(6.0);
                        if ios_row_toggle(ui, "Use artwork colors", &mut settings.use_artwork_colors) {
                            *settings_dirty = true;
                        }

                        ui.add_space(10.0);
                        // Side-by-side Primary & Secondary circular HSV color wheels (aligned on same row!)
                        let wheel_sz = ((drawer_w - 64.0) * 0.5).clamp(96.0, 122.0);
                        ui.columns(2, |cols| {
                            cols[0].vertical_centered(|ui| {
                                ui.label(RichText::new("Primary").size(11.5).color(TEXT_MUTED));
                                ui.add_space(6.0);
                                if ios_color_wheel(
                                    ctx,
                                    ui,
                                    &mut settings.custom_primary,
                                    wheel_sz,
                                    "wheel_primary",
                                    settings.use_artwork_colors,
                                ) {
                                    settings.use_artwork_colors = false;
                                    *settings_dirty = true;
                                }
                            });
                            cols[1].vertical_centered(|ui| {
                                ui.label(RichText::new("Secondary").size(11.5).color(TEXT_MUTED));
                                ui.add_space(6.0);
                                if ios_color_wheel(
                                    ctx,
                                    ui,
                                    &mut settings.custom_secondary,
                                    wheel_sz,
                                    "wheel_secondary",
                                    settings.use_artwork_colors,
                                ) {
                                    settings.use_artwork_colors = false;
                                    *settings_dirty = true;
                                }
                            });
                        });

                        ui.add_space(10.0);
                        if ios_slider_row(ui, "Glow Intensity", &mut settings.edge_intensity, 0.2..=1.5) {
                            *settings_dirty = true;
                        }
                        ui.add_space(4.0);
                        if ios_slider_row(ui, "Edge Thickness", &mut settings.edge_thickness, 0.05..=0.30) {
                            *settings_dirty = true;
                        }

                        ui.add_space(10.0);
                        hairline_divider(ui);

                        // === COLLAPSIBLE iOS SETTINGS ROWS ===
                        ios_accordion(ui, "sec_player", "Player", |ui| {
                            if ios_segmented(
                                ui,
                                &mut settings.player_style,
                                &PlayerStyle::ALL,
                                |s| s.label(),
                            ) {
                                *settings_dirty = true;
                            }
                            ui.add_space(8.0);
                            if ios_row_toggle(ui, "Floating Queue", &mut settings.show_queue) {
                                *settings_dirty = true;
                            }
                        });

                        ios_accordion(ui, "sec_clock", "Clock", |ui| {
                            if ios_row_toggle(ui, "Show Desktop Clock", &mut settings.show_clock) {
                                *settings_dirty = true;
                            }
                        });

                        ios_accordion(ui, "sec_lyrics", "Lyrics", |ui| {
                            if ios_row_toggle(ui, "Show Synced Lyrics", &mut settings.show_lyrics) {
                                *settings_dirty = true;
                            }
                            ui.add_space(6.0);
                            if ios_segmented(
                                ui,
                                &mut settings.lyric_style,
                                &LyricStyle::ALL,
                                |s| s.label(),
                            ) {
                                *settings_dirty = true;
                            }
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for mode in GenreFontMode::ALL {
                                    let active = settings.genre_font_mode == mode;
                                    if ios_chip(ui, mode.label(), active) {
                                        settings.genre_font_mode = mode;
                                        *settings_dirty = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            if ios_chip(ui, "Fine-tune Lyric Timing...", anims.timing_popup_open) {
                                anims.timing_popup_open = !anims.timing_popup_open;
                            }
                        });

                        ios_accordion(ui, "sec_wallpaper", "Wallpaper & Media", |ui| {
                            let (bridge_text, bridge_dot) = match &media.active_bridge_source {
                                Some(src) => (
                                    format!("{src} Bridge Connected"),
                                    Color32::from_rgb(48, 209, 88),
                                ),
                                None => (
                                    format!("Bridge listening on :{}", media.bridge.port),
                                    Color32::from_rgb(142, 152, 178),
                                ),
                            };
                            ui.horizontal(|ui| {
                                let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 3.8, bridge_dot);
                                ui.label(RichText::new(bridge_text).size(11.5).color(TEXT_PRIMARY));
                            });
                            let audio_status = if audio.is_live_capture {
                                "PipeWire Monitor (Live FFT)"
                            } else {
                                "Synthetic Beat Fallback"
                            };
                            ui.label(RichText::new(audio_status).size(11.0).color(TEXT_MUTED));
                            ui.add_space(6.0);
                            if ios_segmented(
                                ui,
                                &mut settings.background_mode,
                                &BackgroundMode::ALL,
                                |m| m.label(),
                            ) {
                                *settings_dirty = true;
                            }
                            ui.add_space(6.0);
                            ui.text_edit_singleline(&mut anims.local_path_input);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ios_chip(ui, "Load Folder / Video", false) {
                                    let p = PathBuf::from(anims.local_path_input.trim());
                                    let msg = media.load_local_path(&p);
                                    if p.is_dir() {
                                        settings.last_local_dir = Some(p);
                                    } else if p.is_file() {
                                        settings.last_video_path = Some(p);
                                    }
                                    *settings_dirty = true;
                                    anims.status_toast = Some((msg, Instant::now()));
                                }
                                if ios_chip(ui, "Clear Video", false) {
                                    media.clear_manual_video();
                                    settings.last_video_path = None;
                                    *settings_dirty = true;
                                }
                            });
                        });

                        ios_accordion(ui, "sec_general", "General", |ui| {
                            if ios_row_toggle(ui, "Low-Power Idle", &mut settings.idle_throttle) {
                                *settings_dirty = true;
                            }
                        });
                    });
            });
        });

    glass.push(
        area_resp.response.rect,
        20.0,
        0.84,
        [0.0, 0.0, 0.0],
        0.0,
        28.0,
        1.0,
    );
}

fn hairline_divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, HAIRLINE);
}

/// Authentic iOS 26 pill toggle switch (38x22px, smooth animated thumb)
pub fn ios_toggle(ui: &mut Ui, on: &mut bool) -> bool {
    let desired = Vec2::new(38.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();

    let bg = Color32::from_rgba_unmultiplied(
        (58.0 + (IOS_BLUE.r() as f32 - 58.0) * t) as u8,
        (60.0 + (IOS_BLUE.g() as f32 - 60.0) * t) as u8,
        (70.0 + (IOS_BLUE.b() as f32 - 70.0) * t) as u8,
        (170.0 + 85.0 * t) as u8,
    );
    p.rect_filled(rect, Rounding::same(11.0), bg);
    p.rect_stroke(
        rect,
        Rounding::same(11.0),
        Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    let cx = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    let center = Pos2::new(cx, rect.center().y);
    p.circle_filled(center + Vec2::new(0.0, 1.0), 8.6, Color32::from_black_alpha(65));
    p.circle_filled(center, 8.5, Color32::WHITE);
    changed
}

fn ios_row_toggle(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.5).color(TEXT_PRIMARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = ios_toggle(ui, on);
        });
    });
    changed
}

fn ios_slider_row(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.5).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{:.0}%", ((*value - *range.start()) / (*range.end() - *range.start())).clamp(0.0, 1.0) * 100.0))
                    .size(11.0)
                    .color(TEXT_MUTED),
            );
        });
    });
    ios_slider(ui, value, range)
}

fn ios_slider(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click_and_drag());
    let mut changed = false;
    let min = *range.start();
    let max = *range.end();

    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        let px = resp.interact_pointer_pos().unwrap().x;
        let frac = ((px - (rect.left() + 7.0)) / (rect.width() - 14.0).max(1.0)).clamp(0.0, 1.0);
        *value = min + frac * (max - min);
        changed = true;
    }

    let frac = ((*value - min) / (max - min).max(0.0001)).clamp(0.0, 1.0);
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 4.0, 4.0));
    let p = ui.painter();
    p.rect_filled(track, Rounding::same(2.0), Color32::from_rgba_unmultiplied(255, 255, 255, 34));

    let fill_w = (track.width() * frac).max(4.0);
    let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, 4.0));
    p.rect_filled(fill, Rounding::same(2.0), IOS_BLUE);

    let thumb_x = track.left() + track.width() * frac;
    let tc = Pos2::new(thumb_x, rect.center().y);
    p.circle_filled(tc + Vec2::new(0.0, 1.0), 7.2, Color32::from_black_alpha(95));
    p.circle_filled(tc, 6.8, Color32::WHITE);
    changed
}

fn ios_accordion(ui: &mut Ui, id_str: &str, title: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(id_str);
    let mut open = ui.data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(
            rect,
            Rounding::same(8.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 14),
        );
    }
    p.text(
        Pos2::new(rect.left() + 4.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        TEXT_PRIMARY,
    );
    // Crisp vector chevron (> closed, v open)
    let cx = rect.right() - 10.0;
    let cy = rect.center().y;
    let st = Stroke::new(1.5_f32, TEXT_MUTED);
    if open {
        p.line_segment([Pos2::new(cx - 4.0, cy - 2.0), Pos2::new(cx, cy + 2.5)], st);
        p.line_segment([Pos2::new(cx, cy + 2.5), Pos2::new(cx + 4.0, cy - 2.0)], st);
    } else {
        p.line_segment([Pos2::new(cx - 2.0, cy - 4.0), Pos2::new(cx + 2.5, cy)], st);
        p.line_segment([Pos2::new(cx + 2.5, cy), Pos2::new(cx - 2.0, cy + 4.0)], st);
    }

    if open {
        ui.add_space(4.0);
        ui.indent(id_str, |ui| {
            body(ui);
        });
        ui.add_space(8.0);
    }
    hairline_divider(ui);
}

fn ios_segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    options: &[T],
    label: impl Fn(T) -> &'static str,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(Vec2::new(total_w, 28.0), Sense::hover());
    ui.painter().rect_filled(
        outer,
        Rounding::same(9.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
    );
    let seg_w = (outer.width() - 4.0) / options.len().max(1) as f32;
    for (i, &opt) in options.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(outer.left() + 2.0 + i as f32 * seg_w, outer.top() + 2.0),
            Vec2::new(seg_w, 24.0),
        );
        let resp = ui.interact(r, ui.id().with(("seg", i)), Sense::click());
        let active = *current == opt;
        if active {
            ui.painter().rect_filled(
                r,
                Rounding::same(7.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 38),
            );
        }
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            label(opt),
            egui::FontId::proportional(11.0),
            if active { Color32::WHITE } else { TEXT_MUTED },
        );
        if resp.clicked() && !active {
            *current = opt;
            changed = true;
        }
    }
    changed
}

fn ios_chip(ui: &mut Ui, label: &str, active: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), egui::FontId::proportional(11.0), Color32::WHITE);
    let sz = Vec2::new(galley.size().x + 16.0, 24.0);
    let (r, resp) = ui.allocate_exact_size(sz, Sense::click());
    let bg = if active {
        IOS_BLUE
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 30)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    };
    ui.painter().rect_filled(r, Rounding::same(8.0), bg);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        if active { Color32::WHITE } else { TEXT_PRIMARY },
    );
    resp.clicked()
}

/// Interactive iOS-style circular HSV color wheel + brightness bar (matches showcase 0:10 & 0:23)
fn ios_color_wheel(
    ctx: &Context,
    ui: &mut Ui,
    rgb: &mut [f32; 3],
    diameter: f32,
    id: &str,
    dimmed: bool,
) -> bool {
    let tex = get_or_create_wheel_texture(ctx);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click_and_drag());
    let (mut h, mut s, mut v) = rgb_to_hsv(rgb[0], rgb[1], rgb[2]);
    let mut changed = false;

    let radius = diameter * 0.5;
    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        let pos = resp.interact_pointer_pos().unwrap();
        let d = pos - rect.center();
        let dist = (d.length() / radius).clamp(0.0, 1.0);
        let mut ang = d.y.atan2(d.x) / std::f32::consts::TAU;
        if ang < 0.0 {
            ang += 1.0;
        }
        h = ang;
        s = dist;
        if v < 0.25 {
            v = 0.92;
        }
        *rgb = hsv_to_rgb(h, s, v);
        changed = true;
    }

    let alpha = if dimmed { 145 } else { 255 };
    let p = ui.painter();
    p.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::from_white_alpha(alpha),
    );
    p.circle_stroke(
        rect.center(),
        radius - 0.5,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, if dimmed { 30 } else { 65 })),
    );

    // Reticle thumb showing current Hue/Saturation
    let angle = h * std::f32::consts::TAU;
    let thumb = rect.center() + Vec2::new(angle.cos(), angle.sin()) * (s * (radius - 6.0));
    let cur_col = Color32::from_rgb(
        (rgb[0] * 255.0) as u8,
        (rgb[1] * 255.0) as u8,
        (rgb[2] * 255.0) as u8,
    );
    p.circle_filled(thumb, 7.0, cur_col);
    p.circle_stroke(thumb, 7.0, Stroke::new(2.0_f32, Color32::from_white_alpha(alpha)));

    ui.add_space(6.0);
    // Compact brightness bar below wheel
    let (br, bresp) = ui.allocate_exact_size(Vec2::new(diameter, 12.0), Sense::click_and_drag());
    let _ = id;
    if (bresp.clicked() || bresp.dragged()) && bresp.interact_pointer_pos().is_some() {
        let px = bresp.interact_pointer_pos().unwrap().x;
        v = ((px - br.left()) / br.width().max(1.0)).clamp(0.15, 1.0);
        *rgb = hsv_to_rgb(h, s, v);
        changed = true;
    }
    let bp = ui.painter();
    let track = Rect::from_center_size(br.center(), Vec2::new(br.width(), 4.0));
    bp.rect_filled(track, Rounding::same(2.0), Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    let fw = (track.width() * v).max(4.0);
    bp.rect_filled(
        Rect::from_min_size(track.min, Vec2::new(fw, 4.0)),
        Rounding::same(2.0),
        cur_col,
    );
    let bx = track.left() + track.width() * v;
    bp.circle_filled(Pos2::new(bx, br.center().y), 5.2, Color32::from_white_alpha(alpha));

    changed
}

fn get_or_create_wheel_texture(ctx: &Context) -> TextureHandle {
    static WHEEL_PIXELS: OnceLock<Vec<u8>> = OnceLock::new();
    let sz = 128usize;
    let pixels = WHEEL_PIXELS.get_or_init(|| {
        let mut rgba = vec![0u8; sz * sz * 4];
        let half = sz as f32 * 0.5;
        for y in 0..sz {
            for x in 0..sz {
                let dx = (x as f32 + 0.5 - half) / half;
                let dy = (y as f32 + 0.5 - half) / half;
                let r = (dx * dx + dy * dy).sqrt();
                let aa = ((1.0 - r) * half).clamp(0.0, 1.0);
                if aa > 0.0 {
                    let mut h = dy.atan2(dx) / std::f32::consts::TAU;
                    if h < 0.0 {
                        h += 1.0;
                    }
                    let [cr, cg, cb] = hsv_to_rgb(h, r.min(1.0), 1.0);
                    let idx = (y * sz + x) * 4;
                    rgba[idx] = (cr * 255.0) as u8;
                    rgba[idx + 1] = (cg * 255.0) as u8;
                    rgba[idx + 2] = (cb * 255.0) as u8;
                    rgba[idx + 3] = (aa * 255.0) as u8;
                }
            }
        }
        rgba
    });
    let img = ColorImage::from_rgba_unmultiplied([sz, sz], pixels);
    ctx.load_texture("ios_hsv_wheel", img, TextureOptions::LINEAR)
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max <= 0.0001 { 0.0 } else { d / max };
    let h = if d <= 0.0001 {
        0.0
    } else if (max - r).abs() < 1e-5 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}
