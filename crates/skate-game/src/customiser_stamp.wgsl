// StandardMaterial entry point; the added block only composes skin-stamp albedo.
// Bevy 0.18.1 pbr.wgsl, MIT/Apache-2.0, copyright Bevy contributors.
struct SkinStamp {
    transform: vec4<f32>,
    rectangle: vec4<f32>,
    enabled: vec4<f32>,
    row_x: vec4<f32>,
    row_y: vec4<f32>,
    dirt: vec4<f32>,
    board: vec4<f32>,
    board_grip: vec4<f32>,
    board_graphic: vec4<f32>,
    board_edge: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var stamp_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var stamp_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var hair_opacity: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var hair_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> stamp: SkinStamp;
#import bevy_pbr::{
    pbr_types,
    pbr_functions::alpha_discard,
    pbr_fragment::pbr_input_from_standard_material,
    decal::clustered::apply_decals,
}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import skate_character_lighting::{CharacterParams, shade_character, character_normal, character_albedo}
#import bevy_pbr::pbr_bindings
#import bevy_pbr::mesh_functions::get_tag
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var retail_mask: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var retail_mask_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var<uniform> retail: CharacterParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var dirt_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var board_grip_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var board_graphic_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(111) var board_edge_texture: texture_2d<f32>;

// The deck's texture layout (docs/hails-additions/58-custom-boards.md#deck-layout). Swap this one if the grip and the
// graphic picture come out on each other's side.
const GRIP_IS_UPPER_HALF: bool = true;
const UPPER_HALF: vec4<f32> = vec4<f32>(0.008, 0.012, 0.898, 0.486);
const LOWER_HALF: vec4<f32> = vec4<f32>(0.006, 0.512, 0.883, 0.993);
const EDGE_STRIP: vec4<f32> = vec4<f32>(0.921, 0.012, 0.973, 0.979);
const EDGE_BEGINS_AT_U: f32 = 0.91;

// `uv` in `area` (min.xy, max.zw) to the shown `cell` of the picture, half a texel inside it so frames do not bleed.
fn board_uv(uv: vec2<f32>, area: vec4<f32>, cell: vec4<f32>, size: vec2<u32>) -> vec2<f32> {
    let p = saturate((uv - area.xy) / (area.zw - area.xy));
    let inset = 0.5 / vec2<f32>(size);
    return clamp(cell.xy + p * cell.zw, cell.xy + inset, cell.xy + cell.zw - inset);
}
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#endif

#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither;
#endif

#ifdef MESHLET_MESH_MATERIAL_PASS
#import bevy_pbr::meshlet_visibility_buffer_resolve::resolve_vertex_output
#endif

#ifdef OIT_ENABLED
#import bevy_core_pipeline::oit::oit_draw
#endif // OIT_ENABLED

#ifdef FORWARD_DECAL
#import bevy_pbr::decal::forward::get_forward_decal_info
#endif

@fragment
fn fragment(
#ifdef MESHLET_MESH_MATERIAL_PASS
    @builtin(position) frag_coord: vec4<f32>,
#else
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
#endif
) -> FragmentOutput {
#ifdef MESHLET_MESH_MATERIAL_PASS
    let vertex_output = resolve_vertex_output(frag_coord);
    let is_front = true;
#endif

    var in = vertex_output;

    // If we're in the crossfade section of a visibility range, conditionally
    // discard the fragment according to the visibility pattern.
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif

#ifdef FORWARD_DECAL
    let forward_decal_info = get_forward_decal_info(in);
    in.world_position = forward_decal_info.world_position;
    in.uv = forward_decal_info.uv;
#endif

    // generate a PbrInput struct from the StandardMaterial bindings
    var pbr_input = pbr_input_from_standard_material(in, is_front);
#ifndef PREPASS_PIPELINE
    // Preserve authored alpha as specular data before opacity/tattoos/discard.
    let retail_albedo=textureSample(pbr_bindings::base_color_texture,pbr_bindings::base_color_sampler,in.uv);
    let retail_mapped=character_normal(in.world_position,in.world_normal,in.uv,
        textureSample(pbr_bindings::normal_map_texture,pbr_bindings::normal_map_sampler,in.uv).xy);
    let retail_n=select(normalize(in.world_normal),retail_mapped,retail.options.x>0.0);
    if retail.light.w>0.0 && retail.tint.w>0.0 {
        pbr_input.material.base_color=vec4<f32>(character_albedo(retail_albedo.rgb)*retail.tint.rgb,retail_albedo.a);
    }
#endif



#ifdef VERTEX_UVS_B
    // The diffuse alpha is NOT coverage. Hair has a separate red-channel
    // opacity map on secondary UVs (cac_hair_defaultVS/PS).
    let hair_alpha = textureSample(hair_opacity, hair_sampler, in.uv_b).r;
    pbr_input.material.base_color.a = mix(pbr_input.material.base_color.a, hair_alpha, stamp.enabled.y);
    // cacstamp_skin_defaultPS: skin * (1 + (decal.rgb - 1) * decal.a).
    // Its VS transforms TEXCOORD1 by the two i_customGraphic rows.
    // A retail placement (enabled.z): the matrix rows (82C2E3A8), drawn where the graphic UV is inside 0..1
    // (what retail draws outside is not read; doc 43 "Tattoos").
    let matrix_uv = vec2<f32>(dot(stamp.row_x.xyz, vec3<f32>(in.uv_b, 1.0)), dot(stamp.row_y.xyz, vec3<f32>(in.uv_b, 1.0)));
    let retail_placed = stamp.enabled.z > 0.0;
    let stamp_uv = select(in.uv_b * stamp.transform.xy + stamp.transform.zw, matrix_uv, retail_placed);
    let decal = textureSample(stamp_texture, stamp_sampler, stamp_uv);
    let inside = select(all(in.uv_b >= stamp.rectangle.xy) && all(in.uv_b <= stamp.rectangle.zw),
        all(matrix_uv >= vec2<f32>(0.0)) && all(matrix_uv <= vec2<f32>(1.0)), retail_placed);
    let opacity = decal.a * stamp.enabled.x * select(0.0, 1.0, inside);
    let base = pbr_input.material.base_color.rgb;
    let stamped = select(base * mix(vec3<f32>(1.0), decal.rgb, opacity), mix(base, decal.rgb, opacity), stamp.enabled.w > 0.0);
    pbr_input.material.base_color = vec4<f32>(stamped, pbr_input.material.base_color.a);
#endif

#ifndef PREPASS_PIPELINE
    if stamp.board.w < 0.0 {
        pbr_input.N = retail_n;
    }
    if stamp.board.x + stamp.board.y + stamp.board.z > 0.0 {
        let grip_area = select(LOWER_HALF, UPPER_HALF, GRIP_IS_UPPER_HALF);
        let graphic_area = select(UPPER_HALF, LOWER_HALF, GRIP_IS_UPPER_HALF);
        let grip = textureSample(board_grip_texture, pbr_bindings::base_color_sampler,
            board_uv(in.uv, grip_area, stamp.board_grip, textureDimensions(board_grip_texture)));
        let graphic = textureSample(board_graphic_texture, pbr_bindings::base_color_sampler,
            board_uv(in.uv, graphic_area, stamp.board_graphic, textureDimensions(board_graphic_texture)));
        let edge = textureSample(board_edge_texture, pbr_bindings::base_color_sampler,
            board_uv(in.uv, EDGE_STRIP, stamp.board_edge, textureDimensions(board_edge_texture)));
        let on_edge = in.uv.x > EDGE_BEGINS_AT_U;
        let on_grip = (in.uv.y < 0.5) == GRIP_IS_UPPER_HALF;
        let picture = select(select(graphic, grip, on_grip), edge, on_edge);
        let used = select(select(stamp.board.y, stamp.board.x, on_grip), stamp.board.z, on_edge);
        let retail_shaded = retail.light.w > 0.0 && retail.tint.w > 0.0;
        let painted = select(picture.rgb * pbr_bindings::material.base_color.rgb,
            character_albedo(picture.rgb) * retail.tint.rgb, retail_shaded);
        let below = pbr_input.material.base_color;
        pbr_input.material.base_color = vec4<f32>(mix(below.rgb, painted, picture.a * used), below.a);
    }

    // decal2 (cloth, skin) / decal (face), after the stamp: lerp to the unsquared dirt by its alpha x i_params.
    let dirt = textureSample(dirt_texture, pbr_bindings::base_color_sampler, in.uv);
    let soiled = mix(pbr_input.material.base_color.rgb, dirt.rgb, dirt.a * stamp.dirt.x);
    pbr_input.material.base_color = vec4<f32>(soiled, pbr_input.material.base_color.a);

    // An NPC fade (vendor/README.md "Fade alpha in MeshTag"): the blocks above put the outfit's own alpha back.
#ifndef MESHLET_MESH_MATERIAL_PASS
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    let fade_tag = get_tag(in.instance_index);
    if fade_tag != 0u {
        let fade = bitcast<f32>(fade_tag ^ 0x80000000u);
        var own = retail_albedo.a;
#ifdef VERTEX_UVS_B
        own = mix(own, hair_alpha, stamp.enabled.y);
#endif
        pbr_input.material.base_color.a = select(own * fade, -fade, fade < 0.0);
    }
#endif
#endif
#endif

    // alpha discard
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);

    // clustered decals
    apply_decals(&pbr_input);

#ifdef PREPASS_PIPELINE
    // write the gbuffer, lighting pass id, and optionally normal and motion_vector textures
    let out = deferred_output(in, pbr_input);
#else
    // in forward mode, we calculate the lit color immediately, and then apply some post-lighting effects here.
    // in deferred mode the lit color and these effects will be calculated in the deferred lighting shader
    var out: FragmentOutput;
    if retail.light.w > 0.0 && retail.tint.w > 0.0 {
        let mask = textureSample(retail_mask, retail_mask_sampler, in.uv).r;
        let own_model = stamp.board.w > 1.5;
        let shine = select(select(select(retail_albedo.a, mask, retail.options.y > 0.0), stamp.board.w, stamp.board.w > 0.0),
            1.0 - pbr_input.material.perceptual_roughness, own_model);
        out.color = shade_character(retail, retail_n, pbr_input.world_position,
            pbr_input.material.base_color.rgb,
            character_albedo(retail_albedo.rgb),
            shine,
            pbr_input.material.base_color.a);
        out.color = vec4<f32>(out.color.rgb + select(vec3<f32>(0.0), pbr_input.material.emissive.rgb, own_model), out.color.a);
    } else if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }

    // apply in-shader post processing (fog, alpha-premultiply, and also tonemapping, debanding if the camera is non-hdr)
    // note this does not include fullscreen postprocessing effects like bloom.
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
#endif

#ifdef OIT_ENABLED
    let alpha_mode = pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if alpha_mode != pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE {
        // The fragments will only be drawn during the oit resolve pass.
        oit_draw(in.position, out.color);
        discard;
    }
#endif // OIT_ENABLED

#ifdef FORWARD_DECAL
        out.color.a = min(forward_decal_info.alpha, out.color.a);
#endif

        return out;
}
