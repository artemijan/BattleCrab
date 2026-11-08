//! Trading rows: offline traders, freight, buy-list stock, the manor and
//! item auctions.

use super::super::FreightItemRow;
use super::super::ItemRow;
use super::super::ManorProcureRow;
use super::super::ManorProductionRow;
use super::super::item_row_model;
use super::super::warn_err;
use models::entity;
use models::sea_orm::ActiveValue::Set;
use models::sea_orm::DatabaseConnection;
use models::sea_orm::sea_query::OnConflict;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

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

pub(super) async fn add_freight_items(
    db: &DatabaseConnection,
    owner_id: i32,
    items: Vec<FreightItemRow>,
) {
    for it in &items {
        warn_err(
            entity::items::Entity::insert(entity::items::ActiveModel {
                owner_id: Set(Some(owner_id)),
                object_id: Set(it.object_id),
                item_id: Set(Some(it.item_id)),
                count: Set(it.count),
                enchant_level: Set(Some(it.enchant_level)),
                loc: Set(Some("FREIGHT".to_string())),
                loc_data: Set(Some(0)),
                custom_type1: Set(Some(0)),
                custom_type2: Set(Some(0)),
                mana_left: Set(-1),
                time: Set(0),
                ..Default::default()
            })
            .exec(db)
            .await,
        );
    }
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

/// `storeOfflinePlay`: `REMOVE_PLAYER`, then one `SAVE_PLAYER` per entry.
pub(super) async fn store_offline_play(
    db: &DatabaseConnection,
    char_id: i32,
    entries: Vec<(i32, i32)>,
) {
    remove_offline_play(db, char_id).await;
    for (r#type, id) in entries {
        warn_err(
            entity::character_offline_play::Entity::insert(
                entity::character_offline_play::ActiveModel {
                    char_id: Set(char_id),
                    r#type: Set(r#type),
                    id: Set(id),
                },
            )
            .exec(db)
            .await,
        );
    }
}

/// `removeOfflinePlay`: `DELETE FROM character_offline_play WHERE charId=?`.
pub(super) async fn remove_offline_play(db: &DatabaseConnection, char_id: i32) {
    warn_err(
        entity::character_offline_play::Entity::delete_many()
            .filter(entity::character_offline_play::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
}

/// `storeOfflineGroups`: one `SAVE_GROUP_MEMBER` per row.
pub(super) async fn store_offline_play_groups(db: &DatabaseConnection, rows: Vec<(i32, i32, i32)>) {
    for (leader_id, char_id, r#type) in rows {
        warn_err(
            entity::character_offline_play_group::Entity::insert(
                entity::character_offline_play_group::ActiveModel {
                    leader_id: Set(leader_id),
                    char_id: Set(char_id),
                    r#type: Set(r#type),
                },
            )
            .exec(db)
            .await,
        );
    }
}

/// `TRUNCATE TABLE character_offline_play_group`.
pub(super) async fn clear_offline_play_groups(db: &DatabaseConnection) {
    warn_err(
        entity::character_offline_play_group::Entity::delete_many()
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

pub(super) async fn store_offline_warehouse_items(
    db: &DatabaseConnection,
    owner_id: i32,
    items: Vec<ItemRow>,
) {
    for it in &items {
        warn_err(
            entity::items::Entity::insert(item_row_model(owner_id, it, Some(("WAREHOUSE", 0))))
                .on_conflict(
                    OnConflict::column(entity::items::Column::ObjectId)
                        .update_columns([
                            entity::items::Column::OwnerId,
                            entity::items::Column::ItemId,
                            entity::items::Column::Count,
                            entity::items::Column::EnchantLevel,
                            entity::items::Column::Loc,
                            entity::items::Column::LocData,
                            entity::items::Column::CustomType1,
                            entity::items::Column::CustomType2,
                            entity::items::Column::ManaLeft,
                            entity::items::Column::Time,
                        ])
                        .to_owned(),
                )
                .exec(db)
                .await,
        );
    }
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

/// `ItemHistoryTransaction.storeInDB`. A second sale in the same
/// millisecond hits the primary key and is logged, as in Java.
pub(super) async fn insert_item_transaction(
    db: &DatabaseConnection,
    r: crate::db::ItemTransactionRow,
) {
    use entity::item_transaction_history::{ActiveModel, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            created_time: Set(r.created_time),
            item_id: Set(r.item_id),
            transaction_type: Set(r.transaction_type),
            enchant_level: Set(r.enchant_level),
            price: Set(r.price),
            count: Set(r.count),
        })
        .exec(db)
        .await,
    );
}

/// `PrivateStoreHistoryManager.reset`'s `TRUNCATE TABLE`.
pub(super) async fn truncate_item_transactions(db: &DatabaseConnection) {
    warn_err(
        entity::item_transaction_history::Entity::delete_many()
            .exec(db)
            .await,
    );
}

/// `UniqueGachaManager.storeGachaHistory`'s inserts. Java batches them;
/// here each row is its own insert, so a duplicate key loses that row alone.
pub(super) async fn store_gacha_history(
    db: &DatabaseConnection,
    rows: Vec<crate::db::GachaHistoryRow>,
) {
    use entity::character_gacha_history::{ActiveModel, Entity};
    for r in rows {
        warn_err(
            Entity::insert(ActiveModel {
                char_id: Set(r.char_id),
                item_id: Set(Some(r.item_id)),
                item_count: Set(Some(r.count)),
                item_enchant: Set(Some(r.enchant)),
                item_rank: Set(Some(r.rank)),
                receive_time: Set(r.receive_time),
            })
            .exec(db)
            .await,
        );
    }
}

/// `BlackCouponManager`'s deletes, then its `REPLACE INTO`s. Every column
/// is key, so a row already there is left as it is.
pub(super) async fn flush_black_coupon(
    db: &DatabaseConnection,
    delete: Vec<crate::db::BlackCouponRow>,
    store: Vec<crate::db::BlackCouponRow>,
) {
    use entity::black_coupon::{ActiveModel, Column, Entity};
    use models::sea_orm::{ColumnTrait, QueryFilter};
    for r in delete {
        warn_err(
            Entity::delete_many()
                .filter(Column::OwnerId.eq(r.owner_id))
                .filter(Column::ItemId.eq(r.item_id))
                .filter(Column::EnchantLevel.eq(r.enchant_level))
                .filter(Column::AddTime.eq(r.add_time))
                .exec(db)
                .await,
        );
    }
    for r in store {
        warn_err(
            Entity::insert(ActiveModel {
                owner_id: Set(r.owner_id),
                item_id: Set(r.item_id),
                enchant_level: Set(r.enchant_level),
                add_time: Set(r.add_time),
            })
            .on_conflict(
                OnConflict::columns([
                    Column::OwnerId,
                    Column::ItemId,
                    Column::EnchantLevel,
                    Column::AddTime,
                ])
                .do_nothing()
                .to_owned(),
            )
            .exec_without_returning(db)
            .await,
        );
    }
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

/// `LeonasDungeonManager.deleteAllDungeonRankingData`.
pub(super) async fn clear_leonas_ranking(db: &DatabaseConnection) {
    warn_err(
        entity::leonas_dungeon_ranking::Entity::delete_many()
            .exec(db)
            .await,
    );
}

/// `LeonasDungeonManager.saveDungeonRankingToDatabase`: every held entry
/// `REPLACE`d.
pub(super) async fn save_leonas_ranking(db: &DatabaseConnection, rows: Vec<(i32, i32)>) {
    for (char_id, points) in rows {
        warn_err(
            entity::leonas_dungeon_ranking::Entity::insert(
                entity::leonas_dungeon_ranking::ActiveModel {
                    char_id: Set(char_id),
                    points: Set(points),
                },
            )
            .on_conflict(
                OnConflict::column(entity::leonas_dungeon_ranking::Column::CharId)
                    .update_column(entity::leonas_dungeon_ranking::Column::Points)
                    .to_owned(),
            )
            .exec(db)
            .await,
        );
    }
}

/// `ClanDungeonRankingManager.deleteAllDungeonRankingData`.
pub(super) async fn clear_clan_dungeon_ranking(db: &DatabaseConnection) {
    warn_err(
        entity::clan_dungeon_ranking::Entity::delete_many()
            .exec(db)
            .await,
    );
}

/// `ClanDungeonRankingManager.saveDungeonRankingToDatabase`: every held
/// entry `REPLACE`d.
pub(super) async fn save_clan_dungeon_ranking(db: &DatabaseConnection, rows: Vec<(i32, i32)>) {
    for (char_id, points) in rows {
        warn_err(
            entity::clan_dungeon_ranking::Entity::insert(
                entity::clan_dungeon_ranking::ActiveModel {
                    char_id: Set(char_id),
                    points: Set(points),
                },
            )
            .on_conflict(
                OnConflict::column(entity::clan_dungeon_ranking::Column::CharId)
                    .update_column(entity::clan_dungeon_ranking::Column::Points)
                    .to_owned(),
            )
            .exec(db)
            .await,
        );
    }
}

/// The gacha warehouse flush: the owner's `GACHA` rows replaced.
pub(super) async fn store_gacha_warehouse(
    db: &DatabaseConnection,
    owner_id: i32,
    items: Vec<ItemRow>,
) {
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::OwnerId.eq(owner_id))
            .filter(entity::items::Column::Loc.eq("GACHA"))
            .exec(db)
            .await,
    );
    for it in &items {
        warn_err(
            entity::items::Entity::insert(item_row_model(owner_id, it, Some(("GACHA", 0))))
                .exec(db)
                .await,
        );
    }
}

/// `MableGameData.getPlayerState`'s `INSERT`; an account already stored
/// hits the primary key and is logged, as in Java.
pub(super) async fn insert_mable_game(db: &DatabaseConnection, r: crate::db::MableRow) {
    use entity::mable_game::{ActiveModel, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            account_name: Set(r.account_name),
            round: Set(r.round),
            current_cell_id: Set(r.current_cell_id),
            remain_common_dice: Set(r.remain_common_dice),
            remain_prison_rolls: Set(r.remain_prison_rolls),
        })
        .exec(db)
        .await,
    );
}

/// `MableGameData.save`: each account's row updated; one with no row stays
/// unwritten.
pub(super) async fn save_mable_game(db: &DatabaseConnection, rows: Vec<crate::db::MableRow>) {
    use entity::mable_game::{ActiveModel, Entity};
    for r in rows {
        warn_err(
            Entity::update_many()
                .set(ActiveModel {
                    round: Set(r.round),
                    current_cell_id: Set(r.current_cell_id),
                    remain_common_dice: Set(r.remain_common_dice),
                    remain_prison_rolls: Set(r.remain_prison_rolls),
                    ..Default::default()
                })
                .filter(entity::mable_game::Column::AccountName.eq(r.account_name))
                .exec(db)
                .await,
        );
    }
}

/// `RevengeHistoryManager.storeMe`: `TRUNCATE`, then every entry.
pub(super) async fn store_revenge_history(
    db: &DatabaseConnection,
    rows: Vec<(i32, crate::db::RevengeRow)>,
) {
    use entity::character_revenge_history::{ActiveModel, Entity};
    warn_err(Entity::delete_many().exec(db).await);
    if rows.is_empty() {
        return;
    }
    let models = rows.into_iter().map(|(char_id, r)| ActiveModel {
        char_id: Set(char_id),
        r#type: Set(r.kind),
        killer_name: Set(Some(r.killer.name)),
        killer_clan: Set(Some(r.killer.clan)),
        killer_level: Set(r.killer.level),
        killer_race: Set(r.killer.race),
        killer_class: Set(r.killer.class_id),
        victim_name: Set(Some(r.victim.name)),
        victim_clan: Set(Some(r.victim.clan)),
        victim_level: Set(r.victim.level),
        victim_race: Set(r.victim.race),
        victim_class: Set(r.victim.class_id),
        shared: Set(i32::from(r.shared)),
        show_location_remaining: Set(r.show_location_remaining),
        teleport_remaining: Set(r.teleport_remaining),
        shared_teleport_remaining: Set(r.shared_teleport_remaining),
        kill_time: Set(r.kill_time),
        share_time: Set(r.share_time),
    });
    warn_err(Entity::insert_many(models).exec(db).await);
}

/// `WorldExchangeManager`'s `REPLACE INTO world_exchange_items`, by
/// `world_exchange_id`.
pub(super) async fn store_world_exchange(
    db: &DatabaseConnection,
    rows: Vec<crate::db::WorldExchangeRow>,
) {
    use entity::world_exchange_items::{ActiveModel, Column, Entity};
    for r in rows {
        warn_err(
            Entity::insert(ActiveModel {
                world_exchange_id: Set(r.world_exchange_id as i32),
                item_object_id: Set(r.item_object_id),
                item_status: Set(r.item_status),
                category_id: Set(r.category_id),
                price: Set(r.price),
                old_owner_id: Set(r.old_owner_id),
                start_time: Set(r.start_time),
                end_time: Set(r.end_time),
            })
            .on_conflict(
                OnConflict::column(Column::WorldExchangeId)
                    .update_columns([
                        Column::ItemObjectId,
                        Column::ItemStatus,
                        Column::CategoryId,
                        Column::Price,
                        Column::OldOwnerId,
                        Column::StartTime,
                        Column::EndTime,
                    ])
                    .to_owned(),
            )
            .exec(db)
            .await,
        );
    }
}

/// One item where the world exchange put it: the `items` row upserted by
/// object id at the row's `loc`, then its augmentation and soul crystal rows
/// rewritten.
pub(super) async fn store_exchange_item(db: &DatabaseConnection, owner_id: i32, it: ItemRow) {
    let loc = it.loc.clone();
    warn_err(
        entity::items::Entity::insert(item_row_model(owner_id, &it, Some((&loc, it.loc_data))))
            .on_conflict(
                OnConflict::column(entity::items::Column::ObjectId)
                    .update_columns([
                        entity::items::Column::OwnerId,
                        entity::items::Column::ItemId,
                        entity::items::Column::Count,
                        entity::items::Column::EnchantLevel,
                        entity::items::Column::Loc,
                        entity::items::Column::LocData,
                        entity::items::Column::CustomType1,
                        entity::items::Column::CustomType2,
                        entity::items::Column::ManaLeft,
                        entity::items::Column::Time,
                    ])
                    .to_owned(),
            )
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_variations::Entity::delete_by_id(it.object_id)
            .exec(db)
            .await,
    );
    if it.augment_option1 != 0 || it.augment_option2 != 0 || it.augment_option3 != 0 {
        warn_err(
            entity::item_variations::Entity::insert(entity::item_variations::ActiveModel {
                item_id: Set(it.object_id),
                mineral_id: Set(it.augment_mineral),
                option1: Set(it.augment_option1),
                option2: Set(it.augment_option2),
                option3: Set(it.augment_option3),
            })
            .exec(db)
            .await,
        );
    }
    set_item_transmog(db, it.object_id, it.transmog_id).await;
    set_item_blessed(db, it.object_id, it.blessed).await;
    set_item_visual(db, it.object_id, it.visual_id, it.visual_stone_id).await;
    warn_err(
        entity::item_elementals::Entity::delete_many()
            .filter(entity::item_elementals::Column::ItemId.eq(it.object_id))
            .exec(db)
            .await,
    );
    for (element, value) in it.elementals.iter() {
        warn_err(
            entity::item_elementals::Entity::insert(entity::item_elementals::ActiveModel {
                item_id: Set(it.object_id),
                elem_type: Set(element.index() as i32),
                elem_value: Set(value),
            })
            .exec(db)
            .await,
        );
    }
    warn_err(
        entity::item_special_abilities::Entity::delete_many()
            .filter(entity::item_special_abilities::Column::ObjectId.eq(it.object_id))
            .exec(db)
            .await,
    );
    for (option_id, (r#type, position)) in crate::db::queries::character_store::ensoul_rows(&it) {
        warn_err(
            entity::item_special_abilities::Entity::insert(
                entity::item_special_abilities::ActiveModel {
                    object_id: Set(it.object_id),
                    r#type: Set(r#type),
                    option_id: Set(option_id),
                    position: Set(position),
                },
            )
            .exec(db)
            .await,
        );
    }
}

/// `Item.setBlessed`: the item's `ItemVariables.BLESSED` row rewritten
/// (`storeMe`), at once.
pub(super) async fn set_item_blessed(db: &DatabaseConnection, object_id: i32, blessed: bool) {
    warn_err(
        entity::item_variables::Entity::delete_many()
            .filter(entity::item_variables::Column::Id.eq(object_id))
            .filter(entity::item_variables::Column::Var.eq(crate::db::queries::BLESSED_VAR))
            .exec(db)
            .await,
    );
    if blessed {
        warn_err(
            entity::item_variables::Entity::insert(
                crate::db::queries::character_store::blessed_var_model(object_id),
            )
            .exec(db)
            .await,
        );
    }
}

/// `Item.getVariables().storeMe()` after an appearance change: the item's
/// `visualId` and `visualAppearanceStoneId` rows rewritten at once.
pub(super) async fn set_item_visual(
    db: &DatabaseConnection,
    object_id: i32,
    visual_id: i32,
    stone_id: i32,
) {
    warn_err(
        entity::item_variables::Entity::delete_many()
            .filter(entity::item_variables::Column::Id.eq(object_id))
            .filter(entity::item_variables::Column::Var.is_in([
                crate::db::queries::VISUAL_ID_VAR,
                crate::db::queries::VISUAL_STONE_VAR,
            ]))
            .exec(db)
            .await,
    );
    for row in
        crate::db::queries::character_store::visual_var_models(object_id, visual_id, stone_id)
    {
        warn_err(entity::item_variables::Entity::insert(row).exec(db).await);
    }
}

/// `Item.setTransmogId` / `removeTransmog` (`0`): the item's
/// `ItemVariables.TRANSMOG_ID` row rewritten (`storeMe`), at once.
pub(super) async fn set_item_transmog(db: &DatabaseConnection, object_id: i32, transmog_id: i32) {
    warn_err(
        entity::item_variables::Entity::delete_many()
            .filter(entity::item_variables::Column::Id.eq(object_id))
            .filter(entity::item_variables::Column::Var.eq(crate::db::queries::TRANSMOG_VAR))
            .exec(db)
            .await,
    );
    if transmog_id != 0 {
        warn_err(
            entity::item_variables::Entity::insert(
                crate::db::queries::character_store::transmog_var_model(object_id, transmog_id),
            )
            .exec(db)
            .await,
        );
    }
}

/// `Transmog.onPlayerLogout`: the collection written by `REPLACE INTO
/// character_transmogs (owner,itemId)`, rows already there kept.
pub(super) async fn store_transmogs(db: &DatabaseConnection, owner: String, item_ids: Vec<i32>) {
    for item_id in item_ids {
        warn_err(
            entity::character_transmogs::Entity::insert(entity::character_transmogs::ActiveModel {
                owner: Set(owner.clone()),
                item_id: Set(item_id),
            })
            .on_conflict(
                OnConflict::columns([
                    entity::character_transmogs::Column::Owner,
                    entity::character_transmogs::Column::ItemId,
                ])
                .do_nothing()
                .to_owned(),
            )
            .exec_without_returning(db)
            .await,
        );
    }
}

/// Java `Item.removeFromDb`: the `items` row, its attribute rows and its
/// `item_variables`.
pub(super) async fn delete_item_row(db: &DatabaseConnection, object_id: i32) {
    warn_err(
        entity::items::Entity::delete_by_id(object_id)
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_variables::Entity::delete_many()
            .filter(entity::item_variables::Column::Id.eq(object_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_variations::Entity::delete_by_id(object_id)
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_elementals::Entity::delete_many()
            .filter(entity::item_elementals::Column::ItemId.eq(object_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::item_special_abilities::Entity::delete_many()
            .filter(entity::item_special_abilities::Column::ObjectId.eq(object_id))
            .exec(db)
            .await,
    );
}

/// `Player.addPenaltyItem`'s row.
pub(super) async fn insert_item_restore(
    db: &DatabaseConnection,
    owner_id: i32,
    object_id: i32,
    date_lost: String,
    killer_obj: i32,
) {
    warn_err(
        entity::item_restore::Entity::insert(entity::item_restore::ActiveModel {
            owner_id: Set(owner_id),
            object_id: Set(object_id),
            date_lost: Set(date_lost),
            killer_obj: Set(killer_obj),
        })
        .exec_without_returning(db)
        .await,
    );
}

/// `Player.removePenaltyItem`: every row of the object id.
pub(super) async fn delete_item_restore(db: &DatabaseConnection, object_id: i32) {
    warn_err(
        entity::item_restore::Entity::delete_many()
            .filter(entity::item_restore::Column::ObjectId.eq(object_id))
            .exec(db)
            .await,
    );
}

/// `setOwnerId(0)` + `updateDatabase(true)` on one item row.
pub(super) async fn orphan_item(db: &DatabaseConnection, object_id: i32) {
    warn_err(
        entity::items::Entity::update_many()
            .col_expr(entity::items::Column::OwnerId, 0.into())
            .filter(entity::items::Column::ObjectId.eq(object_id))
            .exec(db)
            .await,
    );
}
