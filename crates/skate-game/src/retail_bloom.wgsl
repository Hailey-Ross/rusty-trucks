// Retail bloom (postfx 827EFD98): docs/hails-additions/55-bloom.md.
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

struct Pass {
    // xy = blur direction, w = C (mgr+0xC3C, 0 in plain play).
    dir: vec4<f32>,
    // f_BloomMultiply: x / y = combine gains, w = this pass's blur gain.
    gain: vec4<f32>,
    // Threshold: x = c4.x, y = c4.z, z = threshold, w = saturation offset g.
    threshold: vec4<f32>,
    // Source texel size (xy) for the threshold box taps.
    texel: vec4<f32>,
    // Gaussian taps: x = offset (uv along dir), z = weight.
    taps: array<vec4<f32>, 9>,
    // Ghosts: rgb = color, w = scale (sampled at (uv - 0.5) * -scale + 0.5).
    ghosts: array<vec4<f32>, 6>,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<uniform> p: Pass;
@group(0) @binding(3) var second: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> exposure: vec4<f32>;

// The hwgamma scene value retail's threshold taps square back: tm / 2, stored in 8 bits.
fn half_tm(c: vec3<f32>) -> vec3<f32> {
    let xe = max(c * exposure.x / 2.5, vec3<f32>(0.0));
    let t = saturate(1.0 - xe);
    let tm = max(xe * 0.25 + 0.75, vec3<f32>(1.0)) - t * t;
    return saturate(tm * 0.5);
}

// Retail's taps filter the 8-bit gamma target (sqrt(tm / 2)) bilinearly and square the result; our source is HDR,
// so the gamma value is made per texel and filtered by hand.
fn gamma_tap(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(source));
    let pos = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(pos));
    let f = pos - floor(pos);
    var s = array<vec3<f32>, 4>();
    for (var k = 0; k < 4; k++) {
        let at = clamp(base + vec2<i32>(k & 1, k >> 1u), vec2<i32>(0), size - 1);
        s[k] = sqrt(half_tm(textureLoad(source, at, 0).rgb));
    }
    let g = mix(mix(s[0], s[1], f.x), mix(s[2], s[3], f.x), f.y);
    return g * g;
}

// bloom_dof_tap4_minusthresholdPS: 4 box taps, threshold, saturation matrix.
@fragment
fn threshold(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var sum = vec3<f32>(0.0);
    for (var k = 0u; k < 4u; k++) {
        let o = vec2<f32>(select(-1.0, 1.0, (k & 1u) == 1u), select(-1.0, 1.0, (k & 2u) == 2u)) * p.texel.xy;
        sum += gamma_tap(i.uv + o);
    }
    let m = sum * 0.25;
    let r = saturate((m - p.threshold.z) * p.threshold.y) + p.threshold.x;
    // 827EF1F0's saturation matrix (luma 0.3 / 0.6 / 0.1, g = saturation offset); identity at g = 0.
    let g = p.threshold.w;
    let rgb = saturate(vec3<f32>(
        dot(vec3<f32>(0.3 + (1.0 + g) * 0.7, -g * 0.6, -g * 0.1), r),
        dot(vec3<f32>(-g * 0.3, 0.6 + (1.0 + g) * 0.4, -g * 0.1), r),
        dot(vec3<f32>(-g * 0.3, -g * 0.6, 0.1 + (1.0 + g) * 0.9), r),
    ));
    let a = saturate(dot(saturate(m), vec3<f32>(0.3, 0.4, 0.3)));
    return vec4<f32>(rgb, a);
}

// The 1/16 level's downsample (technique bloom_alpha): 4 taps one source texel out, the rgba mean saturated
// (bloom_dof_tap4_minusthreshold_alphalumPS; which program the technique uses is inferred, b1215).
@fragment
fn downsample(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var sum = vec4<f32>(0.0);
    for (var k = 0u; k < 4u; k++) {
        let o = vec2<f32>(select(-1.0, 1.0, (k & 1u) == 1u), select(-1.0, 1.0, (k & 2u) == 2u)) * p.texel.xy;
        sum += textureSampleLevel(source, source_sampler, i.uv + o, 0.0);
    }
    return saturate(sum * 0.25);
}

fn blur(uv: vec2<f32>) -> vec4<f32> {
    let d = p.dir.w * (5.0 * uv - 2.5 - p.dir.xy) + p.dir.xy;
    let base = uv - 0.75 * p.dir.w * p.taps[4].x * d;
    var s = vec4<f32>(0.0);
    for (var k = 0u; k < 9u; k++) {
        s += p.taps[k].z * textureSampleLevel(source, source_sampler, base + p.taps[k].x * d, 0.0);
    }
    return s;
}

// bloom_dof_tap9PS.
@fragment
fn tap9(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let s = blur(i.uv);
    return vec4<f32>(p.gain.w * (1.0 + p.dir.w) * s.rgb, s.a);
}

// bloom_dof_tap9_combine3PS: vertical blur of level 1 plus level 2, and the center-box alpha mask.
@fragment
fn combine(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let b = blur(i.uv).rgb;
    let rgb = saturate(p.gain.x * (1.0 + p.dir.w) * b + p.gain.y * textureSampleLevel(second, source_sampler, i.uv, 0.0).rgb);
    let a = 1.0 - saturate(5.0 * length(saturate(abs(2.0 * i.uv - 1.0) - 0.6)) - 1.0);
    return vec4<f32>(rgb, a);
}

// bloom_ghost.
@fragment
fn ghost(i: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var g = vec4<f32>(0.0);
    for (var k = 0u; k < 6u; k++) {
        let t = textureSampleLevel(source, source_sampler, (i.uv - 0.5) * -p.ghosts[k].w + 0.5, 0.0);
        g += dot(t.rgb, vec3<f32>(0.33)) * t.a * vec4<f32>(p.ghosts[k].rgb, 1.0);
    }
    return textureSampleLevel(source, source_sampler, i.uv, 0.0) + saturate(g);
}
