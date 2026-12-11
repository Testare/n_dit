use charmi::CharmiImage;
use game_core::NDitCoreSet;
use game_core::player::{ForPlayer, Player};

use super::{NodeUi, NodeUiQItem};
use crate::key_map::NamedInput;
use crate::layout::{CalculatedSizeTty, StyleTty};
use crate::prelude::*;
use crate::render::{RENDER_TTY_SCHEDULE, RenderTtySet, TerminalRendering};
use crate::{KeyMap, Submap};

#[derive(Component, Debug, Default, Deref, DerefMut, Reflect)]
pub struct MessageBarUi(pub Vec<String>);

#[derive(Debug, Default)]
pub struct MessageBarUiPlugin;

pub fn kb_messages(
    mut ev_keys: MessageReader<KeyEvent>,
    mut message_bar_ui: Query<(&mut MessageBarUi, &ForPlayer)>,
    players: Query<(Entity, &KeyMap), With<Player>>,
) {
    for KeyEvent {
        code, modifiers, ..
    } in ev_keys.read()
    {
        for (player, key_map) in players.iter() {
            if let Some(NamedInput::NextMsg) =
                key_map.named_input_for_key(Submap::Node, *code, *modifiers)
            {
                for (mut msg_bar, ForPlayer(for_player)) in message_bar_ui.iter_mut() {
                    if *for_player == player {
                        if !msg_bar.is_empty() {
                            msg_bar.0 = msg_bar.0[1..].into();
                        }
                        break;
                    }
                }
            }
        }
    }
}

pub fn style_message_bar(mut ui: Query<(&CalculatedSizeTty, &MessageBarUi, &mut StyleTty)>) {
    use taffy::prelude::*;
    for (size, ui, mut style) in ui.iter_mut() {
        let height = length(if let Some(msg) = ui.first() {
            2.0 + textwrap::wrap(msg.as_str(), size.width()).len() as f32
        } else {
            1.0
        });
        if height != style.size.height {
            style.size.height = height;
        }
    }
}

pub fn render_message_bar(
    mut ui: Query<(&MessageBarUi, &CalculatedSizeTty, &mut TerminalRendering)>,
) {
    if let Ok((msgbar, size, mut tr)) = ui.single_mut() {
        let mut charmi = CharmiImage::build_fixed_width(size.width32());
        charmi.add_line(&format!("{0:─<1$}", "─Messages", size.width()));
        if let Some(msg) = msgbar.first() {
            for line in textwrap::wrap(msg.as_str(), size.width()).into_iter() {
                charmi.add_line(&line);
            }
            charmi.add_line("---Enter to continue---");
        }
        tr.update_charmi(charmi.build());
    }
}

impl Plugin for MessageBarUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, (kb_messages.in_set(NDitCoreSet::ProcessInputs),))
            .add_systems(
                RENDER_TTY_SCHEDULE,
                (
                    style_message_bar.in_set(RenderTtySet::AdjustLayoutStyle),
                    render_message_bar.in_set(RenderTtySet::PostCalculateLayout),
                ),
            );
    }
}

impl NodeUi for MessageBarUi {
    const NAME: &'static str = "Message Bar";
    type UiBundleExtras = ();
    type UiPlugin = MessageBarUiPlugin;

    fn initial_style(_: &NodeUiQItem) -> StyleTty {
        use taffy::prelude::*;
        StyleTty(Style {
            size: Size {
                width: Dimension::Auto,
                height: length(1_f32),
            },
            flex_shrink: 0.0,
            ..default()
        })
    }

    fn ui_bundle_extras() -> Self::UiBundleExtras {}
}
