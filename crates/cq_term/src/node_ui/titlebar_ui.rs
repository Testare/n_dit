use charmi::charmi_toml;
use game_core::prelude::*;

use super::{NodeUi, NodeUiQItem};
use crate::layout::StyleTty;
use crate::render::{RENDER_TTY_SCHEDULE, RenderTtySet, TerminalRendering};

#[derive(Component, Default)]
pub struct TitleBarUi;

pub fn render_title_bar_system(
    mut render_title_bar: Query<&mut TerminalRendering, With<TitleBarUi>>,
) {
    let charmi = charmi_toml!["text='Common Quest'"];
    for mut tr in render_title_bar.iter_mut() {
        tr.update_charmi(charmi.clone());
    }
}

impl Plugin for TitleBarUi {
    fn build(&self, app: &mut App) {
        app.add_systems(
            RENDER_TTY_SCHEDULE,
            render_title_bar_system.in_set(RenderTtySet::PostCalculateLayout),
        );
    }
}

impl NodeUi for TitleBarUi {
    const NAME: &'static str = "Node Title Bar";
    type UiBundleExtras = ();
    type UiPlugin = Self;

    fn initial_style(_: &NodeUiQItem) -> StyleTty {
        use taffy::prelude::*;

        StyleTty(Style {
            size: Size {
                width: Dimension::Auto,
                height: length(2_f32),
            },
            padding: Rect {
                bottom: length(1.0_f32),
                ..TaffyZero::ZERO
            },
            max_size: Size {
                width: length(100.0_f32),
                height: Dimension::Auto,
            },
            flex_shrink: 0.0,
            ..default()
        })
    }

    fn ui_bundle_extras() -> Self::UiBundleExtras {}
}
