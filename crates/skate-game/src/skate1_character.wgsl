// The first Skate's skater, clothes, board and hair: one program, options.w picks the kind.
// The sums are made on display values like the original's; the result is squared as the engine squares a lightmap page.
#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings as frame}
#import bevy_pbr::shadows::fetch_directional_shadow
#import skate_character_lighting::character_albedo

struct Lamp {
    // rgb and strength, in the sun and in shadow.
    sun: vec4<f32>, shade: vec4<f32>,
    sun_gloss: vec4<f32>, shade_gloss: vec4<f32>,
    // Direction toward the light; w = 1 when it turns with the camera.
    place: vec4<f32>,
}
// retail_character_depth.wgsl draws the depth of this material too: light, tint and options stay first.
struct Params {
    light: vec4<f32>, tint: vec4<f32>,
    // Normal map present, mask source (0 none, 1 red, 2 roughness), alpha cutoff, kind (0 cloth and board, 1 skin, 2 hair).
    options: vec4<f32>,
    // Key light follows the map's sun, camera lights turn with the camera, power map present.
    switches: vec4<f32>,
    camera_axes: vec4<f32>,
    channels: vec4<f32>,
    diffuse_tint: vec4<f32>,
    // xy key light, zw secondary light.
    spec_power: vec4<f32>,
    key_spread: vec4<f32>, second_spread: vec4<f32>,
    broad_tint: vec4<f32>, tight_tint: vec4<f32>,
    rim_spread: vec4<f32>, rim_tint: vec4<f32>, rim_crank: vec4<f32>,
    ambient: vec4<f32>, shadow_color: vec4<f32>,
    desaturate: vec4<f32>, luminance: vec4<f32>,
    hair_spread: vec4<f32>, hair_roughness: vec4<f32>,
    // Hair highlight base and slope, exposure.
    scales: vec4<f32>,
    // Key, secondary, fill, rim.
    lamps: array<Lamp,4>,
    sh: array<vec4<f32>,9>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> p: Params;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var normal_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var mask_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var mask_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var power_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var power_sampler: sampler;

struct Basis { along: vec3<f32>, across: vec3<f32> }

// The axes character_normal uses; the models carry no tangents.
fn surface_basis(position: vec3<f32>, n: vec3<f32>, uv: vec2<f32>) -> Basis {
    let at = position - frame::view.world_position;
    let px = dpdx(at);
    let py = dpdy(at);
    let ux = dpdx(uv);
    let uy = dpdy(uv);
    let a = cross(py, n);
    let b = cross(n, px);
    let along = a * ux.x + b * uy.x;
    let across = a * ux.y + b * uy.y;
    return Basis(-along * inverseSqrt(max(dot(along, along), 1e-12)), across * inverseSqrt(max(dot(across, across), 1e-12)));
}

fn lamp_direction(id: u32) -> vec3<f32> {
    let place = p.lamps[id].place;
    if place.w > 0.0 && p.switches.y > 0.0 {
        // Inferred: the original turns these by its camera's matrix; camera_axes takes its axes to ours.
        return normalize((frame::view.world_from_view * vec4<f32>(place.xyz * p.camera_axes.xyz, 0.0)).xyz);
    }
    if id == 0u && p.switches.x > 0.0 { return normalize(p.light.xyz); }
    return place.xyz;
}

fn sun_visibility(position: vec4<f32>, n: vec3<f32>) -> f32 {
    let view_z = (frame::view.view_from_world * position).z;
    for (var id = 0u; id < frame::lights.n_directional_lights; id += 1u) {
        if (frame::lights.directional_lights[id].flags & 13u) == 1u {
            return fetch_directional_shadow(id, position, n, view_z);
        }
    }
    return 1.0;
}

fn irradiance(n: vec3<f32>) -> vec3<f32> {
    return p.sh[0].rgb + n.x * p.sh[1].rgb + n.y * p.sh[2].rgb + n.z * p.sh[3].rgb
        + n.x * n.z * p.sh[4].rgb + n.z * n.y * p.sh[5].rgb + n.y * n.x * p.sh[6].rgb
        + (3.0 * n.z * n.z - 1.0) * p.sh[7].rgb + (n.x * n.x - n.y * n.y) * p.sh[8].rgb;
}

// How much of each highlight the mask lets through; the bounds are 0 to 255.
fn mask_shares(mask: f32, bounds: vec4<f32>) -> vec2<f32> {
    return saturate((vec2<f32>(mask * 255.0) - bounds.xz) / max(bounds.yw - bounds.xz, vec2<f32>(1e-3)));
}

fn blinn(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, powers: vec2<f32>) -> vec2<f32> {
    let nh = max(dot(n, normalize(l + v)), 0.0);
    return pow(vec2<f32>(nh), powers);
}

// Ward's stretched highlight with a dielectric Fresnel term.
fn ward(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, axes: Basis, spread: vec2<f32>, roughness: f32, index: f32) -> f32 {
    // The floor is ours: the original divides by the root of this product as it is.
    let facing = max(dot(n, l) * dot(n, v), 0.0);
    if facing <= 0.0 { return 0.0; }
    let h = normalize(l + v);
    let vh = dot(v, h);
    let g = sqrt(max(index * index + vh * vh - 1.0, 0.0));
    let low = g - vh;
    let high = g + vh;
    let ratio = (vh * high - 1.0) / (vh * low + 1.0);
    let fresnel = 0.5 * (low * low) / max(high * high, 1e-6) * (1.0 + ratio * ratio);
    let width = 2.0 * roughness / spread;
    let slope = vec2<f32>(dot(h, axes.along), dot(h, axes.across)) / width;
    let falloff = exp(-2.0 * dot(slope, slope) / max(1.0 + dot(h, n), 1e-3));
    return fresnel * falloff / (sqrt(max(facing, 1e-3)) * 12.56 * width.x * width.y);
}

fn rim(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, lamp: vec4<f32>) -> vec3<f32> {
    let side = cross(vec3<f32>(0.0, 1.0, 0.0), n);
    let b = side * inverseSqrt(max(dot(side, side), 1e-12));
    let t = cross(n * p.rim_spread.x, b) / p.rim_spread.y;
    let h = normalize(l + v * p.rim_spread.z);
    let th = dot(t, h);
    let bh = dot(b, h);
    let nh = max(dot(n, h) * p.rim_spread.x, 0.0);
    let glow = clamp(dot(n, l) * nh * nh / max(th * th + bh * bh, 1e-6), 0.0, lamp.w);
    let edge = pow(max(1.0 - abs(dot(n, v)), 0.0), p.rim_spread.w);
    // Inferred: the original's sun vector points toward the sun, so the rim grows against it.
    let against = max(-dot(normalize(p.light.xyz), v) * p.rim_crank.rgb, vec3<f32>(0.0));
    return glow * edge * p.rim_tint.rgb * lamp.rgb * lamp.w * (1.0 + against);
}

@fragment
fn fragment(i: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(diffuse, diffuse_sampler, i.uv);
    let bump = textureSample(normal_map, normal_sampler, i.uv).xyz * 2.0 - 1.0;
    let gloss = textureSample(mask_map, mask_sampler, i.uv);
    let power = textureSample(power_map, power_sampler, i.uv).r;
    let vertex_normal = normalize(i.world_normal);
    let axes = surface_basis(i.world_position.xyz, vertex_normal, i.uv);
    if texel.a < p.options.z { discard; }

    var n = vertex_normal;
    if p.options.x > 0.0 {
        n = normalize(bump.x * axes.along + bump.y * axes.across + bump.z * vertex_normal);
    }
    var mask = 0.0;
    if p.options.y > 1.5 { mask = 1.0 - gloss.g; } else if p.options.y > 0.5 { mask = gloss.r; }
    let sharp = select(1.0, clamp(power, 0.01, 1.0), p.switches.z > 0.0);
    let skin = p.options.w > 0.5 && p.options.w < 1.5;
    let hair = p.options.w > 1.5;

    // The texture's stored value, before the sRGB decode.
    let d = sqrt(character_albedo(texel.rgb)) * p.tint.rgb;
    let v = normalize(frame::view.world_position - i.world_position.xyz);
    let visibility = sun_visibility(i.world_position, n);

    // NOT RETAIL YET: the original mixes sun and shade by a sunlight texture laid over the map, apart from the shadow map.
    let key = mix(p.lamps[0].shade, p.lamps[0].sun, visibility);
    let second = mix(p.lamps[1].shade, p.lamps[1].sun, visibility);
    let fill = mix(p.lamps[2].shade, p.lamps[2].sun, visibility);
    let back = mix(p.lamps[3].shade, p.lamps[3].sun, visibility);
    let key_gloss = mix(p.lamps[0].shade_gloss, p.lamps[0].sun_gloss, visibility);
    let second_gloss = mix(p.lamps[1].shade_gloss, p.lamps[1].sun_gloss, visibility);
    let to_key = lamp_direction(0u);
    let to_second = lamp_direction(1u);
    let to_fill = lamp_direction(2u);
    let key_facing = max(dot(n, to_key), 0.0);

    let direct = key_facing * key.rgb * key.w
        + max(dot(n, to_second), 0.0) * second.rgb * second.w
        + max(dot(n, to_fill), 0.0) * fill.rgb * fill.w;

    var key_lobes: vec2<f32>;
    var second_lobes: vec2<f32>;
    if hair {
        key_lobes = vec2<f32>(
            ward(n, v, to_key, axes, p.hair_spread.xy, p.hair_roughness.x, p.hair_roughness.z),
            ward(n, v, to_key, axes, p.hair_spread.zw, p.hair_roughness.y, p.hair_roughness.w));
        second_lobes = vec2<f32>(
            ward(n, v, to_second, axes, p.hair_spread.xy, p.hair_roughness.x, p.hair_roughness.z),
            ward(n, v, to_second, axes, p.hair_spread.zw, p.hair_roughness.y, p.hair_roughness.w));
        let angle = p.scales.x + dot(v, n) * p.scales.y;
        key_lobes *= angle;
        second_lobes *= angle;
    } else {
        key_lobes = blinn(n, v, to_key, p.spec_power.xy * sharp);
        second_lobes = blinn(n, v, to_second, p.spec_power.zw * sharp);
    }
    key_lobes *= mask_shares(mask, p.key_spread);
    second_lobes *= mask_shares(mask, p.second_spread);
    let specular = (key_lobes.x * p.broad_tint.rgb + key_lobes.y * p.tight_tint.rgb) * key_gloss.rgb * key_gloss.w
        + (second_lobes.x * p.broad_tint.rgb + second_lobes.y * p.tight_tint.rgb) * second_gloss.rgb * second_gloss.w;

    let around = irradiance(n) * select(d, vec3<f32>(1.0), hair);
    let edge = rim(n, v, lamp_direction(3u), back) * select(1.0, mask, skin || hair);
    // Cloth and board darken their cast shadow by the key light's angle too.
    let shadow = visibility * select(key_facing, 1.0, skin || hair);
    var c = (p.ambient.rgb * p.channels.x
        + d * direct * p.channels.y * p.diffuse_tint.rgb
        + around * p.channels.z
        + specular * p.channels.w
        + edge) * max(vec3<f32>(shadow), p.shadow_color.rgb);
    c = max(c, vec3<f32>(0.0));
    if skin {
        let mean = (c.r + c.g + c.b) / 3.0;
        let amount = p.desaturate.x * min(pow(mean, p.desaturate.y), 1.0);
        c = max(mix(c, vec3<f32>(dot(c, p.luminance.rgb)), amount), vec3<f32>(0.0));
    }
    c *= p.scales.z;
    return vec4<f32>(c * c * p.light.w, texel.a * p.tint.a);
}
