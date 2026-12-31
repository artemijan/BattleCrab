use bevy_ecs::component::Component;

#[derive(Component, Debug, Clone)]
pub struct GroundItem {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant: i32,
    /// Until `owner_until_tick` only `owner_id`, their party or, for raid
    /// drops, their command channel may pick it up. `0`/`0` = unprotected.
    pub owner_id: i32,
    pub owner_until_tick: u64,
    /// A second lock on every NPC drop: for 15 s only `protect_owner` and their
    /// party (not a command channel) may pick it up. `0`/`0` = unprotected.
    pub protect_owner: i32,
    pub protect_until_tick: u64,
    /// Wall-clock ms, as ticks do not survive a restart; -1 = never
    /// auto-destroyed.
    pub drop_time_ms: i64,
    /// The instance a player dropped, with its enchant and other upgrades;
    /// `None` for a new item, a monster's drop or a row reloaded after a
    /// restart.
    pub carried: Option<crate::model::inventory::ItemInstance>,
}

/// Expires at the first 10 s step, counted from the claim, that finds more than
/// `RaidLootRightsInterval` since the last hit; worked out on read.
#[derive(Component, Debug, Clone, Copy)]
pub struct RaidLootRights {
    pub cc_id: u32,
    pub last_attack_tick: u64,
    pub claim_tick: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct StoreItem {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
    pub enchant: i32,
}

#[derive(Component, Debug, Clone, Default)]
pub struct PrivateStore {
    pub items: Vec<StoreItem>,
    pub title: String,
    /// The whole list is sold as one lot: a buyer must take every line at once.
    pub packaged: bool,
    /// Set when a purchase finds the list invalid or overflowing; purchases are
    /// refused until the list is set again.
    pub locked: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct WantedItem {
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
    pub enchant: i32,
}

#[derive(Component, Debug, Clone, Default)]
pub struct PrivateBuyStore {
    pub items: Vec<WantedItem>,
    pub title: String,
    pub locked: bool,
}

/// `price` is unused in `items`.
#[derive(Component, Debug, Clone, Default)]
pub struct Trade {
    pub partner: i32,
    pub items: Vec<StoreItem>,
    pub confirmed: bool,
    /// Set once both sides confirmed, before the exchange is validated.
    pub locked: bool,
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveWarehouse {
    #[default]
    Private,
    Clan,
    Freight,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ShapeShiftRequest {
    pub stone_oid: i32,
    /// NORMAL and BLESSED stones: the item whose look is borrowed, 0 until one
    /// is accepted.
    pub extract_oid: i32,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EnchantItemAttributeRequest {
    pub stone_oid: i32,
    pub processing: bool,
}

/// The two slots by object id, 0 for an empty one. It shuts out the other item
/// windows, and they it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CompoundRequest {
    pub item_one: i32,
    pub item_two: i32,
    pub processing: bool,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EnchantRequest {
    pub scroll_oid: i32,
    pub item_oid: i32,
    pub support_oid: i32,
    /// Rejects packets that arrive mid-roll.
    pub processing: bool,
    /// Tick of the last window interaction; `None` = never touched, which
    /// counts as cheating. Not a 0 sentinel: tick 0 is a real tick.
    pub stamped_tick: Option<u64>,
}

/// `items` are `(recipe_list_id, cost)`. Not persisted.
#[derive(Component, Debug, Clone, Default)]
pub struct ManufactureStore {
    pub items: Vec<(i32, i64)>,
    pub title: String,
}

/// Each book is kept sorted by id with no repeats: `RecipeBookItemList` lists
/// the recipes in that order.
#[derive(Component, Debug, Clone, Default)]
pub struct RecipeBook {
    pub dwarven: Vec<i32>,
    pub common: Vec<i32>,
}

impl RecipeBook {
    pub fn register(&mut self, list_id: i32, dwarven: bool) {
        let book = if dwarven {
            &mut self.dwarven
        } else {
            &mut self.common
        };
        if let Err(at) = book.binary_search(&list_id) {
            book.insert(at, list_id);
        }
    }

    #[must_use]
    pub fn contains(&self, list_id: i32) -> bool {
        self.dwarven.contains(&list_id) || self.common.contains(&list_id)
    }
}

/// What depends on the NPC is latched when the window opens, so the exchange
/// charges the rate it showed.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ActiveMultisell {
    pub list_id: i32,
    pub npc_oid: i32,
    pub tax_rate: f64,
    /// `MultiSellChoose`'s entry id indexes these rows, not the static list.
    pub rows: Vec<PreparedRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreparedRow {
    pub entry_index: usize,
    pub item_object_id: i32,
    pub enchant_level: i32,
    /// Taken when the window opened, to check the client's echo against; zeros
    /// when unpaired.
    pub augment_options: [i32; 2],
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    pub attributes: [i16; 8],
}

#[derive(Component, Debug, Clone, Default)]
pub struct LastCommissionInfos(pub rustc_hash::FxHashMap<i32, (i64, i64, i32)>);

#[derive(Component, Debug, Clone, Copy)]
pub struct ItemAuctionPolledAt(pub u64);
