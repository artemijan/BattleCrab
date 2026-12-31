//! Reading and writing an object's components in a test. An object that is
//! gone, or lacks the component, fails the test at the caller's line.

use crate::game_loop::world::World;
use bevy_ecs::component::{Component, Mutable};
use data::model::Player;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::inventory::Inventory;

/// `component`, a reference to what the object `id` must have.
#[track_caller]
fn present<C>(component: Option<C>, id: i32) -> C {
    match component {
        Some(component) => component,
        None => panic!("{id} has no {}", std::any::type_name::<C>()),
    }
}

impl World {
    #[track_caller]
    pub(crate) fn comp<T: Component>(&self, id: i32) -> &T {
        present(self.objects.get_component(&id), id)
    }

    #[track_caller]
    pub(crate) fn comp_mut<T: Component<Mutability = Mutable>>(&mut self, id: i32) -> &mut T {
        present(self.objects.get_component_mut(&id), id)
    }

    #[track_caller]
    pub(crate) fn player(&self, id: i32) -> &Player {
        self.comp(id)
    }

    #[track_caller]
    pub(crate) fn player_mut(&mut self, id: i32) -> &mut Player {
        self.comp_mut(id)
    }

    #[track_caller]
    pub(crate) fn vitals(&self, id: i32) -> &Vitals {
        self.comp(id)
    }

    #[track_caller]
    pub(crate) fn vitals_mut(&mut self, id: i32) -> &mut Vitals {
        self.comp_mut(id)
    }

    #[track_caller]
    pub(crate) fn position(&self, id: i32) -> &Position {
        self.comp(id)
    }

    /// The component alone: the region and the zones stay the old ones.
    #[track_caller]
    pub(crate) fn position_mut(&mut self, id: i32) -> &mut Position {
        self.comp_mut(id)
    }

    /// What a player carries.
    #[track_caller]
    pub(crate) fn bag(&self, id: i32) -> &Inventory {
        self.comp(id)
    }

    #[track_caller]
    pub(crate) fn bag_mut(&mut self, id: i32) -> &mut Inventory {
        self.comp_mut(id)
    }
}
