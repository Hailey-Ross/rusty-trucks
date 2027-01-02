// Skate 2's skater: skin, face, cloth and surface share one sum, hair has its own.
// The original ends with a tone curve. The scene's tone pass runs the same curve after this, so only light goes out here.
// NOT RETAIL YET: decals, dirt, fog and the map that bends the sun's direction are missing.
#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings as frame}
#import bevy_pbr::shadows::fetch_directional_shadow
#import skate_character_lighting::{character_albedo, character_normal}

// retail_character_depth.wgsl draws the depth of this material too: light, tint and options stay first, and the whole
// is not shorter than its own.
struct Params {
    // Direction toward the map's sun, scene exposure.
    light: vec4<f32>, tint: vec4<f32>,
    // Normal map present, unused, alpha cutoff, hair.
    options: vec4<f32>,
    // A direction in place of the map's sun; w = 1 when set.
    sun: vec4<f32>,
    // Exposure in place of the scene's (0 when unset), highlight color set.
    settings: vec4<f32>,
    // Brightness, rim Fresnel power, key Fresnel power, ambient scale.
    rates: vec4<f32>,
    key_color: vec4<f32>,
    // w: highlight power.
    key_gloss: vec4<f32>,
    rim_color: vec4<f32>,
    rim_gloss: vec4<f32>,
    // Hair: color and power.
    highlight: vec4<f32>,
    sh: array<vec4<f32>,9>,
    spare: array<vec4<f32>,2>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> p: Params;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var normal_sampler: sampler;

fn sun_visibility(position: vec4<f32>, n: vec3<f32>) -> f32 {
    let view_z = (frame::view.view_from_world * position).z;
    for (var id = 0u; id < frame::lights.n_directional_lights; id += 1u) {
        if (frame::lights.directional_lights[id].flags & 13u) == 1u {
            return fetch_directional_shadow(id, position, n, view_z);
        }
    }
    return 1.0;
}

fn ambient(n: vec3<f32>) -> vec3<f32> {
    let around = p.sh[0].rgb + n.x * p.sh[1].rgb + n.y * p.sh[2].rgb + n.z * p.sh[3].rgb
        + n.x * n.z * p.sh[4].rgb + n.z * n.y * p.sh[5].rgb + n.y * n.x * p.sh[6].rgb
        + (3.0 * n.z * n.z - 1.0) * p.sh[7].rgb + (n.x * n.x - n.y * n.y) * p.sh[8].rgb;
    return max(around, vec3<f32>(0.036, 0.04, 0.042)) * p.rates.w;
}

// The direction the texture's u grows in, as the models carry no tangents.
fn strand_direction(position: vec3<f32>, n: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let at = position - frame::view.world_position;
    let along = cross(dpdy(at), n) * dpdx(uv.x) + cross(n, dpdx(at)) * dpdy(uv.x);
    return along * inverseSqrt(max(dot(along, along), 1e-12));
}

// The view direction against the mirrored light direction.
fn mirrored(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, power: f32) -> f32 {
    return pow(max(saturate(dot(v, 2.0 * dot(n, l) * n - l)), 1e-6), power);
}

fn shade_lit(d: vec3<f32>, mask: f32, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, visibility: f32) -> vec3<f32> {
    let edge = max(1.0 - saturate(dot(n, v)), 1e-6);
    let key_edge = pow(edge, p.rates.z);
    let rim_edge = pow(edge, p.rates.y);
    let back = normalize(l * vec3<f32>(-1.0, 0.2, -1.0) - v);
    let light = p.key_color.rgb * saturate(dot(n, l)) * visibility
        + ambient(n)
        + p.rim_color.rgb * saturate(saturate(dot(n, back)) * rim_edge);
    let gloss = p.key_gloss.rgb * mirrored(n, v, l, p.key_gloss.w) * key_edge * visibility
        + p.rim_gloss.rgb * mirrored(n, v, back, p.rim_gloss.w) * rim_edge;
    return (d * light + saturate(gloss * mask * mask)) * p.rates.x;
}

// NOT RETAIL YET: the original's hair is shadowed by the map only, ours by the skater too.
fn shade_hair(texel: vec3<f32>, n: vec3<f32>, along: vec3<f32>, v: vec3<f32>, l: vec3<f32>, visibility: f32) -> vec3<f32> {
    let nl = dot(n, l);
    let th = dot(along, normalize(l + v));
    let shine = pow(max(1.0 - th * th, 1e-6), 0.5 * p.highlight.w) * saturate(nl * 1.75 + 0.25) * visibility;
    let light = saturate(nl * 0.75 + 0.25) * visibility + ambient(n);
    let gloss = select(p.tint.rgb, p.highlight.rgb, p.settings.y > 0.0);
    return texel * (p.tint.rgb * light + gloss * shine);
}

@fragment
fn fragment(i: VertexOutput) -> @location(0) vec4<f32> {
    let stored = textureSample(diffuse, diffuse_sampler, i.uv);
    let bump = textureSample(normal_map, normal_sampler, i.uv).xy;
    let vertex_normal = normalize(i.world_normal);
    let mapped = character_normal(i.world_position, i.world_normal, i.uv, bump);
    let along = strand_direction(i.world_position.xyz, vertex_normal, i.uv);
    if stored.a < p.options.z { discard; }

    let n = select(vertex_normal, mapped, p.options.x > 0.0);
    let v = normalize(frame::view.world_position - i.world_position.xyz);
    var l = p.sun.xyz;
    if p.sun.w <= 0.0 { l = normalize(p.light.xyz); }
    let visibility = sun_visibility(i.world_position, n);
    let texel = character_albedo(stored.rgb);
    // The tone pass multiplies by the scene's exposure over its base value, which light.w holds.
    let gain = select(p.light.w, p.settings.x, p.settings.x > 0.0);

    if p.options.w > 0.0 {
        return vec4<f32>(shade_hair(texel, n, along, v, l, visibility) * gain, stored.a * p.tint.a);
    }
    // The texture's alpha is the highlight mask here, so it does not fade the surface.
    return vec4<f32>(shade_lit(texel * p.tint.rgb, stored.a, n, v, l, visibility) * gain, p.tint.a);
}
