//! Trading rows: offline traders, freight, buy-list stock, the manor and
//! item auctions.

use crate::{
    CommissionItemRow, DbCommand, DbEvent, EventTx, ManorRow, delete, insert, item_row_model,
    store_item_extras, update_by_id, upsert, warn_err,
};
use commons::number::ToNumber;
use data::model::char_data::ItemRow;
use data::model::manor::{CropProcure, SeedProduction};
use entities::entity::{
    buylists, castle_manor_procure, castle_manor_production, character_offline_trade,
    character_offline_trade_items, commission_items, item_auction, item_auction_bid, items,
};
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::InsertCommissionItem { row } => insert_commission_item(db, row).await,
        DbCommand::DeleteCommissionItem {
            commission_id,
            object_id,
        } => {
            // An id the column cannot hold was never written.
            if let Ok(id) = i32::try_from(commission_id) {
                let row = commission_items::Entity::delete_by_id(id);
                warn_err(row.exec(db).await);
            }
            let item = [
                items::Column::ObjectId.eq(object_id),
                items::Column::Loc.eq("COMMISSION"),
            ];
            delete::<items::Entity>(db, item).await
        }
        DbCommand::SaveBuyListStock {
            list_id,
            item_id,
            count,
            next_restock_time,
        } => {
            let row = buylists::Model {
                buylist_id: list_id,
                item_id,
                count,
                next_restock_time,
            };
            upsert(db, row).await
        }
        DbCommand::AddFreightItems {
            owner_id,
            items,
            stackable,
            max_slots,
            sender_id,
            fee,
        } => {
            return add_freight_items(
                db, event_tx, owner_id, items, stackable, max_slots, sender_id, fee,
            )
            .await;
        }
        DbCommand::StoreOfflineTrader {
            char_id,
            time,
            store_type,
            title,
            items,
        } => return store_offline_trader(db, char_id, time, store_type, title, items).await,
        DbCommand::ClearOfflineTrader { char_id } => {
            return clear_offline_trader(db, char_id).await;
        }
        DbCommand::StoreManor {
            castle_id,
            production,
            procure,
        } => return store_manor(db, castle_id, production, procure).await,
        DbCommand::LoadFreightPreview { client_id, char_id } => {
            load_freight_preview(db, event_tx, client_id, char_id).await
        }
        DbCommand::StoreOfflineItems {
            owner_id,
            loc,
            items,
        } => return super::store_items_at(db, owner_id, (loc, 0), &items).await,
        // `LongTimeEvent.destroyItemsOnEnd`'s row delete.
        DbCommand::DeleteItemsByItemId { item_id } => {
            delete::<items::Entity>(db, [items::Column::ItemId.eq(item_id)]).await
        }
        // `CastleManager.removeCirclet`'s offline branch: `DELETE FROM items
        // WHERE owner_id = ? and item_id = ?`.
        DbCommand::DeleteOwnerItemsByItemId { owner_id, item_id } => {
            let rows = [
                items::Column::OwnerId.eq(owner_id),
                items::Column::ItemId.eq(item_id),
            ];
            delete::<items::Entity>(db, rows).await
        }
        DbCommand::StoreItemAuction {
            auction_id,
            instance_id,
            auction_item_id,
            starting_time,
            ending_time,
            state_id,
        } => {
            let row = item_auction::Model {
                auction_id,
                instance_id,
                auction_item_id,
                starting_time,
                ending_time,
                auction_state_id: state_id.into(),
            };
            upsert(db, row).await
        }
        DbCommand::StoreItemAuctionBid {
            auction_id,
            player_obj_id,
            bid,
        } => {
            let row = item_auction_bid::Model {
                auction_id,
                player_obj_id,
                player_bid: bid,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteItemAuctionBid {
            auction_id,
            player_obj_id,
        } => {
            let row = item_auction_bid::Entity::delete_by_id((auction_id, player_obj_id));
            row.exec(db).await.map(drop)
        }
        DbCommand::DeleteItemAuction { auction_id } => {
            let row = item_auction::Entity::delete_by_id(auction_id);
            warn_err(row.exec(db).await);
            let bids = [item_auction_bid::Column::AuctionId.eq(auction_id)];
            delete::<item_auction_bid::Entity>(db, bids).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-commerce command here"),
    };
    warn_err(written);
}

/// The rows of `owner_id`'s freight.
async fn freight_rows(db: &DatabaseConnection, owner_id: i32) -> Result<Vec<items::Model>, DbErr> {
    items::Entity::find()
        .filter(items::Column::OwnerId.eq(owner_id))
        .filter(items::Column::Loc.eq("FREIGHT"))
        .all(db)
        .await
}

/// An unread table gives no preview; the send then falls back on the check
/// [`add_freight_items`] makes against the rows.
async fn load_freight_preview(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_id: i32,
) -> Result<(), DbErr> {
    let rows = freight_rows(db, char_id).await?;
    let _ = event_tx.send(DbEvent::FreightPreviewLoaded {
        client_id,
        char_id,
        item_ids: rows.into_iter().map(|r| r.item_id.unwrap_or(0)).collect(),
    });
    Ok(())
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
async fn add_freight_items(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    owner_id: i32,
    items: Vec<ItemRow>,
    stackable: Vec<i32>,
    max_slots: i32,
    sender_id: i32,
    fee: i64,
) {
    let held = match freight_rows(db, owner_id).await {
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
        if it.item_id == data::item_data::ADENA_ID {
            continue;
        }
        if !stackable.contains(&it.item_id) {
            slots += it.count.max(1);
        } else if !stacks.contains_key(&it.item_id) {
            slots += 1;
        }
    }
    if held.len().to_i64() + slots > i64::from(max_slots) {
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
            let grown = [(items::Column::Count, (*count).into())];
            warn_err(update_by_id::<items::Entity>(db, *object_id, grown).await);
            continue;
        }
        let row = item_row_model(owner_id, &it, Some(("FREIGHT", 0)));
        warn_err(insert(db, row).await);
        if stackable.contains(&it.item_id) {
            stacks.insert(it.item_id, (it.object_id, it.count));
        }
        inserted.push(it);
    }
    warn_err(store_item_extras(db, &inserted).await);
}

async fn store_offline_trader(
    db: &DatabaseConnection,
    char_id: i32,
    time: i64,
    store_type: i32,
    title: String,
    items: Vec<(i32, i64, i64)>,
) {
    // Java rewrites both tables for this trader (`onTransaction`
    // clears the item rows first, then re-inserts).
    clear_offline_trader(db, char_id).await;
    let row = character_offline_trade::Model {
        char_id,
        time,
        r#type: store_type,
        title: Some(title),
    };
    warn_err(insert(db, row).await);
    for (item, count, price) in items {
        let row = character_offline_trade_items::Model {
            char_id,
            item,
            count,
            price,
        };
        warn_err(insert(db, row).await);
    }
}

async fn clear_offline_trader(db: &DatabaseConnection, char_id: i32) {
    use character_offline_trade as shop;
    use character_offline_trade_items as lines;
    warn_err(delete::<lines::Entity>(db, [lines::Column::CharId.eq(char_id)]).await);
    warn_err(delete::<shop::Entity>(db, [shop::Column::CharId.eq(char_id)]).await);
}

async fn store_manor(
    db: &DatabaseConnection,
    castle_id: i32,
    production: Vec<ManorRow<SeedProduction>>,
    procure: Vec<ManorRow<CropProcure>>,
) {
    let old = [castle_manor_production::Column::CastleId.eq(castle_id)];
    warn_err(delete::<castle_manor_production::Entity>(db, old).await);
    for r in production {
        let row = castle_manor_production::Model {
            castle_id: r.castle_id,
            seed_id: r.line.seed_id,
            amount: r.line.amount.to_i32(),
            start_amount: r.line.start_amount.to_i32(),
            price: r.line.price.to_i32(),
            next_period: i32::from(r.next_period),
        };
        warn_err(insert(db, row).await);
    }
    let old = [castle_manor_procure::Column::CastleId.eq(castle_id)];
    warn_err(delete::<castle_manor_procure::Entity>(db, old).await);
    for r in procure {
        let row = castle_manor_procure::Model {
            castle_id: r.castle_id,
            crop_id: r.line.crop_id,
            amount: r.line.amount.to_i32(),
            start_amount: r.line.start_amount.to_i32(),
            price: r.line.price.to_i32(),
            reward_type: r.line.reward_type,
            next_period: i32::from(r.next_period),
        };
        warn_err(insert(db, row).await);
    }
}

async fn insert_commission_item(
    db: &DatabaseConnection,
    row: CommissionItemRow,
) -> Result<(), DbErr> {
    // Before the item moves: without its listing it could not be found again.
    let commission_id = i32::try_from(row.commission_id)
        .map_err(|e| DbErr::Custom(format!("commission id {}: {e}", row.commission_id)))?;
    let item = std::slice::from_ref(&row.item);
    super::store_items_at(db, row.owner_id, ("COMMISSION", 0), item).await;
    let listing = commission_items::Model {
        commission_id,
        item_object_id: row.item.object_id,
        price_per_unit: row.price_per_unit,
        start_time: commons::util::format_datetime(row.start_millis),
        duration_in_days: row.duration_days,
        discount_in_percentage: row.discount_percent,
    };
    insert(db, listing).await
}
