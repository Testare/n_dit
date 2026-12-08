use std::collections::HashMap;
use std::fmt::Debug;

use bevy::asset::UntypedAssetId;
use bevy::material::descriptor::BindGroupLayoutDescriptor;
use bevy::prelude::*;
use bevy::render::globals::GlobalsBuffer;
use bevy::render::render_resource::{
    AsBindGroup, BindGroupEntries, BindGroupLayoutEntries, ComputePass, ComputePassDescriptor, PipelineCache, ShaderStages,
};
use bevy::render::renderer::{FlushCommands, RenderContext, RenderDevice, RenderGraphSystems};
use bevy::render::{Render, RenderApp, RenderSystems, RenderStartup};
use bevy::utils::define_atomic_id;
use bevy::render::render_resource::binding_types::{storage_buffer, uniform_buffer};

use bevy::render::globals::GlobalsUniform;

use crate::{
    CharmiBindGroupLayouts, CharmiGlobalsBindGroup, TransformChOffset, TransformChUniforms, ViewCh,
    ViewChBindGroup, CharmiImage, TransformCh, CharmiImageSpriteBuffer
};

use super::ViewClearPipeline;

pub struct CharmiRenderPipelinePlugin;
impl Plugin for CharmiRenderPipelinePlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return; 
        };

        render_app
            .add_systems(RenderStartup, (rsys_init_charmi_bind_group_layouts, rsys_init_charmi_functions,))
            .add_systems(
                Render,
                (
                    (rsys_prepare_charmi_globals_bind_group.run_if(
                        |transforms: Res<TransformChUniforms>| transforms.buffer_recreated(),
                    ),)
                        .in_set(RenderSystems::PrepareBindGroups),
                    rsys_clear_charmi_phase.in_set(RenderSystems::Cleanup),
                    rsys_sort_charmi_phase.in_set(RenderSystems::PhaseSort),
                ),
            )
            // TODO Create CoreCharmi schedule?
            .add_systems(RenderGraph, (
                    rsys_main_pass_ch.in_set(RenderGraphSystems::Render),
                    (|mut flush: FlushCommands| flush.flush()).in_set(RenderGraphSystems::Submit))
                );
    }
}

#[allow(unused_variables, reason = "better default names when implemented")]
pub trait CharmiFunction: Send + Sync {
    fn draw(
        &self,
        world: &World,
        pass: &mut ComputePass,
        view: Entity,
        item: &CharmiPhaseItem,
    ) -> Result<(), CharmiFunctionError>;

    fn prepare(&mut self, world: &World) {}
}

// TODO better errors (replace with Bevy's Error type?)
#[derive(Debug)]
pub struct CharmiFunctionError;

define_atomic_id!(CharmiFunctionId);

#[derive(Default, Deref, DerefMut, Resource)]
pub struct CharmiFunctions(HashMap<CharmiFunctionId, Box<dyn CharmiFunction>>);

impl Debug for CharmiFunctions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CharmiFunctions")
            .field(&self.0.keys().collect::<Vec<_>>())
            .finish()
    }
}


pub fn rsys_init_charmi_functions(mut commands: Commands) {
    commands.init_resource::<CharmiFunctions>();
}

#[derive(Debug, Default, Deref, DerefMut, Component)]
pub struct CharmiPhase(Vec<CharmiPhaseItem>);

#[derive(Debug)]
pub struct CharmiPhaseItem {
    pub z: i32,
    pub asset_id: Option<UntypedAssetId>,
    pub function: CharmiFunctionId,
    pub id: Entity,
}

// TODO Investigate replacing this with a ViewQuery
fn rsys_main_pass_ch(
    world: &World,
    views: Query<(Entity, &ViewCh, &ViewChBindGroup, &CharmiPhase)>,
    mut render_context: RenderContext,
) {
        let globals_bind_group = world.resource::<CharmiGlobalsBindGroup>();
        let charmi_functions = world.resource::<CharmiFunctions>();
        let pipeline_cache = world.resource::<PipelineCache>();
        let view_clear_pipeline = world.resource::<ViewClearPipeline>();
        // TODO sort with view
        for (view_id, view, view_bind_group, charmi_phase) in views.iter() {
            let view_offset = world
                .get::<TransformChOffset>(view_id)
                .map(|o| **o)
                .unwrap_or(0);

            if let Some(view_clear_pipeline) =
                pipeline_cache.get_compute_pipeline(view_clear_pipeline.pipeline)
            {
                // TODO Possibly make view clear into its own phase/node
                let mut clear_pass =
                    render_context
                        .command_encoder()
                        .begin_compute_pass(&ComputePassDescriptor {
                            label: Some("Charmi compute pass"),
                            ..default()
                        });

                clear_pass.set_bind_group(0, &**view_bind_group, &[view_offset]);
                clear_pass.set_pipeline(view_clear_pipeline);
                clear_pass.dispatch_workgroups(view.buffer_len(), 1, 1);
            }

            for charmi_phase_item in charmi_phase.iter() {
                let Some(function) = charmi_functions.get(&charmi_phase_item.function) else {
                    continue;
                };
                let mut pass =
                    render_context
                        .command_encoder()
                        .begin_compute_pass(&ComputePassDescriptor {
                            label: Some("Charmi compute pass"),
                            ..default()
                        });

                let sprite_offset = world
                    .get::<TransformChOffset>(charmi_phase_item.id)
                    .map(|o| **o)
                    .unwrap_or(0);
                pass.set_bind_group(0, &**view_bind_group, &[view_offset]);
                pass.set_bind_group(1, &globals_bind_group.0, &[sprite_offset]);
                if let Err(e) = function.draw(world, &mut pass, view_id, charmi_phase_item) {
                    log::error!("Charmi function error {e:?}");
                }
            }
        }
}

pub fn rsys_init_charmi_bind_group_layouts(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
) {

        let view_layout = BindGroupLayoutDescriptor::new(
            "CharmiBindGroupLayouts->view_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    storage_buffer::<CharmiImage>(false),
                    uniform_buffer::<TransformCh>(true),
                    uniform_buffer::<GlobalsUniform>(false),
                ),
            ),
        );
        let sprite_layout = BindGroupLayoutDescriptor::new(
            "CharmiBindGroupLayouts->sprite_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    uniform_buffer::<TransformCh>(true),
                    uniform_buffer::<GlobalsUniform>(false),
                ),
            ),
        );
        let image_sprite_layout = CharmiImageSpriteBuffer::bind_group_layout_descriptor(&render_device);
        commands.insert_resource(CharmiBindGroupLayouts {
            view_layout,
            sprite_layout,
            image_sprite_layout,
        });

}

fn rsys_prepare_charmi_globals_bind_group(
    mut commands: Commands,
    charmi_layouts: Res<CharmiBindGroupLayouts>,
    render_device: Res<RenderDevice>,
    transform_uniforms: Res<TransformChUniforms>,
    globals_buffer: Res<GlobalsBuffer>,
    res_pipeline_cache: Res<PipelineCache>,
) {
    let transform_binding = transform_uniforms.binding().unwrap();
    let globals_binding = globals_buffer.buffer.binding().unwrap();
    let bind_group = render_device.create_bind_group(
        "Charmi sprite bind group",
        &res_pipeline_cache.get_bind_group_layout(&charmi_layouts.sprite_layout),
        &BindGroupEntries::sequential((transform_binding, globals_binding)),
    );
    commands.insert_resource(CharmiGlobalsBindGroup(bind_group));
}

fn rsys_clear_charmi_phase(
    mut q_charmi_phase: Query<&mut CharmiPhase>,
) {
    for mut charmi_phase in q_charmi_phase.iter_mut() {
        charmi_phase.clear();
    }
}

fn rsys_sort_charmi_phase(
    mut q_charmi_phase: Query<&mut CharmiPhase>,
) {
    for mut charmi_phase in q_charmi_phase.iter_mut() {
        charmi_phase.sort_by_key(|phase| phase.z);
    }
}
