// The NIS fisheye lens and vignette (postfx_basictex_fisheyePS, b1077), in the display's gamma space like retail.
// c[0] = (vignette offset, -, -, lift), c[1] = (curve, zoom, vignette radius, -), c[2] = (-, strength, -, -).
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var gradient: texture_2d<f32>;
@group(0) @binding(2) var clamp_sampler: sampler;
@group(0) @binding(3) var<uniform> c: array<vec4<f32>, 3>;

fn to_gamma(l: vec3<f32>) -> vec3<f32> {
    let x = max(l, vec3<f32>(0.0));
    return select(x * 12.92, 1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x > vec3<f32>(0.0031308));
}

fn to_linear(g: vec3<f32>) -> vec3<f32> {
    return select(g / 12.92, pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g > vec3<f32>(0.04045));
}

@fragment
fn fragment(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let q = i.uv - 0.5;
    let d2 = dot(q, q);
    let r = length(vec2<f32>(q.x * 1.7777778, q.y));
    let source = q * (c[1].x * d2 * d2 + c[1].y) + 0.5;
    let frame_color = textureSampleLevel(frame, clamp_sampler, source, 0.0);
    let v = textureSampleLevel(gradient, clamp_sampler, vec2<f32>(c[0].x + 1.0 - r * c[1].z, c[1].x * d2), 0.0);
    let shade = (saturate(v + c[0].w) - 1.0) * c[2].y + 1.0;
    return vec4<f32>(to_linear(to_gamma(frame_color.rgb) * shade.rgb), frame_color.a);
}
