//! What goes in and out of the bag — add, insert, move and remove, the change
//! notes the game loop drains — and the per-instance setters (augmentation,
//! attributes, soul crystals, appearance, enchant) keyed by object id.

use super::{
    Inventory, ItemAppearance, ItemChange, ItemData, ItemInstance, PAPERDOLL_TOTAL_SLOTS,
    PaperdollEvent, fresh_expiry,
};

impl Inventory {
    /// `PlayerInventory.addItem`: stacks onto an existing instance of the same
    /// item id if the template says stackable (stackable items are always
    /// `EtcItem`s, which `equip_item` refuses to equip, so there's no risk of
    /// merging into an equipped instance), else adds a new instance. Returns
    /// the resulting `object_id`.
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
        // Java's `Item` constructors stamp `_mana = _itemTemplate.getDuration()`
        // on every freshly created instance — that (and only that) is what makes
        // an item a shadow item. `-1` for everything else.
        inst.mana_left = catalog.get(item_id).map_or(-1, |t| t.duration);
        // And `_time = getTime() == -1 ? -1 : now + getTime() minutes`.
        inst.time = fresh_expiry(catalog, item_id);
        self.items.push(inst);
        object_id
    }

    /// Applies `change` to the item `object_id`; `None` when it is gone.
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

    /// Write back a shadow item's remaining mana (Java `Item._mana` after
    /// `decreaseMana`). No-op if the object id is gone. See
    /// `game_loop::items::item_mana`.
    pub fn set_mana_left(&mut self, object_id: i32, mana_left: i32) {
        self.change(object_id, |it| it.mana_left = mana_left);
    }

    /// Stamp a just-created Monster Race ticket's fields (Java `Item
    /// .setCustomType1`/`setEnchantLevel`/`setCustomType2` on a fresh 4443):
    /// the lane, the race number and the price / 100. No-op if the object id is
    /// gone.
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

    /// `Item.setCustomType2` on one instance; the changed item for the
    /// `InventoryUpdate`, or `None` if the object id is gone.
    pub fn set_custom_type2(&mut self, object_id: i32, custom_type2: i32) -> Option<ItemChange> {
        self.change(object_id, |it| {
            it.custom_type2 = custom_type2;
            ItemChange::Modified(*it)
        })
    }

    /// Insert an item preserving its enchant level (warehouse deposit/withdraw
    /// transfers), stacking into an existing same-id stack when stackable. Unlike
    /// [`add_item`](Self::add_item) — which always starts enchant 0 — this keeps
    /// the moved instance's enchant.
    ///
    /// `mana` is the moved instance's remaining shadow-item mana. Java moves the
    /// same `Item` object between containers, so its `_mana` rides along; here
    /// the instance is rebuilt, so the caller has to carry it. A genuinely new
    /// item (server-generated adena, a mail or auction prize) passes the
    /// template's `duration`, as Java's `Item` constructor stamps it — but a
    /// moved one must not: re-deriving it from the template would **refill** a worn shadow
    /// weapon on every private-warehouse round trip, and the private warehouse
    /// is the one container that accepts them (`Item.isDepositable`:
    /// `isPrivateWareHouse || (isTradeable() && !isShadowItem())`).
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

    /// Insert `count` of a moved instance under `object_id`, as Java's
    /// `transferItem` moves the `Item` itself: enchant, mana, augmentation,
    /// soul crystal options, appearance and attributes come along. A stackable
    /// merges into the stack already held.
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

    /// [`Self::insert_moved`], and the row the owner's `InventoryUpdate` shows:
    /// the stack it merged into, or the new item.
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

    /// Give the instance `object_id` what `src` carries beyond its id and
    /// count: enchant, augmentation, soul crystal options, appearance and
    /// attributes, and its expiry stamp. A stackable carries none of them, so a stack it merged
    /// into is left as it was.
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

    /// Put a complete instance back (refund buy-back): merge into an existing
    /// stack when stackable, otherwise re-add the instance as-is — keeping its
    /// object id, enchant, augment, and remaining time. Returns the resulting
    /// instance snapshot for the `InventoryUpdate`.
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
        // `transferItem` → `setItemLocation(INVENTORY)`: back in the bag at
        // grid slot 0.
        let inst = ItemInstance {
            loc_data: 0,
            ..inst
        };
        self.items.push(inst);
        inst
    }

    /// Total count of an item id across all instances
    /// (`Inventory.getInventoryItemCount` narrowed to no-enchant matching —
    /// what `AbstractScript.getQuestItemsCount` calls).
    #[must_use]
    pub fn count_of(&self, item_id: i32) -> i64 {
        self.items
            .iter()
            .filter(|i| i.item_id == item_id)
            .map(|i| i.count)
            .sum()
    }

    /// Destroy up to `count` of an item id (negative = all, Java
    /// `takeItems`' clamp). Returns what happened per touched instance so the
    /// caller can mirror it to the client (`InventoryUpdate`) and the DB.
    ///
    /// A destroyed instance is lifted off the paperdoll first, mirroring
    /// Java's `Inventory.removeItem` ("Unequip item if equiped"). Worn items
    /// *do* reach this path — a registered quest item can be equipment (Q229
    /// `Test of Witchcraft` registers the Sword of Seal, a weapon, which
    /// `exitQuest` then destroys while it is still in the player's hand). The
    /// clearing alone is not enough: Java's `setPaperdollItem` also drops the
    /// item's bonuses, recalculates stats and pushes `ExUserInfoEquipSlot`,
    /// none of which a plain data component can do. Snapshot
    /// [`Self::equipped_object_ids`] before calling and hand what this
    /// unequipped to `game_loop::items::finish_equipped_item_destroyed`.
    pub fn remove_item(&mut self, item_id: i32, count: i64) -> Vec<ItemChange> {
        self.load_settled = false;
        self.bag_changed = true;
        let mut remaining = if count < 0 { i64::MAX } else { count };
        // The *actual* amount that left, which is not `count`: a request for
        // more than the player holds removes only what is there, and `count < 0`
        // means "all of it". An audit record has to state what really moved.
        let mut removed_total: i64 = 0;
        let mut changes = Vec::new();
        while remaining > 0 {
            // `PlayerInventory.destroyItemByItemId`: "Attempt to find non
            // equipped items" — a worn copy goes only when no other is left.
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
            self.vacate(&removed); // Java `Inventory.removeItem`; see doc comment
            changes.push(ItemChange::Removed(removed));
        }
        if removed_total > 0 {
            self.pending_audit.push((item_id, removed_total));
        }
        changes
    }

    /// Clear every paperdoll slot holding `removed`, which has just left the
    /// bag, noting each as an unequip.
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

    /// Whether the bag changed since the last call, clearing the note.
    pub fn take_bag_changed(&mut self) -> bool {
        std::mem::take(&mut self.bag_changed)
    }

    /// The `(object id, item id)` pairs that left the bag whole since the
    /// last call, leaving the list empty — see `Self::removed_objects`.
    pub fn take_removed_objects(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.removed_objects)
    }

    /// Whether any object left the bag since the last
    /// [`Self::take_removed_objects`].
    #[must_use]
    pub fn has_removed_objects(&self) -> bool {
        !self.removed_objects.is_empty()
    }

    /// Whether the bag changed since the last [`Self::take_bag_changed`].
    #[must_use]
    pub fn bag_changed(&self) -> bool {
        self.bag_changed
    }

    /// The paperdoll moves noted since the last call, oldest first, leaving
    /// the buffer empty — see [`Self::paperdoll_events`].
    pub fn take_paperdoll_events(&mut self) -> Vec<PaperdollEvent> {
        std::mem::take(&mut self.paperdoll_events)
    }

    /// The paperdoll moves noted so far, without taking them.
    #[must_use]
    pub fn paperdoll_events(&self) -> &[PaperdollEvent] {
        &self.paperdoll_events
    }

    /// Takes the noted losses, leaving the buffer empty. Called by
    /// `game_loop::character::inventory::drain_item_audit` — see
    /// `Self::pending_audit`.
    pub fn take_pending_audit(&mut self) -> Vec<(i32, i64)> {
        std::mem::take(&mut self.pending_audit)
    }

    /// Whether anything is waiting, so the per-tick drain can skip the common
    /// case without allocating.
    #[must_use]
    pub fn has_pending_audit(&self) -> bool {
        !self.pending_audit.is_empty()
    }

    /// Destroy `count` of one specific instance by `object_id` (Java
    /// `destroyItem(process, objectId, count, ...)`) — unlike [`Self::remove_item`],
    /// which targets any stack of a given item id, this targets exactly the
    /// clicked instance. Used by `UseItem`'s `EtcItem` branch (e.g.
    /// `ExtractableItems`), where the client names the object id, not the
    /// item id.
    pub fn remove_by_object_id(&mut self, object_id: i32, count: i64) -> Option<ItemChange> {
        self.load_settled = false;
        self.bag_changed = true;
        let idx = self.items.iter().position(|i| i.object_id == object_id)?;
        let item_id = self.items[idx].item_id;
        if self.items[idx].count > count {
            self.items[idx].count -= count;
            // A partial take: `count` is bounded by the stack above, so here it
            // really is the amount that left.
            self.pending_audit.push((item_id, count));
            return Some(ItemChange::Modified(self.items[idx]));
        }
        let removed = self.items.remove(idx);
        self.removed_objects
            .push((removed.object_id, removed.item_id));
        self.pending_audit.push((item_id, removed.count));
        self.vacate(&removed); // defensive; see remove_item's doc comment
        Some(ItemChange::Removed(removed))
    }

    /// The augment option ids of an item by object id, if augmented.
    #[must_use]
    pub fn augmentation_of(&self, object_id: i32) -> Option<(i32, i32)> {
        let item = self.items.iter().find(|i| i.object_id == object_id)?;
        item.is_augmented()
            .then_some((item.augment_option1, item.augment_option2))
    }

    /// Whether the item `object_id` is augmented (Java `Item.isAugmented`).
    #[must_use]
    pub fn is_augmented(&self, object_id: i32) -> bool {
        self.items
            .iter()
            .any(|i| i.object_id == object_id && i.is_augmented())
    }

    /// Attach a variation to an item (Java `Item.setAugmentation`).
    pub fn set_augmentation(&mut self, object_id: i32, mineral: i32, option1: i32, option2: i32) {
        self.change(object_id, |item| {
            item.augment_mineral = mineral;
            item.augment_option1 = option1;
            item.augment_option2 = option2;
        });
    }

    /// An item's elemental attributes, to change (Java `Item.setAttribute`,
    /// `clearAttribute`, `clearAllAttributes`).
    pub fn attributes_mut(
        &mut self,
        object_id: i32,
    ) -> Option<&mut crate::model::attributes::ItemAttributes> {
        self.items
            .iter_mut()
            .find(|i| i.object_id == object_id)
            .map(|i| &mut i.attributes)
    }

    /// Set an item's soul crystal options outright, slot by slot (`0` = empty).
    /// The slot rules of Java `addSpecialAbility` belong to the caller.
    pub fn set_ensoul_options(&mut self, object_id: i32, regular: [i32; 2], special: i32) {
        self.change(object_id, |item| {
            item.ensoul_options = regular;
            item.ensoul_special_option = special;
        });
    }

    /// Set an item's appearance outright (`Item.setVisualId` and the two
    /// variables beside it).
    pub fn set_item_appearance(&mut self, object_id: i32, appearance: ItemAppearance) {
        self.change(object_id, |item| item.appearance = appearance);
    }

    /// The life stone id an item was augmented with (for the cancel fee).
    #[must_use]
    pub fn augment_mineral(&self, object_id: i32) -> Option<i32> {
        self.items
            .iter()
            .find(|i| i.object_id == object_id && i.is_augmented())
            .map(|i| i.augment_mineral)
    }

    /// Remove an item's variation (Java `Item.removeAugmentation`).
    pub fn remove_augmentation(&mut self, object_id: i32) {
        self.set_augmentation(object_id, 0, 0, 0);
    }

    /// Stamp an enchant level onto an instance already in the bag (Java
    /// `Item.setEnchantLevel`). No-op if the object id is gone.
    ///
    /// Needed because the ordinary add path always creates at `+0`: a freshly
    /// created item (the `Restoration`/`RestorationRandom` enchant-roll grants)
    /// or a ground pickup has to re-apply its level, which Java gets for free
    /// by moving the instance instead of minting one.
    pub fn set_item_enchant(&mut self, object_id: i32, level: i32) {
        self.change(object_id, |item| item.enchant_level = level);
    }
}
