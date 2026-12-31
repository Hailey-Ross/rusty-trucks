// Marks the highlighted pieces for piece_look.wgsl: r = in hand, g = under the view or grouped.
struct Placed {
    clip_from_local: mat4x4<f32>,
    mark: vec4<f32>,
}
@group(0) @binding(0) var<uniform> placed: Placed;

@vertex
fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return placed.clip_from_local * vec4<f32>(position, 1.0);
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return placed.mark;
}
