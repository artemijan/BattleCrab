//! All players and NPCs live in one `bevy_ecs::World`, mutated by the game
//! thread only. Game logic speaks `i32` object ids; `Entity` does not leave
//! this module.
use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::{Component, Mutable};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{IterQueryData, QueryState, ReleaseStateQueryData, SingleEntityQueryData};
use bevy_ecs::world::{EntityRef, EntityWorldMut, Mut, World as EcsWorld};

#[derive(Clone, Copy)]
pub struct ObjectRef<'w>(EntityRef<'w>);

impl<'w> ObjectRef<'w> {
    #[must_use]
    pub fn get<C: Component>(&self) -> Option<&'w C> {
        self.0.get::<C>()
    }

    #[must_use]
    pub fn has<C: Component>(&self) -> bool {
        self.0.contains::<C>()
    }
}

#[derive(Default)]
pub struct EntityStore {
    ecs: EcsWorld,
    index: rustc_hash::FxHashMap<i32, Entity>,
}

impl EntityStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn(&mut self, id: i32, bundle: impl Bundle) {
        if let Some(entity) = self.index.remove(&id) {
            self.ecs.despawn(entity);
        }
        let entity = self.ecs.spawn(bundle).id();
        self.index.insert(id, entity);
    }

    /// Gather anything needed from the object before despawning: its components
    /// drop here.
    pub fn despawn(&mut self, id: &i32) -> bool {
        match self.index.remove(id) {
            Some(entity) => {
                self.ecs.despawn(entity);
                true
            }
            None => false,
        }
    }

    pub fn contains_id(&self, id: &i32) -> bool {
        self.index.contains_key(id)
    }

    fn entity_mut(&mut self, id: i32) -> Option<EntityWorldMut<'_>> {
        self.index.get(&id).map(|&e| self.ecs.entity_mut(e))
    }

    pub fn object(&self, id: &i32) -> Option<ObjectRef<'_>> {
        let entity = *self.index.get(id)?;
        self.ecs.get_entity(entity).ok().map(ObjectRef)
    }

    pub fn get_component<C: Component>(&self, id: &i32) -> Option<&C> {
        self.index.get(id).and_then(|e| self.ecs.get::<C>(*e))
    }

    pub fn get_component_mut<C: Component<Mutability = Mutable>>(
        &mut self,
        id: &i32,
    ) -> Option<&mut C> {
        let entity = *self.index.get(id)?;
        self.ecs.get_mut::<C>(entity).map(Mut::into_inner)
    }

    pub fn has_component<C: Component>(&self, id: &i32) -> bool {
        self.object(id).is_some_and(|o| o.has::<C>())
    }

    /// `None` for a dead id or a missing component. An `Option<&C>` in `Q`
    /// fails while `C` was never registered; probe with `has_component`
    /// instead.
    pub fn get_many_mut<Q>(&mut self, id: &i32) -> Option<Q::Item<'_, 'static>>
    where
        Q: ReleaseStateQueryData + SingleEntityQueryData,
    {
        self.entity_mut(*id)?.into_components_mut::<Q>().ok()
    }

    pub fn add_components(&mut self, id: &i32, bundle: impl Bundle) {
        if let Some(mut entity) = self.entity_mut(*id) {
            entity.insert(bundle);
        }
    }

    pub fn remove_component<C: Component>(&mut self, id: &i32) -> Option<C> {
        self.entity_mut(*id)?.take::<C>()
    }

    pub fn remove_components<B: Bundle>(&mut self, id: &i32) {
        if let Some(mut entity) = self.entity_mut(*id) {
            entity.remove::<B>();
        }
    }

    pub fn for_each_mut<Q: IterQueryData>(&mut self, f: impl FnMut(Q::Item<'_, '_>)) {
        let mut query = QueryState::<Q>::new(&mut self.ecs);
        query.iter_mut(&mut self.ecs).for_each(f);
    }

    pub fn filter_map<Q: IterQueryData, R>(
        &mut self,
        mut f: impl FnMut(Q::Item<'_, '_>) -> Option<R>,
    ) -> Vec<R> {
        let mut picked = Vec::new();
        self.for_each_mut::<Q>(|item| picked.extend(f(item)));
        picked
    }

    pub fn count<C: Component>(&mut self) -> usize {
        let mut query = QueryState::<&C>::new(&mut self.ecs);
        query.iter(&self.ecs).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component, Debug, PartialEq)]
    struct Thing(i32);

    #[derive(Component, Debug, PartialEq, Clone, Copy)]
    struct Extra(i32);

    #[test]
    fn spawn_get_despawn_roundtrip() {
        let mut s = EntityStore::new();
        s.spawn(7, (Thing(70), Extra(700)));
        s.spawn(8, Thing(80));
        assert!(s.contains_id(&7) && s.contains_id(&8) && !s.contains_id(&9));
        assert_eq!(s.count::<Thing>(), 2);
        assert_eq!(s.count::<Extra>(), 1);
        assert_eq!(s.get_component::<Extra>(&7), Some(&Extra(700)));
        assert_eq!(s.get_component::<Extra>(&8), None);
        assert_eq!(s.get_component::<Thing>(&7), Some(&Thing(70)));

        s.get_component_mut::<Extra>(&7).unwrap().0 = 701;
        assert_eq!(s.get_component::<Extra>(&7), Some(&Extra(701)));

        let o = s.object(&7).unwrap();
        assert_eq!(o.get::<Thing>(), Some(&Thing(70)));
        assert!(o.has::<Extra>());
        assert!(!s.object(&8).unwrap().has::<Extra>());
        assert!(s.object(&9).is_none());

        let (mut t, mut e) = s.get_many_mut::<(&mut Thing, &mut Extra)>(&7).unwrap();
        t.0 += 1;
        e.0 += 1;
        assert_eq!(s.get_component::<Thing>(&7), Some(&Thing(71)));
        assert_eq!(s.get_component::<Extra>(&7), Some(&Extra(702)));
        assert!(s.get_many_mut::<(&mut Thing, &mut Extra)>(&8).is_none());
        assert!(s.get_many_mut::<(&mut Thing, &mut Extra)>(&9).is_none());

        let mut seen = Vec::new();
        s.for_each_mut::<(&Thing, &mut Extra)>(|(t, mut e)| {
            e.0 += 1;
            seen.push(t.0);
        });
        assert_eq!(seen, vec![71]);
        assert_eq!(s.get_component::<Extra>(&7), Some(&Extra(703)));

        s.remove_component::<Extra>(&7);
        assert!(!s.has_component::<Extra>(&7));
        s.add_components(&7, Extra(1));
        assert_eq!(s.get_component::<Extra>(&7), Some(&Extra(1)));

        assert!(s.despawn(&7));
        assert!(!s.despawn(&7));
        assert_eq!(s.get_component::<Thing>(&7), None);
        assert_eq!(s.count::<Thing>(), 1);
    }
}
