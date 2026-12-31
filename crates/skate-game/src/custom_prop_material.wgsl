// The retail loose prop shader (dynamicobject_defaultPS, family 15 of retail_world.wgsl) for a mod's own GLB.
// docs/hails-additions/59-custom-props.md#light
#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings as frame}
#import bevy_pbr::shadows::fetch_directional_shadow
#import skate_character_lighting::character_albedo

struct PropParams {
    // xyz: towards the sun, w: scene exposure.
    light: vec4<f32>,
    // m_params of material_dynamicobject.
    rows: array<vec4<f32>, 2>,
    // The props' world shadow (retail_render PropWorldShadow::row) and the dynamic shadow switch in z.
    shadow: vec4<f32>,
    // glTF: base color factor, emissive factor.
    tint: vec4<f32>,
    glow: vec4<f32>,
    // glTF: x roughness factor, y normal map present, z emissive map present, w alpha cutoff (0 = opaque).
    options: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> p: PropParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var normal_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var rough_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var rough_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var glow_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var glow_sampler: sampler;

@fragment
fn fragment(i: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let tex = textureSample(diffuse, diffuse_sampler, i.uv);
    let nm = textureSample(normal_map, normal_sampler, i.uv).xyz;
    let rough = saturate(textureSample(rough_map, rough_sampler, i.uv).g * p.options.x);
    let glow_tex = textureSample(glow_map, glow_sampler, i.uv).rgb;
    let wn = normalize(i.world_normal) * select(-1.0, 1.0, front);
    // glTF's tangent frame from the derivatives (character_normal's).
    let rpos = i.world_position.xyz - frame::view.world_position;
    let dp1 = dpdx(rpos);
    let dp2 = dpdy(rpos);
    let du1 = dpdx(i.uv);
    let du2 = dpdy(i.uv);
    var kt = cross(dp2, wn) * du1.x + cross(wn, dp1) * du2.x;
    var kb = cross(dp2, wn) * du1.y + cross(wn, dp1) * du2.y;
    kt *= -inverseSqrt(max(dot(kt, kt), 1e-12));
    kb *= inverseSqrt(max(dot(kb, kb), 1e-12));
    let alpha = tex.a * p.tint.a;
    if p.options.w > 0.0 && alpha < p.options.w { discard; }

    let d = character_albedo(tex.rgb) * p.tint.rgb;
    let raw = select(vec3<f32>(0.0, 0.0, 1.0), nm * 2.0 - 1.0, p.options.y > 0.0);
    let vnd = raw * inverseSqrt(max(dot(raw, raw), 1e-12));
    let n = normalize(vnd.x * kt + vnd.y * kb + vnd.z * wn);
    let sun = p.light.xyz;
    let nl = dot(n, sun);
    let s = vec2<f32>(0.58 * sign(dot(kt, sun)), 0.62 * sign(dot(kb, sun)));
    let kd_raw = vnd.x * s.x + vnd.y * s.y + vnd.z * 0.39;
    let view_z = (frame::view.view_from_world * i.world_position).z;
    var csm = 1.0;
    var world_visibility = 1.0;
    for (var id = 0u; id < frame::lights.n_directional_lights; id += 1u) {
        if (frame::lights.directional_lights[id].flags & 5u) == 5u && p.shadow.z > 0.0 {
            csm = fetch_directional_shadow(id, i.world_position, wn, view_z);
            break;
        }
    }
    if p.shadow.w > 0.0 {
        for (var id = 0u; id < frame::lights.n_directional_lights; id += 1u) {
            let wl = frame::lights.directional_lights[id];
            if (wl.flags & 9u) != 9u { continue; }
            let c = wl.cascades[0].clip_from_world * i.world_position;
            if all(abs(c.xy) <= vec2<f32>(1.0)) {
                let scale = p.shadow.y / f32(textureDimensions(frame::directional_shadow_textures).x);
                let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * scale;
#ifdef NO_ARRAY_TEXTURES_SUPPORT
                let lit = textureSampleCompareLevel(frame::directional_shadow_textures, frame::directional_shadow_textures_comparison_sampler, uv, c.z);
#else
                let lit = textureSampleCompareLevel(frame::directional_shadow_textures, frame::directional_shadow_textures_comparison_sampler, uv, i32(wl.depth_texture_base_index), c.z);
#endif
                world_visibility = max(lit, p.shadow.x);
            }
            break;
        }
    }
    let shade = min(select(0.0, 1.0, nl >= 0.0) * csm, world_visibility);
    let counter = p.rows[1].w * saturate(dot(n, vec3<f32>(-sun.x, sun.y, -sun.z)));
    let light = vec3<f32>(saturate(nl) * shade + counter) + p.rows[1].xyz;
    var lin = kd_raw * 2.39562 * light * d;
    // A glTF model has a roughness map in place of the retail specular map (strength, power).
    let smooth_part = 1.0 - rough;
    let vd = -normalize(rpos);
    let vt = normalize(vec3<f32>(dot(vd, kt), dot(vd, kb), dot(vd, wn)));
    let reflected = vec3<f32>(s, 0.39) - 2.0 * kd_raw * vnd;
    let ks = pow(max(saturate(dot(vt, -reflected)), 1e-6), 10.0 + 290.0 * smooth_part);
    lin += ks * vec3<f32>(2.1, 1.8, 1.5) * shade * smooth_part * smooth_part;
    lin += p.glow.rgb * select(vec3<f32>(1.0), character_albedo(glow_tex), p.options.z > 0.0);
    return vec4<f32>(max(lin, vec3<f32>(0.0)) * p.rows[0].y * p.light.w, 1.0);
}
