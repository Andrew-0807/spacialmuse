pub mod headless;
#[cfg(target_os = "linux")]
pub mod wayland_layer;
pub mod window;

use crate::audio::AudioAnalyzer;
use crate::config::{load_settings, save_settings};
use crate::fonts::install_genre_fonts;
use crate::media::MediaEngine;
use crate::render::SpatialRenderer;
use crate::state::{AppSettings, UiAnimations};
use crate::ui::draw_desktop_ui;
use crate::ui::glass::ArtworkTextures;
use std::path::PathBuf;
use std::time::Instant;

pub struct AppCore {
    pub settings: AppSettings,
    pub anims: UiAnimations,
    pub audio: AudioAnalyzer,
    pub media: MediaEngine,
    pub textures: ArtworkTextures,
    pub egui_ctx: egui::Context,
    pub started_at: Instant,
    pub last_frame: Instant,
    pub last_video_gen: u64,
}

impl AppCore {
    pub fn new(initial_video: Option<PathBuf>, initial_folder: Option<PathBuf>) -> Self {
        let mut settings = load_settings();
        if let Some(vp) = initial_video {
            settings.last_video_path = Some(vp);
        }
        if let Some(dir) = initial_folder {
            settings.last_local_dir = Some(dir);
            settings.preferred_source = "local".into();
        }

        let egui_ctx = egui::Context::default();
        configure_egui_style(&egui_ctx);
        install_genre_fonts(&egui_ctx);

        let media = MediaEngine::new(
            settings.preferred_source.clone(),
            settings.last_local_dir.as_deref(),
            settings.last_video_path.as_deref(),
        );
        let audio = AudioAnalyzer::start();

        Self {
            settings,
            anims: UiAnimations::default(),
            audio,
            media,
            textures: ArtworkTextures::new(),
            egui_ctx,
            started_at: Instant::now(),
            last_frame: Instant::now(),
            last_video_gen: 0,
        }
    }

    pub fn handle_dropped_path(&mut self, path: PathBuf) {
        let msg = self.media.load_local_path(&path);
        if path.is_dir() {
            self.settings.last_local_dir = Some(path);
        } else if path.is_file() {
            self.settings.last_video_path = Some(path);
        }
        save_settings(&self.settings);
        self.anims.status_toast = Some((msg, Instant::now()));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_view: &wgpu::TextureView,
        spatial: &mut SpatialRenderer,
        egui_renderer: &mut egui_wgpu::Renderer,
        raw_input: egui::RawInput,
        width: u32,
        height: u32,
        scale_factor: f32,
    ) -> egui::FullOutput {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.1);
        self.last_frame = now;
        let time = self.started_at.elapsed().as_secs_f32();

        self.media.update(dt);
        let audio = self.audio.snapshot(self.media.is_playing, time);
        let video_motion = self.media.video_motion();

        if let Some((vw, vh, rgba)) = self.media.video.take_if_newer(&mut self.last_video_gen) {
            spatial.upload_video_frame(device, queue, vw, vh, &rgba);
        }

        let mut glass = crate::ui::glass::GlassCollector::new(scale_factor);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            let dirty = draw_desktop_ui(
                ctx,
                &mut self.media,
                &audio,
                &mut self.settings,
                &mut self.anims,
                &mut self.textures,
                &mut glass,
                dt,
            );
            if dirty {
                save_settings(&self.settings);
            }
        });

        spatial.update_uniforms(
            queue,
            width,
            height,
            time,
            self.anims.activity,
            self.media.current_palette,
            &audio,
            &video_motion,
            &self.settings,
            &glass.panels,
        );

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width.max(1), height.max(1)],
            pixels_per_point: scale_factor,
        };

        let paint_jobs = self
            .egui_ctx
            .tessellate(full_output.shapes.clone(), scale_factor);

        for (id, delta) in &full_output.textures_delta.set {
            egui_renderer.update_texture(device, queue, *id, delta);
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("spacialmuse_frame"),
        });

        egui_renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &screen_desc);

        // Pass 1..4: Spatial + Video + EdgeLight -> 2-Pass Kawase Blur -> GPU Liquid Glass Panels
        spatial.render_with_glass(device, queue, &mut encoder, surface_view, width, height);

        // Pass 5: Crisp Typography, Circular/Rounded Artwork, and Vector Icons over Liquid Glass
        {
            let mut rpass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui_overlay_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: surface_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
            egui_renderer.render(&mut rpass, &paint_jobs, &screen_desc);
        }

        queue.submit(std::iter::once(encoder.finish()));

        for id in &full_output.textures_delta.free {
            egui_renderer.free_texture(id);
        }

        full_output
    }

    pub fn is_resting(&self) -> bool {
        self.settings.idle_throttle && !self.media.is_playing && self.anims.activity < 0.015
    }
}

fn configure_egui_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::from_rgba_unmultiplied(16, 20, 30, 220);
    visuals.panel_fill = egui::Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgba_unmultiplied(36, 42, 62, 160);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgba_unmultiplied(54, 64, 92, 210);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgba_unmultiplied(78, 96, 148, 240);
    visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);
    visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);
    visuals.widgets.active.rounding = egui::Rounding::same(10.0);
    ctx.set_visuals(visuals);
}
