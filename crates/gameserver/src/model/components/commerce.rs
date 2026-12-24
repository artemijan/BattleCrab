//! Trading state: ground items, the player-run stores, trade and warehouse
//! sessions, enchant and multisell, the recipe book.

use bevy_ecs::component::Component;

/// An item lying on the ground (Java `Item` in `ItemLocation.VOID`, tracked by
/// `ItemsOnGroundManager`). A world entity with [`super::space::Position`]/[`super::space::RegionCell`];
/// indexed in `World::ground_item_regions`. Dropped by players (`//` drop) or
/// monster death (auto-loot off), picked up via a click (`Action`).
#[derive(Component, Debug, Clone)]
pub struct GroundItem {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant: i32,
    /// Loot protection (Java `Item._ownerId` + the `ResetOwner` schedule,
    /// set by `ItemData.createItem("loot")`): while `world.tick <
    /// owner_until_tick`, only `owner_id`, their party, or — for raid drops —
    /// their command channel may pick the item up. `0`/`0` = unprotected.
    /// Expiry is lazy (checked at pickup) instead of Java's scheduled task.
    pub owner_id: i32,
    pub owner_until_tick: u64,
    /// Java `Item.getDropProtection()` (`DropProtection.protect(creature)`),
    /// a second lock beside `owner_id`: for 15 s only `protect_owner` and
    /// **their party** (never a wider command channel) may pick the item up.
    /// Every NPC drop gets it. `0`/`0` = unprotected; expiry is lazy.
    pub protect_owner: i32,
    pub protect_until_tick: u64,
    /// Java `Item._dropTime`, wall-clock ms — **`-1` means protected**, i.e.
    /// never auto-destroyed (`item.setProtected(dropTime == -1)`).
    ///
    /// Only [`game_loop::ground_items`](crate::game_loop::items::ground_items)'
    /// persistence reads it: the decay itself is a scheduler entry, but a row
    /// reloaded from `itemsonground` has to know how much of its lifetime was
    /// already spent, and ticks do not survive a restart.
    pub drop_time_ms: i64,
    /// The instance a player dropped, whose enchant, augmentation, soul
    /// crystals, appearance and attributes the item keeps on the ground (Java
    /// drops the `Item` itself). `None` for a new item, a monster's drop or a
    /// row reloaded after a restart.
    pub carried: Option<crate::model::inventory::ItemInstance>,
}

/// Java `Attackable._firstCommandChannelAttacked` + `_commandChannelLastAttack`:
/// the command channel that earned raid looting rights on this boss, refreshed
/// on every hit from that channel. Expires at the first of Java's 10 s
/// `CommandChannelTimer` polls (counted from the claim) that finds more than
/// `RaidLootRightsInterval` since the last hit — worked out on read instead of
/// a polling timer.
#[derive(Component, Debug, Clone, Copy)]
pub struct RaidLootRights {
    pub cc_id: u32,
    pub last_attack_tick: u64,
    /// When the claim was made: the polls run 10 s, 20 s, ... after it.
    pub claim_tick: u64,
}

/// One line in a player's private sell store (Java `TradeItem`): the inventory
/// instance offered, how many, and the asking price per unit.
#[derive(Debug, Clone, Copy)]
pub struct StoreItem {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
    pub enchant: i32,
}

/// A player's active private sell store (Java `Player._sellList` + store title).
/// Present only while the store is open; the store *type* (the CharInfo byte)
/// lives on [`Player::store_type`](crate::model::Player::store_type).
#[derive(Component, Debug, Clone, Default)]
pub struct PrivateStore {
    pub items: Vec<StoreItem>,
    pub title: String,
    /// Java `TradeList.isPackaged()` — a **package** store (`/packagesale`,
    /// `PrivateStoreType.PACKAGE_SELL`): the whole list is sold as one lot, so
    /// a buyer must take every line at once.
    pub packaged: bool,
    /// Java `TradeList._locked`: set when a purchase finds the list invalid
    /// or overflowing; every later purchase is refused until the list is
    /// set again.
    pub locked: bool,
}

/// One line of a private **buy** store: what the owner wants, how many are
/// still wanted, and what they pay each. Keyed by item id — the owner doesn't
/// hold the item yet, which is what separates this from [`StoreItem`].
#[derive(Debug, Clone, Copy)]
pub struct WantedItem {
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
    pub enchant: i32,
}

/// A player's active private *buy* store (Java `Player._buyList` + store
/// title). Present only while the store is open; the store *type* byte
/// (BUY / BUY_MANAGE) lives on
/// [`Player::store_type`](crate::model::Player::store_type).
#[derive(Component, Debug, Clone, Default)]
pub struct PrivateBuyStore {
    pub items: Vec<WantedItem>,
    pub title: String,
    /// Java `TradeList._locked`, as on [`PrivateStore::locked`].
    pub locked: bool,
}

/// An in-progress player-to-player trade (Java `Player._activeTradeList`).
/// Present on both partners while the trade window is open; `items` are this
/// player's offered lines (`price` unused), `confirmed` is their "OK" press.
#[derive(Component, Debug, Clone, Default)]
pub struct Trade {
    pub partner: i32,
    pub items: Vec<StoreItem>,
    pub confirmed: bool,
    /// Java `TradeList._locked`: set once both sides confirmed, before the
    /// exchange validates.
    pub locked: bool,
}

/// Which warehouse the player currently has open (Java
/// `Player._activeWarehouse`), set by the warehouse-keeper bypass. The
/// deposit/withdraw client packets carry no warehouse type, so the handlers
/// read this to route items to the right container.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveWarehouse {
    #[default]
    Private,
    Clan,
    Freight,
}

/// An open enchant window (Java `EnchantItemRequest`, held as a `Player`
/// request). Present from the `EnchantScrolls` handler's `ChooseInventoryItem`
/// until the enchant completes or is cancelled. Object ids are `0` (none) until
/// the client fills them via the Ex-packet handshake.
/// Java `ShapeShiftingItemRequest` — the appearance-stone window is open.
/// Added by the stone's item handler, removed on cancel or when the modify
/// finishes; see [`crate::game_loop::items::appearance`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ShapeShiftRequest {
    /// The appearance stone's object id.
    pub stone_oid: i32,
    /// The item whose look is borrowed (NORMAL/BLESSED stones), 0 until
    /// `RequestExTryToPutShapeShiftingEnchantSupportItem` accepts one.
    pub extract_oid: i32,
}

/// Java `EnchantItemAttributeRequest` — an attribute stone's window is open.
/// Added by the `EnchantAttribute` item handler, removed by
/// `RequestExEnchantItemAttribute` whatever it decides; see
/// [`crate::game_loop::items::attributes`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EnchantItemAttributeRequest {
    /// The stone's object id.
    pub stone_oid: i32,
    /// `setProcessing(true)` — set when the client answers the window.
    pub processing: bool,
}

/// Java `CompoundRequest`: the compound window's two slots, by object id (0
/// for an empty one). An item request, so it shuts out the other item
/// windows, and they it. See [`crate::game_loop::items::compound`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CompoundRequest {
    pub item_one: i32,
    pub item_two: i32,
    /// `setProcessing(true)`, set by `RequestNewEnchantTry`.
    pub processing: bool,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EnchantRequest {
    /// The scroll's inventory object id (set when the window opens).
    pub scroll_oid: i32,
    /// The item being enchanted (set by `RequestExTryToPutEnchantTargetItem`).
    pub item_oid: i32,
    /// The support item, if any (`0` = none). Support items are not yet wired.
    pub support_oid: i32,
    /// `_isProcessing` — set once `RequestEnchantItem` starts, to reject
    /// re-entrant packets mid-roll.
    pub processing: bool,
    /// Java `AbstractRequest._timestamp` — the tick of the **last window
    /// interaction** (add scroll / put target / put or remove support).
    /// `None` means the window was opened and never touched, which Java treats
    /// as cheating outright. Read only by the anti-autoenchant guard in
    /// `game_loop::enchant`.
    ///
    /// An `Option` rather than Java's `0` sentinel on purpose: Java compares
    /// wall-clock milliseconds, which are never 0, but **tick 0 is a real
    /// tick** — a server's first 100 ms would have read as "never stamped" and
    /// punished an honest player.
    pub stamped_tick: Option<u64>,
}

/// A player's active private *manufacture* store (Java `Player._manufactureItems`
/// + store title): the recipes they craft-for-hire and the adena fee each.
///   Present only while the store is open; not persisted (`StoreRecipeShopList =
/// False`). The store *type* byte (MANUFACTURE) lives on
///   [`Player::store_type`](crate::model::Player::store_type). `items` are
///   `(recipe_list_id, cost)`.
#[derive(Component, Debug, Clone, Default)]
pub struct ManufactureStore {
    pub items: Vec<(i32, i64)>,
    pub title: String,
}

/// The player's registered crafting recipes as recipe-*list* ids, split by
/// book (Java `Player._dwarvenRecipeBook` / `_commonRecipeBook`, keyed by
/// `RecipeList.getId()`). Loaded from `character_recipebook`, persisted in the
/// store transaction (the `type` column = dwarven/common, derived from
/// `RecipeData`). Player-only. Each book is kept sorted by id with no
/// repeats, as Java's `ConcurrentSkipListMap` keeps it: `RecipeBookItemList`
/// lists the recipes in that order.
#[derive(Component, Debug, Clone, Default)]
pub struct RecipeBook {
    pub dwarven: Vec<i32>,
    pub common: Vec<i32>,
}

impl RecipeBook {
    /// Java `registerDwarvenRecipeList` / `registerCommonRecipeList`: a
    /// `put` into the sorted map.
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

    /// Whether either book holds this recipe-list id (Java `hasRecipeList`).
    pub fn contains(&self, list_id: i32) -> bool {
        self.dwarven.contains(&list_id) || self.common.contains(&list_id)
    }
}

/// The multisell list the player currently has open (Java
/// `Player._currentMultiSell` / `setMultiSell`), player-only. Presence-based:
/// added when a `MultiSellList` is sent, read/validated by `MultiSellChoose`,
/// removed on a stale/forged choose. The multipliers still come off the list
/// itself (the community-board path uses the default 1.0), but the two fields
/// `PreparedMultisellListHolder` derives *from the NPC* are latched here, so the
/// exchange charges exactly the rate the window displayed.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ActiveMultisell {
    pub list_id: i32,
    /// Object id of the NPC the window was opened from (Java `_npcObjectId`),
    /// 0 for the npc-less community-board path. Tax is paid to its castle.
    pub npc_oid: i32,
    /// Java `PreparedMultisellListHolder.getTaxRate()` — already 0 for a list
    /// that doesn't `applyTaxes`, and for an NPC outside every tax zone.
    pub tax_rate: f64,
    /// The rows the window actually displayed, in order — Java's prepared
    /// `_entries` (+ the parallel `_itemInfos`). `MultiSellChoose`'s entry id
    /// indexes *this*, not the static list, which is what makes an
    /// inventory-only (`exc_multisell`) window addressable.
    pub rows: Vec<PreparedRow>,
}

/// One displayed multisell row: which entry of the static list it shows and,
/// for an inventory-only window, which of the player's item instances it was
/// paired with (Java `PreparedMultisellListHolder._itemInfos`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreparedRow {
    /// Index into `MultisellList.entries`.
    pub entry_index: usize,
    /// The paired inventory instance, `0` on a normal (non-inventory) window.
    pub item_object_id: i32,
    /// That instance's enchant level (0 when unpaired) — displayed in the
    /// window and echoed back by the client on the choose.
    pub enchant_level: i32,
    /// The rest of Java's `ItemInfo` snapshot that `MultiSellChoose` checks
    /// the echo against: the augment options and the soul crystal options,
    /// taken when the window opened (zeros when unpaired).
    pub augment_options: [i32; 2],
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    /// And its attributes, in `writeItemElemental` order.
    pub attributes: [i16; 8],
}

/// Java `Player.getLastCommissionInfos()`: by item id, the price per unit,
/// count and duration type of the player's last auction house registration of
/// that item, which `RequestCommissionInfo` hands back as the form's preset.
/// Lives as long as the player object, as Java's map does.
#[derive(Component, Debug, Clone, Default)]
pub struct LastCommissionInfos(pub std::collections::HashMap<i32, (i64, i64, i32)>);

/// Java `Player._lastItemAuctionInfoRequest`, as the game tick of the last
/// `RequestInfoItemAuction` answered with a window (`updateLastItemAuctionRequest`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ItemAuctionPolledAt(pub u64);
