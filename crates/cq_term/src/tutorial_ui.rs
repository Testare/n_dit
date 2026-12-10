use bevy::asset::io::embedded::GetAssetServer;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use charmi::{MaterialCh, MaterialChPlugin};
use game_core::op::tutorial::{InTutorial, TutorialId, TutorialIndication, TutorialIndicatorName};
use game_core::player::ForPlayer;

use crate::prelude::*;

#[derive(Debug)]
pub struct TutorialUiPlugin;

impl Plugin for TutorialUiPlugin {
    fn build(&self, app: &mut App) {
        // app.add_plugins(MaterialChPlugin::<TutorialIndicator>::default())
        // .init_resource::<TheTutorialIndicatorHandle>()
        // app.add_systems(PreUpdate, sys_add_tutorial_commands_to_player)
        app.add_systems(
            Update,
            (
                sys_add_tutorial_ui_flags_on_tutorial_entered,
                sys_react_to_tutorial_indication_events,
            ),
        );
    }
}

// This should not be a resource - There can be multiple players in a tutorial indicator
#[derive(Resource)]
struct TheTutorialIndicatorHandle(Handle<TutorialIndicator>);

impl FromWorld for TheTutorialIndicatorHandle {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.get_asset_server();
        Self(asset_server.add(TutorialIndicator::default()))
    }
}

#[derive(AsBindGroup, Asset, Clone, Debug, Default, TypePath)]
struct TutorialIndicator {
    enabled: bool,
    pos: UVec2,
    size: UVec2,
}

impl MaterialCh for TutorialIndicator {
    fn shader() -> ShaderRef {
        "shaders/tutorial_indicator.wgsl".into()
    }
}

fn sys_add_tutorial_ui_flags_on_tutorial_entered(
    mut commands: Commands,
    q_new_players: Query<(Entity, &InTutorial), Added<InTutorial>>,
    q_all_players: Query<(Entity, &InTutorial)>,
    q_all_ui_entities: Query<(Entity, &TutorialIndicatorName, &ForPlayer)>,
    q_new_ui_entities: Query<
        (Entity, &TutorialIndicatorName, &ForPlayer),
        Added<TutorialIndicatorName>,
    >,
) {
    // Player just entered a tutorial: attach TutorialId to all existing indicator entities.
    for (player_entity, in_tutorial) in q_new_players.iter() {
        let tutorial_entity = in_tutorial.tutorial_entity();
        for (ui_entity, TutorialIndicatorName(name), _) in q_all_ui_entities
            .iter()
            .filter(|(_, _, fp)| fp.0 == player_entity)
        {
            commands
                .entity(ui_entity)
                .insert(TutorialId::new(name.clone(), tutorial_entity));
        }
    }
    // UI entity spawned while player is already in a tutorial: attach TutorialId immediately.
    for (ui_entity, TutorialIndicatorName(name), &ForPlayer(player_entity)) in
        q_new_ui_entities.iter()
    {
        if let Some((_, in_tutorial)) = q_all_players.iter().find(|(e, _)| *e == player_entity) {
            commands
                .entity(ui_entity)
                .insert(TutorialId::new(name.clone(), in_tutorial.tutorial_entity()));
        }
    }
}

fn sys_react_to_tutorial_indication_events(mut evr: MessageReader<TutorialIndication>) {
    for TutorialIndication(id) in evr.read() {
        // Currently a stub
        log::debug!("Received tutorial indication for {id:?}")
    }
}
