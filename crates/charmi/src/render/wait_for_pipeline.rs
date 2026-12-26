use std::collections::HashSet;

use bevy::{material::descriptor::CachedComputePipelineId, prelude::*, render::{MainWorld, RenderApp, render_resource::PipelineCache, sync_world::{RenderEntity, SyncToRenderWorld}}};


pub fn plugin_wait_for_piplines(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };

    render_app.add_systems(ExtractSchedule, rsys_prune_wait_for_pipelines);
}

pub trait FetchPipelineId {
    type Res: Resource;

    fn pipeline_id(res: &Self::Res) -> CachedComputePipelineId;
}

#[derive(Component, Clone, Debug, Default)]
#[require(SyncToRenderWorld)]
pub struct WaitForPipelines {
    pipeline_ids: HashSet<CachedComputePipelineId>,
    pipeline_id_fetchers: Vec<fn(&World) -> Option<CachedComputePipelineId>>,
}

#[derive(Component, Clone, Debug, Default)]
pub struct BlockedWaiting;

impl WaitForPipelines {

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_ids(pipeline_ids: HashSet<CachedComputePipelineId>) -> Self {
        Self {
            pipeline_ids,
            pipeline_id_fetchers: Vec::new(),
        }
    }
    pub fn wait_for_id(mut self, pipeline_id: CachedComputePipelineId) -> Self {
        self.pipeline_ids.insert(pipeline_id);
        self
    }

    pub fn wait_for<T: FetchPipelineId>(mut self) -> Self{
        self.pipeline_id_fetchers.push(|world: &World|world.get_resource::<T::Res>().map(T::pipeline_id));
        self
    }

    pub fn check_done(&mut self, world: &World) -> bool {
        self.evaluate_fetchers(world);
        self.check_against_waiting(world);
        self.pipeline_ids.is_empty() && self.pipeline_id_fetchers.is_empty()
    }

    fn evaluate_fetchers(&mut self, world: &World) {
        let Self {pipeline_ids, pipeline_id_fetchers} = self;
        pipeline_id_fetchers.retain(|fetcher| {
            if let Some(id) = fetcher(world) {
                pipeline_ids.insert(id);
                false
            } else {
                true
            }
        });
    }

    fn check_against_waiting(&mut self, world: &World) {
        if let Some(pipeline_cache) = world.get_resource::<PipelineCache>() {
            self.pipeline_ids.retain(|id| {
                use bevy::render::render_resource::CachedPipelineState::*;

                match pipeline_cache.get_compute_pipeline_state(*id) {
                    Ok(_) => false,
                    Err(e) => {
                        log::error!("Pipeline [{id:?}] errored out while we were waiting for it to compile: {e:?}");
                        false
                    },
                    Queued | Creating(_) => true
                }
            });
        }
    }
}

pub fn rsys_prune_wait_for_pipelines(rworld: &mut World) {
    rworld.resource_scope(|rworld, mut main_world: Mut<MainWorld>| {
        let mut q_waiter = main_world.query::<(Entity, RenderEntity, &mut WaitForPipelines)>();
        let mut done = Vec::new();
        let mut not_done = Vec::new();
        for (id, rid, mut waiter) in q_waiter.iter_mut(&mut main_world) {
            if waiter.check_done(rworld) {
                done.push((id, rid));
            } else {
                not_done.push(rid)
            }
        }
        for (id, rid) in done {
            main_world.entity_mut(id).remove::<WaitForPipelines>();
            rworld.entity_mut(rid).remove::<BlockedWaiting>();
        }
        for rid in not_done {
            rworld.entity_mut(rid).insert_if_new(BlockedWaiting);
        }
    })
}
