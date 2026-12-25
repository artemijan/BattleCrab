//! Port of `model/itemcontainer/Inventory` + `PlayerInventory`, scoped to G5:
//! DB-backed item instances, the paperdoll, and the equip/unequip slot
//! resolution ordinary gear exercises. Warehouse/trade/pickup/enchant/
//! augmentation arrive with later milestones.
//!
//! The types and the bag's lookups live here; `contents` adds and removes
//! items, `paperdoll` equips and unequips them.

use crate::item_data::{self, ItemData};
use crate::model::char_data::ItemRow;

mod contents;
mod paperdoll;

/// Port of the `Inventory.PAPERDOLL_*` constants — the 37 equipment-slot
/// indices of the paperdoll array. The numeric values are storage/DB indices
/// (`items.loc_data`), **not** the client wire order; packets order slots via
/// `InventorySlot` / `PAPERDOLL_ORDER`.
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
    /// Every slot, in index order.
    pub const ALL: [PaperdollSlot; PAPERDOLL_TOTAL_SLOTS] = {
        use PaperdollSlot::*;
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

    /// The slot at a paperdoll index (`items.loc_data`), if it is one.
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

/// The run of slots a piece in `slot` holds open, emptied when it comes off:
/// the talismans behind the right bracelet, the agathions behind the left one
/// and the jewels behind the brooch. Java keys its three listeners on the
/// item's body part, which is the slot's own for these three.
fn dependent_run(slot: usize) -> Option<std::ops::RangeInclusive<usize>> {
    use PaperdollSlot as P;
    match PaperdollSlot::from_index(slot)? {
        P::RBracelet => Some(P::Deco1 as usize..=P::Deco6 as usize),
        P::LBracelet => Some(P::Agathion1 as usize..=P::Agathion5 as usize),
        P::Brooch => Some(P::BroochJewel1 as usize..=P::BroochJewel6 as usize),
        _ => None,
    }
}

/// Wedding Bouquet — the one item `Inventory.equipItem` lets past formal wear.
const WEDDING_BOUQUET_ITEM_ID: i32 = 21163;

/// `Inventory.PAPERDOLL_TOTALSLOTS`.
pub const PAPERDOLL_TOTAL_SLOTS: usize = 37;

/// How many talisman, brooch-jewel and agathion slots are open — Java's
/// `PlayerStat.getTalismanSlots` / `getBroochJewelSlots` / `getAgathionSlots`,
/// which `Inventory.equipItem` reads to place those three multi-slot body
/// parts. Resolved by the caller, because the answer depends on the owner
/// rather than on the bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSlots {
    pub talisman: usize,
    pub brooch_jewel: usize,
    pub agathion: usize,
}

impl OpenSlots {
    /// Before `hasEnteredWorld`, `PlayerStat` reports the maximum of each
    /// (6/6/5), so character creation and restore can place anything.
    pub const BEFORE_ENTER_WORLD: Self = Self {
        talisman: 6,
        brooch_jewel: 6,
        agathion: 5,
    };
    /// `PlayerStat`'s three getters for a player: the maximum until
    /// `EnterWorld` has finished, then `(int) getValue(stat, 0)` of each.
    pub fn of_player(
        entered_world: bool,
        mods: &crate::model::components::stats::StatModifiers,
    ) -> Self {
        use crate::model::stats::Stat;
        if !entered_world {
            return Self::BEFORE_ENTER_WORLD;
        }
        let count = |v: f64| usize::try_from(v as i32).unwrap_or(0);
        let stat = |s| count(crate::model::stat_finalize::finalize(mods, s, 0.0));
        Self {
            // A counter rather than a stat in Java: no multiplier or
            // `//setparam` override reaches it.
            talisman: count(mods.add.get(&Stat::TalismanSlots).copied().unwrap_or(0.0)),
            brooch_jewel: stat(Stat::BroochJewels),
            agathion: stat(Stat::AgathionSlots),
        }
    }

    /// A pet's bag: Java would call `asPlayer()` on a pet and fail, but a pet
    /// never reaches these body parts — none of its gear has them.
    pub const NONE: Self = Self {
        talisman: 0,
        brooch_jewel: 0,
        agathion: 0,
    };
}

/// A stored item, as it lives in `Inventory.items` (Java: `Item`). Elemental
/// attributes and enchant-effect ids are later milestones — every item reports
/// "none" for those until then.
/// One `setPaperdollItem` call that moved something: `item` went into
/// (`equipped`) or came out of paperdoll index `slot`. See
/// [`Inventory::take_paperdoll_events`].
#[derive(Debug, Clone, Copy)]
pub struct PaperdollEvent {
    pub slot: usize,
    pub item: ItemInstance,
    pub equipped: bool,
}

/// An item's appearance — Java's three `ItemVariables`: `visualId` (the item
/// id it is drawn as, 0 for its own look), `visualAppearanceStoneId` (the
/// FIXED stone that set it) and `visualAppearanceLifetime` (epoch ms the
/// modification ends, 0 for permanent). See
/// `game_loop::items::appearance`.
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
    /// Java `Item._time`: when a time-limited item expires, in epoch
    /// milliseconds; `-1` for an item that does not.
    pub time: i64,
    /// Augmentation (Java `VariationInstance` on the item): the life stone
    /// ("mineral") id and the two rolled option ids. All `0` when unaugmented.
    /// Stat effects of the options aren't applied yet (a later milestone); the
    /// ids drive `isAugmented`, the display, and cancellation.
    pub augment_mineral: i32,
    pub augment_option1: i32,
    pub augment_option2: i32,
    /// Soul crystal options (Java `Item._ensoulOptions[2]` and
    /// `_ensoulSpecialOptions[1]`), by slot: the option id, `0` when the slot
    /// is empty. The skills they grant apply while the item is worn — see
    /// `game_loop::items::ensoul`.
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    /// The appearance-stone modification, if any.
    pub appearance: ItemAppearance,
    /// Elemental attributes added by stones and crystals (`item_elementals`).
    pub attributes: crate::model::attributes::ItemAttributes,
    /// Java `Item._locData` (`items.loc_data`): for a bag item the grid slot
    /// the client saved with `RequestSaveInventoryOrder`, written as the
    /// item row's T1 byte; the paperdoll index while worn. `0` for an item
    /// that entered the bag (or came off the paperdoll) since, as Java's
    /// `setItemLocation(INVENTORY)` resets it.
    pub loc_data: i32,
}

/// Java's `Item` constructors: `_time = getTime() == -1 ? -1 : now + getTime()
/// minutes` — the expiry stamp of a freshly created instance.
fn fresh_expiry(catalog: &ItemData, item_id: i32) -> i64 {
    catalog.get(item_id).filter(|t| t.time > 0).map_or(-1, |t| {
        commons::util::now_millis() + i64::from(t.time) * 60_000
    })
}

impl ItemInstance {
    /// The instance a stored `items` row describes, wherever it is stored.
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

    /// The `items` row for this instance at `loc`/`loc_data`, the inverse of
    /// [`Self::from_row`].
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
            attributes: Default::default(),
            loc_data: 0,
        }
    }

    /// A standalone instance with an enchant level, defaulted exactly like
    /// [`Self::new`]. For the transient items that are serialized into a
    /// packet without ever entering a container — a store row, a trade offer,
    /// an auction's advertised reward — where the alternative is spelling the
    /// eight zeroed fields out at the call site.
    pub fn detached(object_id: i32, item_id: i32, count: i64, enchant: i32) -> Self {
        Self {
            enchant_level: enchant,
            ..Self::new(object_id, item_id, count)
        }
    }

    /// Java `Item.isTimeLimitedItem`.
    pub fn is_time_limited(&self) -> bool {
        self.time > 0
    }

    /// `ItemInfo`'s time field: the seconds a time-limited item has left,
    /// `-9999` for any other.
    pub fn packet_time(&self, now_ms: i64) -> i32 {
        if self.is_time_limited() {
            ((self.time - now_ms) / 1000) as i32
        } else {
            -9999
        }
    }

    /// Java `Item.isAugmented` — has a variation attached.
    pub fn is_augmented(&self) -> bool {
        self.augment_option1 != 0 || self.augment_option2 != 0
    }
}

/// One inventory mutation, as the Java `InventoryUpdate` change types
/// (1 = added, 2 = modified, 3 = removed). The variant is decided at the
/// mutation site, where the information lives: `addItem` knows whether it
/// minted a fresh instance (`Added` — the client must create the slot) or
/// grew an existing stack (`Modified`); `remove_item` knows whether the
/// stack survived. Every variant carries a snapshot taken *after* the
/// mutation — for `Removed` because the instance is gone from the list,
/// for the others so the packet shows the post-change state.
#[derive(Debug, Clone, Copy)]
pub enum ItemChange {
    Added(ItemInstance),
    Modified(ItemInstance),
    Removed(ItemInstance),
}

impl ItemChange {
    /// The snapshot inside, whichever way the instance changed.
    pub fn instance(&self) -> &ItemInstance {
        match self {
            ItemChange::Added(i) | ItemChange::Modified(i) | ItemChange::Removed(i) => i,
        }
    }
}

/// Port of `PlayerRefund`: the merchant buy-back window. Items sold to a
/// merchant land here (Java `Config.ALLOW_REFUND`, on for this dist) and can
/// be bought back at the same half-reference-price until the container
/// overflows or the player logs out. Java never persists it (`restore()` is
/// empty, `deleteMe` destroys the contents), so this component simply dies
/// with the player entity.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Refund {
    items: Vec<ItemInstance>,
}

impl Refund {
    /// Java `PlayerRefund` caps the container at 12 items, destroying the
    /// oldest on overflow.
    const CAPACITY: usize = 12;

    pub fn items(&self) -> &[ItemInstance] {
        &self.items
    }

    /// `PlayerRefund.addItem`: append, then drop the oldest past capacity.
    pub fn push(&mut self, item: ItemInstance) {
        self.items.push(item);
        if self.items.len() > Self::CAPACITY {
            self.items.remove(0);
        }
    }

    /// Remove and return the entry at `index` (a `RequestRefundItem` slot).
    pub fn take(&mut self, index: usize) -> Option<ItemInstance> {
        (index < self.items.len()).then(|| self.items.remove(index))
    }
}

/// Port of `PlayerInventory`: the flat item list plus the paperdoll (indices
/// into that list by `object_id`, mirroring Java's paperdoll array referencing
/// the same `Item` objects).
#[derive(Debug, Clone, bevy_ecs::component::Component)]
pub struct Inventory {
    items: Vec<ItemInstance>,
    paperdoll: [Option<i32>; PAPERDOLL_TOTAL_SLOTS],
    /// Item losses awaiting an audit record, as `(item_id, count_removed)`.
    ///
    /// Java records ownership changes down in `Item.setOwnerId`/`changeCount`,
    /// which every path funnels through. This component cannot do that — it has
    /// no access to `World`, so it cannot reach the config gate, the item names
    /// or the owning player. Rather than route all ~43 callers of
    /// [`Self::remove_item`] through a `World`-aware helper (borrow surgery at
    /// every site, for an audit feature), the removal is *noted* here and
    /// `game_loop::character::inventory::drain_item_audit` turns it
    /// into a record on the next tick, where the context exists.
    ///
    /// Only ever appended by the removal methods and drained by that function,
    /// so an inventory nobody drains (mail attachments, which never call the
    /// removal methods) cannot accumulate.
    pending_audit: Vec<(i32, i64)>,
    /// The paperdoll moves since the last [`Self::take_paperdoll_events`], in
    /// order — Java's `PaperdollListener` calls, one per `setPaperdollItem`
    /// that changed a slot. Java runs `ItemSkillsListener` right there; this
    /// component has no `World`, so the moves are noted and the game loop runs
    /// the listener when it takes them (`items::item_skills`).
    ///
    /// Taken by every path that finishes an equip change, so it only ever
    /// holds the moves of the action in progress. The load fills the paperdoll
    /// without events: enter-world has its own pass.
    paperdoll_events: Vec<PaperdollEvent>,
    /// Memoized [`total_load`] so the periodic weight sweep only walks
    /// inventories that changed. `false` (the default — a fresh or restored
    /// inventory is unsettled) until the sweep computes and stores the load;
    /// every count-mutating method clears it again. The funnel is closed:
    /// `items` is private and only the five methods in `contents` change counts, and
    /// the sweep re-derives and asserts the cache in debug builds.
    load_settled: bool,
    cached_load: i64,
    /// Set by the same funnel as `load_settled`: the bag's contents changed
    /// since [`Self::take_bag_changed`] last ran. The rune-skill sweep
    /// (`item_skills::sync_rune_skills_sweep`) reads it, because the
    /// `giveSkillsToOwner` / `removeSkillsFromOwner` Java runs on each move
    /// needs the world this component cannot reach.
    bag_changed: bool,
    /// The `(object id, item id)` of each instance that left the bag whole
    /// since the last [`Self::take_removed_objects`]. Java's `PlayerInventory.removeItem`
    /// drops every request using the item right there
    /// (`removeRequestsThatProcessesItem`); this component has no `World`, so
    /// the ids are noted and `items::item_lock::drop_requests_of_removed`
    /// does it.
    removed_objects: Vec<(i32, i32)>,
    /// Java `_blockMode`/`_blockItems`: the item ids a transformation lets the
    /// player handle (whitelist) or keeps from them (blacklist). Not stored;
    /// set and cleared by the transformation.
    block: Option<(InventoryBlockType, Vec<i32>)>,
}

/// Java `InventoryBlockType`; the client id is what `ItemList` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryBlockType {
    Blacklist,
    Whitelist,
}

impl InventoryBlockType {
    pub fn client_id(self) -> u8 {
        match self {
            InventoryBlockType::Blacklist => 0,
            InventoryBlockType::Whitelist => 1,
        }
    }
}

// By hand: `Default` stops at 32-element arrays.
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

/// `Player.getCurrentLoad()` — the summed weight of everything carried.
///
/// Equipped items count: in L2 wearing armour does not make it weightless.
pub fn total_load(inventory: &Inventory, data: &crate::GameData) -> i64 {
    inventory
        .items()
        .iter()
        .map(|item| {
            data.item_data
                .get(item.item_id)
                .map_or(0, |t| t.weight as i64 * item.count)
        })
        .sum()
}

impl Inventory {
    pub fn new() -> Self {
        Self::default()
    }

    /// The memoized carried weight, `None` while a count change (or a fresh
    /// restore) has it unsettled — the caller recomputes and [`Self::settle_load`]s.
    pub fn cached_load(&self) -> Option<i64> {
        self.load_settled.then_some(self.cached_load)
    }

    pub fn settle_load(&mut self, load: i64) {
        self.cached_load = load;
        self.load_settled = true;
    }

    /// Build from stored `items` rows (Java: `PlayerInventory.restore`). Rows
    /// with `loc == "PAPERDOLL"` populate the paperdoll at `loc_data`; every
    /// other row (currently just `"INVENTORY"`) lands in the flat item list.
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        let mut inv = Self::new();
        for r in rows {
            inv.items.push(ItemInstance::from_row(r));
            if r.loc == "PAPERDOLL" && (r.loc_data as usize) < PAPERDOLL_TOTAL_SLOTS {
                inv.paperdoll[r.loc_data as usize] = Some(r.object_id);
            }
        }
        inv
    }

    pub fn items(&self) -> &[ItemInstance] {
        &self.items
    }

    /// Java `setInventoryBlock(items, mode)`.
    pub fn set_block(&mut self, items: Vec<i32>, mode: InventoryBlockType) {
        self.block = Some((mode, items));
    }

    /// Java `unblock()`.
    pub fn unblock(&mut self) {
        self.block = None;
    }

    /// Java `hasInventoryBlock` + `getBlockMode`/`getBlockItems`: the block
    /// when one with items is set.
    pub fn block(&self) -> Option<(InventoryBlockType, &[i32])> {
        self.block
            .as_ref()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(mode, ids)| (*mode, ids.as_slice()))
    }

    /// Java `canManipulateWithItemId`.
    pub fn can_manipulate_with_item_id(&self, item_id: i32) -> bool {
        match &self.block {
            None => true,
            Some((InventoryBlockType::Whitelist, ids)) => ids.contains(&item_id),
            Some((InventoryBlockType::Blacklist, ids)) => !ids.contains(&item_id),
        }
    }

    /// Java `PlayerInventory.getAvailableItems` — every **unequipped** instance
    /// paired with its template, the shape each "pick items out of your bag"
    /// window starts from (warehouse deposit, freight, mail attachments, trade,
    /// private store).
    ///
    /// Equipped gear is excluded because Java's own accessor is
    /// `!item.isEquipped()`; an instance whose `item_id` has no template is
    /// dropped rather than shown untyped. Callers layer their own predicate on
    /// top (tradable, freightable, priced, …) — that part genuinely differs per
    /// window, the two filters here did not.
    pub fn unequipped_with_templates<'a>(
        &'a self,
        data: &'a ItemData,
    ) -> impl Iterator<Item = (&'a ItemInstance, &'a item_data::template::ItemTemplate)> {
        self.items
            .iter()
            .filter(|it| self.paperdoll_slot_of(it.object_id).is_none())
            .filter_map(|it| data.get(it.item_id).map(|t| (it, t)))
    }

    /// Java `Inventory.getItemByItemId` — the first instance of `item_id`, or
    /// `None` when the bag holds none.
    ///
    /// For a stackable this is *the* stack; for a non-stackable it is whichever
    /// copy sorts first, which is what every caller wanted when it open-coded
    /// `items().iter().find(|i| i.item_id == id)`.
    pub fn first_of_item(&self, item_id: i32) -> Option<&ItemInstance> {
        self.items.iter().find(|i| i.item_id == item_id)
    }

    /// Java `Inventory.getItemByObjectId` — one specific instance in this bag,
    /// or `None` when it isn't here.
    ///
    /// The object-id counterpart of [`first_of_item`](Self::first_of_item), and
    /// the shape every packet handler needs: the client names the instance it
    /// acted on, and "not in this inventory" is the same refusal as "no such
    /// item".
    pub fn by_object_id(&self, object_id: i32) -> Option<&ItemInstance> {
        self.items.iter().find(|i| i.object_id == object_id)
    }

    /// Serialize the whole inventory to `items` rows for a persistence flush
    /// (`PlayerSaveData`) — the inverse of [`from_rows`](Self::from_rows). An
    /// equipped instance gets `loc="PAPERDOLL"` with `loc_data` = its paperdoll
    /// slot (the lowest slot it occupies, matching how Java stores a
    /// slot-spanning item under a single row). Plain inventory items get
    /// `loc="INVENTORY"` with their own `loc_data` (Java `Item._locData`), so
    /// the client's saved grid slots (`RequestSaveInventoryOrder` →
    /// [`apply_inventory_order`](Self::apply_inventory_order)) survive relog.
    pub fn to_rows(&self) -> Vec<ItemRow> {
        self.items
            .iter()
            .map(|i| {
                let (loc, loc_data) =
                    match self.paperdoll.iter().position(|p| *p == Some(i.object_id)) {
                        Some(slot) => ("PAPERDOLL".to_string(), slot as i32),
                        None => ("INVENTORY".to_string(), i.loc_data),
                    };
                i.to_row(loc, loc_data)
            })
            .collect()
    }

    /// The item instances currently occupying a paperdoll slot (Java: the
    /// `isEquipped()` subset of `getItems()`). Each instance is returned once
    /// even if it spans two slots (e.g. full armor covering chest + legs).
    /// Used by `refresh_expertise_penalty` to scan equipped gear grades.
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

    /// The `(item_id, count)` of the instance with this object id, if held
    /// (Java `getInventory().getItemByObjectId(objId)`).
    pub fn item_by_object_id(&self, object_id: i32) -> Option<(i32, i64)> {
        self.find(object_id).map(|i| (i.item_id, i.count))
    }

    /// `Item.setEnchantLevel` on the first item of `item_id`; `false` if absent.
    /// The enchant-scroll path is a later milestone, but a few systems already
    /// read an item's enchant level as data — quest 421 reads a Dragonflute's
    /// as its hatchling's level.
    pub fn set_item_enchant_level(&mut self, item_id: i32, level: i32) -> bool {
        match self.items.iter_mut().find(|i| i.item_id == item_id) {
            Some(item) => {
                item.enchant_level = level;
                true
            }
            None => false,
        }
    }

    /// Apply a client `RequestSaveInventoryOrder` arrangement: Java's
    /// `item.setItemLocation(INVENTORY, order, false)` for each `(object_id,
    /// order)` pair, i.e. the item's `_locData` becomes the client's grid
    /// slot, sent back as T1 in every item row and persisted to
    /// `items.loc_data` on the next flush (memory-first — no per-packet DB
    /// write). The list order is left alone: Java's container is a hash set,
    /// so the client lays the grid out from T1, not from the row order.
    /// The caller filters out worn items, as Java's `INVENTORY` test does.
    pub fn apply_inventory_order(&mut self, order: &[(i32, i32)]) {
        for &(object_id, slot) in order {
            if let Some(item) = self.items.iter_mut().find(|i| i.object_id == object_id) {
                item.loc_data = slot;
            }
        }
    }
    /// Sum of `count` for adena (`Inventory.getAdena`).
    pub fn adena(&self) -> i64 {
        self.items
            .iter()
            .filter(|i| i.item_id == item_data::ADENA_ID)
            .map(|i| i.count)
            .sum()
    }

    /// `PlayerInventory.getNonQuestSize` — item count excluding quest items,
    /// what the ordinary inventory-slot cap (`getInventoryLimit`) is checked
    /// against, so quest rewards never crowd out bag space.
    pub fn non_quest_size(&self, catalog: &ItemData) -> usize {
        self.items
            .iter()
            .filter(|i| catalog.get(i.item_id).is_none_or(|t| !t.is_quest_item))
            .count()
    }

    /// `PlayerInventory.getQuestSize` — quest items are checked against
    /// their own separate `getQuestInventoryLimit`, never the ordinary one.
    pub fn quest_size(&self, catalog: &ItemData) -> usize {
        self.items
            .iter()
            .filter(|i| catalog.get(i.item_id).is_some_and(|t| t.is_quest_item))
            .count()
    }

    /// `Player.isInventoryUnder80(false)`: ordinary (non-quest) item count is
    /// under 80% of `normal_limit` — the gate `ExtractableItems.useItem`
    /// checks before granting reward items.
    pub fn is_under_80_percent(&self, catalog: &ItemData, normal_limit: i32) -> bool {
        (self.non_quest_size(catalog) as f64) <= (normal_limit as f64 * 0.8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::kinds::ItemKind;
    use crate::item_data::template::ItemTemplate;

    fn armor(id: i32, body_part: i64) -> ItemTemplate {
        ItemTemplate {
            item_id: id,
            name: format!("armor{id}"),
            kind: ItemKind::Armor,
            body_part,
            is_stackable: false,
            is_quest_item: false,
            ..ItemTemplate::for_test()
        }
    }

    fn weapon(id: i32, body_part: i64) -> ItemTemplate {
        ItemTemplate {
            item_id: id,
            name: format!("weapon{id}"),
            kind: ItemKind::Weapon,
            body_part,
            is_stackable: false,
            is_quest_item: false,
            ..ItemTemplate::for_test()
        }
    }

    /// The audit note must state what actually left, not what was asked for.
    /// Java records the real count change; a record saying 500 adena moved when
    /// only 100 existed would be worse than no record.
    #[test]
    fn the_pending_audit_note_is_what_actually_left() {
        let catalog = ItemData::from_templates(vec![armor(1, item_data::SLOT_CHEST)]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        assert!(!inv.has_pending_audit(), "adding must not note a loss");

        // Ask for more than is held.
        inv.remove_item(1, 50);
        assert_eq!(inv.take_pending_audit(), vec![(1, 1)]);
        // Draining empties it, so the next tick cannot re-record the same loss.
        assert!(!inv.has_pending_audit());
    }

    /// `count < 0` is the "remove all of it" convention; the note has to
    /// resolve that to the real amount rather than passing the sentinel on.
    #[test]
    fn removing_all_notes_the_real_amount_not_the_sentinel() {
        let catalog = ItemData::from_templates(vec![armor(1, item_data::SLOT_CHEST)]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 1, 1);
        inv.remove_item(1, -1);
        let noted = inv.take_pending_audit();
        assert_eq!(
            noted,
            vec![(1, 2)],
            "expected both instances, got {noted:?}"
        );
    }

    /// A removal that matches nothing must stay silent — an audit file full of
    /// zero-count entries is how a real one stops being read.
    #[test]
    fn a_removal_that_finds_nothing_notes_nothing() {
        let mut inv = Inventory::new();
        inv.remove_item(1, 5);
        assert!(!inv.has_pending_audit());
    }

    #[test]
    fn plain_chest_keeps_legs_equipped() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_CHEST),
            armor(2, item_data::SLOT_LEGS),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Chest), 1);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::Legs),
            2,
            "plain chest must not unequip Legs"
        );
    }

    #[test]
    fn full_armor_clears_chest_and_legs_and_vice_versa() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_CHEST),
            armor(2, item_data::SLOT_LEGS),
            armor(3, item_data::SLOT_FULL_ARMOR),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Chest), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Legs), 2);

        inv.add_item(&catalog, 3, 3, 1);
        inv.equip_item(&catalog, 3, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Chest), 3);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::Legs),
            0,
            "full armor clears Legs"
        );

        // Equipping Legs again displaces the full-armor piece from Chest.
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Legs), 2);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::Chest),
            0,
            "equipping Legs displaces full armor"
        );
    }

    #[test]
    fn two_handed_weapon_clears_both_hands_and_is_displaced_by_offhand() {
        let catalog = ItemData::from_templates(vec![
            weapon(1, item_data::SLOT_R_HAND),
            armor(2, item_data::SLOT_L_HAND), // shield
            weapon(3, item_data::SLOT_LR_HAND),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::RHand), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 2);

        // Equipping a two-handed weapon clears both hands, occupies RHand only.
        inv.add_item(&catalog, 3, 3, 1);
        inv.equip_item(&catalog, 3, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::RHand), 3);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 0);

        // Equipping the shield again displaces the two-handed weapon from RHand.
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LHand), 2);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::RHand),
            0,
            "off-hand item displaces the two-handed weapon"
        );
    }

    #[test]
    fn dual_slot_items_fill_left_then_right() {
        let catalog = ItemData::from_templates(vec![
            armor(1, item_data::SLOT_R_EAR | item_data::SLOT_L_EAR),
            armor(2, item_data::SLOT_R_EAR | item_data::SLOT_L_EAR),
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LEar), 1);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::REar), 0);

        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LEar), 1);
        assert_eq!(
            inv.paperdoll_object_id(PaperdollSlot::REar),
            2,
            "second earring fills the free REar slot"
        );
    }

    /// Java's pair rule: left, then right, then the left one again.
    #[test]
    fn a_third_earring_replaces_the_left_one() {
        let ear = item_data::SLOT_LR_EAR;
        let catalog = ItemData::from_templates(vec![armor(1, ear), armor(2, ear), armor(3, ear)]);
        let mut inv = Inventory::new();
        for oid in 1..=3 {
            inv.add_item(&catalog, oid, oid, 1);
        }
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
        let changed = inv.equip_item(&catalog, 3, OpenSlots::BEFORE_ENTER_WORLD);
        assert_eq!(changed, [1, 3]);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::LEar), 3);
        assert_eq!(inv.paperdoll_object_id(PaperdollSlot::REar), 2);
    }

    /// Agathions, talismans and brooch jewels fill their run up to the open
    /// count, swap a copy of the same item in place, and do nothing when the
    /// run is full or closed.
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
        // A second copy of item 10 takes the first one's slot.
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
        // A hair-all piece covers both; a hair2 accessory then displaces it.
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
        assert!(inv.equip_item(&catalog, 2, open).is_empty());
        assert_eq!(inv.equip_item(&catalog, 3, open), [3]);
        assert_eq!(
            inv.equip_item(&catalog, 4, open),
            [4],
            "jewellery is not covered"
        );
    }

    /// `fromPaperdollSlot` folds each multi-slot run onto its first slot, so
    /// a body-part unequip by any of them clears the first.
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
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 1, 1, 1);
        inv.add_item(&catalog, 2, 2, 1);
        inv.equip_item(&catalog, 1, OpenSlots::BEFORE_ENTER_WORLD);
        inv.equip_item(&catalog, 2, OpenSlots::BEFORE_ENTER_WORLD);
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
                item_id: 1,
                name: "quest_item".into(),
                kind: ItemKind::Etc,
                body_part: item_data::SLOT_NONE,
                is_stackable: false,
                is_quest_item: true,
                ..ItemTemplate::for_test()
            },
            ItemTemplate {
                item_id: 2,
                name: "ordinary_item".into(),
                kind: ItemKind::Etc,
                body_part: item_data::SLOT_NONE,
                is_stackable: false,
                is_quest_item: false,
                ..ItemTemplate::for_test()
            },
        ]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 100, 1, 1);
        inv.add_item(&catalog, 101, 2, 1);

        assert_eq!(inv.quest_size(&catalog), 1);
        assert_eq!(inv.non_quest_size(&catalog), 1);
        // A full quest-item bag mustn't count against the ordinary cap.
        assert!(inv.is_under_80_percent(&catalog, 2));
    }

    #[test]
    fn etc_items_are_never_equipped() {
        let catalog = ItemData::from_templates(vec![ItemTemplate {
            item_id: 57,
            name: "Adena".into(),
            kind: ItemKind::Etc,
            body_part: item_data::SLOT_NONE,
            is_stackable: true,
            is_quest_item: false,
            ..ItemTemplate::for_test()
        }]);
        let mut inv = Inventory::new();
        let oid = inv.add_item(&catalog, 1, 57, 100);
        let changed = inv.equip_item(&catalog, oid, OpenSlots::BEFORE_ENTER_WORLD);
        assert!(changed.is_empty());
        assert_eq!(inv.paperdoll_slot_of(oid), None);
    }

    /// `remove_item` lifts a destroyed instance off the paperdoll by itself —
    /// Java `Inventory.removeItem`'s "Unequip item if equiped".
    ///
    /// Call sites used to run `unequip_item` first, guarded by
    /// `paperdoll_slot_of(..).is_some()`. Both halves were dead: the guard
    /// repeated the lookup `unequip_item` does internally, and `unequip_item`
    /// repeated the clearing `remove_item` does one line later — less
    /// thoroughly, since it frees only the first matching slot while the
    /// removal frees every slot the instance occupies. This pins the behaviour
    /// those call sites now lean on.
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

/// Port of the player's personal `Warehouse` (an `ItemContainer` at
/// `ItemLocation.WAREHOUSE`). A flat item list — no paperdoll — so it reuses
/// [`Inventory`]'s stacking add / remove / lookup logic. Persisted alongside the
/// inventory (its rows carry `loc="WAREHOUSE"`), loaded by [`Warehouse::from_rows`].
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Warehouse(pub Inventory);

impl Warehouse {
    /// Build from the character's `WAREHOUSE`-location item rows (non-paperdoll,
    /// so they land in the flat list).
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        Self(Inventory::from_rows(rows))
    }

    /// Serialize to `items` rows with `loc="WAREHOUSE"` (nothing is equipped in a
    /// warehouse, so [`Inventory::to_rows`] yields `INVENTORY`; remap the loc).
    pub fn to_rows(&self) -> Vec<ItemRow> {
        let mut rows = self.0.to_rows();
        for r in &mut rows {
            r.loc = "WAREHOUSE".to_string();
            r.loc_data = 0;
        }
        rows
    }

    /// Serialize to `items` rows with `loc="CLANWH"` — the clan warehouse's
    /// persistence location (`owner_id` = clan id, bound by the DB layer).
    pub fn to_rows_clan(&self) -> Vec<ItemRow> {
        let mut rows = self.0.to_rows();
        for r in &mut rows {
            r.loc = "CLANWH".to_string();
            r.loc_data = 0;
        }
        rows
    }

    /// Current item count (Java `ItemContainer.getSize`).
    pub fn size(&self) -> usize {
        self.0.items().len()
    }
}

/// A pet's inventory (Java `PetInventory` / `ItemLocation.PET`).
///
/// Java keys these rows by the **player-owner's** object id, not the pet's
/// (`PetInventory.getOwnerId()` returns `_owner.getOwner().getObjectId()`), so
/// they ride along with the character's items exactly like the warehouse does
/// — the pet entity is transient, the rows are not.
///
/// A consequence worth knowing rather than "fixing": because the rows carry no
/// per-pet discriminator, a player with two collars sees the *same* pet
/// inventory on both pets. That is Java's behaviour on this dist.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct PetInventory(pub Inventory);

impl PetInventory {
    /// Build from the character's `PET`/`PET_EQUIP` rows. `PET_EQUIP` is
    /// renamed back to `PAPERDOLL` so the shared loader restores the pet's
    /// worn slots the same way it restores a player's.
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

    /// Serialize to `items` rows: `loc="PET"` for carried items and
    /// `loc="PET_EQUIP"` for worn ones, matching Java's
    /// `PetInventory.getBaseLocation()`/`getEquipLocation()`.
    ///
    /// `Inventory::to_rows` already marks equipped rows `PAPERDOLL` with the
    /// slot in `loc_data`; remapping the name preserves the slot, so a pet's
    /// armour comes back **on** rather than in its bag.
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

/// What an **offline** freight recipient's stored freight holds, fetched for
/// the sender when they open the send window for that recipient
/// (`RequestPackageSendableItemList`), so `RequestPackageSend` can run Java's
/// `new PlayerFreight(objectId)` + `validateCapacity` up front: the item id of
/// each stored row.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct FreightPreview {
    pub recipient: i32,
    pub item_ids: Vec<i32>,
}

/// A `RequestPackageSend` to an offline recipient that arrived before their
/// [`FreightPreview`]: held, with the packet body, until the preview lands
/// and the send runs again with Java's up-front capacity check.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct PendingFreightSend {
    pub recipient: i32,
    pub body: Vec<u8>,
}

/// The character's freight (Java `PlayerFreight` / `ItemLocation.FREIGHT`) —
/// the account-package warehouse other characters send items *to*. Like
/// [`Warehouse`] it's a flat, per-owner container persisted in the player's
/// `items` rows (`loc="FREIGHT"`, `owner_id` = char id).
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Freight(pub Inventory);

impl Freight {
    /// Build from the character's `FREIGHT`-location item rows.
    pub fn from_rows(rows: &[ItemRow]) -> Self {
        Self(Inventory::from_rows(rows))
    }

    /// Serialize to `items` rows with `loc="FREIGHT"`.
    pub fn to_rows(&self) -> Vec<ItemRow> {
        let mut rows = self.0.to_rows();
        for r in &mut rows {
            r.loc = "FREIGHT".to_string();
            r.loc_data = 0;
        }
        rows
    }

    /// Current item count (Java `ItemContainer.getSize`).
    pub fn size(&self) -> usize {
        self.0.items().len()
    }
}
