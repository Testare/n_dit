use bevy::ecs::query::QueryData;
use bevy::ecs::schedule::common_conditions;
use bevy_yarnspinner::events::{DialogueCompleted, ExecuteCommand, PresentLine, PresentOptions};
use bevy_yarnspinner::prelude::*;
use getset::Getters;

use crate::op::CoreOps;
use crate::prelude::*;
use crate::shop::ShopOp;

const LAST_LINE_METADATA_FLAG: &'static str = "lastline";

#[derive(Debug, Message)]
pub struct DialogTrigger(pub Entity, pub String);

#[derive(Debug)]
pub struct DialogPlugin;

impl Plugin for DialogPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(YarnSpinnerPlugin::new())
            .add_message::<DialogTrigger>()
            .add_observer(observe_yarnspinner_present_line)
            .add_observer(observe_yarnspinner_present_options)
            .add_observer(observe_yarnspinner_present_options)
            .add_observer(observe_yarnspinner_execute_command)
            .add_systems(
                PreUpdate,
                sys_setup_dialogue_runners.run_if(common_conditions::resource_added::<YarnProject>),
            )
            .add_systems(
                Update,
                (
                    sys_dialog_response_to_node_op,
                )
                    .after(YarnSpinnerSystemSet),
            );
    }
}

// To help protect us from being too tightly coupled with bevy_yarnspinner
#[derive(Debug, QueryData)]
#[query_data(mutable)]
pub struct DialogInterface {
    dialog_runner: &'static mut DialogueRunner,
}

/*
pub enum DialogType {
    ChatAlert, // Message appears in "chat box"
    Alert, // Pops up for a period of time. Is this really dialogue?
    Menu, // Interactive, but easily left
    Character, // Interactive, but cannot be easily left?
}
*/

#[derive(Component, Debug, Default, Getters)]
pub struct Dialog {
    #[getset(get = "pub")]
    line: Option<LocalizedLine>,
    #[getset(get = "pub")]
    next_line: Option<LocalizedLine>,
    #[getset(get = "pub")]
    options: Vec<DialogueOption>,
}

pub fn observe_yarnspinner_present_line(
    event: On<PresentLine>,
    mut q_dialogue_runner: Query<(&mut Dialog, &mut DialogueRunner)>,
) {
    if let Ok((mut dialog, mut dialogue_runner)) = q_dialogue_runner.get_mut(event.entity) {
        dialog.options.clear();
        if event.line.metadata.iter().any(|metadata_line|LAST_LINE_METADATA_FLAG == metadata_line) {
            dialog.next_line = Some(event.line.clone());
            dialogue_runner.continue_in_next_update();
        } else {
            dialog.line = Some(event.line.clone());
        }
    }

}

pub fn observe_yarnspinner_present_options(
    event: On<PresentOptions>,
    mut q_dialogue_runner: Query<&mut Dialog, With<DialogueRunner>>,
) {
    if let Ok(mut dialog) = q_dialogue_runner.get_mut(event.entity) {
        dialog.line = dialog.next_line.take();
        dialog.options.clone_from(&event.options);
    }
}

pub fn observe_yarnspinner_dialogue_completed(
    event: On<DialogueCompleted>,
    mut q_dialogue_runner: Query<&mut Dialog, With<DialogueRunner>>,
) {
    if let Ok(mut dialog) = q_dialogue_runner.get_mut(event.entity) {
        dialog.line = None;
        dialog.options.clear();
    }
}

/// TODO make yarn commands more flexible
fn observe_yarnspinner_execute_command(
    event: On<ExecuteCommand>,
    mut res_core_ops: ResMut<CoreOps>,
) {
    match event.command.name.as_str() {
        "open_shop" => {
            if let Some(shop_sid_str) = event.command.parameters.first() {
                match shop_sid_str.to_string().parse() {
                    Ok(shop_sid) => {
                        res_core_ops.request(event.entity, ShopOp::Enter(shop_sid));
                    },
                    Err(err) => {
                        log::error!(
                            "Error with dialog: unable to parse shop id [{shop_sid_str:?}]: {err:?}"
                        );
                    },
                }
            } else {
                log::error!("open_shop requires a parameter")
            }
        },
        _ => {},
    }
}



fn sys_setup_dialogue_runners(
    mut commands: Commands,
    res_yarn: Res<YarnProject>,
    q_dialog_without_runner: Query<Entity, (With<Dialog>, Without<DialogueRunner>)>,
) {
    for id in q_dialog_without_runner.iter() {
        let dialogue_runner = res_yarn.create_dialogue_runner(&mut commands);
        commands.entity(id).insert(dialogue_runner);
    }
}

/// Node ops can create [DialogTrigger] events, which are used to move a dialog forward on a hidden
/// option.
fn sys_dialog_response_to_node_op(
    mut evr_triggers: MessageReader<DialogTrigger>,
    mut q_dialog: Query<(&Dialog, &mut DialogueRunner)>,
) {
    for DialogTrigger(source, dialog_trigger_name) in evr_triggers.read() {
        let Ok((dialog, mut runner)) = q_dialog.get_mut(*source) else {
            continue;
        };
        let mut move_option: Option<OptionId> = None;
        for option in dialog.options.iter() {
            let Some(trigger) = option.line.attribute("trigger") else {
                continue;
            };
            if let Some(MarkupValue::String(trigger_name)) = trigger.property("name") {
                // TODO allow for more nuanced op reactions
                if trigger_name == dialog_trigger_name {
                    move_option = Some(option.id);
                    break;
                }
            }
        }
        if let Some(move_option) = move_option {
            if let Err(e) = runner.select_option(move_option) {
                log::error!(
                    " Error triggering option {move_option:?} from op path event {dialog_trigger_name:?}: {e:?}",
                );
            }
            // dialog
        }
    }
}

