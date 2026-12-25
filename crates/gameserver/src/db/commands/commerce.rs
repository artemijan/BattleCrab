//! Trading rows: offline traders, freight, buy-list stock, the manor and
//! item auctions.

use super::super::DbCommand;
use super::super::DbEvent;
use super::super::EventTx;
use super::super::ManorProcureRow;
use super::super::ManorProductionRow;
use super::super::item_row_model;
use super::super::item_row_upsert;
use super::super::warn_err;
use crate::model::char_data::ItemRow;
use models::entity;
use models::sea_orm::ActiveValue::Set;
use models::sea_orm::DatabaseConnection;
use models::sea_orm::sea_query::OnConflict;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    match cmd {
        DbCommand::InsertCommissionItem { row } => insert_commission_item(db, row).await,
        DbCommand::DeleteCommissionItem {
            commission_id,
            object_id,
        } => delete_commission_item(db, commission_id, object_id).await,
        DbCommand::SaveBuyListStock {
            list_id,
            item_id,
            count,
            next_restock_time,
        } => save_buy_list_stock(db, list_id, item_id, count, next_restock_time).await,
        DbCommand::AddFreightItems {
            owner_id,
            items,
            stackable,
            max_slots,
            sender_id,
            fee,
        } => {
            add_freight_items(
                db, event_tx, owner_id, items, stackable, max_slots, sender_id, fee,
            )
            .await
        }
        DbCommand::StoreOfflineTrader {
            char_id,
            time,
            store_type,
            title,
            items,
        } => store_offline_trader(db, char_id, time, store_type, title, items).await,
        DbCommand::ClearOfflineTrader { char_id } => clear_offline_trader(db, char_id).await,
        DbCommand::StoreManor {
            castle_id,
            production,
            procure,
        } => store_manor(db, castle_id, production, procure).await,
        DbCommand::LoadFreightPreview { client_id, char_id } => {
            load_freight_preview(db, event_tx, client_id, char_id).await
        }
        DbCommand::StoreOfflineItems {
            owner_id,
            loc,
            items,
        } => store_offline_items(db, owner_id, loc, items).await,
        DbCommand::DeleteItemsByItemId { item_id } => delete_items_by_item_id(db, item_id).await,
        DbCommand::DeleteOwnerItemsByItemId { owner_id, item_id } => {
            delete_owner_items_by_item_id(db, owner_id, item_id).await
        }
        DbCommand::StoreItemAuction {
            auction_id,
            instance_id,
            auction_item_id,
            starting_time,
            ending_time,
            state_id,
        } => {
            store_item_auction(
                db,
                auction_id,
                instance_id,
                auction_item_id,
                starting_time,
                ending_time,
                state_id,
            )
            .await
        }
        DbCommand::StoreItemAuctionBid {
            auction_id,
            player_obj_id,
            bid,
        } => store_item_auction_bid(db, auction_id, player_obj_id, bid).await,
        DbCommand::DeleteItemAuctionBid {
            auction_id,
            player_obj_id,
        } => delete_item_auction_bid(db, auction_id, player_obj_id).await,
        DbCommand::DeleteItemAuction { auction_id } => delete_item_auction(db, auction_id).await,
        DbCommand::StoreOfflineWarehouseItem {
            owner_id,
            object_id,
            item_id,
            count,
            enchant,
        } => store_offline_warehouse_item(db, owner_id, object_id, item_id, count, enchant).await,
        _ => unreachable!("`db::commands::handle` routed a non-commerce command here"),
    }
}

pub(super) async fn save_buy_list_stock(
    db: &DatabaseConnection,
    list_id: i32,
    item_id: i32,
    count: i64,
    next_restock_time: i64,
) {
    warn_err(
        entity::buylists::Entity::insert(entity::buylists::ActiveModel {
            buylist_id: Set(list_id),
            item_id: Set(item_id),
            count: Set(count),
            next_restock_time: Set(next_restock_time),
        })
        .on_conflict(
            OnConflict::columns([
                entity::buylists::Column::BuylistId,
                entity::buylists::Column::ItemId,
            ])
            .update_columns([
                entity::buylists::Column::Count,
                entity::buylists::Column::NextRestockTime,
            ])
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

/// `RequestPackageSend` to an offline recipient, against their stored
/// `FREIGHT` rows as Java's `new PlayerFreight(objectId)` restores them:
/// `PlayerFreight.validateCapacity` (`getSize() + slots <= max_slots`) with
/// the rows already there, then `ItemContainer.addItem` — a stackable
/// (`stackable` lists the item ids among `items` that stack) grows the row the
/// freight already holds, anything else is a new row.
///
/// The game thread cannot see these rows, so it has already taken the items
/// and the fee from the sender when this runs. Over the cap nothing is
/// written and [`DbEvent::FreightRefused`] hands both back.
#[allow(clippy::too_many_arguments)]
pub(super) async fn load_freight_preview(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_id: i32,
) {
    let rows = entity::items::Entity::find()
        .filter(entity::items::Column::OwnerId.eq(char_id))
        .filter(entity::items::Column::Loc.eq("FREIGHT"))
        .all(db)
        .await;
    // An unread table gives no preview; the send then falls back on the
    // check `add_freight_items` makes against the rows.
    let Ok(rows) = rows else {
        warn_err::<()>(rows.map(|_| ()));
        return;
    };
    let _ = event_tx.send(DbEvent::FreightPreviewLoaded {
        client_id,
        char_id,
        item_ids: rows.into_iter().map(|r| r.item_id.unwrap_or(0)).collect(),
    });
}

pub(super) async fn add_freight_items(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    owner_id: i32,
    items: Vec<ItemRow>,
    stackable: Vec<i32>,
    max_slots: i32,
    sender_id: i32,
    fee: i64,
) {
    let held = entity::items::Entity::find()
        .filter(entity::items::Column::OwnerId.eq(owner_id))
        .filter(entity::items::Column::Loc.eq("FREIGHT"))
        .all(db)
        .await;
    let held = match held {
        Ok(held) => held,
        Err(e) => {
            // Unread rows cannot be counted or merged into: refuse.
            warn_err::<()>(Err(e));
            let _ = event_tx.send(DbEvent::FreightRefused {
                sender_id,
                items,
                fee,
            });
            return;
        }
    };
    // The stack each stackable item id merges into: `(object_id, count)`.
    let mut stacks: rustc_hash::FxHashMap<i32, (i32, i64)> = rustc_hash::FxHashMap::default();
    for row in &held {
        if let Some(item_id) = row.item_id {
            stacks.entry(item_id).or_insert((row.object_id, row.count));
        }
    }
    // Java's slot count: adena none, a non-stackable one per unit, a
    // stackable one only when the freight does not hold the item yet.
    let mut slots = 0i64;
    for it in &items {
        if it.item_id == crate::data::item_data::ADENA_ID {
            continue;
        }
        if !stackable.contains(&it.item_id) {
            slots += it.count.max(1);
        } else if !stacks.contains_key(&it.item_id) {
            slots += 1;
        }
    }
    if held.len() as i64 + slots > i64::from(max_slots) {
        let _ = event_tx.send(DbEvent::FreightRefused {
            sender_id,
            items,
            fee,
        });
        return;
    }
    let mut inserted = Vec::new();
    for it in items {
        if stackable.contains(&it.item_id)
            && let Some((object_id, count)) = stacks.get_mut(&it.item_id)
        {
            *count = count.saturating_add(it.count);
            warn_err(
                entity::items::Entity::update_many()
                    .col_expr(entity::items::Column::Count, (*count).into())
                    .filter(entity::items::Column::ObjectId.eq(*object_id))
                    .exec(db)
                    .await,
            );
            continue;
        }
        warn_err(
            entity::items::Entity::insert(item_row_model(owner_id, &it, Some(("FREIGHT", 0))))
                .exec(db)
                .await,
        );
        if stackable.contains(&it.item_id) {
            stacks.insert(it.item_id, (it.object_id, it.count));
        }
        inserted.push(it);
    }
    warn_err(crate::db::queries::store_item_extras(db, &inserted).await);
}

pub(super) async fn store_offline_trader(
    db: &DatabaseConnection,
    char_id: i32,
    time: i64,
    store_type: i32,
    title: String,
    items: Vec<(i32, i64, i64)>,
) {
    // Java rewrites both tables for this trader (`onTransaction`
    // clears the item rows first, then re-inserts).
    warn_err(
        entity::character_offline_trade_items::Entity::delete_many()
            .filter(entity::character_offline_trade_items::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_offline_trade::Entity::delete_many()
            .filter(entity::character_offline_trade::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_offline_trade::Entity::insert(
            entity::character_offline_trade::ActiveModel {
                char_id: Set(char_id),
                time: Set(time),
                r#type: Set(store_type),
                title: Set(Some(title)),
            },
        )
        .exec(db)
        .await,
    );
    for (item, count, price) in &items {
        warn_err(
            entity::character_offline_trade_items::Entity::insert(
                entity::character_offline_trade_items::ActiveModel {
                    char_id: Set(char_id),
                    item: Set(*item),
                    count: Set(*count),
                    price: Set(*price),
                },
            )
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn clear_offline_trader(db: &DatabaseConnection, char_id: i32) {
    warn_err(
        entity::character_offline_trade_items::Entity::delete_many()
            .filter(entity::character_offline_trade_items::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_offline_trade::Entity::delete_many()
            .filter(entity::character_offline_trade::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_manor(
    db: &DatabaseConnection,
    castle_id: i32,
    production: Vec<ManorProductionRow>,
    procure: Vec<ManorProcureRow>,
) {
    warn_err(
        entity::castle_manor_production::Entity::delete_many()
            .filter(entity::castle_manor_production::Column::CastleId.eq(castle_id))
            .exec(db)
            .await,
    );
    for r in &production {
        warn_err(
            entity::castle_manor_production::Entity::insert(
                entity::castle_manor_production::ActiveModel {
                    castle_id: Set(r.castle_id),
                    seed_id: Set(r.seed_id),
                    amount: Set(r.amount as i32),
                    start_amount: Set(r.start_amount as i32),
                    price: Set(r.price as i32),
                    next_period: Set(i32::from(r.next_period)),
                },
            )
            .exec(db)
            .await,
        );
    }
    warn_err(
        entity::castle_manor_procure::Entity::delete_many()
            .filter(entity::castle_manor_procure::Column::CastleId.eq(castle_id))
            .exec(db)
            .await,
    );
    for r in &procure {
        warn_err(
            entity::castle_manor_procure::Entity::insert(
                entity::castle_manor_procure::ActiveModel {
                    castle_id: Set(r.castle_id),
                    crop_id: Set(r.crop_id),
                    amount: Set(r.amount as i32),
                    start_amount: Set(r.start_amount as i32),
                    price: Set(r.price as i32),
                    reward_type: Set(r.reward_type),
                    next_period: Set(i32::from(r.next_period)),
                },
            )
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn store_offline_items(
    db: &DatabaseConnection,
    owner_id: i32,
    loc: &str,
    items: Vec<ItemRow>,
) {
    for it in &items {
        warn_err(
            entity::items::Entity::insert(item_row_model(owner_id, it, Some((loc, 0))))
                .on_conflict(item_row_upsert())
                .exec(db)
                .await,
        );
    }
    warn_err(crate::db::queries::store_item_extras(db, &items).await);
}

pub(super) async fn store_item_auction(
    db: &DatabaseConnection,
    auction_id: i32,
    instance_id: i32,
    auction_item_id: i32,
    starting_time: i64,
    ending_time: i64,
    state_id: i8,
) {
    warn_err(
        entity::item_auction::Entity::insert(entity::item_auction::ActiveModel {
            auction_id: Set(auction_id),
            instance_id: Set(instance_id),
            auction_item_id: Set(auction_item_id),
            starting_time: Set(starting_time),
            ending_time: Set(ending_time),
            auction_state_id: Set(state_id.into()),
        })
        .on_conflict(
            OnConflict::column(entity::item_auction::Column::AuctionId)
                .update_columns([
                    entity::item_auction::Column::InstanceId,
                    entity::item_auction::Column::AuctionItemId,
                    entity::item_auction::Column::StartingTime,
                    entity::item_auction::Column::EndingTime,
                    entity::item_auction::Column::AuctionStateId,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn store_item_auction_bid(
    db: &DatabaseConnection,
    auction_id: i32,
    player_obj_id: i32,
    bid: i64,
) {
    warn_err(
        entity::item_auction_bid::Entity::insert(entity::item_auction_bid::ActiveModel {
            auction_id: Set(auction_id),
            player_obj_id: Set(player_obj_id),
            player_bid: Set(bid),
        })
        .on_conflict(
            OnConflict::columns([
                entity::item_auction_bid::Column::AuctionId,
                entity::item_auction_bid::Column::PlayerObjId,
            ])
            .update_column(entity::item_auction_bid::Column::PlayerBid)
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_item_auction_bid(
    db: &DatabaseConnection,
    auction_id: i32,
    player_obj_id: i32,
) {
    warn_err(
        entity::item_auction_bid::Entity::delete_by_id((auction_id, player_obj_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_item_auction(db: &DatabaseConnection, auction_id: i32) {
    warn_err(
        entity::item_auction::Entity::delete_by_id(auction_id)
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_auction_bid::Entity::delete_many()
            .filter(entity::item_auction_bid::Column::AuctionId.eq(auction_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_offline_warehouse_item(
    db: &DatabaseConnection,
    owner_id: i32,
    object_id: i32,
    item_id: i32,
    count: i64,
    enchant: i32,
) {
    warn_err(
        entity::items::Entity::insert(entity::items::ActiveModel {
            owner_id: Set(Some(owner_id)),
            object_id: Set(object_id),
            item_id: Set(Some(item_id)),
            count: Set(count),
            enchant_level: Set(Some(enchant)),
            loc: Set(Some("WAREHOUSE".to_string())),
            loc_data: Set(Some(0)),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(entity::items::Column::ObjectId)
                .update_columns([
                    entity::items::Column::OwnerId,
                    entity::items::Column::ItemId,
                    entity::items::Column::Count,
                    entity::items::Column::EnchantLevel,
                    entity::items::Column::Loc,
                    entity::items::Column::LocData,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn insert_commission_item(
    db: &DatabaseConnection,
    row: crate::db::CommissionItemRow,
) {
    // The item keeps its object id when a whole stack is listed, so its
    // `INVENTORY` row may still be there: overwrite it.
    warn_err(
        entity::items::Entity::insert(item_row_model(
            row.owner_id,
            &row.item,
            Some(("COMMISSION", 0)),
        ))
        .on_conflict(item_row_upsert())
        .exec(db)
        .await,
    );
    warn_err(crate::db::queries::store_item_extras(db, std::slice::from_ref(&row.item)).await);
    warn_err(
        entity::commission_items::Entity::insert(entity::commission_items::ActiveModel {
            commission_id: Set(row.commission_id as i32),
            item_object_id: Set(row.item.object_id),
            price_per_unit: Set(row.price_per_unit),
            start_time: Set(commons::util::format_datetime(row.start_millis)),
            duration_in_days: Set(row.duration_days),
            discount_in_percentage: Set(row.discount_percent),
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_commission_item(
    db: &DatabaseConnection,
    commission_id: i64,
    object_id: i32,
) {
    warn_err(
        entity::commission_items::Entity::delete_by_id(commission_id as i32)
            .exec(db)
            .await,
    );
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::ObjectId.eq(object_id))
            .filter(entity::items::Column::Loc.eq("COMMISSION"))
            .exec(db)
            .await,
    );
}

/// `CastleManager.removeCirclet`'s offline branch: `DELETE FROM items WHERE
/// owner_id = ? and item_id = ?`.
pub(super) async fn delete_owner_items_by_item_id(
    db: &DatabaseConnection,
    owner_id: i32,
    item_id: i32,
) {
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::OwnerId.eq(owner_id))
            .filter(entity::items::Column::ItemId.eq(item_id))
            .exec(db)
            .await,
    );
}

/// `LongTimeEvent.destroyItemsOnEnd`'s row delete.
pub(super) async fn delete_items_by_item_id(db: &DatabaseConnection, item_id: i32) {
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::ItemId.eq(item_id))
            .exec(db)
            .await,
    );
}
