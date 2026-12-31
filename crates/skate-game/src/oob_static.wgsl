// The out-of-bounds static, mixed in display values: docs/hails-additions/42-challenges.md#out-of-bounds-static-2026-12-20
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

struct Params {
    scroll: vec4<f32>,
    first: vec4<f32>,
    second: vec4<f32>,
    tiling: vec4<f32>,
    // x amount, y gain, z offset
    level: vec4<f32>,
}
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var noise: texture_2d<f32>;
@group(0) @binding(2) var noise_sampler: sampler;
@group(0) @binding(3) var<uniform> params: Params;

fn to_gamma(l: vec3<f32>) -> vec3<f32> {
    return select(l * 12.92, 1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l > vec3<f32>(0.0031308));
}

fn to_linear(g: vec3<f32>) -> vec3<f32> {
    return select(g / 12.92, pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g > vec3<f32>(0.04045));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let scene = textureLoad(frame, vec2<i32>(in.position.xy), 0);
    let a = textureSampleLevel(noise, noise_sampler, in.uv * params.tiling.xy + params.scroll.xy, 0.0);
    let b = textureSampleLevel(noise, noise_sampler, in.uv * params.tiling.zw + params.scroll.zw, 0.0);
    let speck = saturate(params.level.y * (dot(a, params.first) + dot(b, params.second)) + params.level.z);
    let s = saturate(params.level.x);
    let color = to_gamma(saturate(scene.rgb)) * (1.0 - s) + speck * s;
    return vec4<f32>(to_linear(color), scene.a);
}
