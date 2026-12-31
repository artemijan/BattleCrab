use super::{
    Inventory, ItemAppearance, ItemChange, ItemData, ItemInstance, PAPERDOLL_TOTAL_SLOTS,
    PaperdollEvent, fresh_expiry,
};

impl Inventory {
    pub fn add_item(
        &mut self,
        catalog: &ItemData,
        object_id: i32,
        item_id: i32,
        count: i64,
    ) -> i32 {
        self.load_settled = false;
        self.bag_changed = true;
        let stackable = catalog.get(item_id).is_some_and(|t| t.is_stackable);
        if stackable && let Some(existing) = self.items.iter_mut().find(|i| i.item_id == item_id) {
            existing.count = existing.count.saturating_add(count);
            return existing.object_id;
        }
        let mut inst = ItemInstance::new(object_id, item_id, count);
        // Only a freshly created instance takes the template's duration; that
        // is what makes a shadow item. -1 for the rest.
        inst.mana_left = catalog.get(item_id).map_or(-1, |t| t.duration);
        inst.time = fresh_expiry(catalog, item_id);
        self.items.push(inst);
        object_id
    }

    fn change<R>(
        &mut self,
        object_id: i32,
        change: impl FnOnce(&mut ItemInstance) -> R,
    ) -> Option<R> {
        self.items
            .iter_mut()
            .find(|i| i.object_id == object_id)
            .map(change)
    }

    pub fn set_mana_left(&mut self, object_id: i32, mana_left: i32) {
        self.change(object_id, |it| it.mana_left = mana_left);
    }

    /// A Monster Race ticket: the lane, the race number and the price / 100.
    pub fn set_ticket_fields(
        &mut self,
        object_id: i32,
        custom_type1: i32,
        enchant: i32,
        custom_type2: i32,
    ) {
        self.change(object_id, |it| {
            it.custom_type1 = custom_type1;
            it.enchant_level = enchant;
            it.custom_type2 = custom_type2;
        });
    }

    pub fn set_custom_type2(&mut self, object_id: i32, custom_type2: i32) -> Option<ItemChange> {
        self.change(object_id, |it| {
            it.custom_type2 = custom_type2;
            ItemChange::Modified(*it)
        })
    }

    /// `mana` is the moved instance's remaining shadow mana. Only a new item
    /// passes the template's `duration`: a moved one would be refilled by it.
    pub fn insert_instance(
        &mut self,
        catalog: &ItemData,
        object_id: i32,
        item_id: i32,
        count: i64,
        enchant: i32,
        mana: i32,
    ) {
        self.load_settled = false;
        self.bag_changed = true;
        let stackable = catalog.get(item_id).is_some_and(|t| t.is_stackable);
        if stackable && let Some(existing) = self.items.iter_mut().find(|i| i.item_id == item_id) {
            existing.count = existing.count.saturating_add(count);
            return;
        }
        let mut inst = ItemInstance::new(object_id, item_id, count);
        inst.enchant_level = enchant;
        inst.mana_left = mana;
        // A moved instance gets its own stamp back in `carry_extras`.
        inst.time = fresh_expiry(catalog, item_id);
        self.items.push(inst);
    }

    pub fn insert_moved(
        &mut self,
        catalog: &ItemData,
        object_id: i32,
        src: &ItemInstance,
        count: i64,
    ) {
        self.insert_instance(
            catalog,
            object_id,
            src.item_id,
            count,
            src.enchant_level,
            src.mana_left,
        );
        self.carry_extras(object_id, src);
    }

    pub fn receive_moved(
        &mut self,
        catalog: &ItemData,
        object_id: i32,
        src: &ItemInstance,
        count: i64,
    ) -> Option<ItemChange> {
        let is_stackable = catalog.get(src.item_id).is_some_and(|t| t.is_stackable);
        let merged = is_stackable && self.count_of(src.item_id) > 0;
        self.insert_moved(catalog, object_id, src, count);
        if merged {
            let stack = self.first_of_item(src.item_id).copied();
            stack.map(ItemChange::Modified)
        } else {
            let item = self.by_object_id(object_id).copied();
            item.map(ItemChange::Added)
        }
    }

    pub fn carry_extras(&mut self, object_id: i32, src: &ItemInstance) {
        self.change(object_id, |item| {
            item.enchant_level = src.enchant_level;
            item.time = src.time;
            item.augment_mineral = src.augment_mineral;
            item.augment_option1 = src.augment_option1;
            item.augment_option2 = src.augment_option2;
            item.ensoul_options = src.ensoul_options;
            item.ensoul_special_option = src.ensoul_special_option;
            item.appearance = src.appearance;
            item.attributes = src.attributes;
        });
    }

    pub fn restore_instance(&mut self, catalog: &ItemData, inst: ItemInstance) -> ItemInstance {
        self.load_settled = false;
        self.bag_changed = true;
        let stackable = catalog.get(inst.item_id).is_some_and(|t| t.is_stackable);
        if stackable
            && let Some(existing) = self.items.iter_mut().find(|i| i.item_id == inst.item_id)
        {
            existing.count = existing.count.saturating_add(inst.count);
            return *existing;
        }
        let inst = ItemInstance {
            loc_data: 0,
            ..inst
        };
        self.items.push(inst);
        inst
    }

    #[must_use]
    pub fn count_of(&self, item_id: i32) -> i64 {
        self.items
            .iter()
            .filter(|i| i.item_id == item_id)
            .map(|i| i.count)
            .sum()
    }

    /// A negative `count` takes all. A worn instance is unequipped here as data
    /// only: snapshot [`Self::equipped_object_ids`] first and pass what came
    /// off to `game_loop::items::finish_equipped_item_destroyed`.
    pub fn remove_item(&mut self, item_id: i32, count: i64) -> Vec<ItemChange> {
        self.load_settled = false;
        self.bag_changed = true;
        let mut remaining = if count < 0 { i64::MAX } else { count };
        let mut removed_total: i64 = 0;
        let mut changes = Vec::new();
        while remaining > 0 {
            // A worn copy goes only when no other is left.
            let Some(idx) = self
                .items
                .iter()
                .position(|i| i.item_id == item_id && !self.paperdoll.contains(&Some(i.object_id)))
                .or_else(|| self.items.iter().position(|i| i.item_id == item_id))
            else {
                break;
            };
            if self.items[idx].count > remaining {
                self.items[idx].count -= remaining;
                removed_total += remaining;
                changes.push(ItemChange::Modified(self.items[idx]));
                break;
            }
            let removed = self.items.remove(idx);
            self.removed_objects
                .push((removed.object_id, removed.item_id));
            remaining -= removed.count;
            removed_total += removed.count;
            self.vacate(&removed);
            changes.push(ItemChange::Removed(removed));
        }
        if removed_total > 0 {
            self.pending_audit.push((item_id, removed_total));
        }
        changes
    }

    fn vacate(&mut self, removed: &ItemInstance) {
        for slot in 0..PAPERDOLL_TOTAL_SLOTS {
            if self.paperdoll[slot] == Some(removed.object_id) {
                self.paperdoll[slot] = None;
                self.paperdoll_events.push(PaperdollEvent {
                    slot,
                    item: *removed,
                    equipped: false,
                });
                self.empty_dependent_run(slot);
            }
        }
    }

    pub fn take_bag_changed(&mut self) -> bool {
        std::mem::take(&mut self.bag_changed)
    }

    pub fn take_removed_objects(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.removed_objects)
    }

    #[must_use]
    pub fn has_removed_objects(&self) -> bool {
        !self.removed_objects.is_empty()
    }

    #[must_use]
    pub fn bag_changed(&self) -> bool {
        self.bag_changed
    }

    pub fn take_paperdoll_events(&mut self) -> Vec<PaperdollEvent> {
        std::mem::take(&mut self.paperdoll_events)
    }

    #[must_use]
    pub fn paperdoll_events(&self) -> &[PaperdollEvent] {
        &self.paperdoll_events
    }

    pub fn take_pending_audit(&mut self) -> Vec<(i32, i64)> {
        std::mem::take(&mut self.pending_audit)
    }

    #[must_use]
    pub fn has_pending_audit(&self) -> bool {
        !self.pending_audit.is_empty()
    }

    pub fn remove_by_object_id(&mut self, object_id: i32, count: i64) -> Option<ItemChange> {
        self.load_settled = false;
        self.bag_changed = true;
        let idx = self.items.iter().position(|i| i.object_id == object_id)?;
        let item_id = self.items[idx].item_id;
        if self.items[idx].count > count {
            self.items[idx].count -= count;
            self.pending_audit.push((item_id, count));
            return Some(ItemChange::Modified(self.items[idx]));
        }
        let removed = self.items.remove(idx);
        self.removed_objects
            .push((removed.object_id, removed.item_id));
        self.pending_audit.push((item_id, removed.count));
        self.vacate(&removed);
        Some(ItemChange::Removed(removed))
    }

    #[must_use]
    pub fn augmentation_of(&self, object_id: i32) -> Option<(i32, i32)> {
        let item = self.items.iter().find(|i| i.object_id == object_id)?;
        item.is_augmented()
            .then_some((item.augment_option1, item.augment_option2))
    }

    #[must_use]
    pub fn is_augmented(&self, object_id: i32) -> bool {
        self.items
            .iter()
            .any(|i| i.object_id == object_id && i.is_augmented())
    }

    pub fn set_augmentation(&mut self, object_id: i32, mineral: i32, option1: i32, option2: i32) {
        self.change(object_id, |item| {
            item.augment_mineral = mineral;
            item.augment_option1 = option1;
            item.augment_option2 = option2;
        });
    }

    pub fn attributes_mut(
        &mut self,
        object_id: i32,
    ) -> Option<&mut crate::model::attributes::ItemAttributes> {
        self.items
            .iter_mut()
            .find(|i| i.object_id == object_id)
            .map(|i| &mut i.attributes)
    }

    /// `0` = empty. The caller enforces the slot rules.
    pub fn set_ensoul_options(&mut self, object_id: i32, regular: [i32; 2], special: i32) {
        self.change(object_id, |item| {
            item.ensoul_options = regular;
            item.ensoul_special_option = special;
        });
    }

    pub fn set_item_appearance(&mut self, object_id: i32, appearance: ItemAppearance) {
        self.change(object_id, |item| item.appearance = appearance);
    }

    #[must_use]
    pub fn augment_mineral(&self, object_id: i32) -> Option<i32> {
        self.items
            .iter()
            .find(|i| i.object_id == object_id && i.is_augmented())
            .map(|i| i.augment_mineral)
    }

    pub fn remove_augmentation(&mut self, object_id: i32) {
        self.set_augmentation(object_id, 0, 0, 0);
    }

    pub fn set_item_enchant(&mut self, object_id: i32, level: i32) {
        self.change(object_id, |item| item.enchant_level = level);
    }
}
