pub mod image_sprite;
pub mod layer;
pub mod material_ch;
pub mod pipeline;
pub mod shaders;
pub mod transform;
pub mod view;
pub mod core_ch;
pub mod wait_for_pipeline;

use std::fmt::Debug;

use bevy::app::{App, Plugin, TerminalCtrlCHandlerPlugin};
use bevy::asset::AssetPlugin;
use bevy::camera::CameraPlugin;
use bevy::diagnostic::FrameCountPlugin;
use bevy::ecs::component::Component;
use bevy::material::descriptor::BindGroupLayoutDescriptor;
use bevy::mesh::MeshPlugin;
use bevy::prelude::{ImagePlugin, Resource};
use bevy::render::render_resource::BindGroup;
use bevy::render::RenderPlugin;
use bevy::time::TimePlugin;
use bevy::window::{ExitCondition, WindowPlugin};

pub use self::image_sprite::*;
pub use self::layer::*;
pub use self::material_ch::*;
pub use self::pipeline::*;
pub use self::shaders::*;
pub use self::transform::*;
pub use self::view::*;
pub use self::core_ch::*;
pub use self::wait_for_pipeline::*;

#[derive(Debug)]
pub struct CharmiRenderPlugin;

impl Plugin for CharmiRenderPlugin {
    fn build(&self, app: &mut App) {
        require_plugin(app, TimePlugin); // Used for shader resources
        require_plugin(app, FrameCountPlugin); // Used for shader resources
        require_plugin(app, TerminalCtrlCHandlerPlugin); // Handle CtrlC in terminal
        require_plugin(app, AssetPlugin::default());
        require_plugin(app, RenderPlugin::default());
        require_plugin(app, ImagePlugin::default());
        // TODO open issue with bevy so I don't need this plugin to use the render plugin
        require_plugin(
            app,
            WindowPlugin {
                primary_cursor_options: None,
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
            },
        );

        // TODO open issue with bevy so I don't need this plugin to use the render plugin
        require_plugin(app, MeshPlugin);

        // TODO Needed for "ClearColor resource, which is required in
        // bevy::bevy_render::prepare_view_targets"
        require_plugin(app, CameraPlugin);

        app.add_plugins((
            self::layer::RenderLayerPlugin,
            self::view::ViewPlugin,
            self::core_ch::CoreChPlugin,
            self::image_sprite::ImageSpritePlugin,
            self::transform::CharmiTransformPlugin,
            self::pipeline::CharmiRenderPipelinePlugin,
            self::wait_for_pipeline::plugin_wait_for_piplines,
        ));
        shaders::load_shaders(app);
    }
}

fn require_plugin<P: Plugin>(app: &mut App, plugin: P) {
    if !app.is_plugin_added::<P>() {
        app.add_plugins(plugin);
    }
}

// Should possibly rename to "SpriteBindGroup"
#[derive(Debug, Resource)]
pub struct CharmiGlobalsBindGroup(pub BindGroup);

#[derive(Debug, Resource)]
pub struct CharmiBindGroupLayouts {
    pub view_layout: BindGroupLayoutDescriptor,
    pub sprite_layout: BindGroupLayoutDescriptor,
    pub image_sprite_layout: BindGroupLayoutDescriptor,
}

#[derive(Debug, Component)]
pub enum VisibilityCh {
    Inherited,
    Hidden,
    Visible,
}

#[derive(Debug, Component)]
pub struct InheritedVisibilityCh {
    visible: bool
}
