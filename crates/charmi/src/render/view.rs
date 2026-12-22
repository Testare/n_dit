use bevy::asset::{Assets, Handle};
use bevy::math::UVec2;
use bevy::prelude::*;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::globals::GlobalsBuffer;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    encase, BindGroup, BindGroupEntries, BufferUsages, CachedComputePipelineId,
    ComputePipelineDescriptor, PipelineCache,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::sync_world::RenderEntity;
use bevy::render::{Extract, Render, RenderApp, RenderStartup, RenderSystems};

use super::CharmiPhase;
use crate::{
    rsys_init_charmi_bind_group_layouts, CharCell, CharmiBindGroupLayouts, CharmiImage,
    TransformCh, TransformChUniforms,
};

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<ViewCh>::default(),));
    }

    fn finish(&self, app: &mut App) {
        let render_app = app.sub_app_mut(RenderApp);
        render_app
            .init_resource::<SortedViewChs>()
            .add_systems(
                RenderStartup,
                rsys_init_view_clear_pipeline.after(rsys_init_charmi_bind_group_layouts),
            )
            .add_systems(
                Render,

                (
                    rsys_sort_views.in_set(RenderSystems::CreateViews),
                    rsys_prepare_view_bind_groups.in_set(RenderSystems::PrepareBindGroups)
                ),)
            .add_systems(ExtractSchedule, rsys_on_view_changed);
    }
}

/// Represents the MainView, the one rendered to the terminal
/// In the future, will probably simply make a "ViewOutput(Box<dyn Write>)"
/// component or something like that
#[derive(Component, Debug)]
pub struct MainView;

#[derive(Resource, Clone, Debug, Default, Deref, DerefMut)]
pub struct SortedViewChs(pub Vec<Entity>);

/// Represents a Charmi "view"
#[derive(Clone, Component, Debug, ExtractComponent)]
#[require(TransformCh, CharmiPhase)]
#[extract_app(RenderApp)]
pub struct ViewCh {
    order: usize,
    size: UVec2,
    buffer: Handle<ShaderBuffer>,
}

impl ViewCh {
    pub fn resize(&mut self, size: UVec2, ast_buffers: &mut Assets<ShaderBuffer>) {
        self.size = size;
        Self::create_buffer(size, ast_buffers, &self.buffer);
    }

    pub fn new(order: usize, size: UVec2, ast_buffers: &mut Assets<ShaderBuffer>) -> Self {
        // Maybe we should initialize the buffers in a system and allow creating a ViewCh without
        // one?
        let buffer = ast_buffers.reserve_handle();
        Self::create_buffer(size, ast_buffers, &buffer);
        Self {
            order,
            size,
            buffer,
        }
    }

    fn create_buffer(
        size: UVec2,
        ast_buffers: &mut Assets<ShaderBuffer>,
        handle: &Handle<ShaderBuffer>,
    ) {
        let buffer_image = CharmiImage::new_fill(
            size.x,
            size.y,
            CharCell {
                ch: ' ' as u32,
                fg: 15,
                bg: 0,
                attr: 0,
            },
        );

        // Is this really the way we have to do this?
        let bytes =
            encase::StorageBuffer::<Vec<u8>>::content_of::<CharmiImage, Vec<u8>>(&buffer_image)
                .expect("Should have no trouble converting CharmiImage to Vec<u8>");
        let mut buffer = ShaderBuffer::from(bytes);
        // We need to enable the COPY_SRC usage so we can copy the buffer to the cpu
        buffer.buffer_usage |= BufferUsages::COPY_SRC;
        ast_buffers
            .insert(handle.id(), buffer)
            .expect("Should never fail after reserve_handle");
    }

    pub fn buffer(&self) -> &Handle<ShaderBuffer> {
        &self.buffer
    }

    pub fn buffer_len(&self) -> u32 {
        self.size.x * self.size.y
    }

    pub fn order(&self) -> usize {
        self.order
    }
}

#[derive(Clone, Component, ExtractComponent, Deref)]
#[extract_app(RenderApp)]
pub struct ViewChBindGroup(pub BindGroup);

fn rsys_on_view_changed(
    mut commands: Commands,
    eq_changed_views: Extract<Query<RenderEntity, Changed<ViewCh>>>,
) {
    for id in eq_changed_views.iter() {
        commands.entity(id).remove::<ViewChBindGroup>();
    }
}

fn rsys_sort_views(mut res_sorted_views: ResMut<SortedViewChs>, q_views: Query<(Entity, &ViewCh)>) {
    // TODO Run conditions or other optimizations
    **res_sorted_views = q_views.iter()
        .sort_by_key::<(Entity, &ViewCh), _>(|(_, view)|view.order())
        .map(|(entity, _)| entity)
        .collect();
}

fn rsys_prepare_view_bind_groups(
    mut commands: Commands,
    res_pipeline_cache: Res<PipelineCache>,
    charmi_layouts: Res<CharmiBindGroupLayouts>,
    render_device: Res<RenderDevice>,
    globals_buffer: Res<GlobalsBuffer>,
    transform_uniforms: Res<TransformChUniforms>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    mut q_views: ParamSet<(
        Query<(Entity, &ViewCh), Without<ViewChBindGroup>>,
        Query<(Entity, &ViewCh)>,
    )>,
) {
    let mut construct_bind_group = |id: Entity, view: &ViewCh| {
        let buffer = buffers.get(view.buffer()).unwrap();
        let transform_binding = transform_uniforms.binding().unwrap();
        let globals_binding = globals_buffer.buffer.binding().unwrap();

        let bind_group = render_device.create_bind_group(
            "Charmi view bind group",
            &res_pipeline_cache.get_bind_group_layout(&charmi_layouts.view_layout),
            &BindGroupEntries::sequential((
                buffer.buffer.as_entire_buffer_binding(),
                transform_binding,
                globals_binding,
            )),
        );
        commands.entity(id).insert(ViewChBindGroup(bind_group));
    };

    if transform_uniforms.buffer_recreated() {
        // Transform uniform
        for (id, view) in q_views.p1().iter() {
            construct_bind_group(id, view);
        }
    } else {
        for (id, view) in q_views.p0().iter() {
            construct_bind_group(id, view);
        }
    }
}

#[derive(Resource)]
pub struct ViewClearPipeline {
    pub pipeline: CachedComputePipelineId,
}

fn rsys_init_view_clear_pipeline(
    mut commands: Commands,
    res_charmi_layouts: Res<CharmiBindGroupLayouts>,
    res_pipeline_cache: Res<PipelineCache>,
) {
    let pipeline = res_pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("View Clear Pipeline".into()),
        layout: vec![res_charmi_layouts.view_layout.clone()],
        shader: super::CHARMI_VIEW_CLEAR_HANDLE,
        entry_point: Some("main".into()),
        zero_initialize_workgroup_memory: false,
        ..default()
    });
    commands.insert_resource(ViewClearPipeline { pipeline });
}
