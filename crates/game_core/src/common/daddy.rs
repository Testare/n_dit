use std::marker::PhantomData;

use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    log::error,
    reflect::TypePath,
};

use crate::prelude::*;

#[derive(Debug, Deref, Resource)]
pub struct Daddy<T> {
    #[deref]
    entity: Entity,
    _phantom_data: PhantomData<fn(T) -> T>, // Invariant, but Sync+Send
}

/// We don't really have T
unsafe impl<T> Send for Daddy<T> {}
unsafe impl<T> Sync for Daddy<T> {}

#[derive(Debug, Deref, Resource)]
#[component(on_add)]
pub struct Daddies(Entity);

impl FromWorld for Daddies {
    fn from_world(world: &mut World) -> Self {
        let id = world.spawn(Name::new("Daddies")).id();
        world.entity_mut(id).insert(Daddies(id));
        Daddies(id)
    }
}

impl Daddies {
    fn on_add(mut world: DeferredWorld, context: HookContext) {
        world.entity(context.entity).insert(Name::new("Daddies"))
    }
}

impl<T: TypePath> Default for Daddy<T> {
    fn default() -> Self {
        Daddy {
            entity: Entity::PLACEHOLDER,
            _phantom_data: PhantomData::<fn(T) -> T>,
        }
    }
}

impl<T: TypePath> Daddy<T> {
    fn on_add(mut world: DeferredWorld, context: HookContext) {
        world.init_resource::<Daddies>();
        let Ok(daddies_id) = world
            .query_filtered::<Entity, With<Daddies>>()
            .single(&world)
        else {
            error!("Unable to initialitize daddy - Daddies not found");
            return;
        };
        let mut daddy_entity = world.entity_mut(context.entity);
        daddy_entity.insert((Name::new(format!("Daddy [{}]", T::type_path())),));

        let mut daddy = daddy_entity.get_components_mut::<Daddy<T>>().unwrap();
        daddy.entity = context.entity;
    }
}
