//! The paperdoll: body part to slot resolution, equip and unequip with the
//! slots each piece displaces, and the reads of what sits in each slot.

use crate::item_data;
use crate::item_data::kinds::{EtcItemType, WeaponType};

use super::{
    Inventory, ItemAppearance, ItemData, ItemInstance, OpenSlots, PaperdollEvent, PaperdollSlot,
    WEDDING_BOUQUET_ITEM_ID, dependent_run,
};

impl Inventory {
    /// `BodyPart.getPaperdollSlot` — the slot a body part names directly.
    /// `None` for the parts that name none: the paired ones (`rear;lear`,
    /// `rfinger;lfinger`), `lrhand`, `fullarmor`, `alldress`, `hairall`, the
    /// pet parts and `none`.
    ///
    /// Java maps `none` to `PAPERDOLL_TOTALSLOTS`, one past the array; the
    /// only caller that does not first rule out a slotless item is the try-on
    /// preview, which handles that case itself.
    #[must_use]
    pub fn body_part_slot(body_part: i64) -> Option<PaperdollSlot> {
        use item_data::{
            SLOT_AGATHION, SLOT_BACK, SLOT_BELT, SLOT_BROOCH, SLOT_BROOCH_JEWEL, SLOT_CHEST,
            SLOT_DECO, SLOT_FEET, SLOT_GLOVES, SLOT_HAIR, SLOT_HAIR2, SLOT_HEAD, SLOT_L_BRACELET,
            SLOT_L_EAR, SLOT_L_FINGER, SLOT_L_HAND, SLOT_LEGS, SLOT_NECK, SLOT_R_BRACELET,
            SLOT_R_EAR, SLOT_R_FINGER, SLOT_R_HAND, SLOT_UNDERWEAR,
        };
        Some(match body_part {
            SLOT_UNDERWEAR => PaperdollSlot::Under,
            SLOT_R_EAR => PaperdollSlot::REar,
            SLOT_L_EAR => PaperdollSlot::LEar,
            SLOT_NECK => PaperdollSlot::Neck,
            SLOT_R_FINGER => PaperdollSlot::RFinger,
            SLOT_L_FINGER => PaperdollSlot::LFinger,
            SLOT_HEAD => PaperdollSlot::Head,
            SLOT_R_HAND => PaperdollSlot::RHand,
            SLOT_L_HAND => PaperdollSlot::LHand,
            SLOT_GLOVES => PaperdollSlot::Gloves,
            SLOT_CHEST => PaperdollSlot::Chest,
            SLOT_LEGS => PaperdollSlot::Legs,
            SLOT_FEET => PaperdollSlot::Feet,
            SLOT_BACK => PaperdollSlot::Cloak,
            SLOT_HAIR => PaperdollSlot::Hair,
            SLOT_HAIR2 => PaperdollSlot::Hair2,
            SLOT_R_BRACELET => PaperdollSlot::RBracelet,
            SLOT_L_BRACELET => PaperdollSlot::LBracelet,
            SLOT_DECO => PaperdollSlot::Deco1,
            SLOT_BELT => PaperdollSlot::Belt,
            SLOT_BROOCH => PaperdollSlot::Brooch,
            SLOT_BROOCH_JEWEL => PaperdollSlot::BroochJewel1,
            SLOT_AGATHION => PaperdollSlot::Agathion1,
            _ => return None,
        })
    }

    /// `BodyPart.getPaperdollIndex` — [`Self::body_part_slot`] plus the parts
    /// that borrow another's slot: `lrhand` the right hand, `fullarmor` and
    /// `alldress` the chest, `hairall` the hair.
    #[must_use]
    pub fn body_part_index(body_part: i64) -> Option<PaperdollSlot> {
        use item_data::{SLOT_ALLDRESS, SLOT_FULL_ARMOR, SLOT_HAIRALL, SLOT_LR_HAND};
        match body_part {
            SLOT_LR_HAND => Some(PaperdollSlot::RHand),
            SLOT_FULL_ARMOR | SLOT_ALLDRESS => Some(PaperdollSlot::Chest),
            SLOT_HAIRALL => Some(PaperdollSlot::Hair),
            other => Self::body_part_slot(other),
        }
    }

    /// `BodyPart.fromPaperdollSlot` — the body part a paperdoll index belongs
    /// to. The multi-slot runs collapse onto their part: every agathion,
    /// talisman and brooch-jewel slot answers `agathion`, `deco1` and
    /// `brooch_jewel`, whose own slot is the *first* of the run.
    #[must_use]
    pub fn body_part_of_slot(slot: PaperdollSlot) -> i64 {
        use PaperdollSlot as P;
        use item_data::{
            SLOT_AGATHION, SLOT_BACK, SLOT_BELT, SLOT_BROOCH, SLOT_BROOCH_JEWEL, SLOT_CHEST,
            SLOT_DECO, SLOT_FEET, SLOT_GLOVES, SLOT_HAIR, SLOT_HAIR2, SLOT_HEAD, SLOT_L_BRACELET,
            SLOT_L_EAR, SLOT_L_FINGER, SLOT_L_HAND, SLOT_LEGS, SLOT_NECK, SLOT_R_BRACELET,
            SLOT_R_EAR, SLOT_R_FINGER, SLOT_R_HAND, SLOT_UNDERWEAR,
        };
        match slot {
            P::Under => SLOT_UNDERWEAR,
            P::Head => SLOT_HEAD,
            P::Hair => SLOT_HAIR,
            P::Hair2 => SLOT_HAIR2,
            P::Neck => SLOT_NECK,
            P::RHand => SLOT_R_HAND,
            P::Chest => SLOT_CHEST,
            P::LHand => SLOT_L_HAND,
            P::REar => SLOT_R_EAR,
            P::LEar => SLOT_L_EAR,
            P::Gloves => SLOT_GLOVES,
            P::Legs => SLOT_LEGS,
            P::Feet => SLOT_FEET,
            P::RFinger => SLOT_R_FINGER,
            P::LFinger => SLOT_L_FINGER,
            P::LBracelet => SLOT_L_BRACELET,
            P::RBracelet => SLOT_R_BRACELET,
            P::Agathion1 | P::Agathion2 | P::Agathion3 | P::Agathion4 | P::Agathion5 => {
                SLOT_AGATHION
            }
            P::Deco1 | P::Deco2 | P::Deco3 | P::Deco4 | P::Deco5 | P::Deco6 => SLOT_DECO,
            P::Cloak => SLOT_BACK,
            P::Belt => SLOT_BELT,
            P::Brooch => SLOT_BROOCH,
            P::BroochJewel1
            | P::BroochJewel2
            | P::BroochJewel3
            | P::BroochJewel4
            | P::BroochJewel5
            | P::BroochJewel6 => SLOT_BROOCH_JEWEL,
        }
    }

    /// Port of `PlayerInventory.equipItem`'s slot-conflict resolution, scoped
    /// to what ordinary gear (and `initialEquipment.xml`) exercises. Returns
    /// the `object_id`s whose paperdoll/unequipped state changed (for
    /// `InventoryUpdate`). No-op if `object_id` isn't a known, equipable item.
    /// Put ammunition in the left hand, bypassing the ordinary equip rules —
    /// Java's `checkAndEquipAmmunition` calls `setPaperdollItem(PAPERDOLL_LHAND,
    /// arrows)` directly rather than going through `equipItem`.
    ///
    /// Both of `equip_item`'s rules are wrong for ammunition: arrows are `Etc`
    /// items (which it refuses outright), and its `SLOT_L_HAND` branch
    /// *displaces a two-handed weapon* — which would unequip the very bow the
    /// arrows are for.
    pub fn equip_ammunition(&mut self, object_id: i32) -> Vec<i32> {
        if self.find(object_id).is_none() {
            return Vec::new();
        }
        let mut changed = self.clear(PaperdollSlot::LHand);
        changed.push(self.set(PaperdollSlot::LHand, object_id));
        changed
    }

    pub fn equip_item(&mut self, catalog: &ItemData, object_id: i32, open: OpenSlots) -> Vec<i32> {
        use PaperdollSlot as P;
        let Some(item) = self.find(object_id) else {
            return Vec::new();
        };
        let item_id = item.item_id;
        let Some(template) = catalog.get(item_id) else {
            return Vec::new();
        };
        if !template.is_worn_by_use() {
            return Vec::new();
        }
        let body_part = template.body_part;
        let body_part_in = |inv: &Self, slot: P| {
            inv.paperdoll_item(slot)
                .and_then(|i| catalog.get(i.item_id))
                .map(|t| t.body_part)
        };

        // "Check if player is using Formal Wear and item isn't Wedding Bouquet.
        // Only chest target can pass this."
        if item_id != WEDDING_BOUQUET_ITEM_ID
            && body_part_in(self, P::Chest) == Some(item_data::SLOT_ALLDRESS)
            && matches!(
                body_part,
                item_data::SLOT_LR_HAND
                    | item_data::SLOT_L_HAND
                    | item_data::SLOT_R_HAND
                    | item_data::SLOT_LEGS
                    | item_data::SLOT_FEET
                    | item_data::SLOT_GLOVES
                    | item_data::SLOT_HEAD
            )
        {
            return Vec::new();
        }

        let mut changed = Vec::new();
        match body_part {
            item_data::SLOT_LR_HAND => {
                changed.extend(self.clear(P::LHand));
                changed.extend(self.put(P::RHand, object_id));
            }
            item_data::SLOT_L_HAND => {
                // A two-handed weapon is displaced by an off-hand item. Java
                // spares a rod from its bait, a bow from its arrows and a
                // crossbow from its bolts.
                let weapon = catalog.weapon_type(self.paperdoll_item_id(P::RHand));
                let baits_rod = match template.etc_item_type {
                    EtcItemType::Lure => weapon == WeaponType::FishingRod,
                    EtcItemType::Arrow => weapon == WeaponType::Bow,
                    EtcItemType::Bolt => {
                        matches!(weapon, WeaponType::Crossbow | WeaponType::TwoHandCrossbow)
                    }
                    _ => false,
                };
                if !baits_rod && body_part_in(self, P::RHand) == Some(item_data::SLOT_LR_HAND) {
                    changed.extend(self.clear(P::RHand));
                }
                changed.extend(self.put(P::LHand, object_id));
            }
            item_data::SLOT_L_EAR | item_data::SLOT_R_EAR | item_data::SLOT_LR_EAR => {
                changed.extend(self.put_pair(P::LEar, P::REar, object_id));
            }
            item_data::SLOT_L_FINGER | item_data::SLOT_R_FINGER | item_data::SLOT_LR_FINGER => {
                changed.extend(self.put_pair(P::LFinger, P::RFinger, object_id));
            }
            item_data::SLOT_FULL_ARMOR => {
                changed.extend(self.clear(P::Legs));
                changed.extend(self.put(P::Chest, object_id));
            }
            item_data::SLOT_LEGS => {
                if body_part_in(self, P::Chest) == Some(item_data::SLOT_FULL_ARMOR) {
                    changed.extend(self.clear(P::Chest));
                }
                changed.extend(self.put(P::Legs, object_id));
            }
            item_data::SLOT_HAIR => {
                // A hair-all piece in Hair covers Hair2 as well.
                if body_part_in(self, P::Hair) == Some(item_data::SLOT_HAIRALL) {
                    changed.extend(self.clear(P::Hair2));
                } else {
                    changed.extend(self.clear(P::Hair));
                }
                changed.extend(self.put(P::Hair, object_id));
            }
            item_data::SLOT_HAIR2 => {
                if body_part_in(self, P::Hair) == Some(item_data::SLOT_HAIRALL) {
                    changed.extend(self.clear(P::Hair));
                } else {
                    changed.extend(self.clear(P::Hair2));
                }
                changed.extend(self.put(P::Hair2, object_id));
            }
            item_data::SLOT_HAIRALL => {
                changed.extend(self.clear(P::Hair2));
                changed.extend(self.put(P::Hair, object_id));
            }
            item_data::SLOT_ALLDRESS => {
                for slot in [P::Legs, P::LHand, P::RHand, P::Head, P::Feet, P::Gloves] {
                    changed.extend(self.clear(slot));
                }
                changed.extend(self.put(P::Chest, object_id));
            }
            item_data::SLOT_DECO => {
                changed.extend(self.put_in_run(P::Deco1, open.talisman, item_id, object_id));
            }
            item_data::SLOT_BROOCH_JEWEL => {
                changed.extend(self.put_in_run(
                    P::BroochJewel1,
                    open.brooch_jewel,
                    item_id,
                    object_id,
                ));
            }
            item_data::SLOT_AGATHION => {
                changed.extend(self.put_in_run(P::Agathion1, open.agathion, item_id, object_id));
            }
            other => {
                // Every remaining part goes in its own slot; Java logs
                // "Unknown body slot" for the pet parts and equips nothing.
                if let Some(slot) = Self::body_part_slot(other) {
                    changed.extend(self.put(slot, object_id));
                }
            }
        }

        changed.sort_unstable();
        changed.dedup();
        changed
    }

    /// Port of `Inventory.unEquipItemInBodySlot`: clear the slot
    /// [`Self::body_part_index`] names (`hairall` clears Hair first, which is
    /// that same slot). Returns the changed `object_id`s.
    pub fn unequip_body_part(&mut self, body_part: i64) -> Vec<i32> {
        if body_part == item_data::SLOT_HAIRALL {
            self.clear(PaperdollSlot::Hair);
        }
        match Self::body_part_index(body_part) {
            Some(slot) => self.clear(slot),
            None => Vec::new(),
        }
    }

    /// The `UseItem` click-to-unequip path (Java: `Player.useEquippableItem`
    /// resolves `Inventory.getSlotFromItem(item)` — the single-bit slot the
    /// item is *actually* occupying, read off `item.getLocationSlot()` — and
    /// only then calls `unEquipItemInBodySlotAndRecord`). Passing the item's
    /// raw template body part straight to [`Self::unequip_body_part`] instead
    /// is wrong for rings/earrings: their template body part is the combined
    /// `SLOT_LR_EAR`/`SLOT_LR_FINGER` bitmask, which matches none of that
    /// function's single-bit arms and silently no-ops. Since we already know
    /// which exact `PaperdollSlot` the object id occupies, clear it directly
    /// instead of re-deriving an ambiguous body-part value from it.
    pub fn unequip_item(&mut self, object_id: i32) -> Vec<i32> {
        match self.paperdoll_slot_of(object_id) {
            Some(idx) => self.take_slot(idx),
            None => Vec::new(),
        }
    }

    /// `setPaperdollItem(slot, null)`: empty the slot, noting the unequip,
    /// then whatever run the piece held open ([`dependent_run`]). Returns
    /// every object id that came off, the slot's own first.
    fn take_slot(&mut self, slot: usize) -> Vec<i32> {
        let Some(oid) = self.paperdoll[slot].take() else {
            return Vec::new();
        };
        self.note_unequipped(slot, oid);
        let mut out = vec![oid];
        out.extend(self.empty_dependent_run(slot));
        out
    }

    /// Java's `BraceletListener`, `AgathionBraceletListener` and
    /// `BroochListener`: the right bracelet, the left bracelet or the brooch
    /// coming off `slot` takes every talisman, agathion or brooch jewel with
    /// it (`unEquipItemInSlot` on each slot of the run).
    pub(super) fn empty_dependent_run(&mut self, slot: usize) -> Vec<i32> {
        let mut out = Vec::new();
        if let Some(run) = dependent_run(slot) {
            for s in run {
                out.extend(self.take_slot(s));
            }
        }
        out
    }

    fn set(&mut self, slot: PaperdollSlot, object_id: i32) -> i32 {
        self.paperdoll[slot as usize] = Some(object_id);
        // `item.setItemLocation(getEquipLocation(), slot)`.
        if let Some(item) = self.items.iter_mut().find(|i| i.object_id == object_id) {
            item.loc_data = slot as i32;
        }
        if let Some(item) = self.find(object_id).copied() {
            self.paperdoll_events.push(PaperdollEvent {
                slot: slot as usize,
                item,
                equipped: true,
            });
        }
        object_id
    }

    /// `setPaperdollItem(slot, item)`: the item goes in, and whatever sat
    /// there comes out. Both are changes.
    fn put(&mut self, slot: PaperdollSlot, object_id: i32) -> Vec<i32> {
        let mut changed = self.clear(slot);
        changed.push(self.set(slot, object_id));
        changed
    }

    /// The ear and finger pairs: the left slot if free, else the right one,
    /// else the left one again.
    fn put_pair(&mut self, left: PaperdollSlot, right: PaperdollSlot, object_id: i32) -> Vec<i32> {
        let target = if self.paperdoll[left as usize].is_none() {
            left
        } else if self.paperdoll[right as usize].is_none() {
            right
        } else {
            left
        };
        self.put(target, object_id)
    }

    /// `equipTalisman` / `equipBroochJewel` / `equipAgathion`: within the
    /// first `open` slots of the run, replace a copy of the same item if one
    /// is worn, else take the first free slot. A full run equips nothing.
    fn put_in_run(
        &mut self,
        first: PaperdollSlot,
        open: usize,
        item_id: i32,
        object_id: i32,
    ) -> Vec<i32> {
        let run = first as usize..first as usize + open;
        let same = run.clone().find(|&i| {
            self.paperdoll[i]
                .and_then(|oid| self.find(oid))
                .is_some_and(|w| w.item_id == item_id)
        });
        let free = || run.clone().find(|&i| self.paperdoll[i].is_none());
        match same.or_else(free).and_then(PaperdollSlot::from_index) {
            Some(slot) => self.put(slot, object_id),
            None => Vec::new(),
        }
    }

    fn clear(&mut self, slot: PaperdollSlot) -> Vec<i32> {
        self.take_slot(slot as usize)
    }

    #[must_use]
    pub fn paperdoll_item(&self, slot: PaperdollSlot) -> Option<&ItemInstance> {
        self.paperdoll[slot as usize].and_then(|oid| self.find(oid))
    }

    /// The paperdoll index (`items.loc_data`) an `object_id` is equipped in,
    /// if any. Used to persist character-creation results and runtime
    /// equip/unequip changes.
    #[must_use]
    pub fn paperdoll_slot_of(&self, object_id: i32) -> Option<usize> {
        self.paperdoll.iter().position(|s| *s == Some(object_id))
    }

    /// Every object id currently sitting in a paperdoll slot. Snapshot this
    /// *before* a destroy to learn which instances the removal unequipped —
    /// see [`Self::remove_item`] for why that has to be driven by hand here
    /// when Java gets it for free inside `Inventory.removeItem`.
    #[must_use]
    pub fn equipped_object_ids(&self) -> Vec<i32> {
        self.paperdoll.iter().flatten().copied().collect()
    }

    /// `getPaperdollObjectId` — 0 when the slot is empty.
    #[must_use]
    pub fn paperdoll_object_id(&self, slot: PaperdollSlot) -> i32 {
        self.paperdoll_item(slot).map_or(0, |i| i.object_id)
    }

    /// `getPaperdollItemId` — 0 when the slot is empty.
    #[must_use]
    pub fn paperdoll_item_id(&self, slot: PaperdollSlot) -> i32 {
        self.paperdoll_item(slot).map_or(0, |i| i.item_id)
    }

    /// The stored visual id of the item in `slot`, 0 when empty — what the
    /// character-select screen reads (Java `restoreVisibleInventory` takes
    /// the `visualId` variable as stored, without the race check).
    #[must_use]
    pub fn paperdoll_visual_id(&self, slot: PaperdollSlot) -> i32 {
        self.paperdoll_appearance(slot).visual_id
    }

    /// The appearance of the item in `slot` (default when empty), for
    /// `getPaperdollItemVisualId` through
    /// [`crate::appearance_data::AppearanceData::visual_id`].
    pub fn paperdoll_appearance(&self, slot: PaperdollSlot) -> ItemAppearance {
        self.paperdoll_item(slot)
            .map_or_else(ItemAppearance::default, |i| i.appearance)
    }

    /// `getPaperdollAugmentation` — the option ids of the item equipped in
    /// `slot`, or `None` when the slot is empty / unaugmented.
    #[must_use]
    pub fn paperdoll_augmentation(&self, slot: PaperdollSlot) -> Option<(i32, i32)> {
        let item = self.paperdoll_item(slot)?;
        item.is_augmented()
            .then_some((item.augment_option1, item.augment_option2))
    }

    /// Note a slot that has just been emptied of `object_id`.
    fn note_unequipped(&mut self, slot: usize, object_id: i32) {
        // `old.setItemLocation(getBaseLocation())`: back in the bag, grid
        // slot 0.
        if let Some(item) = self.items.iter_mut().find(|i| i.object_id == object_id) {
            item.loc_data = 0;
        }
        if let Some(item) = self.find(object_id).copied() {
            self.paperdoll_events.push(PaperdollEvent {
                slot,
                item,
                equipped: false,
            });
        }
    }

    #[must_use]
    pub fn paperdoll_enchant_level(&self, slot: PaperdollSlot) -> i32 {
        self.paperdoll_item(slot).map_or(0, |i| i.enchant_level)
    }
}
