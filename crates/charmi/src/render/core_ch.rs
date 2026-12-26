use bevy::{ecs::schedule::{ScheduleBuildSettings, ScheduleLabel}, prelude::*, render::{RenderApp, renderer::{CurrentView, FlushCommands, RenderGraphSystems}}};

use crate::{BlockedWaiting, SortedViewChs};

#[derive(Debug)]
pub struct CoreChPlugin;

impl Plugin for CoreChPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app
            .add_schedule(CoreCharmi::base_schedule())
            .add_systems(RenderGraph, (
                    rsys_camera_ch_driver.in_set(RenderGraphSystems::Render), 
                    (|mut flush: FlushCommands| flush.flush()).in_set(RenderGraphSystems::Submit)
            ));
    }
}

#[derive(ScheduleLabel, Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct CoreCharmi;

impl CoreCharmi {
    pub fn base_schedule() -> Schedule {
        use CoreCharmiSystems::*;
        let mut sched = Schedule::new(Self);
        sched.set_build_settings(ScheduleBuildSettings {
            auto_insert_apply_deferred: false,
            ..default()
        });

        sched.configure_sets((Prepass, MainPass, EarlyPostProcess, PostProcess).chain_weak());
        sched
    }
}

#[derive(SystemSet, Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum CoreCharmiSystems {
    Prepass,
    #[default]
    MainPass,
    EarlyPostProcess,
    PostProcess,
}

fn rsys_camera_ch_driver(world: &mut World) {
    let Some(sorted_views) = world.get_resource::<SortedViewChs>() else {
        log::error!("Charmi main pass unable to run - No SortedViewChs found");
        return;
    };
    for entity in sorted_views.0.clone().into_iter() {
        if world.entity(entity).contains::<BlockedWaiting>() {
            continue;
        }
        world.insert_resource(CurrentView(entity));
        world.run_schedule(CoreCharmi);
    }
}
