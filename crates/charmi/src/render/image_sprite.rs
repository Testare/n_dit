use bevy::asset::{Assets, Handle};
use bevy::ecs::system::StaticSystemParam;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::material_bind_groups::FallbackBuffer;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    encase, AsBindGroup, BindGroup, CachedComputePipelineId, ComputePass,
    ComputePipelineDescriptor, PipelineCache,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::sync_world::MainEntity;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::{
    CharmiBindGroupLayouts, CharmiFunction, CharmiFunctionError, CharmiFunctionId, CharmiFunctions, CharmiImage, CharmiPhase, CharmiPhaseItem, DefaultRenderLayer, FetchPipelineId, TransformCh, TranslatedRenderLayer, ViewCh, ViewLayers, rsys_init_charmi_bind_group_layouts, rsys_init_charmi_functions,
};

#[derive(Debug)]
pub struct ImageSpritePlugin;

impl Plugin for ImageSpritePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractComponentPlugin::<CharmiImageSpriteBuffer>::default())
            .add_systems(PostUpdate, sys_image_sprite_update_buffer);
    }

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(
                RenderStartup,
                rsys_init_draw_image_function
                    .after(rsys_init_charmi_bind_group_layouts)
                    .after(rsys_init_charmi_functions),
            )
            .add_systems(
                Render,
                (
                    (
                        rsys_remove_unused_bind_groups,
                        rsys_prepare_image_sprite_bind_groups,
                    )
                        .chain()
                        .in_set(RenderSystems::PrepareBindGroups),
                    rsys_queue_charmi_image_sprites.in_set(RenderSystems::Queue),
                ),
            );
    }
}

// TODO Consider if CharmiImageSprite could be split into RenderedImage component and CharmiSprite.
#[derive(
    Clone, Component, Debug, Default, Deref, DerefMut, ExtractComponent, AsBindGroup, TypePath,
)]
#[extract_app(RenderApp)]
pub struct CharmiImageSprite {
    pub image: CharmiImage,
}

impl FetchPipelineId for CharmiImageSprite {
    type Res = DrawImageFunction;

    fn pipeline_id(res: &Self::Res) -> CachedComputePipelineId {
        res.pipeline
    }
}

impl CharmiImageSprite {
    pub fn to_bytes(&self) -> Vec<u8> {
        encase::StorageBuffer::<Vec<u8>>::content_of::<CharmiImage, Vec<u8>>(&self.image)
            .expect("Should have no trouble converting CharmiImage to Vec<u8>")
    }
}

#[derive(Clone, Component, Debug, Deref, DerefMut, ExtractComponent, AsBindGroup, TypePath)]
#[extract_app(RenderApp)]
pub(crate) struct CharmiImageSpriteBuffer {
    #[storage(0, visibility(compute), read_only)]
    pub buffer: Handle<ShaderBuffer>,
}

#[derive(Clone, Component, Debug, Deref, DerefMut, ExtractComponent)]
#[extract_app(RenderApp)]
struct CharmiImageSpriteBindGroup {
    pub bind_group: BindGroup,
}

#[derive(Clone, Debug, Resource)]
pub struct DrawImageFunction {
    function_id: CharmiFunctionId,
    pipeline: CachedComputePipelineId,
}

impl DrawImageFunction {
    pub fn function_id(&self) -> CharmiFunctionId {
        self.function_id
    }
}

fn rsys_init_draw_image_function(
    mut commands: Commands,
    res_charmi_layouts: Res<CharmiBindGroupLayouts>,
    res_pipeline_cache: Res<PipelineCache>,
    mut res_charmi_functions: ResMut<CharmiFunctions>,
) {
    let pipeline = res_pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("DrawImageFunction pipeline".into()),
        layout: vec![
            res_charmi_layouts.view_layout.clone(),
            res_charmi_layouts.sprite_layout.clone(),
            res_charmi_layouts.image_sprite_layout.clone(),
        ],
        shader: super::CHARMI_IMAGE_SPRITE_OPAQUE_SHADER_HANDLE,
        shader_defs: Vec::new(),
        entry_point: Some("main".into()), // None for default?
        zero_initialize_workgroup_memory: false,
        ..default()
    });

    let function = DrawImageFunction {
        function_id: CharmiFunctionId::new(),
        pipeline,
    };
    res_charmi_functions.insert(function.function_id, Box::new(function.clone()));
    commands.insert_resource(function);
}

impl CharmiFunction for DrawImageFunction {
    fn draw(
        &self,
        world: &World,
        pass: &mut ComputePass,
        view: Entity,
        item: &CharmiPhaseItem,
    ) -> Result<(), CharmiFunctionError> {
        let pipeline_cache = world.resource::<PipelineCache>();
        let pipeline = self.pipeline;
        let Some(image_sprite_bind_group) =
            world.entity(item.id).get::<CharmiImageSpriteBindGroup>()
        else {
            return Err(CharmiFunctionError);
        };
        let Some(view_ch) = world.entity(view).get::<ViewCh>() else {
            return Err(CharmiFunctionError);
        };
        let Some(init_pipeline) = pipeline_cache.get_compute_pipeline(pipeline) else {
            return Err(CharmiFunctionError);
        };
        pass.set_bind_group(2, &image_sprite_bind_group.bind_group, &[]);
        pass.set_pipeline(init_pipeline);

        log::trace!(
            "Rendering sprite for entity {}",
            world
                .get::<MainEntity>(item.id)
                .map(|me| format!("{:3}", me.index()))
                .unwrap_or("".to_string())
        );
        // TODO calculate clip and dispatch workgroups based on item size?
        pass.dispatch_workgroups(view_ch.buffer_len(), 1, 1);
        Ok(())
    }
}

fn sys_image_sprite_update_buffer(
    mut commands: Commands,
    mut ast_buffers: ResMut<Assets<ShaderBuffer>>,
    q_buffers_without_sprites: Query<
        Entity,
        (With<CharmiImageSpriteBuffer>, Without<CharmiImageSprite>),
    >,
    q_image_sprite: Query<
        (Entity, &CharmiImageSprite, Option<&CharmiImageSpriteBuffer>),
        // Changed<CharmiImageSprite>,
    >,
) {
    // TODO Consider: Instead of applying updates to an image in the main world and copying them to
    // the buffer here, we should dbe making updates to the buffers directly?
    for id in q_buffers_without_sprites.iter() {
        commands.entity(id).remove::<CharmiImageSpriteBuffer>();
    }
    for (id, image_sprite, buffer) in q_image_sprite.iter() {
        if let Some(buffer) = buffer {
            let Some(mut buffer) = ast_buffers.get_mut(&**buffer) else {
                log::error!("Cannot find ShaderBuffer asset for {id:?}");
                continue;
            };
            buffer.clear();
            buffer.extend(image_sprite.to_bytes());
        } else {
            let buffer = ShaderBuffer::from(image_sprite.to_bytes());
            let buffer = ast_buffers.add(buffer);
            commands
                .entity(id)
                .insert(CharmiImageSpriteBuffer { buffer });
        }
    }
}

// TODO Question - should this just become a specialized materialCh and reuse
// rsys_queue_charmi_material_sprites?
fn rsys_queue_charmi_image_sprites(
    res_default_layer: Res<DefaultRenderLayer>,
    res_draw_image: Res<DrawImageFunction>,
    q_charmi_sprites: Query<(Entity, &TransformCh), With<CharmiImageSpriteBindGroup>>,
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

        for (id, transform) in render_layer_entities
            .into_iter()
            .flat_map(|id| q_charmi_sprites.get(*id).ok())
        {
            charmi_phase.push(CharmiPhaseItem {
                z: transform.position.z,
                asset_id: None,
                function: res_draw_image.function_id(),
                id,
            });
        }
    }
}

fn rsys_remove_unused_bind_groups(
    mut commands: Commands,
    q_charmi_material_rect: Query<
        Entity,
        (
            With<CharmiImageSpriteBindGroup>,
            Without<CharmiImageSpriteBuffer>,
        ),
    >,
) {
    for id in q_charmi_material_rect.iter() {
        commands.entity(id).remove::<CharmiImageSpriteBindGroup>();
    }
}

fn rsys_prepare_image_sprite_bind_groups(
    mut commands: Commands,
    charmi_layouts: Res<CharmiBindGroupLayouts>,
    render_device: Res<RenderDevice>,
    mut q_image_sprite: Query<
        (
            Entity,
            &CharmiImageSpriteBuffer,
            Option<&mut CharmiImageSpriteBindGroup>,
        ),
        Changed<CharmiImageSpriteBuffer>,
    >,
    sprite_param: StaticSystemParam<<CharmiImageSprite as AsBindGroup>::Param>,
    res_pipeline_cache: Res<PipelineCache>,
    res_fallback_buffer: Res<FallbackBuffer>,
    rast_gpu_shader_buffers: Res<RenderAssets<GpuShaderBuffer>>,
) {
    let mut sprite_param = sprite_param.into_inner();
    for (id, image_sprite_buffer, bind_group_component) in q_image_sprite.iter_mut() {
        let bind_group = image_sprite_buffer
            .as_bind_group(
                &charmi_layouts.image_sprite_layout,
                &render_device,
                &res_pipeline_cache,
                &res_fallback_buffer,
                &rast_gpu_shader_buffers,
                &mut sprite_param,
            )
            .expect("Error creating bind group")
            .bind_group;

        if let Some(mut bind_group_component) = bind_group_component {
            bind_group_component.bind_group = bind_group;
        } else {
            commands
                .entity(id)
                .insert(CharmiImageSpriteBindGroup { bind_group });
        }
    }
}
