pub mod glass;
pub mod icons;
pub mod lyrics_view;
pub mod player;
pub mod queue;
pub mod settings;

use crate::fonts::FONT_CLOCK_THIN;
use crate::media::MediaEngine;
use crate::state::{AppSettings, AudioFeatures, PlayerStyle, UiAnimations};
use crate::ui::glass::{transparent_frame, ArtworkTextures, GlassCollector};
use egui::{Align2, Color32, Context, FontFamily, FontId, Key, Pos2, RichText};
use std::sync::Mutex;
use std::time::Instant;

#[allow(clippy::too_many_arguments)]
pub fn draw_desktop_ui(
    ctx: &Context,
    media: &mut MediaEngine,
    audio: &AudioFeatures,
    settings: &mut AppSettings,
    anims: &mut UiAnimations,
    textures: &mut ArtworkTextures,
    glass: &mut GlassCollector,
    dt: f32,
) -> bool {
    let mut settings_dirty = false;

    // Step smooth animations & springs
    let target_activity = if media.is_playing { 1.0 } else { 0.0 };
    let decay_rate = if media.is_playing { 4.2 } else { 2.2 };
    anims.activity += (target_activity - anims.activity) * (dt * decay_rate).min(1.0);
    if anims.activity > 0.01 {
        anims.bob_phase += dt * (0.9 + audio.energy * 0.45);
    }

    anims.chrome_opacity.target = if settings.clear_desk { 0.0 } else { 1.0 };
    anims.chrome_opacity.step(dt);
    anims.cover_index.step(dt);
    anims.lyric_scroll.step(dt);
    anims.lyrics_split.target = if settings.show_lyrics { 1.0 } else { 0.0 };
    anims.lyrics_split.step(dt);

    let chrome_alpha = anims.chrome_opacity.value.clamp(0.0, 1.0);

    // Keyboard shortcuts (ignored while typing into the path input)
    if !ctx.wants_keyboard_input() {
        ctx.input(|i| {
            if i.key_pressed(Key::Space) {
                media.toggle_play_pause();
            }
            if i.key_pressed(Key::ArrowRight) {
                media.next();
            }
            if i.key_pressed(Key::ArrowLeft) {
                media.previous();
            }
            if i.key_pressed(Key::M) {
                settings.clear_desk = !settings.clear_desk;
                settings_dirty = true;
            }
            if i.key_pressed(Key::S) {
                anims.settings_open = !anims.settings_open;
            }
            if i.key_pressed(Key::L) {
                settings.show_lyrics = !settings.show_lyrics;
                settings_dirty = true;
            }
            if i.key_pressed(Key::Q) {
                settings.show_queue = !settings.show_queue;
                settings_dirty = true;
            }
            if i.key_pressed(Key::Num1) {
                settings.player_style = PlayerStyle::Albums;
                settings_dirty = true;
            }
            if i.key_pressed(Key::Num2) {
                settings.player_style = PlayerStyle::Arc;
                settings_dirty = true;
            }
            if i.key_pressed(Key::Num3) {
                settings.player_style = PlayerStyle::Spotlight;
                settings_dirty = true;
            }
            if i.key_pressed(Key::Num4) {
                settings.player_style = PlayerStyle::Pocket;
                settings_dirty = true;
            }
        });
    }

    // Sync custom 2-color lighting override vs artwork-extracted palette
    media.set_color_override(
        settings.use_artwork_colors,
        settings.custom_primary,
        settings.custom_secondary,
    );

    // 0. Tall Architectural Desktop Clock (top-center, tinted subtly to album palette)
    if settings.show_clock {
        draw_desktop_clock(ctx, media, chrome_alpha);
    }

    // 1. Dynamic synced lyrics stage (splits right beside hero album card!)
    lyrics_view::draw_lyrics_stage(ctx, media, audio, settings, anims, &mut settings_dirty);

    // 2. Floating Left Queue Rail (with gently bobbing active card)
    if settings.show_queue {
        queue::draw_queue_rail(ctx, media, audio, anims, textures, glass, chrome_alpha);
    }

    // 3. Glass Desktop Player & Cover Flow
    player::draw_player_widget(
        ctx,
        media,
        audio,
        settings,
        anims,
        textures,
        glass,
        chrome_alpha,
        &mut settings_dirty,
    );

    // 4. Settings Drawer
    settings::draw_settings_drawer(ctx, media, audio, settings, anims, glass, &mut settings_dirty);

    // 5. Minimal Restore Pill when Clear Desk ("Moon") mode is active
    if settings.clear_desk {
        let screen = ctx.screen_rect();
        let pill_resp = egui::Area::new(egui::Id::new("restore_desk_pill"))
            .fixed_pos(Pos2::new(screen.right() - 124.0, screen.bottom() - 48.0))
            .show(ctx, |ui| {
                transparent_frame(6.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let r1 = icons::icon_button(
                            ui,
                            icons::Icon::Moon,
                            12.0,
                            Color32::WHITE,
                            None,
                            "Restore UI (M)",
                        );
                        let r2 = ui.add(
                            egui::Label::new(
                                RichText::new("Restore UI")
                                    .size(11.5)
                                    .color(Color32::from_white_alpha(235)),
                            )
                            .sense(egui::Sense::click()),
                        );
                        ui.add_space(6.0);
                        if r1.clicked() || r2.clicked() {
                            settings.clear_desk = false;
                            settings_dirty = true;
                        }
                    });
                });
            });
        glass.push(
            pill_resp.response.rect,
            18.0,
            0.88,
            media.current_palette.glow,
            0.22,
            14.0,
            1.1,
        );
    }

    // 6. Transient status toast
    if let Some((msg, at)) = anims.status_toast.clone() {
        if at.elapsed().as_secs_f32() < 3.5 {
            let screen = ctx.screen_rect();
            let toast_resp = egui::Area::new(egui::Id::new("status_toast"))
                .fixed_pos(Pos2::new(screen.center().x - 160.0, 18.0))
                .show(ctx, |ui| {
                    transparent_frame(10.0).show(ui, |ui| {
                        ui.label(RichText::new(msg).size(12.0).color(Color32::WHITE));
                    });
                });
            glass.push(
                toast_resp.response.rect,
                16.0,
                0.94,
                media.current_palette.glow,
                0.24,
                16.0,
                1.1,
            );
        } else {
            anims.status_toast = None;
        }
    }

    settings_dirty
}

static CLOCK_CACHE: Mutex<Option<(Instant, String, String)>> = Mutex::new(None);

fn current_date_time() -> (String, String) {
    let mut guard = CLOCK_CACHE.lock().unwrap();
    if let Some((at, ref d, ref t)) = *guard {
        if at.elapsed().as_secs() < 5 {
            return (d.clone(), t.clone());
        }
    }
    let out = std::process::Command::new("date")
        .env("LC_ALL", "C")
        .arg("+%a, %b %-d\n%-H:%M")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_else(|| "Fri, Dec 18\n23:12".into());
    let mut lines = out.lines();
    let date = lines.next().unwrap_or("Fri, Dec 18").to_string();
    let time = lines.next().unwrap_or("23:12").to_string();
    *guard = Some((Instant::now(), date.clone(), time.clone()));
    (date, time)
}

/// Normalized pointer offset (-1..1) for subtle multi-plane spatial 3D parallax.
pub fn spatial_parallax(ctx: &Context) -> egui::Vec2 {
    let screen = ctx.screen_rect();
    if let Some(pos) = ctx.pointer_hover_pos() {
        let nx = ((pos.x - screen.center().x) / (screen.width() * 0.5).max(1.0)).clamp(-1.0, 1.0);
        let ny = ((pos.y - screen.center().y) / (screen.height() * 0.5).max(1.0)).clamp(-1.0, 1.0);
        egui::Vec2::new(nx, ny)
    } else {
        egui::Vec2::ZERO
    }
}

fn draw_desktop_clock(ctx: &Context, _media: &MediaEngine, opacity: f32) {
    if opacity < 0.05 {
        return;
    }
    let (date_str, time_str) = current_date_time();
    let screen = ctx.screen_rect();
    let par = spatial_parallax(ctx);
    // Back depth plane moves gently opposite the foreground glass for spatial 3D depth
    let cx = screen.center().x - par.x * 5.0;
    let top_y = 40.0_f32 - par.y * 3.0;

    // Quiet translucent neutral off-white Lock Screen clock (centered cleanly, zero lavender wash)
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.text(
        Pos2::new(cx, top_y + 8.0),
        Align2::CENTER_CENTER,
        &date_str,
        FontId::proportional(14.0),
        Color32::from_rgba_unmultiplied(161, 161, 166, (220.0 * opacity) as u8),
    );
    painter.text(
        Pos2::new(cx, top_y + 92.0),
        Align2::CENTER_CENTER,
        &time_str,
        FontId::new(140.0, FontFamily::Name(FONT_CLOCK_THIN.into())),
        Color32::from_rgba_unmultiplied(237, 237, 237, (218.0 * opacity) as u8),
    );
}
