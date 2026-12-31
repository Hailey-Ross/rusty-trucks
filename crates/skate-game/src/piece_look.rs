//! How the Object Dropper shows the piece under the view, a group and the pieces in hand: one extra pass on the
//! gameplay camera that exists only while something is highlighted.
//! docs/hails-additions/31-retail-menus.md#highlighted-pieces
use crate::park_layout::ParkPiece;
use crate::skate_world::PropInstance;
use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    core_pipeline::{
        FullscreenShader,
        core_3d::{CORE_3D_DEPTH_FORMAT, graph::{Core3d, Node3d}},
    },
    ecs::query::QueryItem,
    image::BevyDefault,
    mesh::{MeshVertexBufferLayoutRef, PrimitiveTopology},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_graph::{NodeRunError, RenderGraphContext, RenderGraphExt, RenderLabel, ViewNode, ViewNodeRunner},
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderDevice, RenderQueue},
        texture::{CachedTexture, TextureCache},
        view::{ExtractedView, ViewDepthTexture, ViewTarget},
    },
};

/// The colors (class `skatepark_presentation`, row `selection`: 82780830, 827808C8, 82780960) and the outline's edge
/// offset (class `post_fx`, row `edgedetect`: 827F7928). Display values, as retail adds them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LookTuning {
    /// Added to the piece under the view and to a group's pieces (look 1).
    pub hover: [f32; 3],
    /// The outline of the pieces in hand (look 2), and on a refused spot (look 5).
    pub held: [f32; 3],
    pub refused: [f32; 3],
    /// Pixels of a 720 line picture; 0 = no outline.
    pub outline: f32,
}

impl Default for LookTuning {
    fn default() -> Self {
        let color = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
        Self { hover: color([8, 16, 16]), held: color([55, 165, 255]), refused: color([255, 0, 0]), outline: 2.0 }
    }
}

impl LookTuning {
    /// Take a catalog value; false when `key` is not one of the looks'.
    pub(crate) fn set(&mut self, key: &str, value: f32) -> bool {
        let value = if value.is_finite() { value.max(0.0) } else { 0.0 };
        if key == "look_outline" {
            self.outline = value;
            return true;
        }
        let Some((name, channel)) = key.rsplit_once('_') else { return false };
        let color = match name {
            "look_hover" => &mut self.hover,
            "look_held" => &mut self.held,
            "placement_refused" => &mut self.refused,
            _ => return false,
        };
        let Some(channel) = ["red", "green", "blue"].iter().position(|c| *c == channel) else { return false };
        color[channel] = value;
        true
    }
}

/// The highlighted park pieces and loose objects by id.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub lit: Vec<u32>,
    pub held: Vec<u32>,
    pub refused: bool,
}

pub(crate) fn show(world: &mut World, shown: Shown) {
    let mut now = world.get_resource_or_init::<Shown>();
    if *now != shown {
        *now = shown;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Marked {
    mesh: AssetId<Mesh>,
    world_from_local: Mat4,
    held: bool,
}

/// What the pass draws this frame; no pieces = it does nothing.
#[derive(Resource, Clone, Debug, Default, ExtractResource)]
struct Draw {
    pieces: Vec<Marked>,
    outline: Vec4,
    glow: Vec4,
}

#[derive(Component, Clone, Copy, Default, ExtractComponent)]
struct LookView;

fn mark_camera(mut commands: Commands, cameras: Query<Entity, (With<crate::camera::GameplayCamera>, Without<LookView>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(LookView);
    }
}

fn gather(shown: Res<Shown>, tuning: Option<Res<crate::object_dropper::Tuning>>, mut draw: ResMut<Draw>,
    roots: Query<(Entity, Option<&ParkPiece>, Option<&PropInstance>), Or<(With<ParkPiece>, With<PropInstance>)>>,
    children: Query<&Children>, meshes: Query<(&Mesh3d, &GlobalTransform, &InheritedVisibility)>) {
    if shown.lit.is_empty() && shown.held.is_empty() {
        if !draw.pieces.is_empty() {
            draw.pieces = Vec::new();
        }
        return;
    }
    let look = tuning.map_or_else(LookTuning::default, |t| t.look);
    draw.pieces.clear();
    for (root, piece, prop) in &roots {
        let Some(id) = piece.map(|p| p.id).or(prop.map(|p| p.id)) else { continue };
        let held = shown.held.contains(&id);
        if !held && !shown.lit.contains(&id) {
            continue;
        }
        for part in children.iter_descendants(root) {
            if let Ok((mesh, place, visible)) = meshes.get(part) && visible.get() {
                draw.pieces.push(Marked { mesh: mesh.0.id(), world_from_local: place.to_matrix(), held });
            }
        }
    }
    let line = if shown.refused { look.refused } else { look.held };
    draw.outline = Vec3::from_array(line).extend(look.outline);
    draw.glow = Vec3::from_array(look.hover).extend(0.0);
}

/// Pixels for an edge offset given for 720 lines; at least one while there is an outline.
fn edge_pixels(offset: f32, height: u32) -> f32 {
    if offset > 0.0 { (offset * height as f32 / 720.0).round().max(1.0) } else { 0.0 }
}

pub(crate) struct PieceLookPlugin;

impl Plugin for PieceLookPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "piece_mask.wgsl");
        embedded_asset!(app, "piece_look.wgsl");
        app.init_resource::<Shown>()
            .init_resource::<Draw>()
            .add_plugins((ExtractResourcePlugin::<Draw>::default(), ExtractComponentPlugin::<LookView>::default()))
            .add_systems(Update, mark_camera)
            .add_systems(PostUpdate, gather
                .after(bevy::transform::TransformSystems::Propagate)
                .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<SpecializedMeshPipelines<MaskPipeline>>()
                .init_resource::<Prepared>()
                .add_systems(RenderStartup, initialize)
                .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
                .add_render_graph_node::<ViewNodeRunner<LookNode>>(Core3d, LookLabel)
                .add_render_graph_edges(Core3d, (crate::retail_exposure::ExposureLabel, LookLabel, Node3d::EndMainPassPostProcessing));
        }
    }
}

const MASK_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// One draw of piece_mask.wgsl.
#[derive(Clone, Copy, Debug, ShaderType)]
struct Placed {
    clip_from_local: Mat4,
    mark: Vec4,
}

/// Layout of `Look` in piece_look.wgsl.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct Look {
    outline: Vec4,
    glow: Vec4,
}

#[derive(Resource)]
struct MaskPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct MaskKey {
    samples: u32,
    held: bool,
}

impl SpecializedMeshPipeline for MaskPipeline {
    type Key = MaskKey;

    fn specialize(&self, key: MaskKey, layout: &MeshVertexBufferLayoutRef) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        // Depth states 8 and 9 (82CF5A10): a piece in hand is marked through whatever stands before it.
        let (depth_compare, bias) = if key.held {
            (CompareFunction::Always, DepthBiasState::default())
        } else {
            // Reverse depth: the bias keeps the piece in front of its own drawn surface.
            (CompareFunction::GreaterEqual, DepthBiasState { constant: 64, slope_scale: 1.0, clamp: 0.0 })
        };
        Ok(RenderPipelineDescriptor {
            label: Some("piece mask".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState {
                shader: self.shader.clone(),
                buffers: vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0)])?],
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                targets: vec![Some(ColorTargetState { format: MASK_FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT, depth_write_enabled: false, depth_compare, stencil: default(), bias,
            }),
            multisample: MultisampleState { count: key.samples, ..default() },
            ..default()
        })
    }
}

#[derive(Resource)]
struct LookPipeline {
    layout: BindGroupLayoutDescriptor,
    /// HDR and LDR views.
    pipelines: [CachedRenderPipelineId; 2],
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>) {
    commands.insert_resource(MaskPipeline {
        layout: BindGroupLayoutDescriptor::new("piece mask",
            &BindGroupLayoutEntries::single(ShaderStages::VERTEX_FRAGMENT, uniform_buffer::<Placed>(true))),
        shader: assets.load(AssetPath::from(embedded_path!("piece_mask.wgsl")).with_source("embedded")),
    });
    let layout = BindGroupLayoutDescriptor::new("piece look", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (
        texture_2d(TextureSampleType::Float { filterable: false }),
        texture_2d(TextureSampleType::Float { filterable: false }),
        uniform_buffer::<Look>(false),
    )));
    let queue = |format| cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("piece look".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load(AssetPath::from(embedded_path!("piece_look.wgsl")).with_source("embedded")),
            targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    let pipelines = [queue(ViewTarget::TEXTURE_FORMAT_HDR), queue(TextureFormat::bevy_default())];
    commands.insert_resource(LookPipeline { layout, pipelines });
}

struct MaskDraw {
    pipeline: CachedRenderPipelineId,
    mesh: AssetId<Mesh>,
    offset: u32,
}

/// The pass of this frame; empty while nothing is highlighted.
#[derive(Resource, Default)]
struct Prepared {
    draws: Vec<MaskDraw>,
    placed: DynamicUniformBuffer<Placed>,
    look: UniformBuffer<Look>,
    /// The mask, and what a multisampled one resolves into.
    mask: Option<(CachedTexture, Option<CachedTexture>)>,
}

#[allow(clippy::too_many_arguments)]
fn prepare(draw: Res<Draw>, mut prepared: ResMut<Prepared>, pipeline: Option<Res<MaskPipeline>>, mut pipelines: ResMut<SpecializedMeshPipelines<MaskPipeline>>,
    cache: Res<PipelineCache>, meshes: Res<RenderAssets<RenderMesh>>, mut textures: ResMut<TextureCache>, device: Res<RenderDevice>, queue: Res<RenderQueue>,
    views: Query<(&ExtractedView, &ViewDepthTexture), With<LookView>>) {
    let p = &mut *prepared;
    p.draws.clear();
    p.mask = None;
    if draw.pieces.is_empty() {
        return;
    }
    let (Some(pipeline), Some((view, depth))) = (pipeline, views.iter().next()) else { return };
    let samples = depth.texture.sample_count();
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    p.placed.clear();
    for piece in &draw.pieces {
        let Some(mesh) = meshes.get(piece.mesh).filter(|m| m.primitive_topology() == PrimitiveTopology::TriangleList) else { continue };
        let key = MaskKey { samples, held: piece.held };
        let Ok(id) = pipelines.specialize(&cache, &pipeline, key, &mesh.layout) else { continue };
        let mark = if piece.held { Vec4::X } else { Vec4::Y };
        let offset = p.placed.push(&Placed { clip_from_local: clip_from_world * piece.world_from_local, mark });
        p.draws.push(MaskDraw { pipeline: id, mesh: piece.mesh, offset });
    }
    if p.draws.is_empty() {
        return;
    }
    let size = depth.texture.size();
    p.placed.write_buffer(&device, &queue);
    p.look.set(Look { outline: draw.outline.truncate().extend(edge_pixels(draw.outline.w, size.height)), glow: draw.glow });
    p.look.write_buffer(&device, &queue);
    let mut texture = |sample_count, usage| textures.get(&device, TextureDescriptor {
        label: Some("piece mask"), size, mip_level_count: 1, sample_count, dimension: TextureDimension::D2, format: MASK_FORMAT,
        usage, view_formats: &[],
    });
    let read = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    p.mask = Some(if samples > 1 {
        (texture(samples, TextureUsages::RENDER_ATTACHMENT), Some(texture(1, read)))
    } else {
        (texture(1, read), None)
    });
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, RenderLabel)]
struct LookLabel;

#[derive(Default)]
struct LookNode;

impl ViewNode for LookNode {
    type ViewQuery = (&'static ViewTarget, &'static ViewDepthTexture, &'static LookView);

    fn run<'w>(&self, _: &mut RenderGraphContext, context: &mut RenderContext, (target, depth, _): QueryItem<Self::ViewQuery>,
        world: &'w World) -> Result<(), NodeRunError> {
        let prepared = world.resource::<Prepared>();
        let Some((mask, resolved)) = &prepared.mask else { return Ok(()) };
        let (Some(masks), Some(looks)) = (world.get_resource::<MaskPipeline>(), world.get_resource::<LookPipeline>()) else { return Ok(()) };
        let cache = world.resource::<PipelineCache>();
        let (Some(pipeline), Some(placed), Some(look)) = (cache.get_render_pipeline(looks.pipelines[usize::from(!target.is_hdr())]),
            prepared.placed.binding(), prepared.look.binding()) else { return Ok(()) };
        let group = context.render_device().create_bind_group("piece mask", &cache.get_bind_group_layout(&masks.layout),
            &BindGroupEntries::single(placed));
        let (meshes, buffers) = (world.resource::<RenderAssets<RenderMesh>>(), world.resource::<MeshAllocator>());
        {
            let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("piece mask"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &mask.default_view, depth_slice: None, resolve_target: resolved.as_ref().map(|t| &*t.default_view),
                    ops: Operations {
                        load: LoadOp::Clear(LinearRgba::NONE.into()),
                        store: if resolved.is_some() { StoreOp::Discard } else { StoreOp::Store },
                    },
                })],
                // Read only.
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment { view: depth.view(), depth_ops: None, stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            for draw in &prepared.draws {
                let (Some(pipeline), Some(mesh), Some(vertices)) =
                    (cache.get_render_pipeline(draw.pipeline), meshes.get(draw.mesh), buffers.mesh_vertex_slice(&draw.mesh)) else { continue };
                pass.set_render_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[draw.offset]);
                pass.set_vertex_buffer(0, vertices.buffer.slice(..));
                match &mesh.buffer_info {
                    RenderMeshBufferInfo::Indexed { count, index_format } => {
                        let Some(indices) = buffers.mesh_index_slice(&draw.mesh) else { continue };
                        pass.set_index_buffer(indices.buffer.slice(..), *index_format);
                        pass.draw_indexed(indices.range.start..indices.range.start + count, vertices.range.start as i32, 0..1);
                    }
                    RenderMeshBufferInfo::NonIndexed => pass.draw(vertices.range.clone(), 0..1),
                }
            }
        }
        // Past this point the pass must draw: post_process_write swaps the view's textures.
        let post = target.post_process_write();
        let mask = &resolved.as_ref().unwrap_or(mask).default_view;
        let group = context.render_device().create_bind_group("piece look", &cache.get_bind_group_layout(&looks.layout),
            &BindGroupEntries::sequential((post.source, mask, look)));
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("piece look"),
            color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None,
                ops: Operations::default() })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Shown>().init_resource::<Draw>().add_systems(Update, gather);
        app
    }

    fn mesh(app: &mut App, root: Entity, visible: bool) {
        let visible = if visible { InheritedVisibility::VISIBLE } else { InheritedVisibility::HIDDEN };
        app.world_mut().spawn((Mesh3d::default(), GlobalTransform::from_xyz(1.0, 2.0, 3.0), visible, ChildOf(root)));
    }

    #[test]
    fn only_the_shown_pieces_and_objects_are_drawn_and_nothing_afterward() {
        let mut app = app();
        let piece = app.world_mut().spawn(ParkPiece { id: 1, template: "curb".into() }).id();
        let prop = app.world_mut().spawn(PropInstance { id: 2, template: "cone".into(), name: "cone#2".into() }).id();
        let other = app.world_mut().spawn(ParkPiece { id: 3, template: "curb".into() }).id();
        for root in [piece, prop, other] {
            mesh(&mut app, root, true);
        }
        mesh(&mut app, piece, false);
        app.update();
        assert!(app.world().resource::<Draw>().pieces.is_empty());

        show(app.world_mut(), Shown { lit: vec![1, 2], ..default() });
        app.update();
        let draw = app.world().resource::<Draw>();
        assert_eq!(draw.pieces.len(), 2, "a hidden part and the other piece are left out");
        assert!(draw.pieces.iter().all(|p| !p.held && p.world_from_local.w_axis == Vec4::new(1.0, 2.0, 3.0, 1.0)));

        show(app.world_mut(), Shown { held: vec![2], ..default() });
        app.update();
        let draw = app.world().resource::<Draw>();
        assert!(matches!(draw.pieces[..], [Marked { held: true, .. }]));
        assert_eq!(draw.outline, Vec3::from_array(LookTuning::default().held).extend(2.0));

        show(app.world_mut(), Shown { held: vec![2], refused: true, ..default() });
        app.update();
        assert_eq!(app.world().resource::<Draw>().outline, Vec4::new(1.0, 0.0, 0.0, 2.0));

        show(app.world_mut(), Shown::default());
        app.update();
        assert!(app.world().resource::<Draw>().pieces.is_empty());
    }

    #[test]
    fn catalog_values_replace_the_colors_one_channel_at_a_time() {
        let mut look = LookTuning::default();
        assert_eq!(look.held.map(|v| (v * 255.0).round() as u8), [0x37, 0xA5, 0xFF]);
        assert!(look.set("look_held_green", 0.5) && look.set("placement_refused_blue", -1.0) && look.set("look_outline", 3.0));
        assert_eq!((look.held[1], look.refused[2], look.outline), (0.5, 0.0, 3.0));
        assert!(!look.set("look_held", 1.0) && !look.set("held_yaw_speed", 1.0) && !look.set("look_held_alpha", 1.0));
    }

    #[test]
    fn the_outline_keeps_its_width_on_screen() {
        assert_eq!([720, 1080, 1440, 2160, 200].map(|h| edge_pixels(2.0, h)), [2.0, 3.0, 4.0, 6.0, 1.0]);
        assert_eq!(edge_pixels(0.0, 1080), 0.0);
    }

    fn module(source: &str, path: &str) -> naga::Module {
        use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor};
        let mut composer = Composer::default().with_capabilities(naga::valid::Capabilities::all());
        if let Err(e) = composer.add_composable_module(ComposableModuleDescriptor {
            source: include_str!("../../../vendor/bevy_core_pipeline/src/fullscreen_vertex_shader/fullscreen.wgsl"),
            file_path: "fullscreen.wgsl",
            ..Default::default()
        }) {
            panic!("{}", e.emit_to_string(&composer));
        }
        let module = composer
            .make_naga_module(NagaModuleDescriptor { source, file_path: path, ..Default::default() })
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&composer)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap();
        module
    }

    #[test]
    fn both_shaders_validate_and_match_their_uniforms() {
        for (source, path, binding, size) in [
            (include_str!("piece_mask.wgsl"), "piece_mask.wgsl", 0, Placed::min_size().get()),
            (include_str!("piece_look.wgsl"), "piece_look.wgsl", 2, Look::min_size().get()),
        ] {
            let module = module(source, path);
            let uniform = module.global_variables.iter().map(|(_, v)| v)
                .find(|v| v.binding.as_ref().is_some_and(|b| b.group == 0 && b.binding == binding)).expect("uniform");
            let naga::TypeInner::Struct { span, .. } = module.types[uniform.ty].inner else { panic!("a struct") };
            assert_eq!(u64::from(span), size, "{path}");
        }
    }
}
