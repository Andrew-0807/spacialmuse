struct BlurUniforms {
    texel_size: vec2<f32>,
    offset: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> b: BlurUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_samp: sampler;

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

// 9-tap dual-Kawase style smooth blur for buttery frosted glass
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = b.texel_size * b.offset;
    var sum = textureSample(src_tex, src_samp, in.uv).rgb * 4.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-d.x, -d.y)).rgb * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>( d.x, -d.y)).rgb * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-d.x,  d.y)).rgb * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>( d.x,  d.y)).rgb * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-d.x * 2.0, 0.0)).rgb;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>( d.x * 2.0, 0.0)).rgb;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0, -d.y * 2.0)).rgb;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0,  d.y * 2.0)).rgb;
    return vec4<f32>(sum / 16.0, 1.0);
}
