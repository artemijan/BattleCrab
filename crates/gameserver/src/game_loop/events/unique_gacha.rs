//! Port of `UniqueGachaManager` and the `events/UniqueGacha` script's
//! rewards file: the unique gacha, its temporary warehouse (`items` rows at
//! `loc = 'GACHA'`) and its roll history (`character_gacha_history`).
//!
//! The manager starts as Java's singleton does: on first use, which on this
//! dist is the first gacha packet. Starting restores the history, arms the
//! 5-minute history store, and from then on each login gets the sidebar
//! packet. The script is a `LongTimeEvent` ([`init`]) that reads the rewards
//! only when its event is current at boot; on this dist its dates ended in
//! 2023, so the manager stays inactive with no rewards and no game costs, and
//! every roll fails. [`load_rewards`] is the script's `parseDocument`. An
//! event that starts after boot never reads them, as in Java.
//!
//! Java quirks kept:
//! - The history restore reads the oldest 110 rolls of the whole server, not
//!   each character's latest.
//! - A roll landing on the top of a rank's chance range, or on a rank with no
//!   rewards, finds no reward: Java throws there, so the currency is gone,
//!   the rolls before it stay in the warehouse and the history, the progress
//!   is not saved and nothing is sent.
//! - A non-stackable reward of count `n` is added `n` times, each adding `n`
//!   instances (one with `MultipleItemDrop` off); the enchant level is never
//!   applied.
//! - Withdrawing a non-stackable item moves every instance of it, whatever
//!   count was asked; asking for a stackable item the warehouse lacks throws
//!   in Java, so nothing moves and nothing is sent.
//! - A chance is the decimal times a million, truncated to 32 bits.
//! - The game costs go out in `HashMap` bucket order.
//! - No store at shutdown: rolls of the last 5 minutes before one are lost
//!   from the history.
//!
//! Not kept:
//! - Ranks and rewards go out in file order (UR, SR, R), the visible items by
//!   chance; Java's identity-hash `HashSet`/`HashMap` order has no port.
//! - The warehouse is written after every roll and withdrawal and at logout,
//!   standing in for Java's per-item writes.
//! - A history row with an unknown rank shows rank 0, where Java throws.
//! - Each history row is its own insert, so a duplicate key loses that row
//!   alone, not the batch.
//! - `canManipulateWithItemId` has no port (no inventory block mode).

use std::collections::HashMap;

use commons::network::PacketReader;
use quick_xml::events::Event;
use tracing::warn;

use crate::data::xml;
use crate::db::{DbCommand, GachaHistoryRow, ItemRow};
use crate::game_loop::World;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::components::player::PlayerVariables;
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::server_packets as sp;

/// The rewards file, under the datapack root.
pub(crate) const REWARDS_FILE: &str = "data/scripts/events/UniqueGacha/rewards.xml";
/// `GACHA_PLAYER_VARIABLE`: the rolls since the last guaranteed one.
pub(crate) const ROLL_COUNT_VAR: &str = "GACHA_ROLL_COUNT";
/// `GACHA_LOCK_PLAYER_VARIABLE`.
const LOCK_VAR: &str = "UniqueGachaRoll";
/// `GachaWarehouse.MAXIMUM_TEMPORARY_WAREHOUSE_COUNT`.
pub(crate) const MAX_WAREHOUSE: usize = 1_100;
/// `UniqueGachaManager.MINIMUM_CHANCE_AFTER_DOT`.
const CHANCE_DIGITS: u32 = 6;
/// The history store's period.
const STORE_PERIOD_MS: i64 = 5 * 60 * 1000;
/// `ExUniqueGachaInvenItemList`'s page size.
const PER_PAGE: usize = 150;

/// `UniqueGachaRank` client ids.
pub(crate) const RANK_UR: i32 = 1;
pub(crate) const RANK_SR: i32 = 2;
pub(crate) const RANK_R: i32 = 3;

/// `GachaItemHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GachaItem {
    pub item_id: i32,
    pub count: i64,
    /// Millionths.
    pub chance: i32,
    pub enchant: i32,
    pub rank: i32,
}

/// `UniqueGachaManager`'s state.
#[derive(Debug, Default)]
pub struct UniqueGacha {
    /// Whether the singleton exists yet.
    pub started: bool,
    pub active: bool,
    /// `activeUntilPeriod`, epoch ms.
    pub active_until: i64,
    pub guarantee_roll: i32,
    pub show_probability: bool,
    pub currency_item_id: i32,
    total_reward_count: i32,
    total_chance: i32,
    /// UR, SR, R.
    rewards: [Vec<GachaItem>; 3],
    reward_chance: [i32; 3],
    visible: Vec<GachaItem>,
    /// `(rolls, cost)`, in insertion order.
    game_costs: Vec<(i32, i64)>,
    /// `_temporaryWarehouse`, by player object id.
    pub warehouses: HashMap<i32, Vec<ItemInstance>>,
    /// `_gachaHistory`: each character's rolls, with whether each is stored.
    pub history: HashMap<i32, Vec<(GachaHistoryRow, bool)>>,
}

fn rank_index(rank: i32) -> usize {
    match rank {
        RANK_UR => 0,
        RANK_SR => 1,
        _ => 2,
    }
}

/// `getInstance()`: the constructor on first use.
pub(crate) fn ensure_started(world: &mut World) {
    if world.unique_gacha.started {
        return;
    }
    world.unique_gacha.started = true;
    let _ = world.db.send(DbCommand::LoadGachaHistory);
    crate::game_loop::time::schedule_in_ms(
        world,
        STORE_PERIOD_MS,
        crate::scheduler::ScheduledTask::GachaHistoryStore,
    );
}

/// The history restore's reply: the rows go before anything rolled since.
pub(crate) fn on_history_loaded(world: &mut World, rows: Vec<GachaHistoryRow>) {
    let mut by_char: HashMap<i32, Vec<(GachaHistoryRow, bool)>> = HashMap::new();
    for r in rows {
        by_char.entry(r.char_id).or_default().push((r, true));
    }
    for (char_id, mut loaded) in by_char {
        let list = world.unique_gacha.history.entry(char_id).or_default();
        loaded.append(list);
        *list = loaded;
    }
}

/// `storeGachaHistory`, every 5 minutes: each entry not stored yet.
pub(crate) fn store_history(world: &mut World) {
    let mut rows = Vec::new();
    for list in world.unique_gacha.history.values_mut() {
        for (row, stored) in list.iter_mut() {
            if !*stored {
                *stored = true;
                rows.push(*row);
            }
        }
    }
    if !rows.is_empty() {
        let _ = world.db.send(DbCommand::StoreGachaHistory { rows });
    }
    crate::game_loop::time::schedule_in_ms(
        world,
        STORE_PERIOD_MS,
        crate::scheduler::ScheduledTask::GachaHistoryStore,
    );
}

/// The `ON_PLAYER_LOGIN` listener, once started: an active gacha loads the
/// warehouse; the sidebar says whether it is on.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    if !world.unique_gacha.started {
        return;
    }
    if world.unique_gacha.active && !world.unique_gacha.warehouses.contains_key(&oid) {
        let _ = world
            .db
            .send(DbCommand::LoadGachaWarehouse { owner_id: oid });
    }
    helpers::send_to_player(
        world,
        oid,
        sp::unique_gacha_sidebar_info(world.unique_gacha.active),
    );
}

/// `GachaWarehouse.restore`'s reply, for a player still in the game.
pub(crate) fn on_warehouse_loaded(world: &mut World, oid: i32, items: Vec<ItemRow>) {
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    world
        .unique_gacha
        .warehouses
        .entry(oid)
        .or_insert_with(|| items.iter().map(ItemInstance::from_row).collect());
}

/// The `ON_PLAYER_LOGOUT` listener: the warehouse is written and dropped.
pub(crate) fn on_logout(world: &mut World, oid: i32) {
    if world.unique_gacha.warehouses.contains_key(&oid) {
        store_warehouse(world, oid);
        world.unique_gacha.warehouses.remove(&oid);
    }
}

fn store_warehouse(world: &World, oid: i32) {
    if let Some(items) = world.unique_gacha.warehouses.get(&oid) {
        let items = items
            .iter()
            .map(|i| i.to_row("GACHA".to_string(), 0))
            .collect();
        let _ = world.db.send(DbCommand::StoreGachaWarehouse {
            owner_id: oid,
            items,
        });
    }
}

/// The script's `load()`, run in the event's period: the rewards file read
/// and parsed.
/// The script's constructor: in period, read the rewards (its `RELOAD`
/// event, an admin bypass, is not ported).
pub(crate) fn init(world: &mut World) {
    let Some(ev) = world.long_time_events.get("UniqueGacha") else {
        return;
    };
    if !ev.is_event_period() {
        return;
    }
    let end = ev.end.unwrap_or(0);
    load(world, true, end);
}

fn load(world: &mut World, active: bool, active_until: i64) {
    let path = format!("{}{REWARDS_FILE}", world.data.root);
    match std::fs::read_to_string(&path) {
        Ok(content) => load_rewards(world, &content, active, active_until),
        Err(e) => warn!("UniqueGacha: cannot read {path}: {e}"),
    }
}

/// The script's `parseDocument`: the rewards, costs and parameters. Java
/// creates the manager here, so this starts it.
pub(crate) fn load_rewards(world: &mut World, content: &str, active: bool, active_until: i64) {
    ensure_started(world);
    let g = &mut world.unique_gacha;
    let mut params: HashMap<String, String> = HashMap::new();
    params.insert("isActive".into(), active.to_string());
    params.insert("activeUntilPeriod".into(), active_until.to_string());
    let mut rank: Option<i32> = None;
    for event in xml::events(content) {
        let e = match &event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == "reward" {
                    rank = None;
                }
                continue;
            }
            _ => continue,
        };
        match e.name().as_ref() {
            "param" => {
                if let (Some(name), Some(value)) =
                    (xml::attr_str(e, "name"), xml::attr_str(e, "value"))
                {
                    params.insert(name, value);
                }
            }
            "reward" => {
                let name = xml::attr_str(e, "rank").unwrap_or_default();
                rank = match name.as_str() {
                    "RANK_UR" => Some(RANK_UR),
                    "RANK_SR" => Some(RANK_SR),
                    "RANK_R" => Some(RANK_R),
                    _ => {
                        warn!("UniqueGacha: unknown rank {name}");
                        None
                    }
                };
            }
            "item" => {
                let Some(rank) = rank else {
                    continue;
                };
                let item = GachaItem {
                    item_id: xml::attr_i32(e, "id").unwrap_or(0),
                    count: parse_count(xml::attr_str(e, "count")),
                    chance: parse_chance(xml::attr_str(e, "chance").as_deref()),
                    enchant: xml::attr_i32(e, "enchantLevel").unwrap_or(0),
                    rank,
                };
                g.total_reward_count += 1;
                g.total_chance = g.total_chance.wrapping_add(item.chance);
                g.rewards[rank_index(rank)].push(item);
            }
            "roll" => {
                let id = xml::attr_i32(e, "currencyItemId").unwrap_or(57);
                params.insert("currencyItemId".into(), id.to_string());
            }
            "game" => {
                let games = xml::attr_i32(e, "gameCount").unwrap_or(0);
                let cost = parse_count(xml::attr_str(e, "costCount"));
                match g.game_costs.iter_mut().find(|(n, _)| *n == games) {
                    Some(entry) => entry.1 = cost,
                    None => g.game_costs.push((games, cost)),
                }
            }
            _ => {}
        }
    }
    // `recalculateChances`.
    for (i, list) in g.rewards.iter().enumerate() {
        g.reward_chance[i] = list.iter().fold(0i32, |s, r| s.wrapping_add(r.chance));
    }
    let mut ur = g.rewards[0].clone();
    if !ur.is_empty() {
        ur.sort_by_key(|r| r.chance);
        ur.truncate(5);
        g.visible = ur;
    }
    // `setParameters`.
    let bool_of = |k: &str| {
        params
            .get(k)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    };
    g.active = bool_of("isActive");
    g.active_until = params
        .get("activeUntilPeriod")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    g.guarantee_roll = params
        .get("guaranteeRoll")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(200);
    g.show_probability = bool_of("showProbability");
    g.currency_item_id = params
        .get("currencyItemId")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(57);
}

/// `Long.parseLong(count.replace("_", ""))`, default 1.
fn parse_count(v: Option<String>) -> i64 {
    v.map_or(Some(1), |v| v.replace('_', "").trim().parse().ok())
        .unwrap_or(1)
}

/// `parseDoubleWithoutPoint(chance, "0", 6)`: the decimal times 10^6, its
/// integer part truncated to 32 bits (`BigDecimal.intValue`). Malformed reads
/// as 0, with Java's warning.
pub(crate) fn parse_chance(v: Option<&str>) -> i32 {
    let Some(v) = v.filter(|v| !v.is_empty()) else {
        return 0;
    };
    let parsed = (|| {
        let (num, exp) = match v.find(['e', 'E']) {
            Some(i) => (&v[..i], v[i + 1..].parse::<i32>().ok()?),
            None => (v, 0),
        };
        let (neg, num) = match num.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, num.strip_prefix('+').unwrap_or(num)),
        };
        let (int, frac) = num.split_once('.').unwrap_or((num, ""));
        if int.is_empty() && frac.is_empty()
            || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let mut mantissa: i128 = 0;
        for c in int.chars().chain(frac.chars()) {
            mantissa = mantissa
                .wrapping_mul(10)
                .wrapping_add(i128::from(c as u8 - b'0'));
        }
        let shift = CHANCE_DIGITS as i32 + exp - frac.len() as i32;
        let mut value = mantissa;
        if shift >= 0 {
            for _ in 0..shift {
                value = value.wrapping_mul(10);
            }
        } else {
            for _ in 0..-shift {
                value /= 10;
            }
        }
        Some(if neg { -value } else { value } as i32)
    })();
    parsed.unwrap_or_else(|| {
        warn!("UniqueGacha: Value parse error, value type: double, input data: {v}");
        0
    })
}

fn steps_to_guaranteed(world: &World, oid: i32) -> i32 {
    let progress = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(ROLL_COUNT_VAR, 0));
    world.unique_gacha.guarantee_roll - progress
}

fn currency_count(world: &World, oid: i32) -> i64 {
    inventory::count_of(world, oid, world.unique_gacha.currency_item_id)
}

/// `HashMap<Integer, Long>`'s iteration order: by bucket, then insertion.
fn java_map_order(entries: &[(i32, i64)]) -> Vec<(i32, i64)> {
    let mut cap = 16usize;
    while entries.len() > cap * 3 / 4 {
        cap *= 2;
    }
    let bucket = |k: i32| {
        let h = k as u32;
        ((h ^ (h >> 16)) as usize) & (cap - 1)
    };
    let mut out = entries.to_vec();
    out.sort_by_key(|&(k, _)| bucket(k));
    out
}

/// `ExUniqueGachaOpen`: `(fullInfo, openMode)`.
pub(crate) fn handle_open(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(full_info), Some(open_mode)) = (r.read_u8(), r.read_u8()) else {
        return;
    };
    handle_open_at(
        world,
        client_id,
        full_info,
        open_mode,
        commons::util::now_millis(),
    );
}

pub(crate) fn handle_open_at(
    world: &mut World,
    client_id: u32,
    full_info: u8,
    open_mode: u8,
    now: i64,
) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    ensure_started(world);
    let g = &world.unique_gacha;
    let view = |r: &GachaItem| (r.rank, r.item_id, r.count, r.chance);
    let full = full_info == 1;
    let visible: Vec<_> = if full {
        g.visible.iter().map(view).collect()
    } else {
        Vec::new()
    };
    let rewards: Vec<_> = if full {
        g.rewards.iter().flatten().map(view).collect()
    } else {
        Vec::new()
    };
    let costs = java_map_order(&g.game_costs);
    let pkt = sp::unique_gacha_open(&sp::GachaOpenView {
        open_mode,
        full_info,
        currency_count: currency_count(world, oid),
        steps_to_guaranteed: steps_to_guaranteed(world, oid),
        remaining_time: ((g.active_until - now) / 1000) as i32,
        show_probability: g.show_probability,
        visible: &visible,
        total_reward_count: g.total_reward_count,
        rewards: &rewards,
        currency_item_id: g.currency_item_id,
        game_costs: &costs,
    });
    helpers::send_to_player(world, oid, pkt);
}

/// `ExUniqueGachaGame`: roll `count` times.
pub(crate) fn handle_game(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(count) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    ensure_started(world);
    let Some((rewards, rare)) =
        try_to_roll(world, client_id, oid, count, commons::util::now_millis())
    else {
        return;
    };
    let shown: Vec<_> = rewards
        .iter()
        .map(|r| (r.rank, r.item_id, r.count))
        .collect();
    let game = sp::unique_gacha_game(
        !rewards.is_empty(),
        currency_count(world, oid),
        steps_to_guaranteed(world, oid),
        rare,
        &shown,
    );
    helpers::send_to_player(world, oid, game);
    let added: Vec<_> = rewards.iter().map(|r| (r.item_id, r.count)).collect();
    helpers::send_to_player(world, oid, sp::unique_gacha_inven_add_item(&added));
}

/// `checkRequirements`.
fn can_roll(world: &World, oid: i32, count: i32) -> bool {
    let g = &world.unique_gacha;
    if world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .is_some_and(|v| v.get_bool(LOCK_VAR, false))
    {
        return false;
    }
    let Some(&(_, cost)) = g.game_costs.iter().find(|(n, _)| *n == count) else {
        return false;
    };
    if !world.objects.has_component::<Inventory>(&oid)
        || !inventory::can_manipulate(world, oid, g.currency_item_id)
        || currency_count(world, oid) < cost
    {
        return false;
    }
    g.warehouses
        .get(&oid)
        .is_some_and(|w| w.len() < MAX_WAREHOUSE)
}

/// `tryToRoll`: the rewards and whether one is rare; `None` where Java
/// throws.
fn try_to_roll(
    world: &mut World,
    client_id: u32,
    oid: i32,
    count: i32,
    now: i64,
) -> Option<(Vec<GachaItem>, bool)> {
    if !can_roll(world, oid, count) {
        return Some((Vec::new(), false));
    }
    let cost = world
        .unique_gacha
        .game_costs
        .iter()
        .find(|(n, _)| *n == count)
        .map_or(0, |c| c.1);
    let currency = world.unique_gacha.currency_item_id;
    // `removeCurrency` repeats the inventory-block test `checkRequirements`
    // already passed.
    if inventory::can_manipulate(world, oid, currency)
        && inventory::count_of(world, oid, currency) > 0
    {
        inventory::destroy_item_by_item_id(world, client_id, oid, currency, cost, true);
    }
    let mut progress = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(ROLL_COUNT_VAR, 0));
    let mut rare = false;
    let mut rewards = Vec::new();
    let mut finished = true;
    for roll in 0..count {
        progress += 1;
        let guaranteed = progress >= world.unique_gacha.guarantee_roll;
        if guaranteed {
            progress = 0;
        }
        let rank = random_rank(world, guaranteed);
        let Some(item) = random_reward(world, rank) else {
            finished = false;
            break;
        };
        rare = rare || item.rank == RANK_SR || item.rank == RANK_UR;
        add_to_warehouse(world, oid, &item);
        rewards.push(item);
        world.unique_gacha.history.entry(oid).or_default().push((
            GachaHistoryRow {
                char_id: oid,
                item_id: item.item_id,
                count: item.count,
                enchant: item.enchant,
                rank: item.rank,
                receive_time: now / 1000 * 1000 + i64::from(roll),
            },
            false,
        ));
    }
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
        if finished {
            vars.set_int(ROLL_COUNT_VAR, progress);
        }
        vars.remove(LOCK_VAR);
    }
    store_warehouse(world, oid);
    finished.then_some((rewards, rare))
}

/// `randomRank`.
fn random_rank(world: &World, guaranteed: bool) -> i32 {
    let g = &world.unique_gacha;
    let roll = world.roll(g.total_chance.wrapping_add(1));
    let ur = g.reward_chance[0];
    if (guaranteed && world.roll(101) <= 10) || roll <= ur {
        RANK_UR
    } else if guaranteed || roll <= ur.wrapping_add(g.reward_chance[1]) {
        RANK_SR
    } else {
        RANK_R
    }
}

/// `getRandomReward`.
fn random_reward(world: &World, rank: i32) -> Option<GachaItem> {
    let list = &world.unique_gacha.rewards[rank_index(rank)];
    if list.is_empty() {
        return None;
    }
    let total = list.iter().fold(0i32, |s, r| s.wrapping_add(r.chance));
    let index = world.roll(total.wrapping_add(1));
    let mut cumulative = 0i32;
    for item in list {
        cumulative = cumulative.wrapping_add(item.chance);
        if index < cumulative {
            return Some(*item);
        }
    }
    None
}

/// `addItemToTemporaryWarehouse`.
fn add_to_warehouse(world: &mut World, oid: i32, reward: &GachaItem) {
    let Some(stackable) = world
        .data
        .item_data
        .get(reward.item_id)
        .map(|t| t.is_stackable)
    else {
        return;
    };
    if stackable {
        container_add(world, oid, reward.item_id, reward.count, true);
    } else {
        for _ in 0..reward.count {
            if !container_add(world, oid, reward.item_id, reward.count, false) {
                break;
            }
        }
    }
}

/// `ItemContainer.addItem(itemId, count)` on the warehouse: merge into a
/// stack, else one instance (stackable), `count` instances, or one with
/// `MultipleItemDrop` off.
fn container_add(world: &mut World, oid: i32, item_id: i32, count: i64, stackable: bool) -> bool {
    let multiple = world.cfg.general.multiple_item_drop;
    let Some(list) = world.unique_gacha.warehouses.get_mut(&oid) else {
        return false;
    };
    if stackable && let Some(item) = list.iter_mut().find(|i| i.item_id == item_id) {
        item.count += count;
        return true;
    }
    let mut created = false;
    let mut i = 0;
    while i < count {
        let Some(new_oid) = world.alloc_object_id() else {
            break;
        };
        let amount = if stackable { count } else { 1 };
        if let Some(list) = world.unique_gacha.warehouses.get_mut(&oid) {
            list.push(ItemInstance::detached(new_oid, item_id, amount, 0));
        }
        created = true;
        if stackable || !multiple {
            break;
        }
        i += 1;
    }
    created
}

/// `ExUniqueGachaInvenItemList`: the warehouse, 150 to a page.
pub(crate) fn handle_inven_item_list(world: &mut World, client_id: u32, body: &[u8]) {
    if PacketReader::new(body).read_u8().is_none() {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    ensure_started(world);
    let items: Vec<(i32, i64)> = world
        .unique_gacha
        .warehouses
        .get(&oid)
        .map(|w| w.iter().map(|i| (i.item_id, i.count)).collect())
        .unwrap_or_default();
    let pages = items.len() / PER_PAGE;
    for i in 0..=pages {
        let page = &items[(i * PER_PAGE).min(items.len())..((i + 1) * PER_PAGE).min(items.len())];
        helpers::send_to_player(
            world,
            oid,
            sp::unique_gacha_inven_item_list(i as i32 + 1, pages as i32 + 1, page),
        );
    }
}

/// `ExUniqueGachaInvenGetItem`: `(item id, count)` pairs to withdraw.
pub(crate) fn handle_inven_get_item(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(size) = r.read_i32() else {
        return;
    };
    let mut requested = Vec::new();
    // A negative size throws in Java's `new ArrayList<>(size)`.
    if size < 0 {
        return;
    }
    for _ in 0..size {
        let (Some(id), Some(count)) = (r.read_i32(), r.read_i64()) else {
            return;
        };
        requested.push((id, count));
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    ensure_started(world);
    if let Some(ok) = withdraw(world, oid, &requested) {
        helpers::send_to_player(world, oid, sp::unique_gacha_inven_get_item(ok));
    }
}

/// `receiveItemsFromTemporaryWarehouse`; `None` where Java throws.
fn withdraw(world: &mut World, oid: i32, requested: &[(i32, i64)]) -> Option<bool> {
    let Some(list) = world.unique_gacha.warehouses.get(&oid) else {
        return Some(false);
    };
    if !world.objects.has_component::<Inventory>(&oid) {
        return Some(false);
    }
    let stackable_of = |id: i32| world.data.item_data.get(id).map(|t| t.is_stackable);
    for &(id, count) in requested {
        match stackable_of(id) {
            None => return Some(false),
            Some(true) => {
                let item = list.iter().find(|i| i.item_id == id)?;
                if item.count < count {
                    return Some(false);
                }
            }
            Some(false) => {
                let n = list.iter().filter(|i| i.item_id == id).count();
                if n == 0 || (n as i64) < count {
                    return Some(false);
                }
            }
        }
    }
    for &(id, count) in requested {
        let stackable = world.data.item_data.get(id).is_some_and(|t| t.is_stackable);
        let moved: Vec<i32> = world.unique_gacha.warehouses[&oid]
            .iter()
            .filter(|i| i.item_id == id)
            .take(if stackable { 1 } else { usize::MAX })
            .map(|i| i.object_id)
            .collect();
        for object_id in moved {
            transfer(world, oid, object_id, if stackable { count } else { 1 });
        }
    }
    inventory::send_inventory_item_list(world, oid);
    store_warehouse(world, oid);
    Some(true)
}

/// `ItemContainer.transferItem` from the warehouse to the inventory: the
/// whole instance keeps its object id, a part gets a new one.
fn transfer(world: &mut World, oid: i32, object_id: i32, count: i64) {
    let Some(list) = world.unique_gacha.warehouses.get_mut(&oid) else {
        return;
    };
    let Some(pos) = list.iter().position(|i| i.object_id == object_id) else {
        return;
    };
    let count = count.min(list[pos].count);
    if count <= 0 {
        return;
    }
    let item = list[pos];
    let target_oid = if count == item.count {
        list.remove(pos);
        item.object_id
    } else {
        list[pos].count -= count;
        match world.alloc_object_id() {
            Some(id) => id,
            None => return,
        }
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
        inv.insert_instance(
            &world.data.item_data,
            target_oid,
            item.item_id,
            count,
            item.enchant_level,
            item.mana_left,
        );
    }
}

/// `ExUniqueGachaHistory`.
pub(crate) fn handle_history(world: &mut World, client_id: u32, body: &[u8]) {
    if PacketReader::new(body).read_u8().is_none() {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    ensure_started(world);
    let now_secs = commons::util::now_millis() / 1000;
    let entries: Vec<_> = world
        .unique_gacha
        .history
        .get(&oid)
        .map(|l| {
            l.iter()
                .map(|(r, _)| {
                    (
                        r.rank,
                        r.item_id,
                        r.count,
                        (now_secs - r.receive_time / 1000) as i32,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    helpers::send_to_player(world, oid, sp::unique_gacha_history(&entries));
}
