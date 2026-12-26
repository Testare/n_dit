use std::marker::PhantomData;

use bevy::ecs::system::lifetimeless::SRes;
use bevy::ecs::system::SystemParamItem;
use bevy::extract::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::material::descriptor::BindGroupLayoutDescriptor;
use bevy::prelude::*;
use bevy::render::material_bind_groups::FallbackBuffer;
use bevy::render::render_asset::{PrepareAssetError, RenderAsset, RenderAssetPlugin, RenderAssets};
use bevy::render::render_resource::{
    AsBindGroup, AsBindGroupError, BindGroup, CachedComputePipelineId, ComputePass,
    ComputePipelineDescriptor, PipelineCache,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::GpuShaderBuffer;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::ShaderRef;

use crate::{
    CharmiBindGroupLayouts, CharmiFunction, CharmiFunctionError, CharmiFunctionId, CharmiFunctions, CharmiPhase, CharmiPhaseItem, DefaultRenderLayer, FetchPipelineId, TransformCh, TranslatedRenderLayer, ViewCh, ViewLayers, rsys_init_charmi_bind_group_layouts,
};

// TODO BEFOREMERGE rename to MaterialSpriteCh
#[derive(Clone, Component, Debug, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct MaterialPaneCh<M: MaterialCh>(pub Handle<M>);

pub trait MaterialCh: Sized + Asset + Clone + AsBindGroup {
    fn shader() -> ShaderRef;
}

#[derive(Clone, Copy, Debug)]
pub struct MaterialChPlugin<M: MaterialCh>(PhantomData<M>);

impl<M: MaterialCh> Default for MaterialChPlugin<M> {
    fn default() -> Self {
        MaterialChPlugin(PhantomData::<M>)
    }
}

impl <M: MaterialCh> FetchPipelineId for M {
    type Res = MaterialChPipeline<M>;

    fn pipeline_id(res: &Self::Res) -> CachedComputePipelineId {
        res.pipeline
    }
}

impl<M: MaterialCh> Plugin for MaterialChPlugin<M> {
    fn build(&self, app: &mut App) {
        app.init_asset::<M>().add_plugins((
            RenderAssetPlugin::<MaterialChBindGroup<M>>::default(),
            ExtractComponentPlugin::<MaterialPaneCh<M>, RenderApp>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<DrawMaterialFunction<M>>()
            .add_systems(
                RenderStartup,
                rsys_init_material_ch_pipeline::<M>.after(rsys_init_charmi_bind_group_layouts),
            )
            .add_systems(
                Render,
                rsys_queue_charmi_material_sprites::<M>.in_set(RenderSystems::Queue),
            );
    }
}

#[derive(Resource, Debug)]
pub struct MaterialChPipeline<M: MaterialCh> {
    pub material_layout: BindGroupLayoutDescriptor,
    pub pipeline: CachedComputePipelineId,
    _phantom_data: PhantomData<M>,
}

pub fn rsys_init_material_ch_pipeline<M: MaterialCh>(
    mut commands: Commands,
    res_render_device: Res<RenderDevice>,
    res_charmi_layouts: Res<CharmiBindGroupLayouts>,
    res_asset_server: Res<AssetServer>,
    res_pipeline_cache: Res<PipelineCache>,
) {
    let material_layout = M::bind_group_layout_descriptor(&res_render_device);

    let shader = match M::shader() {
        ShaderRef::Default => res_asset_server.load(""), // TODO BEFOREMERGE better default, probably just grey boxes
        ShaderRef::Path(path) => res_asset_server.load(path),
        ShaderRef::Handle(handle) => handle.clone(),
    };
    let pipeline = res_pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some(format!("MaterialChPipeline[{}]", M::type_path()).into()),
        layout: vec![
            res_charmi_layouts.view_layout.clone(),
            res_charmi_layouts.sprite_layout.clone(),
            material_layout.clone(),
        ],
        shader,
        entry_point: Some("main".into()),
        zero_initialize_workgroup_memory: false,
        ..default()
    });
    commands.insert_resource(MaterialChPipeline::<M> {
        material_layout,
        pipeline,
        _phantom_data: default(),
    });
}

#[derive(Debug, Deref)]
pub struct MaterialChBindGroup<M: MaterialCh>(#[deref] BindGroup, PhantomData<M>);

impl<M: MaterialCh> RenderAsset for MaterialChBindGroup<M> {
    type SourceAsset = M;

    type Param = (
        SRes<MaterialChPipeline<M>>,
        SRes<RenderDevice>,
        SRes<PipelineCache>,
        SRes<FallbackBuffer>,
        SRes<RenderAssets<GpuShaderBuffer>>,
        M::Param,
    );

    fn prepare_asset(
        source_asset: Self::SourceAsset,
        _asset_id: AssetId<Self::SourceAsset>,
        param: &mut SystemParamItem<Self::Param>,
        _previous_asset: Option<&Self>,
    ) -> Result<Self, PrepareAssetError<Self::SourceAsset>> {
        let (
            pipeline,
            render_device,
            pipeline_cache,
            fallback_buffer,
            gpu_shader_buffers,
            ref mut mat_param,
        ) = param;

        match source_asset.as_bind_group(
            &pipeline.material_layout,
            render_device.as_ref(),
            pipeline_cache,
            fallback_buffer,
            gpu_shader_buffers,
            mat_param,
        ) {
            Ok(prepared_bind_group) => Ok(Self(prepared_bind_group.bind_group, PhantomData::<M>)),
            Err(AsBindGroupError::RetryNextUpdate) => {
                Err(PrepareAssetError::RetryNextUpdate(source_asset))
            },
            Err(e) => Err(PrepareAssetError::AsBindGroupError(e)),
        }
    }
}

fn rsys_queue_charmi_material_sprites<M: MaterialCh>(
    res_default_layer: Res<DefaultRenderLayer>,
    res_material: Res<DrawMaterialFunction<M>>,
    q_charmi_material_rect: Query<(Entity, &MaterialPaneCh<M>, &TransformCh)>,
    mut q_views: Query<(&mut CharmiPhase, Option<&ViewLayers>), With<ViewCh>>,
    q_render_layers: Query<&TranslatedRenderLayer>,
) {
    for (mut charmi_phase, view_layers) in q_views.iter_mut() {
        let view_layers = res_default_layer.unwrap(view_layers);
        let render_layer_entities: Vec<_> = view_layers
            .iter()
            .flat_map(|id| q_render_layers.get(*id).ok())
            .flat_map(|trl| trl.entities().iter())
            .collect();

        for (id, rect, transform) in render_layer_entities
            .into_iter()
            .flat_map(|id| q_charmi_material_rect.get(*id).ok())
        {
            charmi_phase.push(CharmiPhaseItem {
                z: transform.position.z,
                asset_id: Some(rect.0.id().untyped()),
                function: res_material.function_id(),
                id,
            });
        }
    }
}

// Should probably be moved to material_ch.rs
#[derive(Clone, Debug, Resource)]
pub struct DrawMaterialFunction<M: MaterialCh> {
    function_id: CharmiFunctionId,
    phantom: PhantomData<M>,
}

impl<M: MaterialCh> DrawMaterialFunction<M> {
    pub fn function_id(&self) -> CharmiFunctionId {
        self.function_id
    }
}

impl<M: MaterialCh> FromWorld for DrawMaterialFunction<M> {
    fn from_world(world: &mut World) -> Self {
        let mut charmi_functions = world.get_resource_or_init::<CharmiFunctions>();
        let function_id = CharmiFunctionId::new();
        let function = Self {
            function_id,
            phantom: PhantomData::<M>,
        };
        charmi_functions.insert(function_id, Box::new(function.clone()));
        function
    }
}

impl<M: MaterialCh> CharmiFunction for DrawMaterialFunction<M> {
    fn draw(
        &self,
        world: &World,
        pass: &mut ComputePass,
        view: Entity,
        item: &CharmiPhaseItem,
    ) -> Result<(), CharmiFunctionError> {
        let pipeline_cache = world.resource::<PipelineCache>();
        let pipeline = world.resource::<MaterialChPipeline<M>>();
        let rast_mat_bind_group = world.resource::<RenderAssets<MaterialChBindGroup<M>>>();

        let Some(init_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.pipeline) else {
            return Ok(());
        };
        let Some(view_ch) = world.entity(view).get::<ViewCh>() else {
            return Err(CharmiFunctionError);
        };
        let Some(Ok(asset_id)) = item
            .asset_id
            .as_ref()
            .map(|asset_id| asset_id.try_typed::<M>())
        else {
            return Err(CharmiFunctionError);
        };
        let Some(mat_bind_group) = rast_mat_bind_group.get(asset_id) else {
            return Err(CharmiFunctionError);
        };
        pass.set_bind_group(2, &**mat_bind_group, &[]);
        pass.set_pipeline(init_pipeline);
        // TODO dispatch workgroups based on item size?
        pass.dispatch_workgroups(view_ch.buffer_len(), 1, 1);
        Ok(())
    }
}
