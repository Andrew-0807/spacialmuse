use crate::platform::AppCore;
use crate::render::SpatialRenderer;
use crate::state::{LyricStyle, PlayerStyle};
use egui::{Pos2, RawInput, Rect, Vec2};
use std::path::PathBuf;

pub struct HeadlessOptions {
    pub out_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub style: Option<PlayerStyle>,
    pub lyric_style: Option<LyricStyle>,
    pub clear_desk: bool,
    pub settings_open: bool,
    pub show_lyrics: bool,
    pub initial_video: Option<PathBuf>,
    pub initial_folder: Option<PathBuf>,
    pub frames: u32,
}

/// Renders SpacialMuse offscreen with wgpu (zero windows opened) and saves a crisp PNG.
pub fn run_headless_screenshot(opts: HeadlessOptions) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..Default::default()
    });

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .or_else(|| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
        }))
    })
    .expect("no GPU or software Vulkan/GL adapter available for headless render");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("spacialmuse_headless_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .expect("failed to create headless wgpu device");

    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless_target"),
        size: wgpu::Extent3d {
            width: opts.width,
            height: opts.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let mut spatial = SpatialRenderer::new(&device, &queue, format);
    let mut egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);
    let mut core = AppCore::new(opts.initial_video, opts.initial_folder);

    // Force demo mode for deterministic headless screenshots unless a local folder was provided
    if core.settings.last_local_dir.is_none() {
        core.settings.preferred_source = "demo".into();
        core.media.set_preferred_source("demo".into());
    }
    if let Some(st) = opts.style {
        core.settings.player_style = st;
    }
    if let Some(ls) = opts.lyric_style {
        core.settings.lyric_style = ls;
    }
    core.settings.clear_desk = opts.clear_desk;
    core.settings.show_lyrics = opts.show_lyrics;
    core.anims.lyrics_split.value = if opts.show_lyrics { 1.0 } else { 0.0 };
    core.anims.lyrics_split.target = core.anims.lyrics_split.value;
    core.anims.settings_open = opts.settings_open;
    core.media.demo_pos_ms = 10_400; // Land right on an expressive synced lyric line with adlib

    // Step several frames so springs settle, fonts rasterize, and video frames arrive
    let frame_count = opts.frames.max(8);
    for f in 0..frame_count {
        if core.settings.last_video_path.is_some() && f < 6 {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let raw_input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(opts.width as f32, opts.height as f32),
            )),
            time: Some(f as f64 * 0.032 + 1.2),
            ..Default::default()
        };
        let _ = core.render_frame(
            &device,
            &queue,
            &view,
            &mut spatial,
            &mut egui_renderer,
            raw_input,
            opts.width,
            opts.height,
            1.0,
        );
    }

    // Read back RGBA pixels to PNG
    let bytes_per_pixel = 4u32;
    let unpadded_bpr = opts.width * bytes_per_pixel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;

    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("headless_readback"),
        size: (padded_bpr * opts.height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("headless_copy"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(opts.height),
            },
        },
        wgpu::Extent3d {
            width: opts.width,
            height: opts.height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().expect("failed to map readback buffer");

    let data = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((unpadded_bpr * opts.height) as usize);
    for row in 0..opts.height as usize {
        let start = row * padded_bpr as usize;
        pixels.extend_from_slice(&data[start..start + unpadded_bpr as usize]);
    }
    drop(data);
    readback.unmap();

    if let Some(parent) = opts.out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    image::save_buffer(
        &opts.out_path,
        &pixels,
        opts.width,
        opts.height,
        image::ColorType::Rgba8,
    )
    .expect("failed to save headless screenshot PNG");
    println!("Saved headless screenshot to {}", opts.out_path.display());
}
