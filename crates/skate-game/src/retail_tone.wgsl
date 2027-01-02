#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<storage, read> exposure: vec4<f32>;
// The retail color grade (postfx_visualfxPS): near rows 0..2, far rows 3..5 (rgb . row.xyz + row.w), the depth
// weights (mult.x, mult.y, add.x, add.y), (camera near, roll, no curve, 0), the replay tint RGBA (row 8) and f_bloomColor
// (row 9). The base record is the identity.
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var<uniform> grade: array<vec4<f32>, 10>;
// The retail bloom (retail_bloom.rs, fast_uber tf3), black when off.
@group(0) @binding(5) var bloom: texture_2d<f32>;
#ifdef AREA_CUBE
// The area's color cubes (area_grading.rs): from, to, and (blend, lookup scale, lookup offset, strength).
@group(1) @binding(0) var cube_from: texture_3d<f32>;
@group(1) @binding(1) var cube_to: texture_3d<f32>;
@group(1) @binding(2) var cube_sampler: sampler;
@group(1) @binding(3) var<uniform> area: vec4<f32>;
#endif

fn graded(c: vec3<f32>, base: u32) -> vec3<f32> {
    let v = vec4<f32>(c, 1.0);
    return vec3<f32>(dot(grade[base], v), dot(grade[base + 1u], v), dot(grade[base + 2u], v));
}

@fragment
fn fragment(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let uv = vec2<f32>(i.uv.x, fract(i.uv.y + grade[7].y));
    let c = textureSample(source,source_sampler,uv);
    let xe = max(c.rgb*exposure.x/2.5,vec3<f32>(0.0));
    let t = saturate(1.0-xe);
    let tm = max(xe*0.25+0.75,vec3<f32>(1.0))-t*t;
    let glow = textureSampleLevel(bloom,source_sampler,uv,0.0).rgb;
    var curve = sqrt(max(tm*0.5,vec3<f32>(0.0)))*1.41 + glow;
    // The first Skate (row 7 z) has no curve: its programs write display colors, and the bloom is screened over them.
    if grade[7].z > 0.5 {
        let shown = saturate(sqrt(max(c.rgb,vec3<f32>(0.0))/2.5)*exposure.x);
        curve = shown + glow*(1.0-shown);
    }
    // visualfxPS before the matrices: toward the luma in the bloom color by f_bloomColor.w (b100 / b679).
    let luma = dot(curve, vec3<f32>(0.3, 0.5, 0.2));
    curve = curve + grade[9].w * (luma * grade[9].rgb - curve);
    // The color matrix after the curve, before the clamp: near and far mixed linearly in view depth (reverse-Z
    // infinite perspective: view depth = near / depth; depth 0 = far away).
    let size = vec2<f32>(textureDimensions(depth));
    let d = textureLoad(depth, vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - 1.0)), 0);
    let z = select(1.0e9, grade[7].x / d, d > 0.0);
    let wa = saturate(z * grade[6].x + grade[6].z);
    let wb = saturate(z * grade[6].y + grade[6].w);
    var gamma = saturate(wa * graded(curve, 0u) + wb * graded(curve, 3u));
#ifdef AREA_CUBE
    let at = gamma * area.y + area.z;
    let colored = mix(textureSampleLevel(cube_from, cube_sampler, at, 0.0).rgb, textureSampleLevel(cube_to, cube_sampler, at, 0.0).rgb, area.x);
    gamma = mix(gamma, colored, area.w);
#endif
    // Water-shot vignette (camera/water.rs): dark rounded edges, as retail.
    let xy = i.uv*2.0-1.0;
    let edge = smoothstep(0.55,1.3,length(xy));
    gamma *= 1.0-saturate(exposure.w)*edge;
    // The replay's tint overlay (row 8, b413): straight alpha over the finished frame, in display space like retail's
    // full-screen quad (SRC_ALPHA / INV_SRC_ALPHA). Alpha 0 leaves the frame unchanged.
    gamma = mix(gamma, grade[8].rgb, saturate(grade[8].a));
    // Bevy's final output attachment performs sRGB encoding. The retail
    // curve already includes gamma; invert sRGB here to avoid encoding twice.
    let linear = select(gamma/12.92,pow((gamma+0.055)/1.055,vec3<f32>(2.4)),gamma>vec3<f32>(0.04045));
    // The reference's final tone pass is opaque. Material coverage has
    // already been resolved; carrying it into the presentation blit would
    // composite foliage a second time against the window's clear colour.
#ifdef SEE_THROUGH
    // A picture laid over another one: only what was drawn covers it.
    return vec4<f32>(linear, max(saturate(c.a), select(0.0, 1.0, d > 0.0)));
#else
    return vec4<f32>(linear,1.0);
#endif
}
