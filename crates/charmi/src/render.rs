pub mod image_sprite;
pub mod layer;
pub mod material_ch;
pub mod pipeline;
pub mod transform;
pub mod view;

use std::fmt::Debug;

use bevy::app::{App, Plugin, TerminalCtrlCHandlerPlugin};
use bevy::asset::{load_internal_asset, uuid_handle, AssetPlugin, Handle};
use bevy::camera::CameraPlugin;
use bevy::diagnostic::FrameCountPlugin;
use bevy::material::descriptor::BindGroupLayoutDescriptor;
use bevy::mesh::MeshPlugin;
use bevy::prelude::{ImagePlugin, Resource, Shader};
use bevy::render::render_resource::{
    BindGroup
};
use bevy::render::{RenderPlugin};
use bevy::shader::load_shader_library;
use bevy::time::TimePlugin;
use bevy::window::{ExitCondition, WindowPlugin};

pub use self::image_sprite::*;
pub use self::layer::*;
pub use self::material_ch::*;
pub use self::pipeline::*;
pub use self::transform::*;
pub use self::view::*;

const CHARMI_IMAGE_SPRITE_OPAQUE_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("e52a0fe3-e8b1-438b-99e7-1346c629abd2");
const CHARMI_VIEW_CLEAR_HANDLE: Handle<Shader> =
    uuid_handle!("ceeae3dc-8d00-4062-bd35-911c86ebac77");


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
            self::image_sprite::ImageSpritePlugin,
            self::transform::CharmiTransformPlugin,
            self::pipeline::CharmiRenderPipelinePlugin,
        ));
        load_shader_library!(app, "wesl/charmi.wesl");
        load_shader_library!(app, "wesl/box.wesl");
        load_internal_asset!(
            app,
            CHARMI_IMAGE_SPRITE_OPAQUE_SHADER_HANDLE,
            "wesl/image_sprite.wesl",
            Shader::from_wesl
        );
        load_internal_asset!(
            app,
            CHARMI_VIEW_CLEAR_HANDLE,
            "wesl/view_clear.wesl",
            Shader::from_wesl
        )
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
