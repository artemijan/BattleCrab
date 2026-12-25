//! Castles, sieges, clan halls and cursed weapons — the residence-owned rows.

use super::super::DbCommand;
use super::super::FortRow;
use super::super::warn_err;
use super::{set_castle_col, set_char_cols};
use entities::entity;
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    match cmd {
        DbCommand::StoreCursedWeapon {
            item_id,
            char_id,
            reputation,
            pk_kills,
            nb_kills,
            end_time,
        } => {
            store_cursed_weapon(
                db, item_id, char_id, reputation, pk_kills, nb_kills, end_time,
            )
            .await
        }
        DbCommand::RemoveCursedWeapon { item_id } => remove_cursed_weapon(db, item_id).await,
        DbCommand::RestoreOfflineCursedOwner {
            char_id,
            item_id,
            reputation,
            pk_kills,
            skill_ids,
        } => {
            restore_offline_cursed_owner(db, char_id, item_id, reputation, pk_kills, skill_ids)
                .await
        }
        DbCommand::ControlCursedWeaponHolder {
            item_id,
            reputation,
            pk_kills,
            skill_ids,
        } => control_cursed_weapon_holder(db, item_id, reputation, pk_kills, skill_ids).await,
        DbCommand::UpdateCastleSide { castle_id, side } => {
            update_castle_side(db, castle_id, side).await
        }
        DbCommand::UpdateCastleShowNpcCrest { castle_id, show } => {
            update_castle_show_npc_crest(db, castle_id, show).await
        }
        DbCommand::UpdateCastleTicketCount { castle_id, count } => {
            update_castle_ticket_count(db, castle_id, count).await
        }
        DbCommand::AddHiredSiegeGuard {
            castle_id,
            npc_id,
            x,
            y,
            z,
            heading,
        } => add_hired_siege_guard(db, castle_id, npc_id, x, y, z, heading).await,
        DbCommand::RemoveHiredSiegeGuard { npc_id, x, y, z } => {
            remove_hired_siege_guard(db, npc_id, x, y, z).await
        }
        DbCommand::ClearHiredSiegeGuards { castle_id } => {
            clear_hired_siege_guards(db, castle_id).await
        }
        DbCommand::UpdateCastleTreasury {
            castle_id,
            treasury,
        } => update_castle_treasury(db, castle_id, treasury).await,
        DbCommand::UpdateCastleSiegeTime {
            castle_id,
            siege_date,
            time_registration_over,
            siege_time_registration_end,
        } => {
            update_castle_siege_time(
                db,
                castle_id,
                siege_date,
                time_registration_over,
                siege_time_registration_end,
            )
            .await
        }
        DbCommand::SaveSiegeClan {
            castle_id,
            clan_id,
            kind,
        } => save_siege_clan(db, castle_id, clan_id, kind).await,
        DbCommand::RemoveSiegeClan { castle_id, clan_id } => {
            remove_siege_clan(db, castle_id, clan_id).await
        }
        DbCommand::ClearSiegeClans {
            castle_id,
            owner_clan_id,
        } => clear_siege_clans(db, castle_id, owner_clan_id).await,
        DbCommand::SaveFort(row) => save_fort(db, row).await,
        DbCommand::SaveFortFunction {
            fort_id,
            func_type,
            func,
        } => save_fort_function(db, fort_id, func_type, func).await,
        DbCommand::DeleteFortFunction { fort_id, func_type } => {
            delete_fort_function(db, fort_id, func_type).await
        }
        DbCommand::SaveCastleFunction {
            castle_id,
            func_type,
            func,
        } => save_castle_function(db, castle_id, func_type, func).await,
        DbCommand::DeleteCastleFunction {
            castle_id,
            func_type,
        } => delete_castle_function(db, castle_id, func_type).await,
        DbCommand::SaveFortSiegeClan { fort_id, clan_id } => {
            save_fort_siege_clan(db, fort_id, clan_id).await
        }
        DbCommand::RemoveFortSiegeClan { fort_id, clan_id } => {
            remove_fort_siege_clan(db, fort_id, clan_id).await
        }
        DbCommand::SaveClanHallBid {
            hall_id,
            clan_id,
            bid,
            bid_time,
        } => save_clan_hall_bid(db, hall_id, clan_id, bid, bid_time).await,
        DbCommand::RemoveClanHallBid { hall_id, clan_id } => {
            remove_clan_hall_bid(db, hall_id, clan_id).await
        }
        DbCommand::ClearClanHallBids { hall_id } => clear_clan_hall_bids(db, hall_id).await,
        DbCommand::SaveClanHall {
            id,
            owner_id,
            paid_until,
        } => save_clan_hall(db, id, owner_id, paid_until).await,
        DbCommand::SaveResidenceFunction {
            residence_id,
            func_id,
            level,
            expiration,
        } => save_residence_function(db, residence_id, func_id, level, expiration).await,
        DbCommand::RemoveResidenceFunction {
            residence_id,
            func_id,
        } => remove_residence_function(db, residence_id, func_id).await,
        _ => unreachable!("`db::commands::handle` routed a non-residences command here"),
    }
}

pub(super) async fn store_cursed_weapon(
    db: &DatabaseConnection,
    item_id: i32,
    char_id: i32,
    reputation: i32,
    pk_kills: i32,
    nb_kills: i32,
    end_time: i64,
) {
    warn_err(
        entity::cursed_weapons::Entity::insert(entity::cursed_weapons::ActiveModel {
            item_id: Set(item_id),
            char_id: Set(char_id),
            player_reputation: Set(Some(reputation)),
            player_pk_kills: Set(Some(pk_kills)),
            nb_kills: Set(Some(nb_kills)),
            end_time: Set(end_time),
        })
        .on_conflict(
            OnConflict::column(entity::cursed_weapons::Column::ItemId)
                .update_columns([
                    entity::cursed_weapons::Column::CharId,
                    entity::cursed_weapons::Column::PlayerReputation,
                    entity::cursed_weapons::Column::PlayerPkKills,
                    entity::cursed_weapons::Column::NbKills,
                    entity::cursed_weapons::Column::EndTime,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn remove_cursed_weapon(db: &DatabaseConnection, item_id: i32) {
    warn_err(
        entity::cursed_weapons::Entity::delete_by_id(item_id)
            .exec(db)
            .await,
    );
}

pub(super) async fn restore_offline_cursed_owner(
    db: &DatabaseConnection,
    char_id: i32,
    item_id: i32,
    reputation: i32,
    pk_kills: i32,
    skill_ids: Vec<i32>,
) {
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::OwnerId.eq(char_id))
            .filter(entity::items::Column::ItemId.eq(item_id))
            .exec(db)
            .await,
    );
    set_char_cols(
        db,
        char_id,
        vec![
            (entity::characters::Column::Reputation, reputation.into()),
            (entity::characters::Column::Pkkills, pk_kills.into()),
        ],
    )
    .await;
    if !skill_ids.is_empty() {
        warn_err(
            entity::character_skills::Entity::delete_many()
                .filter(entity::character_skills::Column::CharId.eq(char_id))
                .filter(entity::character_skills::Column::SkillId.is_in(skill_ids))
                .exec(db)
                .await,
        );
    }
}

pub(super) async fn control_cursed_weapon_holder(
    db: &DatabaseConnection,
    item_id: i32,
    reputation: i32,
    pk_kills: i32,
    skill_ids: Vec<i32>,
) {
    let holder = entity::items::Entity::find()
        .filter(entity::items::Column::ItemId.eq(item_id))
        .one(db)
        .await;
    let Ok(Some(row)) = holder else {
        return;
    };
    // Java's `rset.getInt("owner_id")`: a NULL reads as 0.
    let owner_id = row.owner_id.unwrap_or(0);
    tracing::info!(
        "PROBLEM : Player {owner_id} owns the cursed weapon {item_id} but he shouldn't."
    );
    restore_offline_cursed_owner(db, owner_id, item_id, reputation, pk_kills, skill_ids).await;
    remove_cursed_weapon(db, item_id).await;
}

pub(super) async fn update_castle_side(db: &DatabaseConnection, castle_id: i32, side: String) {
    set_castle_col(db, castle_id, entity::castle::Column::Side, side.into()).await;
}

pub(super) async fn update_castle_show_npc_crest(
    db: &DatabaseConnection,
    castle_id: i32,
    show: bool,
) {
    set_castle_col(
        db,
        castle_id,
        entity::castle::Column::ShowNpcCrest,
        if show { "true" } else { "false" }.into(),
    )
    .await;
}

pub(super) async fn update_castle_ticket_count(
    db: &DatabaseConnection,
    castle_id: i32,
    count: i32,
) {
    set_castle_col(
        db,
        castle_id,
        entity::castle::Column::TicketBuyCount,
        count.into(),
    )
    .await;
}

pub(super) async fn add_hired_siege_guard(
    db: &DatabaseConnection,
    castle_id: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) {
    warn_err(
        entity::castle_siege_guards::Entity::insert(entity::castle_siege_guards::ActiveModel {
            castle_id: Set(castle_id),
            npc_id: Set(npc_id),
            x: Set(x),
            y: Set(y),
            z: Set(z),
            heading: Set(heading),
            respawn_delay: Set(0),
            is_hired: Set(1),
            ..Default::default()
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn remove_hired_siege_guard(
    db: &DatabaseConnection,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    warn_err(
        entity::castle_siege_guards::Entity::delete_many()
            .filter(entity::castle_siege_guards::Column::NpcId.eq(npc_id))
            .filter(entity::castle_siege_guards::Column::X.eq(x))
            .filter(entity::castle_siege_guards::Column::Y.eq(y))
            .filter(entity::castle_siege_guards::Column::Z.eq(z))
            .filter(entity::castle_siege_guards::Column::IsHired.eq(1))
            .exec(db)
            .await,
    );
}

pub(super) async fn clear_hired_siege_guards(db: &DatabaseConnection, castle_id: i32) {
    warn_err(
        entity::castle_siege_guards::Entity::delete_many()
            .filter(entity::castle_siege_guards::Column::CastleId.eq(castle_id))
            .filter(entity::castle_siege_guards::Column::IsHired.eq(1))
            .exec(db)
            .await,
    );
}

pub(super) async fn update_castle_treasury(db: &DatabaseConnection, castle_id: i32, treasury: i64) {
    set_castle_col(
        db,
        castle_id,
        entity::castle::Column::Treasury,
        treasury.into(),
    )
    .await;
}

pub(super) async fn update_castle_siege_time(
    db: &DatabaseConnection,
    castle_id: i32,
    siege_date: i64,
    time_registration_over: bool,
    siege_time_registration_end: Option<i64>,
) {
    // `regTimeOver` is an enum('true','false') stored as text.
    let flag = if time_registration_over {
        "true"
    } else {
        "false"
    };
    let mut update = entity::castle::Entity::update_many()
        .col_expr(entity::castle::Column::SiegeDate, siege_date.into())
        .col_expr(entity::castle::Column::RegTimeOver, flag.into());
    if let Some(end) = siege_time_registration_end {
        update = update.col_expr(entity::castle::Column::RegTimeEnd, end.into());
    }
    warn_err(
        update
            .filter(entity::castle::Column::Id.eq(castle_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_siege_clan(
    db: &DatabaseConnection,
    castle_id: i32,
    clan_id: i32,
    kind: i32,
) {
    warn_err(
        entity::siege_clans::Entity::insert(entity::siege_clans::ActiveModel {
            clan_id: Set(clan_id),
            castle_id: Set(castle_id),
            r#type: Set(Some(kind)),
            castle_owner: Set(Some(0)),
        })
        .on_conflict(
            OnConflict::columns([
                entity::siege_clans::Column::ClanId,
                entity::siege_clans::Column::CastleId,
            ])
            .update_columns([
                entity::siege_clans::Column::Type,
                entity::siege_clans::Column::CastleOwner,
            ])
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn remove_siege_clan(db: &DatabaseConnection, castle_id: i32, clan_id: i32) {
    warn_err(
        entity::siege_clans::Entity::delete_many()
            .filter(entity::siege_clans::Column::CastleId.eq(castle_id))
            .filter(entity::siege_clans::Column::ClanId.eq(clan_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn clear_siege_clans(db: &DatabaseConnection, castle_id: i32, owner_clan_id: i32) {
    warn_err(
        entity::siege_clans::Entity::delete_many()
            .filter(entity::siege_clans::Column::CastleId.eq(castle_id))
            .exec(db)
            .await,
    );
    if owner_clan_id > 0 {
        warn_err(
            entity::siege_clans::Entity::delete_many()
                .filter(entity::siege_clans::Column::ClanId.eq(owner_clan_id))
                .exec(db)
                .await,
        );
    }
}

pub(super) async fn save_fort(db: &DatabaseConnection, row: FortRow) {
    use entity::fort::Column;
    warn_err(
        entity::fort::Entity::update_many()
            .col_expr(Column::SiegeDate, row.siege_date.into())
            .col_expr(Column::LastOwnedTime, row.last_owned_time.into())
            .col_expr(Column::Owner, row.owner_id.into())
            .col_expr(Column::State, row.state.into())
            .col_expr(Column::CastleId, row.castle_id.into())
            .col_expr(Column::SupplyLvL, row.supply_level.into())
            .filter(Column::Id.eq(row.id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_fort_function(
    db: &DatabaseConnection,
    fort_id: i32,
    func_type: i32,
    func: data::model::castle::CastleFunc,
) {
    use entity::fort_functions::Column;
    warn_err(
        entity::fort_functions::Entity::insert(entity::fort_functions::ActiveModel {
            fort_id: Set(fort_id),
            r#type: Set(func_type),
            lvl: Set(func.level),
            lease: Set(func.lease as i32),
            rate: Set(func.rate_ms),
            end_time: Set(func.end_time),
        })
        .on_conflict(
            OnConflict::columns([Column::FortId, Column::Type])
                .update_columns([Column::Lvl, Column::Lease, Column::Rate, Column::EndTime])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_fort_function(db: &DatabaseConnection, fort_id: i32, func_type: i32) {
    warn_err(
        entity::fort_functions::Entity::delete_by_id((fort_id, func_type))
            .exec(db)
            .await,
    );
}

/// `CastleFunction.dbSave`: Java's `REPLACE INTO castle_functions`, the old
/// row out and the new one in.
pub(super) async fn save_castle_function(
    db: &DatabaseConnection,
    castle_id: i32,
    func_type: i32,
    func: data::model::castle::CastleFunc,
) {
    delete_castle_function(db, castle_id, func_type).await;
    warn_err(
        entity::castle_functions::Entity::insert(entity::castle_functions::ActiveModel {
            castle_id: Set(castle_id),
            r#type: Set(func_type),
            lvl: Set(func.level),
            lease: Set(func.lease as i32),
            rate: Set(func.rate_ms),
            end_time: Set(func.end_time),
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_castle_function(
    db: &DatabaseConnection,
    castle_id: i32,
    func_type: i32,
) {
    warn_err(
        entity::castle_functions::Entity::delete_by_id((castle_id, func_type))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_fort_siege_clan(db: &DatabaseConnection, fort_id: i32, clan_id: i32) {
    use entity::fortsiege_clans::Column;
    warn_err(
        entity::fortsiege_clans::Entity::insert(entity::fortsiege_clans::ActiveModel {
            fort_id: Set(fort_id),
            clan_id: Set(clan_id),
        })
        .on_conflict(
            OnConflict::columns([Column::FortId, Column::ClanId])
                .update_column(Column::ClanId)
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn remove_fort_siege_clan(db: &DatabaseConnection, fort_id: i32, clan_id: i32) {
    warn_err(
        entity::fortsiege_clans::Entity::delete_by_id((fort_id, clan_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_clan_hall_bid(
    db: &DatabaseConnection,
    hall_id: i32,
    clan_id: i32,
    bid: i64,
    bid_time: i64,
) {
    warn_err(
        entity::clanhall_auctions_bidders::Entity::insert(
            entity::clanhall_auctions_bidders::ActiveModel {
                clan_hall_id: Set(hall_id),
                clan_id: Set(clan_id),
                bid: Set(bid),
                bid_time: Set(bid_time),
            },
        )
        .on_conflict(
            OnConflict::columns([
                entity::clanhall_auctions_bidders::Column::ClanHallId,
                entity::clanhall_auctions_bidders::Column::ClanId,
            ])
            .update_columns([
                entity::clanhall_auctions_bidders::Column::Bid,
                entity::clanhall_auctions_bidders::Column::BidTime,
            ])
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

/// Java `DELETE_CLANHALL_BIDDER`: `DELETE FROM clanhall_auctions_bidders
/// WHERE clanId=?`, every row of the clan whichever hall it names (a clan
/// bids on one hall at a time, so `hall_id` only names the one in memory).
pub(super) async fn remove_clan_hall_bid(db: &DatabaseConnection, _hall_id: i32, clan_id: i32) {
    warn_err(
        entity::clanhall_auctions_bidders::Entity::delete_many()
            .filter(entity::clanhall_auctions_bidders::Column::ClanId.eq(clan_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn clear_clan_hall_bids(db: &DatabaseConnection, hall_id: i32) {
    warn_err(
        entity::clanhall_auctions_bidders::Entity::delete_many()
            .filter(entity::clanhall_auctions_bidders::Column::ClanHallId.eq(hall_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_clan_hall(
    db: &DatabaseConnection,
    id: i32,
    owner_id: i32,
    paid_until: i64,
) {
    warn_err(
        entity::clanhall::Entity::insert(entity::clanhall::ActiveModel {
            id: Set(id),
            owner_id: Set(owner_id),
            paid_until: Set(paid_until),
        })
        .on_conflict(
            OnConflict::column(entity::clanhall::Column::Id)
                .update_columns([
                    entity::clanhall::Column::OwnerId,
                    entity::clanhall::Column::PaidUntil,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn save_residence_function(
    db: &DatabaseConnection,
    residence_id: i32,
    func_id: i32,
    level: i32,
    expiration: i64,
) {
    warn_err(
        entity::residence_functions::Entity::insert(entity::residence_functions::ActiveModel {
            id: Set(func_id),
            level: Set(level),
            expiration: Set(expiration),
            residence_id: Set(residence_id),
        })
        .on_conflict(
            OnConflict::columns([
                entity::residence_functions::Column::Id,
                entity::residence_functions::Column::Level,
                entity::residence_functions::Column::ResidenceId,
            ])
            .update_column(entity::residence_functions::Column::Expiration)
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn remove_residence_function(
    db: &DatabaseConnection,
    residence_id: i32,
    func_id: i32,
) {
    warn_err(
        entity::residence_functions::Entity::delete_many()
            .filter(entity::residence_functions::Column::ResidenceId.eq(residence_id))
            .filter(entity::residence_functions::Column::Id.eq(func_id))
            .exec(db)
            .await,
    );
}
