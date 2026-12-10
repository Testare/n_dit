use std::marker::PhantomData;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::log::error;
use bevy::reflect::TypePath;

use crate::prelude::*;

#[derive(Debug, Deref, Resource)]
#[component(on_add)]
pub struct Daddy<T: TypePath> {
    #[deref]
    entity: Entity,
    _phantom_data: PhantomData<fn(T) -> T>, // Invariant, but Sync+Send
}

/// We don't really have T
unsafe impl<T: TypePath> Send for Daddy<T> {}
unsafe impl<T: TypePath> Sync for Daddy<T> {}

#[derive(Resource, Debug, Default)]
#[component(on_add)]
pub struct Daddies;

impl Daddies {
    fn on_add(mut world: DeferredWorld, context: HookContext) {
        world
            .commands()
            .entity(context.entity)
            .insert(Name::new("Daddies"));
    }
}

impl<T: TypePath> FromWorld for Daddy<T> {
    fn from_world(world: &mut World) -> Self {
        world.init_resource::<Daddies>();
        Daddy {
            entity: Entity::PLACEHOLDER,
            _phantom_data: PhantomData::<fn(T) -> T>,
        }
    }
}

impl<T: TypePath> Daddy<T> {
    fn on_add(mut world: DeferredWorld, context: HookContext) {
        let Some(daddies_id) = world.resource_entity::<Daddies>() else {
            error!("Daddies should've been initialized by FromWorld, but it is not found");
            return;
        };
        world.commands().entity(context.entity).insert((
            Name::new(format!("Daddy [{}]", T::type_path())),
            ChildOf(daddies_id),
        ));

        world
            .entity_mut(context.entity)
            .get_components_mut::<&mut Daddy<T>>()
            .unwrap()
            .entity = context.entity;
    }
}
