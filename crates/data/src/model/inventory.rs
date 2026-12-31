use crate::item_data::{self, ItemData};
use crate::model::attributes::ItemAttributes;
use crate::model::char_data::ItemRow;
use commons::number::ToNumber;

mod contents;
mod paperdoll;

/// The values are storage indices (`items.loc_data`), not the client's wire
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum PaperdollSlot {
    Under = 0,
    Head = 1,
    Hair = 2,
    Hair2 = 3,
    Neck = 4,
    RHand = 5,
    Chest = 6,
    LHand = 7,
    REar = 8,
    LEar = 9,
    Gloves = 10,
    Legs = 11,
    Feet = 12,
    RFinger = 13,
    LFinger = 14,
    LBracelet = 15,
    RBracelet = 16,
    Agathion1 = 17,
    Agathion2 = 18,
    Agathion3 = 19,
    Agathion4 = 20,
    Agathion5 = 21,
    Deco1 = 22,
    Deco2 = 23,
    Deco3 = 24,
    Deco4 = 25,
    Deco5 = 26,
    Deco6 = 27,
    Cloak = 28,
    Belt = 29,
    Brooch = 30,
    BroochJewel1 = 31,
    BroochJewel2 = 32,
    BroochJewel3 = 33,
    BroochJewel4 = 34,
    BroochJewel5 = 35,
    BroochJewel6 = 36,
}

impl PaperdollSlot {
    pub const ALL: [PaperdollSlot; PAPERDOLL_TOTAL_SLOTS] = {
        use PaperdollSlot::{
            Agathion1, Agathion2, Agathion3, Agathion4, Agathion5, Belt, Brooch, BroochJewel1,
            BroochJewel2, BroochJewel3, BroochJewel4, BroochJewel5, BroochJewel6, Chest, Cloak,
            Deco1, Deco2, Deco3, Deco4, Deco5, Deco6, Feet, Gloves, Hair, Hair2, Head, LBracelet,
            LEar, LFinger, LHand, Legs, Neck, RBracelet, REar, RFinger, RHand, Under,
        };
        [
            Under,
            Head,
            Hair,
            Hair2,
            Neck,
            RHand,
            Chest,
            LHand,
            REar,
            LEar,
            Gloves,
            Legs,
            Feet,
            RFinger,
            LFinger,
            LBracelet,
            RBracelet,
            Agathion1,
            Agathion2,
            Agathion3,
            Agathion4,
            Agathion5,
            Deco1,
            Deco2,
            Deco3,
            Deco4,
            Deco5,
            Deco6,
            Cloak,
            Belt,
            Brooch,
            BroochJewel1,
            BroochJewel2,
            BroochJewel3,
            BroochJewel4,
            BroochJewel5,
            BroochJewel6,
        ]
    };

    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

/// The slots a piece in `slot` opens, emptied when it comes off: talismans
/// (right bracelet), agathions (left bracelet), jewels (brooch).
fn dependent_run(slot: usize) -> Option<std::ops::RangeInclusive<usize>> {
    use PaperdollSlot as P;
    match PaperdollSlot::from_index(slot)? {
        P::RBracelet => Some(P::Deco1 as usize..=P::Deco6 as usize),
        P::LBracelet => Some(P::Agathion1 as usize..=P::Agathion5 as usize),
        P::Brooch => Some(P::BroochJewel1 as usize..=P::BroochJewel6 as usize),
        _ => None,
    }
}

/// The one item that can be equipped over formal wear.
const WEDDING_BOUQUET_ITEM_ID: i32 = 21163;

pub const PAPERDOLL_TOTAL_SLOTS: usize = 37;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSlots {
    pub talisman: usize,
    pub brooch_jewel: usize,
    pub agathion: usize,
}

impl OpenSlots {
    /// The maximum of each, used until the player has entered the world, so
    /// that creation and restore can place anything.
    pub const BEFORE_ENTER_WORLD: Self = Self {
        talisman: 6,
        brooch_jewel: 6,
        agathion: 5,
    };
    #[must_use]
    pub fn of_player(
        entered_world: bool,
        mods: &crate::model::components::stats::StatModifiers,
    ) -> Self {
        use crate::model::stats::Stat;
        if !entered_world {
            return Self::BEFORE_ENTER_WORLD;
        }
        let count = |v: f64| usize::try_from(v.to_i32()).unwrap_or(0);
        let stat = |s| count(crate::model::stat_finalize::finalize(mods, s, 0.0));
        Self {
            // Read from the additive map alone: no multiplier or `//setparam`
            // applies.
            talisman: count(mods.add.get(&Stat::TalismanSlots).copied().unwrap_or(0.0)),
            brooch_jewel: stat(Stat::BroochJewels),
            agathion: stat(Stat::AgathionSlots),
        }
    }

    pub const NONE: Self = Self {
        talisman: 0,
        brooch_jewel: 0,
        agathion: 0,
    };
}

#[derive(Debug, Clone, Copy)]
pub struct PaperdollEvent {
    pub slot: usize,
    pub item: ItemInstance,
    pub equipped: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemAppearance {
    pub visual_id: i32,
    pub stone_id: i32,
    pub life_time: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemInstance {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
    pub custom_type1: i32,
    pub custom_type2: i32,
    pub mana_left: i32,
    /// Epoch milliseconds; `-1` for an item that does not expire.
    pub time: i64,
    /// All `0` when unaugmented.
    pub augment_mineral: i32,
    pub augment_option1: i32,
    pub augment_option2: i32,
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    pub appearance: ItemAppearance,
    pub attributes: crate::model::attributes::ItemAttributes,
    /// For a bag item the grid slot the client saved, 0 after it enters the bag
    /// or comes off; the paperdoll index while worn.
    pub loc_data: i32,
}

/// The template's time is in minutes; -1 = never expires.
fn fresh_expiry(catalog: &ItemData, item_id: i32) -> i64 {
    catalog.get(item_id).filter(|t| t.time > 0).map_or(-1, |t| {
        commons::util::now_millis() + i64::from(t.time) * 60_000
    })
}

impl ItemInstance {
    #[must_use]
    pub fn from_row(r: &ItemRow) -> Self {
        Self {
            object_id: r.object_id,
            item_id: r.item_id,
            count: r.count,
            enchant_level: r.enchant_level,
            custom_type1: r.custom_type1,
            custom_type2: r.custom_type2,
            mana_left: r.mana_left,
            time: r.time,
            augment_mineral: r.augment_mineral,
            augment_option1: r.augment_option1,
            augment_option2: r.augment_option2,
            ensoul_options: r.ensoul_options,
            ensoul_special_option: r.ensoul_special_option,
            appearance: r.appearance,
            attributes: r.attributes,
            loc_data: r.loc_data,
        }
    }

    #[must_use]
    pub fn to_row(&self, loc: String, loc_data: i32) -> ItemRow {
        ItemRow {
            object_id: self.object_id,
            item_id: self.item_id,
            count: self.count,
            enchant_level: self.enchant_level,
            loc,
            loc_data,
            custom_type1: self.custom_type1,
            custom_type2: self.custom_type2,
            mana_left: self.mana_left,
            time: self.time,
            augment_mineral: self.augment_mineral,
            augment_option1: self.augment_option1,
            augment_option2: self.augment_option2,
            ensoul_options: self.ensoul_options,
            ensoul_special_option: self.ensoul_special_option,
            appearance: self.appearance,
            attributes: self.attributes,
        }
    }

    #[must_use]
    pub fn new(object_id: i32, item_id: i32, count: i64) -> Self {
        Self {
            object_id,
            item_id,
            count,
            enchant_level: 0,
            custom_type1: 0,
            custom_type2: 0,
            mana_left: -1,
            time: -1,
            augment_mineral: 0,
            augment_option1: 0,
            augment_option2: 0,
            ensoul_options: [0; 2],
            ensoul_special_option: 0,
            appearance: ItemAppearance::default(),
            attributes: ItemAttributes::default(),
            loc_data: 0,
        }
    }

    #[must_use]
    pub fn detached(object_id: i32, item_id: i32, count: i64, enchant: i32) -> Self {
        Self {
            enchant_level: enchant,
            ..Self::new(object_id, item_id, count)
        }
    }

    #[must_use]
    pub fn is_time_limited(&self) -> bool {
        self.time > 0
    }

    /// Seconds left on a time-limited item, `-9999` for any other.
    #[must_use]
    pub fn packet_time(&self, now_ms: i64) -> i32 {
        if self.is_time_limited() {
            ((self.time - now_ms) / 1000).to_i32()
        } else {
            -9999
        }
    }

    #[must_use]
    pub fn is_augmented(&self) -> bool {
        self.augment_option1 != 0 || self.augment_option2 != 0
    }
}

/// Every variant holds a snapshot taken after the change.
#[derive(Debug, Clone, Copy)]
pub enum ItemChange {
    Added(ItemInstance),
    Modified(ItemInstance),
    Removed(ItemInstance),
}

impl ItemChange {
    #[must_use]
    pub fn instance(&self) -> &ItemInstance {
        match self {
            ItemChange::Added(i) | ItemChange::Modified(i) | ItemChange::Removed(i) => i,
        }
    }
}

/// Never persisted: it is lost at logout.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Refund {
    items: Vec<ItemInstance>,
}

impl Refund {
    const CAPACITY: usize = 12;

    #[must_use]
    pub fn items(&self) -> &[ItemInstance] {
        &self.items
    }

    pub fn push(&mut self, item: ItemInstance) {
        self.items.push(item);
        if self.items.len() > Self::CAPACITY {
            self.items.remove(0);
        }
    }

    pub fn take(&mut self, index: usize) -> Option<ItemInstance> {
        (index < self.items.len()).then(|| self.items.remove(index))
    }
}

#[derive(Debug, Clone, bevy_ecs::component::Component)]
pub struct Inventory {
    items: Vec<ItemInstance>,
    paperdoll: [Option<i32>; PAPERDOLL_TOTAL_SLOTS],
    /// Removals noted for the audit log, as this type has no `World`;
    /// `drain_item_audit` turns them into records.
    pending_audit: Vec<(i32, i64)>,
    /// Paperdoll changes for `items::item_skills` to act on: every path that
    /// finishes an equip change must take them. Loading fills the paperdoll
    /// without events.
    paperdoll_events: Vec<PaperdollEvent>,
    /// `false` until the weight sweep stores the load; every method that
    /// changes a count must clear it.
    load_settled: bool,
    cached_load: i64,
    /// Set along with every change to the bag; the rune skill sweep reads it.
    bag_changed: bool,
    /// Items that left the bag whole;
    /// `items::item_lock::drop_requests_of_removed` must drop the requests
    /// using them.
    removed_objects: Vec<(i32, i32)>,
    /// Item ids a transformation allows or forbids. Not stored.
    block: Option<(InventoryBlockType, Vec<i32>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryBlockType {
    Blacklist,
    Whitelist,
}

impl InventoryBlockType {
    #[must_use]
    pub fn client_id(self) -> u8 {
        self as u8
    }
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            paperdoll: [None; PAPERDOLL_TOTAL_SLOTS],
            pending_audit: Vec::new(),
            paperdoll_events: Vec::new(),
            load_settled: false,
            cached_load: 0,
            bag_changed: true,
            removed_objects: Vec::new(),
            block: None,
        }
    }
}

#[must_use]
pub fn total_load(inventory: &Inventory, data: &crate::GameData) -> i64 {
    inventory
        .items()
        .iter()
        .map(|item| {
            data.item_data
                .get(item.item_id)
                .map_or(0, |t| i64::from(t.weight).saturating_mul(item.count))
        })
        .fold(0, i64::saturating_add)
}

impl Inventory {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn cached_load(&self) -> Option<i64> {
        self.load_settled.then_some(self.cached_load)
    }

    pub fn settle_load(&mut self, load: i64) {
        self.cached_load = load;
        self.load_settled = true;
    }

    #[must_use]
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        let mut inv = Self::new();
        for r in rows {
            inv.items.push(ItemInstance::from_row(r));
            if r.loc == "PAPERDOLL"
                && let Some(slot) = usize::try_from(r.loc_data)
                    .ok()
                    .and_then(|i| inv.paperdoll.get_mut(i))
            {
                *slot = Some(r.object_id);
            }
        }
        inv
    }

    #[must_use]
    pub fn items(&self) -> &[ItemInstance] {
        &self.items
    }

    pub fn set_block(&mut self, items: Vec<i32>, mode: InventoryBlockType) {
        self.block = Some((mode, items));
    }

    pub fn unblock(&mut self) {
        self.block = None;
    }

    #[must_use]
    pub fn block(&self) -> Option<(InventoryBlockType, &[i32])> {
        self.block
            .as_ref()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(mode, ids)| (*mode, ids.as_slice()))
    }

    #[must_use]
    pub fn can_manipulate_with_item_id(&self, item_id: i32) -> bool {
        match &self.block {
            None => true,
            Some((InventoryBlockType::Whitelist, ids)) => ids.contains(&item_id),
            Some((InventoryBlockType::Blacklist, ids)) => !ids.contains(&item_id),
        }
    }

    pub fn unequipped_with_templates<'a>(
        &'a self,
        data: &'a ItemData,
    ) -> impl Iterator<Item = (&'a ItemInstance, &'a item_data::template::ItemTemplate)> {
        self.items
            .iter()
            .filter(|it| self.paperdoll_slot_of(it.object_id).is_none())
            .filter_map(|it| data.get(it.item_id).map(|t| (it, t)))
    }

    #[must_use]
    pub fn first_of_item(&self, item_id: i32) -> Option<&ItemInstance> {
        self.items.iter().find(|i| i.item_id == item_id)
    }

    #[must_use]
    pub fn by_object_id(&self, object_id: i32) -> Option<&ItemInstance> {
        self.items.iter().find(|i| i.object_id == object_id)
    }

    /// A worn item that spans two slots is stored once, at its lowest slot.
    #[must_use]
    pub fn to_rows(&self) -> Vec<ItemRow> {
        self.items
            .iter()
            .map(|i| {
                let (loc, loc_data) =
                    match self.paperdoll.iter().position(|p| *p == Some(i.object_id)) {
                        Some(slot) => ("PAPERDOLL".to_string(), slot.to_i32()),
                        None => ("INVENTORY".to_string(), i.loc_data),
                    };
                i.to_row(loc, loc_data)
            })
            .collect()
    }

    fn to_rows_at(&self, loc: &str) -> Vec<ItemRow> {
        let mut rows = self.to_rows();
        for r in &mut rows {
            r.loc = loc.to_string();
            r.loc_data = 0;
        }
        rows
    }

    #[must_use]
    pub fn equipped_items(&self) -> Vec<&ItemInstance> {
        let mut seen: Vec<i32> = Vec::new();
        let mut out = Vec::new();
        for oid in self.paperdoll.iter().flatten() {
            if seen.contains(oid) {
                continue;
            }
            seen.push(*oid);
            if let Some(item) = self.find(*oid) {
                out.push(item);
            }
        }
        out
    }

    fn find(&self, object_id: i32) -> Option<&ItemInstance> {
        self.items.iter().find(|i| i.object_id == object_id)
    }

    #[must_use]
    pub fn item_by_object_id(&self, object_id: i32) -> Option<(i32, i64)> {
        self.find(object_id).map(|i| (i.item_id, i.count))
    }

    pub fn set_item_enchant_level(&mut self, item_id: i32, level: i32) -> bool {
        match self.items.iter_mut().find(|i| i.item_id == item_id) {
            Some(item) => {
                item.enchant_level = level;
                true
            }
            None => false,
        }
    }

    /// Only sets `loc_data`; the list order stays. The caller filters out worn
    /// items.
    pub fn apply_inventory_order(&mut self, order: &[(i32, i32)]) {
        for &(object_id, slot) in order {
            if let Some(item) = self.items.iter_mut().find(|i| i.object_id == object_id) {
                item.loc_data = slot;
            }
        }
    }
    #[must_use]
    pub fn adena(&self) -> i64 {
        self.items
            .iter()
            .filter(|i| i.item_id == item_data::ADENA_ID)
            .map(|i| i.count)
            .sum()
    }

    #[must_use]
    pub fn non_quest_size(&self, catalog: &ItemData) -> usize {
        self.items.len() - self.quest_size(catalog)
    }

    #[must_use]
    pub fn quest_size(&self, catalog: &ItemData) -> usize {
        self.items
            .iter()
            .filter(|i| catalog.get(i.item_id).is_some_and(|t| t.is_quest_item))
            .count()
    }

    #[must_use]
    pub fn is_under_80_percent(&self, catalog: &ItemData, normal_limit: i32) -> bool {
        self.non_quest_size(catalog).to_f64() <= (f64::from(normal_limit) * 0.8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::kinds::ItemKind;
    use crate::item_data::template::ItemTemplate;

    fn item(item_id: i32, kind: ItemKind, body_part: i64) -> ItemTemplate {
        ItemTemplate {
            item_id,
            kind,
            body_part,
            ..ItemTemplate::for_test()
        }
    }

    fn armor(id: i32, body_part: i64) -> ItemTemplate {
        item(id, ItemKind::Armor, body_part)
    }

    fn weapon(id: i32, body_part: i64) -> ItemTemplate {
        item(id, ItemKind::Weapon, body_part)
    }

    #[test]
    fn the_pending_audit_note_is_what_actually_left() {
        let catalog = ItemData::from_templates(vec![armor(1, item_data::SLOT_CHEST)]);
        for (why, held, asked, noted) in [
            ("more than is held", 1, 50, vec![(1, 1)]),
            ("the remove-all sentinel", 2, -1, vec![(1, 2)]),
            ("nothing to remove", 0, 5, vec![]),
        ] {
            let mut inv = Inventory::new();
            for oid in 1..=held {
                inv.add_item(&catalog, oid, 1, 1);
            }
            assert!(!inv.has_pending_audit(), "{why}: adding notes no loss");

            inv.remove_item(1, asked);
            assert_eq!(inv.has_pending_audit(), !noted.is_empty(), "{why}");
            assert_eq!(inv.take_pending_audit(), noted, "{why}");
            assert!(
                !inv.has_pending_audit(),
                "{why}: taken once, so the next tick cannot record it again"
            );
        }
    }

    #[test]
    fn full_armor_and_legs_displace_each_other() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_CHEST),
            armor(2, item_data::SLOT_LEGS),
            armor(3, item_data::SLOT_FULL_ARMOR),
        ]);
        let mut inv = Inventory::new();
        for oid in 1..=3 {
            inv.add_item(&catalog, oid, oid, 1);
        }
        for (why, equip, chest, legs) in [
            ("a plain chest alone", 1, 1, 0),
            ("legs keep the plain chest", 2, 1, 2),
            ("full armor clears both", 3, 3, 0),
            ("legs displace full armor", 2, 0, 2),
            ("a plain chest keeps the legs", 1, 1, 2),
        ] {
            inv.equip_item(&catalog, equip, OpenSlots::BEFORE_ENTER_WORLD);
            assert_eq!(
                (
                    inv.paperdoll_object_id(PaperdollSlot::Chest),
                    inv.paperdoll_object_id(PaperdollSlot::Legs)
                ),
                (chest, legs),
                "{why}"
            );
        }
    }

    fn wearing_1_then_2(catalog: &ItemData) -> Inventory {
        let mut inv = Inventory::new();
        for id in [1, 2] {
            inv.add_item(catalog, id, id, 1);
        }
        for id in [1, 2] {
            inv.equip_item(catalog, id, OpenSlots::BEFORE_ENTER_WORLD);
        }
        inv
    }

    #[test]
    fn two_handed_weapon_clears_both_hands_and_is_displaced_by_offhand() {
        let catalog = ItemData::from_templates(vec![
            weapon(1, item_data::SLOT_R_HAND),
            armor(2, item_data::SLOT_L_HAND),
            weapon(3, item_data::SLOT_LR_HAND),
        ]);
        let mut inv = wearing_1_then_2(&catalog);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::RHand), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 2);

        inv.add_item(&catalog, 3, 3, 1);
        inv.equip_item(&catalog, 3, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::RHand), 3);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 0);

        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 2);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::RHand),
            0,
            "off-hand item displaces the two-handed weapon"
        );
    }

    #[test]
    fn earrings_fill_left_then_right_then_left_again() {
        let ear = item_data::SLOT_LR_EAR;
        let catalog = ItemData::from_templates(vec![armor(1, ear), armor(2, ear), armor(3, ear)]);
        let mut inv = Inventory::new();
        for oid in 1..=3 {
            inv.add_item(&catalog, oid, oid, 1);
        }
        for (why, equip, changed, left, right) in [
            ("the first goes left", 1, vec![1], 1, 0),
            ("the second fills the free right", 2, vec![2], 1, 2),
            ("the third replaces the left", 3, vec![1, 3], 3, 2),
        ] {
            assert_eq!(
                inv.equip_item(&catalog, equip, OpenSlots::BEFORE_ENTER_WORLD),
                changed,
                "{why}"
            );
            assert_eq!(
                (
                    inv.paperdoll_object_id(PaperdollSlot::LEar),
                    inv.paperdoll_object_id(PaperdollSlot::REar)
                ),
                (left, right),
                "{why}"
            );
        }
    }

    #[test]
    fn multi_slot_parts_fill_only_their_open_slots() {
        let catalog = ItemData::from_templates(vec![
            armor(10, item_data::SLOT_AGATHION),
            armor(11, item_data::SLOT_AGATHION),
            armor(12, item_data::SLOT_AGATHION),
            armor(20, item_data::SLOT_DECO),
        ]);
        let mut inv = Inventory::new();
        for (oid, id) in [(1, 10), (2, 11), (3, 12), (4, 10), (5, 20)] {
            inv.add_item(&catalog, oid, id, 1);
        }
        let two = OpenSlots {
            talisman: 0,
            brooch_jewel: 0,
            agathion: 2,
        };
        inv.equip_item(&catalog, 1, two);
        inv.equip_item(&catalog, 2, two);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion1), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion2), 2);
        assert!(
            inv.equip_item(&catalog, 3, two).is_empty(),
            "the run is full"
        );
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion3), 0);
        assert_eq!(inv.equip_item(&catalog, 4, two), [1, 4]);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion1), 4);
        assert!(
            inv.equip_item(&catalog, 5, two).is_empty(),
            "no talisman slot is open"
        );
    }

    #[test]
    fn a_hair_accessory_keeps_the_other_hair_slot() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_HAIR2),
            armor(2, item_data::SLOT_HAIR),
            armor(3, item_data::SLOT_HAIRALL),
            armor(4, item_data::SLOT_HAIR2),
        ]);
        let mut inv = Inventory::new();
        for oid in 1..=4 {
            inv.add_item(&catalog, oid, oid, 1);
        }
        let open = OpenSlots::BEFORE_ENTER_WORLD;
        inv.equip_item(&catalog, 1, open);
        inv.equip_item(&catalog, 2, open);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair2), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair), 2);
        inv.equip_item(&catalog, 3, open);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair), 3);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair2), 0);
        inv.equip_item(&catalog, 4, open);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair), 0);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Hair2), 4);
    }

    #[test]
    fn formal_wear_refuses_everything_but_the_chest_and_the_bouquet() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_ALLDRESS),
            armor(2, item_data::SLOT_GLOVES),
            weapon(WEDDING_BOUQUET_ITEM_ID, item_data::SLOT_R_HAND),
            armor(3, item_data::SLOT_NECK),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.add_item(&catalog, 3, WEDDING_BOUQUET_ITEM_ID, 1);
        inv.add_item(&catalog, 4, 3, 1);
        let open = OpenSlots::BEFORE_ENTER_WORLD;
        inv.equip_item(&catalog, 1, open);
        commons::assert_empty!(inv.equip_item(&catalog, 2, open));
        assert_eq!(inv.equip_item(&catalog, 3, open), [3]);
        assert_eq!(
            inv.equip_item(&catalog, 4, open),
            [4],
            "jewellery is not covered"
        );
    }

    #[test]
    fn a_run_slot_unequips_the_first_of_its_run() {
        assert_eq!(
            Inventory::body_part_of_slot(PaperdollSlot::Deco3),
            item_data::SLOT_DECO
        );
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_DECO),
            armor(2, item_data::SLOT_DECO),
        ]);
        let mut inv = wearing_1_then_2(&catalog);
        let part = Inventory::body_part_of_slot(PaperdollSlot::Deco2);
        assert_eq!(inv.unequip_body_part(part), [1]);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Deco2), 2);
    }

    #[test]
    fn slot_counts_are_the_maximum_until_the_world_is_entered() {
        use crate::model::components::stats::StatModifiers;
        use crate::model::stats::Stat;

        let mut mods = StatModifiers::default();
        assert_eq!(
            OpenSlots::of_player(false, &mods),
            OpenSlots::BEFORE_ENTER_WORLD
        );
        assert_eq!(OpenSlots::of_player(true, &mods), OpenSlots::NONE);
        mods.add.insert(Stat::TalismanSlots, 2.0);
        mods.add.insert(Stat::AgathionSlots, 3.0);
        mods.mul.insert(Stat::TalismanSlots, 4.0);
        assert_eq!(
            OpenSlots::of_player(true, &mods),
            OpenSlots {
                talisman: 2,
                brooch_jewel: 0,
                agathion: 3
            },
            "the talisman counter ignores multipliers"
        );
    }

    #[test]
    fn quest_items_are_excluded_from_the_ordinary_capacity_count() {
        let catalog = ItemData::from_templates(vec![
            ItemTemplate {
                is_quest_item: true,
                ..item(1, ItemKind::Etc, item_data::SLOT_NONE)
            },
            item(2, ItemKind::Etc, item_data::SLOT_NONE),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 100, 1, 1);
        inv.add_item(&catalog, 101, 2, 1);

        assert_eq!(inv.quest_size(&catalog), 1);
        assert_eq!(inv.non_quest_size(&catalog), 1);
        assert!(inv.is_under_80_percent(&catalog, 2));
    }

    #[test]
    fn etc_items_are_never_equipped() {
        let catalog = ItemData::from_templates(vec![ItemTemplate {
            is_stackable: true,
            ..item(57, ItemKind::Etc, item_data::SLOT_NONE)
        }]);
        let mut inv = Inventory::new();
        let oid = inv.add_item(&catalog, 1, 57, 100);
        let changed = inv.equip_item(&catalog, oid, OpenSlots::BEFORE_ENTER_WORLD);
        commons::assert_empty!(changed);
        assert_eq!(inv.paperdoll_slot_of(oid), None);
    }

    #[test]
    fn removing_an_item_frees_its_paperdoll_slot() {
        let catalog = ItemData::from_templates(vec![weapon(1, item_data::SLOT_R_HAND)]);
        let mut inv = Inventory::new();
        let oid = inv.add_item(&catalog, 100, 1, 1);
        inv.equip_item(&catalog, oid, OpenSlots::BEFORE_ENTER_WORLD);
        assert!(inv.paperdoll_slot_of(oid).is_some(), "equipped first");

        inv.remove_item(1, 1);

        assert_eq!(
            inv.paperdoll_slot_of(oid),
            None,
            "the destroyed instance is off the paperdoll"
        );
        assert!(inv.first_of_item(1).is_none(), "and gone from the bag");
    }
}

#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Warehouse(pub Inventory);

impl Warehouse {
    #[must_use]
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        Self(Inventory::from_rows(rows))
    }

    #[must_use]
    pub fn to_rows(&self) -> Vec<ItemRow> {
        self.0.to_rows_at("WAREHOUSE")
    }

    #[must_use]
    pub fn to_rows_clan(&self) -> Vec<ItemRow> {
        self.0.to_rows_at("CLANWH")
    }

    #[must_use]
    pub fn size(&self) -> usize {
        self.0.items().len()
    }
}

/// Rows are keyed by the owner's object id, not the pet's, so all of a player's
/// pets share one inventory. That is intended.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct PetInventory(pub Inventory);

impl PetInventory {
    #[must_use]
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        let rows: Vec<_> = rows
            .iter()
            .cloned()
            .map(|mut r| {
                if r.loc == "PET_EQUIP" {
                    r.loc = "PAPERDOLL".to_string();
                }
                r
            })
            .collect();
        Self(Inventory::from_rows(&rows))
    }

    #[must_use]
    pub fn to_rows(&self) -> Vec<ItemRow> {
        let mut rows = self.0.to_rows();
        for r in &mut rows {
            if r.loc == "PAPERDOLL" {
                r.loc = "PET_EQUIP".to_string();
            } else {
                r.loc = "PET".to_string();
                r.loc_data = 0;
            }
        }
        rows
    }
}

/// The item id of each freight row of an offline recipient, for the capacity
/// check before a send.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct FreightPreview {
    pub recipient: i32,
    pub item_ids: Vec<i32>,
}

/// A send to an offline recipient, held until their [`FreightPreview`] arrives
/// and then run again.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct PendingFreightSend {
    pub recipient: i32,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Freight(pub Inventory);

impl Freight {
    #[must_use]
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        Self(Inventory::from_rows(rows))
    }

    #[must_use]
    pub fn to_rows(&self) -> Vec<ItemRow> {
        self.0.to_rows_at("FREIGHT")
    }

    #[must_use]
    pub fn size(&self) -> usize {
        self.0.items().len()
    }
}
