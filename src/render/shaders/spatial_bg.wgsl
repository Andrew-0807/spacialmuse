struct Uniforms {
    resolution: vec2<f32>,
    time: f32,
    activity: f32,

    primary: vec4<f32>,
    secondary: vec4<f32>,
    accent: vec4<f32>,
    glow: vec4<f32>,

    // x: bass, y: mid, z: treble, w: beat_impulse
    audio: vec4<f32>,
    // x: flow_x, y: flow_y, z: motion_energy, w: has_video (0 or 1)
    video_motion: vec4<f32>,
    // x: edge_enabled, y: edge_thickness, z: edge_intensity, w: side_visualizer
    edge_cfg: vec4<f32>,
    // x: video_aspect, y: shader_mix, z: clear_desk_factor, w: reserved
    misc: vec4<f32>,

    edge_top: vec4<f32>,
    edge_bottom: vec4<f32>,
    edge_left: vec4<f32>,
    edge_right: vec4<f32>,

    // 64 FFT bands packed into 16 vec4s
    spectrum: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var video_tex: texture_2d<f32>;
@group(0) @binding(2) var video_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var out: VsOut;
    let p = positions[idx];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let n = sin(vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3))));
    return fract(n * 43758.5453);
}

fn sample_band(norm_pos: f32) -> f32 {
    let f = clamp(norm_pos, 0.0, 0.999) * 63.0;
    let i0 = u32(floor(f));
    let i1 = min(i0 + 1u, 63u);
    let frac = fract(f);
    let v0 = u.spectrum[i0 / 4u][i0 % 4u];
    let v1 = u.spectrum[i1 / 4u][i1 % 4u];
    return mix(v0, v1, frac);
}

// Deep, velvety midnight spatial aurora in linear light space
fn spatial_mesh(uv: vec2<f32>, p_lin: vec3<f32>, s_lin: vec3<f32>, a_lin: vec3<f32>, g_lin: vec3<f32>) -> vec3<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let p = (uv - 0.5) * vec2<f32>(aspect, 1.0);

    let bass = u.audio.x;
    let mid = u.audio.y;
    let beat = u.audio.w;
    let act = u.activity;
    let flow = u.video_motion.xy * (0.4 + u.video_motion.z * 0.9);

    let t = u.time * (0.22 + bass * 0.16) * (0.2 + 0.8 * act);

    let c1 = vec2<f32>(
        sin(t * 0.78) * 0.58 + flow.x * 0.5,
        cos(t * 0.58) * 0.34 + flow.y * 0.5
    );
    let c2 = vec2<f32>(
        cos(t * 0.65 + 2.1) * 0.66 - flow.x * 0.4,
        sin(t * 0.84 + 0.9) * 0.38 - flow.y * 0.4
    );
    let c3 = vec2<f32>(
        sin(t * 0.46 + 4.0) * 0.46 + flow.y * 0.35,
        cos(t * 0.74 + 2.6) * 0.42 - flow.x * 0.35
    );

    let warp = vec2<f32>(
        sin(p.y * 2.6 + t * 1.1) * (0.045 + mid * 0.055),
        cos(p.x * 2.2 - t * 0.9) * (0.045 + bass * 0.055)
    ) * act;
    let pw = p + warp;

    let w1 = exp(-dot(pw - c1, pw - c1) * (2.6 - beat * 0.5));
    let w2 = exp(-dot(pw - c2, pw - c2) * (2.8 - bass * 0.4));
    let w3 = exp(-dot(pw - c3, pw - c3) * (3.1 - mid * 0.4));

    // Calm darkroom obsidian canvas: chrome stays neutral, color lives in artwork & perimeter light
    var col = vec3<f32>(0.002, 0.0025, 0.0035);
    col += p_lin * w1 * (0.009 + beat * 0.008 * act);
    col += s_lin * w2 * (0.007 + bass * 0.006 * act);
    col += a_lin * w3 * (0.005 + mid * 0.005 * act);

    return col;
}

// Twinkling ember/star sparkles drifting softly near the lit perimeter
fn edge_sparkles(uv: vec2<f32>, edge_mask: f32, time: f32) -> f32 {
    if edge_mask < 0.04 {
        return 0.0;
    }
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let grid = uv * vec2<f32>(aspect * 34.0, 34.0);
    let cell = floor(grid);
    let local = fract(grid) - 0.5;

    let rnd = hash22(cell);
    // Keep only ~15% of cells populated for delicate, crisp sparkles hugging the neon frame
    if rnd.x < 0.85 {
        return 0.0;
    }
    let drift = vec2<f32>(
        sin(time * (0.7 + rnd.y) + rnd.x * 12.0) * 0.24,
        cos(time * (0.6 + rnd.x) + rnd.y * 10.0) * 0.24
    );
    let d = length(local - drift);
    let twinkle = 0.35 + 0.65 * (sin(time * (2.8 + rnd.y * 4.0) + rnd.x * 25.0) * 0.5 + 0.5);
    let star = exp(-d * 18.0) * twinkle;
    return star * edge_mask;
}

// Subtle sparse neutral micro-starlight dust across the darkroom backdrop
fn ambient_starfield(uv: vec2<f32>, time: f32, p_lin: vec3<f32>, s_lin: vec3<f32>) -> vec3<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    var acc = vec3<f32>(0.0);

    let g1 = uv * vec2<f32>(aspect * 36.0, 36.0) + vec2<f32>(time * 0.03, -time * 0.05);
    let c1 = floor(g1);
    let l1 = fract(g1) - 0.5;
    let r1 = hash22(c1);
    if r1.x > 0.84 {
        let off = (r1 - 0.5) * 0.44;
        let d = length(l1 - off);
        let tw = 0.40 + 0.60 * (sin(time * (1.8 + r1.y * 2.5) + r1.x * 37.0) * 0.5 + 0.5);
        let tint = mix(p_lin, s_lin, fract(r1.y * 7.3));
        let core = exp(-d * 56.0);
        acc += mix(tint, vec3<f32>(0.95, 0.96, 1.0), 0.85) * core * tw * 0.24;
    }

    return acc;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let screen_aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let act = u.activity;
    let bass = u.audio.x;
    let beat = u.audio.w;
    let flow = u.video_motion.xy;
    let motion_energy = u.video_motion.z;

    let p_lin = srgb_to_linear(u.primary.rgb);
    let s_lin = srgb_to_linear(u.secondary.rgb);
    let a_lin = srgb_to_linear(u.accent.rgb);
    let g_lin = srgb_to_linear(u.glow.rgb);

    var col = spatial_mesh(uv, p_lin, s_lin, a_lin, g_lin);

    // Live Video Wallpaper with cover-fit & optical-flow reactive motion parallax
    if u.video_motion.w > 0.5 && u.misc.y > 0.01 {
        let vid_aspect = max(u.misc.x, 0.1);
        var vuv = uv - 0.5;
        if screen_aspect > vid_aspect {
            vuv.y *= vid_aspect / screen_aspect;
        } else {
            vuv.x *= screen_aspect / vid_aspect;
        }
        let zoom = 1.0 + (0.014 + beat * 0.018 + motion_energy * 0.025) * act;
        vuv = vuv / zoom - flow * 0.015 * act + 0.5;
        let vid_col = textureSample(video_tex, video_samp, clamp(vuv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
        // Cinematic low-key grade so frosted glass & glowing lyrics pop
        let graded = vid_col * 0.52 + col * 0.35;
        col = mix(col, graded, u.misc.y);
    }

    // Smooth vignette
    let vig_d = length((uv - 0.5) * vec2<f32>(1.12, 1.04));
    col *= mix(1.0, 0.58, smoothstep(0.35, 0.98, vig_d));

    // Ambient drifting starry particle field bathed in primary/secondary light
    let star_strength = mix(1.0, 0.42, u.video_motion.w * u.misc.y) * (0.55 + 0.45 * act);
    col += ambient_starfield(uv, u.time, p_lin, s_lin) * star_strength;

    // Crisp Luminous Edge Lighting + Twinkling Sparkles + Silky Side Visualizers
    if u.edge_cfg.x > 0.5 && act > 0.005 {
        let thickness = clamp(u.edge_cfg.y, 0.04, 0.28);
        let intensity = u.edge_cfg.z * act;
        let pulse = 0.78 + bass * 0.42 + beat * 0.55 + motion_energy * 0.30;

        let e_top = mix(p_lin, srgb_to_linear(u.edge_top.rgb), u.video_motion.w * 0.75);
        let e_bot = mix(s_lin, srgb_to_linear(u.edge_bottom.rgb), u.video_motion.w * 0.75);
        let e_left = mix(a_lin, srgb_to_linear(u.edge_left.rgb), u.video_motion.w * 0.75);
        let e_right = mix(g_lin, srgb_to_linear(u.edge_right.rgb), u.video_motion.w * 0.75);

        let d_left = uv.x * screen_aspect;
        let d_right = (1.0 - uv.x) * screen_aspect;
        let d_top = uv.y;
        let d_bottom = 1.0 - uv.y;

        let d_edge = min(min(d_left, d_right), min(d_top, d_bottom));

        // 1. Crisp tight neon perimeter ribbon hugging the screen bezel
        let core_w = 0.0038 + beat * 0.0022;
        let neon_core = exp(-d_edge / core_w);

        // 2. Tight controlled halo hugging the screen bezel without washing out the center
        let halo_w = thickness * 0.15 * (0.88 + beat * 0.18);
        let halo_top = exp(-d_top / halo_w);
        let halo_bot = exp(-d_bottom / halo_w);
        let halo_left = exp(-d_left / (halo_w * 1.10));
        let halo_right = exp(-d_right / (halo_w * 1.10));

        // Chromatic perimeter color blend following flow + time
        let wave_x = sin(uv.x * 5.0 + u.time * 1.1 + flow.x * 4.0) * 0.5 + 0.5;
        let wave_y = cos(uv.y * 5.0 - u.time * 0.9 + flow.y * 4.0) * 0.5 + 0.5;
        let perim_col = (e_top * halo_top * (0.75 + 0.25 * wave_x)
            + e_bot * halo_bot * (0.75 + 0.25 * (1.0 - wave_x))
            + e_left * halo_left * (0.8 + 0.2 * wave_y)
            + e_right * halo_right * (0.8 + 0.2 * (1.0 - wave_y)));

        // Controlled jewel-toned bezel glow
        let edge_tint = normalize(perim_col + g_lin * 0.25 + vec3<f32>(0.02));
        let hot_core_col = mix(edge_tint, vec3<f32>(0.96, 0.97, 1.0), 0.16);
        var edge_light = perim_col * 0.48 + hot_core_col * neon_core * 0.42;

        // 3. Delicate twinkling ember particles hugging the lit frame
        let sparkle_zone = exp(-d_edge / (halo_w * 0.52));
        let sp = edge_sparkles(uv, sparkle_zone, u.time);
        edge_light += mix(edge_tint, vec3<f32>(1.0, 0.96, 0.90), 0.55) * sp * 0.95;

        // 4. Silky liquid-light side spectrum visualizers (zero harsh stripes!)
        if u.edge_cfg.w > 0.5 {
            let sym_y = abs(uv.y - 0.5) * 2.0;
            let amp = sample_band(sym_y * 0.78);
            // Smooth liquid wave reaching inward proportional to spectrum amplitude
            let reach = (0.010 + amp * thickness * 0.85) * (0.85 + beat * 0.35);
            let left_wave = exp(-d_left / max(reach, 0.004)) * (0.28 + amp * 0.95);
            let right_wave = exp(-d_right / max(reach, 0.004)) * (0.28 + amp * 0.95);

            // Smooth vertical envelope so it tapers elegantly at top/bottom corners
            let v_env = smoothstep(0.0, 0.16, uv.y) * smoothstep(1.0, 0.84, uv.y);
            let left_tint = mix(e_left, g_lin, sym_y * 0.55);
            let right_tint = mix(e_right, a_lin, sym_y * 0.55);

            edge_light += (left_tint * left_wave + right_tint * right_wave) * v_env * 0.65;
        }

        col += edge_light * intensity * pulse;
    }

    // Filmic ACES approximation in linear space (preserves rich saturation & deep blacks)
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    col = clamp((col * (a * col + b)) / (col * (c * col + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));

    // Tiny dither to eliminate dark-gradient banding
    let grain = (hash21(uv * u.resolution + u.time) - 0.5) * (1.0 / 255.0);
    col = max(col + grain, vec3<f32>(0.0));

    return vec4<f32>(col, 1.0);
}
