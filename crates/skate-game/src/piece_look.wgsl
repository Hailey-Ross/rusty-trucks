// The Object Dropper's piece looks, added to the finished picture in the display's gamma space like retail:
// docs/hails-additions/31-retail-menus.md#highlighted-pieces
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

struct Look {
    // rgb, and the edge offset in pixels.
    outline: vec4<f32>,
    glow: vec4<f32>,
}
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var<uniform> look: Look;

fn to_gamma(l: vec3<f32>) -> vec3<f32> {
    let x = max(l, vec3<f32>(0.0));
    return select(x * 12.92, 1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x > vec3<f32>(0.0031308));
}

fn to_linear(g: vec3<f32>) -> vec3<f32> {
    return select(g / 12.92, pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g > vec3<f32>(0.04045));
}

fn held(p: vec2<i32>) -> f32 {
    let last = vec2<i32>(textureDimensions(mask)) - 1;
    return step(0.5, textureLoad(mask, clamp(p, vec2<i32>(0), last), 0).r);
}

// postfx_edgedetectstencilPS: 1 inside a piece in hand with an unmarked pixel one offset away (stencil 128 of 255).
fn edge(p: vec2<i32>, offset: i32) -> f32 {
    let center = held(p);
    if center == 0.0 { return 0.0; }
    let across = held(p - vec2<i32>(offset, 0)) + held(p + vec2<i32>(offset, 0)) - 2.0 * center;
    let down = held(p - vec2<i32>(0, offset)) + held(p + vec2<i32>(0, offset)) - 2.0 * center;
    return saturate((abs(across) + abs(down)) * 0.502 * 100.0 - 1.0);
}

@fragment
fn fragment(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<i32>(i.position.xy);
    let offset = i32(look.outline.w);
    var line = 0.0;
    if offset > 0 {
        for (var y = -1; y <= 1; y += 1) {
            for (var x = -1; x <= 1; x += 1) {
                line += edge(p + vec2<i32>(x, y) * offset, offset);
            }
        }
    }
    let scene = textureLoad(frame, p, 0);
    let added = look.outline.rgb * line / 9.0 + look.glow.rgb * textureLoad(mask, p, 0).g;
    if all(added == vec3<f32>(0.0)) { return scene; }
    return vec4<f32>(to_linear(saturate(to_gamma(scene.rgb) + added)), scene.a);
}
