//! Offline traders, buy-list stock and item auctions.

use super::super::CharData;
use super::character_load::load_character;
use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use tracing::warn;

/// One row of `character_offline_trade` with its `character_offline_trade_items`
/// lines and the full character behind it.
#[derive(Debug, Clone)]
pub struct OfflineTraderRow {
    pub char: CharData,
    /// `time` — when the shop first went offline.
    pub time: i64,
    /// `type` — a `PrivateStoreType` id.
    pub store_type: i32,
    pub title: String,
    /// `(item, count, price)` — see [`DbCommand::StoreOfflineTrader`].
    pub items: Vec<(i32, i64, i64)>,
}
pub(crate) async fn load_item_auctions(
    db: &DatabaseConnection,
) -> (i32, Vec<crate::model::item_auction::ItemAuction>) {
    use crate::model::item_auction::{AuctionState, ItemAuction, ItemAuctionBid};

    let mut auctions: Vec<ItemAuction> = entity::item_auction::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            let state = AuctionState::from_state_id(row.auction_state_id as i8)?;
            Some(ItemAuction::new(
                row.auction_id,
                row.instance_id,
                row.auction_item_id,
                row.starting_time,
                row.ending_time,
                state,
            ))
        })
        .collect();

    // Attach each auction's bids.
    for bid in entity::item_auction_bid::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
    {
        if let Some(a) = auctions.iter_mut().find(|a| a.auction_id == bid.auction_id) {
            a.bids.push(ItemAuctionBid {
                player_obj_id: bid.player_obj_id,
                last_bid: bid.player_bid,
            });
        }
    }

    let next_id = auctions.iter().map(|a| a.auction_id).max().unwrap_or(0) + 1;
    (next_id, auctions)
}
/// `LOAD_OFFLINE_STATUS` + `LOAD_OFFLINE_ITEMS`, joined per trader. A row whose
/// character no longer exists is dropped (Java's `Player.load` returning null
/// lands in its catch block).
pub(crate) async fn load_offline_traders(db: &DatabaseConnection) -> Vec<OfflineTraderRow> {
    let rows = entity::character_offline_trade::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    let mut out = Vec::new();
    for row in rows {
        let items = entity::character_offline_trade_items::Entity::find()
            .filter(entity::character_offline_trade_items::Column::CharId.eq(row.char_id))
            .all(db)
            .await
            .unwrap_or_default();
        let Some(char) = load_character(db, row.char_id).await else {
            warn!(
                "DB thread: offline shop for missing character {}; skipped.",
                row.char_id
            );
            continue;
        };
        out.push(OfflineTraderRow {
            char,
            time: row.time,
            store_type: row.r#type,
            title: row.title.unwrap_or_default(),
            items: items
                .into_iter()
                .map(|i| (i.item, i.count, i.price))
                .collect(),
        });
    }
    out
}
/// One offline player to restore: the character and its
/// `character_offline_play` `(type, id)` entries.
#[derive(Debug, Clone)]
pub struct OfflinePlayRow {
    pub char: CharData,
    pub entries: Vec<(i32, i32)>,
}

/// `restoreOfflinePlayers`' reads: `LOAD_PLAYER_IDS` and each character's
/// `LOAD_PLAYER` rows, then `LOAD_GROUP_LEADER_IDS` with each leader's
/// `LOAD_GROUP_MEMBERS` `(charId, type)`. A character that no longer exists
/// is dropped, as `Player.load` failing lands in Java's catch block.
pub(crate) async fn load_offline_players(
    db: &DatabaseConnection,
) -> (Vec<OfflinePlayRow>, Vec<(i32, Vec<(i32, i32)>)>) {
    use models::sea_orm::QueryOrder;
    let rows = entity::character_offline_play::Entity::find()
        .order_by_asc(entity::character_offline_play::Column::CharId)
        .all(db)
        .await
        .unwrap_or_default();
    let mut players: Vec<OfflinePlayRow> = Vec::new();
    let mut char_ids: Vec<i32> = rows.iter().map(|r| r.char_id).collect();
    char_ids.dedup();
    for char_id in char_ids {
        let Some(char) = load_character(db, char_id).await else {
            warn!("DB thread: offline player for missing character {char_id}; skipped.");
            continue;
        };
        let entries = rows
            .iter()
            .filter(|r| r.char_id == char_id)
            .map(|r| (r.r#type, r.id))
            .collect();
        players.push(OfflinePlayRow { char, entries });
    }
    let members = entity::character_offline_play_group::Entity::find()
        .order_by_asc(entity::character_offline_play_group::Column::LeaderId)
        .all(db)
        .await
        .unwrap_or_default();
    let mut groups: Vec<(i32, Vec<(i32, i32)>)> = Vec::new();
    for m in members {
        match groups.last_mut() {
            Some((leader, list)) if *leader == m.leader_id => list.push((m.char_id, m.r#type)),
            _ => groups.push((m.leader_id, vec![(m.char_id, m.r#type)])),
        }
    }
    (players, groups)
}

/// `ClanTable`'s boot restore: every `clan_data` row + its member roster
/// from `characters WHERE clanid=?` (Java `Clan.restore`).
/// `SELECT * FROM buylists` — the stock counters `BuyListData.load` restores
/// after parsing the XML. Rows for lists or items the datapack no longer
/// declares are dropped on the game thread, where the lists are.
pub(crate) async fn load_buy_list_stock(db: &DatabaseConnection) -> Vec<(i32, i32, i64, i64)> {
    entity::buylists::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.buylist_id, r.item_id, r.count, r.next_restock_time))
        .collect()
}

/// `PrivateStoreHistoryManager.restore`: every `item_transaction_history`
/// row, in the table's order.
pub(crate) async fn load_item_transactions(
    db: &DatabaseConnection,
) -> Vec<super::super::ItemTransactionRow> {
    entity::item_transaction_history::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| super::super::ItemTransactionRow {
            created_time: r.created_time,
            item_id: r.item_id,
            transaction_type: r.transaction_type,
            enchant_level: r.enchant_level,
            price: r.price,
            count: r.count,
        })
        .collect()
}

/// `UniqueGachaManager.restoreGachaHistory`: `ORDER BY receive_time ASC
/// LIMIT 110`, over every character (Java's quirk: the oldest 110 rolls of
/// the whole server, not each character's latest). A null column reads 0,
/// as `ResultSet.getInt` does.
/// `PartyMatchingHistoryTable`'s `ORDER BY id DESC LIMIT 100`.
pub(crate) async fn load_party_matching_history(db: &DatabaseConnection) -> Vec<(String, String)> {
    use entity::party_matching_history::{Column, Entity};
    use models::sea_orm::{QueryOrder, QuerySelect};
    Entity::find()
        .order_by_desc(Column::Id)
        .limit(100)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.title.unwrap_or_default(), r.leader.unwrap_or_default()))
        .collect()
}

pub(crate) async fn load_gacha_history(
    db: &DatabaseConnection,
) -> Vec<super::super::GachaHistoryRow> {
    use entity::character_gacha_history::{Column, Entity};
    use models::sea_orm::{QueryOrder, QuerySelect};
    Entity::find()
        .order_by_asc(Column::ReceiveTime)
        .limit(110)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| super::super::GachaHistoryRow {
            char_id: r.char_id,
            item_id: r.item_id.unwrap_or(0),
            count: r.item_count.unwrap_or(0),
            enchant: r.item_enchant.unwrap_or(0),
            rank: r.item_rank.unwrap_or(0),
            receive_time: r.receive_time,
        })
        .collect()
}

/// `LeonasDungeonManager.restoreDungeonRankingFromDatabase`, plus each
/// ranked character's level (`CharInfoTable.getLevelById`; 0 for a deleted
/// character).
pub(crate) async fn load_leonas_ranking(db: &DatabaseConnection) -> Vec<(i32, i32, i32)> {
    let rows = entity::leonas_dungeon_ranking::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let level = entity::characters::Entity::find_by_id(r.char_id)
            .one(db)
            .await
            .ok()
            .flatten()
            .and_then(|c| c.level)
            .unwrap_or(0);
        out.push((r.char_id, r.points, level));
    }
    out
}

/// `ClanDungeonRankingManager.restoreDungeonRankingFromDatabase`, plus each
/// ranked character's class, race, level and clan for the ranking list.
pub(crate) async fn load_clan_dungeon_ranking(
    db: &DatabaseConnection,
) -> Vec<crate::db::ClanDungeonRankingRow> {
    let rows = entity::clan_dungeon_ranking::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let c = entity::characters::Entity::find_by_id(r.char_id)
            .one(db)
            .await
            .ok()
            .flatten();
        out.push(crate::db::ClanDungeonRankingRow {
            char_id: r.char_id,
            points: r.points,
            class_id: c.as_ref().and_then(|c| c.classid).unwrap_or(0),
            race: c.as_ref().and_then(|c| c.race).unwrap_or(0),
            level: c.as_ref().and_then(|c| c.level).unwrap_or(0),
            clan_id: c.as_ref().and_then(|c| c.clanid).unwrap_or(0),
        });
    }
    out
}

/// `BlackCouponManager.restorePlayerRecords`' select, in key order.
pub(crate) async fn load_black_coupon(
    db: &DatabaseConnection,
    owner_id: i32,
) -> Vec<super::super::BlackCouponRow> {
    use entity::black_coupon::{Column, Entity};
    use models::sea_orm::QueryOrder;
    Entity::find()
        .filter(Column::OwnerId.eq(owner_id))
        .order_by_asc(Column::ItemId)
        .order_by_asc(Column::EnchantLevel)
        .order_by_asc(Column::AddTime)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| super::super::BlackCouponRow {
            owner_id: r.owner_id,
            item_id: r.item_id,
            enchant_level: r.enchant_level,
            add_time: r.add_time,
        })
        .collect()
}

/// `GachaWarehouse.restore`: the owner's `GACHA` items.
pub(crate) async fn load_gacha_warehouse(
    db: &DatabaseConnection,
    owner_id: i32,
) -> Vec<super::super::ItemRow> {
    let items = entity::items::Entity::find()
        .filter(entity::items::Column::OwnerId.eq(owner_id))
        .filter(entity::items::Column::Loc.eq("GACHA"))
        .all(db)
        .await
        .unwrap_or_default();
    super::character_load::item_rows(db, items).await
}

/// `MableGameData.load`: every `mable_game` row.
pub(crate) async fn load_mable_game(db: &DatabaseConnection) -> Vec<super::super::MableRow> {
    entity::mable_game::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| super::super::MableRow {
            account_name: r.account_name,
            round: r.round,
            current_cell_id: r.current_cell_id,
            remain_common_dice: r.remain_common_dice,
            remain_prison_rolls: r.remain_prison_rolls,
        })
        .collect()
}

/// `RevengeHistoryManager`'s constructor: every `character_revenge_history`
/// row, in the table's order. A `type` past the enum is clamped, where Java
/// throws and stops loading.
pub(crate) async fn load_revenge_history(
    db: &DatabaseConnection,
) -> Vec<(i32, super::super::RevengeRow)> {
    use super::super::{RevengePlayer, RevengeRow};
    entity::character_revenge_history::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            (
                r.char_id,
                RevengeRow {
                    kind: r.r#type.clamp(0, 2),
                    killer: RevengePlayer {
                        name: r.killer_name.unwrap_or_default(),
                        clan: r.killer_clan.unwrap_or_default(),
                        level: r.killer_level,
                        race: r.killer_race,
                        class_id: r.killer_class,
                    },
                    victim: RevengePlayer {
                        name: r.victim_name.unwrap_or_default(),
                        clan: r.victim_clan.unwrap_or_default(),
                        level: r.victim_level,
                        race: r.victim_race,
                        class_id: r.victim_class,
                    },
                    shared: r.shared != 0,
                    show_location_remaining: r.show_location_remaining,
                    teleport_remaining: r.teleport_remaining,
                    shared_teleport_remaining: r.shared_teleport_remaining,
                    kill_time: r.kill_time,
                    share_time: r.share_time,
                },
            )
        })
        .collect()
}

/// `WorldExchangeManager.firstLoad`: every `world_exchange_items` row and
/// every `loc = 'EXCHANGE'` item.
pub(crate) async fn load_world_exchange(
    db: &DatabaseConnection,
) -> (
    Vec<super::super::WorldExchangeRow>,
    Vec<super::super::ItemRow>,
) {
    let rows = entity::world_exchange_items::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| super::super::WorldExchangeRow {
            world_exchange_id: i64::from(r.world_exchange_id),
            item_object_id: r.item_object_id,
            item_status: r.item_status,
            category_id: r.category_id,
            price: r.price,
            old_owner_id: r.old_owner_id,
            start_time: r.start_time,
            end_time: r.end_time,
        })
        .collect();
    let items = entity::items::Entity::find()
        .filter(entity::items::Column::Loc.eq("EXCHANGE"))
        .all(db)
        .await
        .unwrap_or_default();
    (rows, super::character_load::item_rows(db, items).await)
}
