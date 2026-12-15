use bevy::{
    app::App,
    asset::{
        embedded_asset, embedded_path, io::embedded::GetAssetServer as _, load_embedded_asset,
        load_internal_asset, uuid_handle, AssetPath, AssetServer, Handle,
    },
    shader::{load_shader_library, Shader},
};

pub const CHARMI_IMAGE_SPRITE_OPAQUE_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("e52a0fe3-e8b1-438b-99e7-1346c629abd2");
pub const CHARMI_VIEW_CLEAR_HANDLE: Handle<Shader> =
    uuid_handle!("ceeae3dc-8d00-4062-bd35-911c86ebac77");

pub(super) fn load_shaders(app: &mut App) {
    // load_shader_library!(app, "core.wesl");
    embedded_asset!(app, "src/render/shaders", "core.wesl");
    // load_shader_library!(app, "box.wesl");
    embedded_asset!(app, "src/render/shaders", "box.wesl");
    let ast = app.get_asset_server();

    let shader: Handle<Shader> = ast.load(
        AssetPath::from_path_buf(embedded_path!("src/render/shaders", "core.wesl"))
            .with_source("embedded"),
    );

    core::mem::forget(shader);

    let shader: Handle<Shader> = ast.load(
        AssetPath::from_path_buf(embedded_path!("src/render/shaders", "box.wesl"))
            .with_source("embedded"),
    );
    core::mem::forget(shader);

    load_internal_asset!(
        app,
        CHARMI_IMAGE_SPRITE_OPAQUE_SHADER_HANDLE,
        "image_sprite.wesl",
        Shader::from_wesl
    );
    load_internal_asset!(
        app,
        CHARMI_VIEW_CLEAR_HANDLE,
        "view_clear.wesl",
        Shader::from_wesl
    )
}
