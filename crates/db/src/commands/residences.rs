//! Castles, sieges, clan halls and cursed weapons — the residence-owned rows.

use crate::{DbCommand, delete, insert, update_by_id, upsert, warn_err};
use commons::number::ToNumber;
use entities::entity::castle::{self, Column as Castle};
use entities::entity::{
    castle_functions, castle_siege_guards, character_skills, characters, clanhall,
    clanhall_auctions_bidders, cursed_weapons, fort, fort_functions, fortsiege_clans, items,
    residence_functions, siege_clans,
};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::StoreCursedWeapon {
            item_id,
            char_id,
            reputation,
            pk_kills,
            nb_kills,
            end_time,
        } => {
            let row = cursed_weapons::Model {
                item_id,
                char_id,
                player_reputation: Some(reputation),
                player_pk_kills: Some(pk_kills),
                nb_kills: Some(nb_kills),
                end_time,
            };
            upsert(db, row).await
        }
        DbCommand::RemoveCursedWeapon { item_id } => remove_cursed_weapon(db, item_id).await,
        DbCommand::RestoreOfflineCursedOwner {
            char_id,
            item_id,
            reputation,
            pk_kills,
            skill_ids,
        } => {
            return restore_offline_cursed_owner(
                db, char_id, item_id, reputation, pk_kills, skill_ids,
            )
            .await;
        }
        DbCommand::ControlCursedWeaponHolder {
            item_id,
            reputation,
            pk_kills,
            skill_ids,
        } => {
            return control_cursed_weapon_holder(db, item_id, reputation, pk_kills, skill_ids)
                .await;
        }
        DbCommand::UpdateCastleSide { castle_id, side } => {
            update_by_id::<castle::Entity>(db, castle_id, [(Castle::Side, side.into())]).await
        }
        DbCommand::UpdateCastleShowNpcCrest { castle_id, show } => {
            let cols = [(Castle::ShowNpcCrest, show.to_string().into())];
            update_by_id::<castle::Entity>(db, castle_id, cols).await
        }
        DbCommand::UpdateCastleTicketCount { castle_id, count } => {
            update_by_id::<castle::Entity>(db, castle_id, [(Castle::TicketBuyCount, count.into())])
                .await
        }
        DbCommand::UpdateCastleTreasury {
            castle_id,
            treasury,
        } => {
            update_by_id::<castle::Entity>(db, castle_id, [(Castle::Treasury, treasury.into())])
                .await
        }
        DbCommand::UpdateCastleSiegeTime {
            castle_id,
            siege_date,
            time_registration_over,
            siege_time_registration_end,
        } => {
            // `regTimeOver` is an enum('true','false') stored as text.
            let over = time_registration_over.to_string();
            let end = siege_time_registration_end.map(|end| (Castle::RegTimeEnd, end.into()));
            let cols = [
                (Castle::SiegeDate, siege_date.into()),
                (Castle::RegTimeOver, over.into()),
            ];
            update_by_id::<castle::Entity>(db, castle_id, cols.into_iter().chain(end)).await
        }
        DbCommand::AddHiredSiegeGuard {
            castle_id,
            npc_id,
            x,
            y,
            z,
            heading,
        } => {
            let row = castle_siege_guards::ActiveModel {
                castle_id: Set(castle_id),
                npc_id: Set(npc_id),
                x: Set(x),
                y: Set(y),
                z: Set(z),
                heading: Set(heading),
                respawn_delay: Set(0),
                is_hired: Set(1),
                ..Default::default()
            };
            insert(db, row).await
        }
        DbCommand::RemoveHiredSiegeGuard { npc_id, x, y, z } => {
            use castle_siege_guards::Column;
            let row = [
                Column::NpcId.eq(npc_id),
                Column::X.eq(x),
                Column::Y.eq(y),
                Column::Z.eq(z),
                Column::IsHired.eq(1),
            ];
            delete::<castle_siege_guards::Entity>(db, row).await
        }
        DbCommand::ClearHiredSiegeGuards { castle_id } => {
            use castle_siege_guards::Column;
            let rows = [Column::CastleId.eq(castle_id), Column::IsHired.eq(1)];
            delete::<castle_siege_guards::Entity>(db, rows).await
        }
        DbCommand::SaveSiegeClan {
            castle_id,
            clan_id,
            kind,
        } => {
            let row = siege_clans::Model {
                castle_id,
                clan_id,
                r#type: Some(kind),
                castle_owner: Some(0),
            };
            upsert(db, row).await
        }
        DbCommand::RemoveSiegeClan { castle_id, clan_id } => {
            use siege_clans::Column;
            let row = [Column::CastleId.eq(castle_id), Column::ClanId.eq(clan_id)];
            delete::<siege_clans::Entity>(db, row).await
        }
        DbCommand::ClearSiegeClans {
            castle_id,
            owner_clan_id,
        } => return clear_siege_clans(db, castle_id, owner_clan_id).await,
        DbCommand::SaveFort(row) => {
            use fort::Column;
            let cols = [
                (Column::SiegeDate, row.siege_date.into()),
                (Column::LastOwnedTime, row.last_owned_time.into()),
                (Column::Owner, row.owner_id.into()),
                (Column::State, row.state.into()),
                (Column::CastleId, row.castle_id.into()),
                (Column::SupplyLvL, row.supply_level.into()),
            ];
            update_by_id::<fort::Entity>(db, row.id, cols).await
        }
        DbCommand::SaveFortSiegeClan { fort_id, clan_id } => {
            save_fort_siege_clan(db, fort_id, clan_id).await
        }
        DbCommand::RemoveFortSiegeClan { fort_id, clan_id } => {
            let row = fortsiege_clans::Entity::delete_by_id((fort_id, clan_id));
            row.exec(db).await.map(drop)
        }
        clan_hall_or_function => write_clan_hall_or_function(db, clan_hall_or_function).await,
    };
    warn_err(written);
}

/// The other half of [`handle`]: the clan halls, and what fortresses, castles
/// and halls rent.
async fn write_clan_hall_or_function(db: &DatabaseConnection, cmd: DbCommand) -> Result<(), DbErr> {
    match cmd {
        DbCommand::SaveFortFunction {
            fort_id,
            func_type,
            func,
        } => {
            let row = fort_functions::Model {
                fort_id,
                r#type: func_type,
                lvl: func.level,
                lease: func.lease.to_i32(),
                rate: func.rate_ms,
                end_time: func.end_time,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteFortFunction { fort_id, func_type } => {
            let row = fort_functions::Entity::delete_by_id((fort_id, func_type));
            row.exec(db).await.map(drop)
        }
        DbCommand::SaveCastleFunction {
            castle_id,
            func_type,
            func,
        } => {
            // `CastleFunction.dbSave`: Java's `REPLACE INTO castle_functions`,
            // the old row out and the new one in.
            warn_err(delete_castle_function(db, castle_id, func_type).await);
            let row = castle_functions::Model {
                castle_id,
                r#type: func_type,
                lvl: func.level,
                lease: func.lease.to_i32(),
                rate: func.rate_ms,
                end_time: func.end_time,
            };
            insert(db, row).await
        }
        DbCommand::DeleteCastleFunction {
            castle_id,
            func_type,
        } => delete_castle_function(db, castle_id, func_type).await,
        DbCommand::SaveClanHallBid {
            hall_id,
            clan_id,
            bid,
            bid_time,
        } => {
            let row = clanhall_auctions_bidders::Model {
                clan_hall_id: hall_id,
                clan_id,
                bid,
                bid_time,
            };
            upsert(db, row).await
        }
        // Java `DELETE_CLANHALL_BIDDER`: `DELETE FROM clanhall_auctions_bidders
        // WHERE clanId=?`, every row of the clan whichever hall it names (a clan
        // bids on one hall at a time, so `hall_id` only names the one in memory).
        DbCommand::RemoveClanHallBid {
            hall_id: _,
            clan_id,
        } => {
            let rows = [clanhall_auctions_bidders::Column::ClanId.eq(clan_id)];
            delete::<clanhall_auctions_bidders::Entity>(db, rows).await
        }
        DbCommand::ClearClanHallBids { hall_id } => {
            let rows = [clanhall_auctions_bidders::Column::ClanHallId.eq(hall_id)];
            delete::<clanhall_auctions_bidders::Entity>(db, rows).await
        }
        DbCommand::SaveClanHall {
            id,
            owner_id,
            paid_until,
        } => {
            let row = clanhall::Model {
                id,
                owner_id,
                paid_until,
            };
            upsert(db, row).await
        }
        DbCommand::SaveResidenceFunction {
            residence_id,
            func_id,
            level,
            expiration,
        } => {
            let row = residence_functions::Model {
                id: func_id,
                level,
                expiration,
                residence_id,
            };
            upsert(db, row).await
        }
        DbCommand::RemoveResidenceFunction {
            residence_id,
            func_id,
        } => {
            use residence_functions::Column;
            let row = [Column::ResidenceId.eq(residence_id), Column::Id.eq(func_id)];
            delete::<residence_functions::Entity>(db, row).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-residences command here"),
    }
}

async fn remove_cursed_weapon(db: &DatabaseConnection, item_id: i32) -> Result<(), DbErr> {
    let row = cursed_weapons::Entity::delete_by_id(item_id);
    row.exec(db).await.map(drop)
}

async fn restore_offline_cursed_owner(
    db: &DatabaseConnection,
    char_id: i32,
    item_id: i32,
    reputation: i32,
    pk_kills: i32,
    skill_ids: Vec<i32>,
) {
    let weapon = [
        items::Column::OwnerId.eq(char_id),
        items::Column::ItemId.eq(item_id),
    ];
    warn_err(delete::<items::Entity>(db, weapon).await);
    let cols = [
        (characters::Column::Reputation, reputation.into()),
        (characters::Column::Pkkills, pk_kills.into()),
    ];
    warn_err(update_by_id::<characters::Entity>(db, char_id, cols).await);
    if !skill_ids.is_empty() {
        let skills = [
            character_skills::Column::CharId.eq(char_id),
            character_skills::Column::SkillId.is_in(skill_ids),
        ];
        warn_err(delete::<character_skills::Entity>(db, skills).await);
    }
}

async fn control_cursed_weapon_holder(
    db: &DatabaseConnection,
    item_id: i32,
    reputation: i32,
    pk_kills: i32,
    skill_ids: Vec<i32>,
) {
    let holder = items::Entity::find()
        .filter(items::Column::ItemId.eq(item_id))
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
    warn_err(remove_cursed_weapon(db, item_id).await);
}

async fn clear_siege_clans(db: &DatabaseConnection, castle_id: i32, owner_clan_id: i32) {
    use siege_clans::Column;
    let registered = [Column::CastleId.eq(castle_id)];
    warn_err(delete::<siege_clans::Entity>(db, registered).await);
    if owner_clan_id > 0 {
        let elsewhere = [Column::ClanId.eq(owner_clan_id)];
        warn_err(delete::<siege_clans::Entity>(db, elsewhere).await);
    }
}

async fn save_fort_siege_clan(
    db: &DatabaseConnection,
    fort_id: i32,
    clan_id: i32,
) -> Result<(), DbErr> {
    use fortsiege_clans::{ActiveModel, Column, Entity};
    let row = ActiveModel {
        fort_id: Set(fort_id),
        clan_id: Set(clan_id),
    };
    // Both columns are the key, so the row is written over itself.
    let same_row = OnConflict::columns([Column::FortId, Column::ClanId])
        .update_column(Column::ClanId)
        .to_owned();
    let insert = Entity::insert(row).on_conflict(same_row);
    insert.exec(db).await.map(drop)
}

async fn delete_castle_function(
    db: &DatabaseConnection,
    castle_id: i32,
    func_type: i32,
) -> Result<(), DbErr> {
    let row = castle_functions::Entity::delete_by_id((castle_id, func_type));
    row.exec(db).await.map(drop)
}
