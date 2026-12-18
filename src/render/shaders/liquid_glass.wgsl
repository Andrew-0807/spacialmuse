struct GlassPanel {
    // xy = center in pixels, zw = half_size in pixels
    rect: vec4<f32>,
    // x = corner radius px, y = opacity, z = tint_strength, w = elevation (shadow spread)
    params: vec4<f32>,
    // rgb = accent tint (sRGB), a = specular intensity
    tint: vec4<f32>,
};

struct GlassUniforms {
    resolution: vec2<f32>,
    panel_count: u32,
    _pad: u32,
    panels: array<GlassPanel, 8>,
};

@group(0) @binding(0) var<uniform> g: GlassUniforms;
@group(0) @binding(1) var scene_tex: texture_2d<f32>;
@group(0) @binding(2) var blur_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_samp: sampler;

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

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var col = textureSample(scene_tex, lin_samp, in.uv).rgb;
    let px = in.uv * g.resolution;
    let blurred_base = textureSample(blur_tex, lin_samp, in.uv).rgb;

    let count = min(g.panel_count, 8u);
    for (var i = 0u; i < count; i = i + 1u) {
        let panel = g.panels[i];
        let opacity = panel.params.y;
        if opacity < 0.01 {
            continue;
        }

        let rel = px - panel.rect.xy;
        let half_sz = panel.rect.zw;
        let radius = panel.params.x;
        let elev = max(panel.params.w, 8.0);

        // 1. Deeper spatial floating drop shadow (separates foreground glass from dark backdrop)
        let shadow_d = sd_rounded_box(rel - vec2<f32>(0.0, elev * 0.52), half_sz + vec2<f32>(3.0), radius + 3.0);
        if shadow_d > -4.0 && shadow_d < elev * 2.8 {
            let shadow_mask = exp(-max(shadow_d, 0.0) / (elev * 0.72)) * 0.66 * opacity;
            col *= (1.0 - shadow_mask);
        }

        // 2. True SDF anti-aliased dark translucent spatial glass surface
        let d = sd_rounded_box(rel, half_sz, radius);
        let fill_mask = clamp(0.5 - d, 0.0, 1.0) * opacity;

        if fill_mask > 0.001 {
            // Spatial lens refraction at the glass bevel
            let norm_y = clamp((rel.y / max(half_sz.y, 1.0)) * 0.5 + 0.5, 0.0, 1.0);
            let edge_prox = smoothstep(-18.0, 0.0, d);
            let refr_uv = clamp(in.uv + normalize(rel + vec2<f32>(0.001)) * (edge_prox * 0.006), vec2<f32>(0.0), vec2<f32>(1.0));
            let frosted = mix(blurred_base, textureSample(blur_tex, lin_samp, refr_uv).rgb, 0.68);

            // Darker AND more transparent smoked obsidian glass (backdrop shines softly through)
            let dark_glass = vec3<f32>(0.0035, 0.004, 0.0055);
            var glass = mix(frosted * 0.36, dark_glass, 0.52);

            // Subtle top-down glass sheen
            let top_sheen = pow(1.0 - norm_y, 3.8) * 0.022 * panel.tint.a;
            glass += vec3<f32>(top_sheen);

            // Crisp 1px top-edge spatial specular hairline
            let rim_band = smoothstep(-1.6, -0.3, d) * (1.0 - smoothstep(-0.1, 0.65, d));
            let top_bias = 0.20 + 0.80 * pow(1.0 - norm_y, 2.0);
            glass += vec3<f32>(0.96, 0.97, 1.0) * rim_band * top_bias * 0.24 * panel.tint.a;

            col = mix(col, glass, fill_mask);
        }
    }

    return vec4<f32>(col, 1.0);
}
