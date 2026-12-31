//! Clan, alliance, pledge and crest writes.

use crate::{
    DbCommand, delete, insert, item_row_model, store_item_extras, update, update_by_id, upsert,
    warn_err,
};
use data::model::char_data::ItemRow;
use entities::entity::characters::{self, Column as Char};
use entities::entity::clan_data::{self, Column as Clan};
use entities::entity::{
    clan_notices, clan_privs, clan_skills, clan_subpledges, clan_variables, clan_wars, crests,
    items, pledge_applicant, pledge_recruit, pledge_waiting_list,
};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::{Expr, ExprTrait};
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::InsertClan {
            clan_id,
            name,
            leader_id,
        } => insert_clan(db, clan_id, name, leader_id).await,
        DbCommand::UpdateCharClan {
            char_id,
            clan_id,
            clan_privs,
        } => {
            let cols = [
                (Char::Clanid, clan_id.into()),
                (Char::ClanPrivs, clan_privs.into()),
            ];
            update_by_id::<characters::Entity>(db, char_id, cols).await
        }
        DbCommand::SaveClanSkill {
            clan_id,
            skill_id,
            skill_level,
            skill_name,
        } => {
            let row = clan_skills::Model {
                clan_id,
                skill_id,
                skill_level,
                skill_name: Some(skill_name),
                sub_pledge_id: -2,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteClanSkill { clan_id, skill_id } => {
            use clan_skills::Column;
            let row = [Column::ClanId.eq(clan_id), Column::SkillId.eq(skill_id)];
            delete::<clan_skills::Entity>(db, row).await
        }
        DbCommand::SaveClanVariable { clan_id, var, val } => {
            save_clan_variable(db, clan_id, var, val).await
        }
        DbCommand::DeleteClanVariable { clan_id, var } => {
            delete::<clan_variables::Entity>(db, clan_variable(clan_id, &var)).await
        }
        DbCommand::SaveClanNotice {
            clan_id,
            enabled,
            notice,
        } => {
            let row = clan_notices::Model {
                clan_id,
                enabled: enabled.to_string(),
                notice,
            };
            upsert(db, row).await
        }
        DbCommand::UpdateClanLeader { clan_id, leader_id } => {
            set_clan(db, clan_id, Clan::LeaderId, leader_id).await
        }
        DbCommand::UpdateClanCastle { clan_id, castle_id } => {
            set_clan(db, clan_id, Clan::HasCastle, castle_id).await
        }
        DbCommand::UpdateClanBloodAlliance { clan_id, count } => {
            set_clan(db, clan_id, Clan::BloodAllianceCount, count).await
        }
        DbCommand::UpdateClanBloodOath { clan_id, count } => {
            set_clan(db, clan_id, Clan::BloodOathCount, count).await
        }
        DbCommand::UpdateClanLevel { clan_id, level } => {
            set_clan(db, clan_id, Clan::ClanLevel, level).await
        }
        DbCommand::UpdateClanReputation {
            clan_id,
            reputation,
        } => set_clan(db, clan_id, Clan::ReputationScore, reputation).await,
        DbCommand::UpdateClanPenalties {
            clan_id,
            char_penalty_expiry_time,
            dissolving_expiry_time,
        } => {
            let cols = [
                (Clan::CharPenaltyExpiryTime, char_penalty_expiry_time.into()),
                (Clan::DissolvingExpiryTime, dissolving_expiry_time.into()),
            ];
            update_by_id::<clan_data::Entity>(db, clan_id, cols).await
        }
        DbCommand::RemoveClanMember {
            char_id,
            clan_join_expiry,
            clan_create_expiry,
        } => {
            let cols = [
                (Char::Clanid, 0.into()),
                (Char::Title, "".into()),
                (Char::ClanPrivs, 0.into()),
                (Char::ClanJoinExpiryTime, clan_join_expiry.into()),
                (Char::ClanCreateExpiryTime, clan_create_expiry.into()),
            ];
            update_by_id::<characters::Entity>(db, char_id, cols).await
        }
        DbCommand::SaveClanRankPrivs {
            clan_id,
            rank,
            privs,
        } => {
            let row = clan_privs::Model {
                clan_id,
                rank,
                party: 0,
                privs,
            };
            upsert(db, row).await
        }
        DbCommand::UpdateCharPowerGrade {
            char_id,
            power_grade,
        } => set_char(db, char_id, Char::PowerGrade, power_grade.into()).await,
        DbCommand::UpdateClanAlly {
            clan_id,
            ally_id,
            ally_name,
            penalty_expiry,
            penalty_type,
        } => {
            let cols = [
                (Clan::AllyId, ally_id.into()),
                (Clan::AllyName, ally_name.into()),
                (Clan::AllyPenaltyExpiryTime, penalty_expiry.into()),
                (Clan::AllyPenaltyType, penalty_type.into()),
            ];
            update_by_id::<clan_data::Entity>(db, clan_id, cols).await
        }
        DbCommand::InsertSubPledge {
            clan_id,
            pledge_type,
            name,
            leader_id,
        } => {
            let row = clan_subpledges::Model {
                clan_id,
                sub_pledge_id: pledge_type,
                name: Some(name),
                leader_id,
            };
            insert(db, row).await
        }
        DbCommand::UpdateSubPledge {
            clan_id,
            pledge_type,
            name,
            leader_id,
        } => {
            use clan_subpledges::Column;
            let cols = [
                (Column::LeaderId, leader_id.into()),
                (Column::Name, name.into()),
            ];
            let row = [
                Column::ClanId.eq(clan_id),
                Column::SubPledgeId.eq(pledge_type),
            ];
            update::<clan_subpledges::Entity>(db, cols, row).await
        }
        DbCommand::UpdateCharAcademyLevel {
            char_id,
            lvl_joined_academy,
        } => {
            set_char(
                db,
                char_id,
                Char::LvlJoinedAcademy,
                lvl_joined_academy.into(),
            )
            .await
        }
        DbCommand::UpdateCharApprenticeSponsor {
            char_id,
            apprentice,
            sponsor,
        } => {
            let cols = [
                (Char::Apprentice, apprentice.into()),
                (Char::Sponsor, sponsor.into()),
            ];
            update_by_id::<characters::Entity>(db, char_id, cols).await
        }
        DbCommand::UpdateCharPledgeType {
            char_id,
            pledge_type,
        } => set_char(db, char_id, Char::Subpledge, pledge_type.into()).await,
        DbCommand::InsertCrest { id, data, kind } => {
            let row = crests::Model {
                crest_id: id,
                data,
                r#type: kind,
            };
            insert(db, row).await
        }
        DbCommand::DeleteCrest { id } => {
            delete::<crests::Entity>(db, [crests::Column::CrestId.eq(id)]).await
        }
        DbCommand::UpdateClanCrest { clan_id, crest_id } => {
            set_clan(db, clan_id, Clan::CrestId, crest_id).await
        }
        DbCommand::UpdateClanCrestLarge {
            clan_id,
            crest_large_id,
        } => set_clan(db, clan_id, Clan::CrestLargeId, crest_large_id).await,
        DbCommand::UpdateClanAllyCrestSelf {
            clan_id,
            ally_crest_id,
        } => set_clan(db, clan_id, Clan::AllyCrestId, ally_crest_id).await,
        DbCommand::UpdateAllyCrestForAlliance {
            ally_id,
            ally_crest_id,
        } => {
            let cols = [(Clan::AllyCrestId, ally_crest_id.into())];
            update::<clan_data::Entity>(db, cols, [Clan::AllyId.eq(ally_id)]).await
        }
        DbCommand::StoreClanWarehouse { clan_id, items } => {
            return store_clan_warehouse(db, clan_id, items).await;
        }
        DbCommand::DestroyClan {
            clan_id,
            leader_id,
            leader_expiry,
        } => return destroy_clan(db, clan_id, leader_id, leader_expiry).await,
        DbCommand::UpdateClanNewLeader {
            clan_id,
            new_leader_id,
        } => set_clan(db, clan_id, Clan::NewLeaderId, new_leader_id).await,
        DbCommand::UpdateCharClanJoinExpiry { char_id, expiry } => {
            set_char(db, char_id, Char::ClanJoinExpiryTime, expiry.into()).await
        }
        DbCommand::UpdateCharClanCreateExpiry { char_id, expiry } => {
            set_char(db, char_id, Char::ClanCreateExpiryTime, expiry.into()).await
        }
        recruiting_or_war => write_recruiting_or_war(db, recruiting_or_war).await,
    };
    warn_err(written);
}

/// The other half of [`handle`]: the clan entry board and the clan wars.
async fn write_recruiting_or_war(db: &DatabaseConnection, cmd: DbCommand) -> Result<(), DbErr> {
    match cmd {
        DbCommand::UpsertPledgeApplicant {
            player_id,
            clan_id,
            karma,
            message,
        } => {
            let row = pledge_applicant::Model {
                char_id: player_id,
                clan_id,
                karma,
                message,
            };
            upsert(db, row).await
        }
        DbCommand::DeletePledgeApplicant { player_id, clan_id } => {
            let row = pledge_applicant::Entity::delete_by_id((player_id, clan_id));
            row.exec(db).await.map(drop)
        }
        DbCommand::InsertPledgeWaiting { player_id, karma } => {
            let row = pledge_waiting_list::Model {
                char_id: player_id,
                karma,
            };
            insert(db, row).await
        }
        DbCommand::DeletePledgeWaiting { player_id } => {
            let row = [pledge_waiting_list::Column::CharId.eq(player_id)];
            delete::<pledge_waiting_list::Entity>(db, row).await
        }
        DbCommand::InsertPledgeRecruit {
            clan_id,
            karma,
            information,
            detailed_information,
            application_type,
            recruit_type,
        } => {
            let row = pledge_recruit::Model {
                clan_id,
                karma,
                information,
                detailed_information,
                application_type,
                recruit_type,
            };
            insert(db, row).await
        }
        DbCommand::UpdatePledgeRecruit {
            clan_id,
            karma,
            information,
            detailed_information,
            application_type,
            recruit_type,
        } => {
            use pledge_recruit::Column;
            let cols = [
                (Column::Karma, karma.into()),
                (Column::Information, information.into()),
                (Column::DetailedInformation, detailed_information.into()),
                (Column::ApplicationType, application_type.into()),
                (Column::RecruitType, recruit_type.into()),
            ];
            update_by_id::<pledge_recruit::Entity>(db, clan_id, cols).await
        }
        DbCommand::DeletePledgeRecruit { clan_id } => {
            let row = [pledge_recruit::Column::ClanId.eq(clan_id)];
            delete::<pledge_recruit::Entity>(db, row).await
        }
        DbCommand::SaveClanWar {
            attacker,
            attacked,
            attacker_kills,
            attacked_kills,
            winner,
            start_time,
            end_time,
            state,
        } => {
            // The clan-id columns are `varchar(35)`; SQLite stored the bound
            // integers as text anyway, and `load_clan_wars` parses them back.
            let row = clan_wars::Model {
                clan1: attacker.to_string(),
                clan2: attacked.to_string(),
                clan1_kill: attacker_kills,
                clan2_kill: attacked_kills,
                winner_clan: winner.to_string(),
                start_time,
                end_time,
                state,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteClanWar { clan1, clan2 } => {
            use clan_wars::Column::{Clan1, Clan2};
            let (a, b) = (&clan1.to_string(), &clan2.to_string());
            let either_way = Clan1
                .eq(a)
                .and(Clan2.eq(b))
                .or(Clan1.eq(b).and(Clan2.eq(a)));
            delete::<clan_wars::Entity>(db, [either_way]).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-clans command here"),
    }
}

/// Sets one column of a character's row.
async fn set_char(
    db: &DatabaseConnection,
    char_id: i32,
    col: Char,
    value: Expr,
) -> Result<(), DbErr> {
    update_by_id::<characters::Entity>(db, char_id, [(col, value)]).await
}

/// Sets one column of a clan's row.
async fn set_clan(
    db: &DatabaseConnection,
    clan_id: i32,
    col: Clan,
    value: i32,
) -> Result<(), DbErr> {
    update_by_id::<clan_data::Entity>(db, clan_id, [(col, value.into())]).await
}

async fn insert_clan(
    db: &DatabaseConnection,
    clan_id: i32,
    name: String,
    leader_id: i32,
) -> Result<(), DbErr> {
    let row = clan_data::ActiveModel {
        clan_id: Set(clan_id),
        clan_name: Set(Some(name)),
        clan_level: Set(Some(0)),
        has_castle: Set(Some(0)),
        blood_alliance_count: Set(0),
        blood_oath_count: Set(0),
        ally_id: Set(Some(0)),
        ally_name: Set(None),
        leader_id: Set(Some(leader_id)),
        crest_id: Set(Some(0)),
        crest_large_id: Set(Some(0)),
        ally_crest_id: Set(Some(0)),
        new_leader_id: Set(0),
        ..Default::default()
    };
    insert(db, row).await
}

/// The table has no key on `(clanId, var)`, so a save is a delete and an
/// insert (Java's `saveNow` runs `UPDATE` for known keys, `INSERT` for new).
async fn save_clan_variable(
    db: &DatabaseConnection,
    clan_id: i32,
    var: String,
    val: String,
) -> Result<(), DbErr> {
    warn_err(delete::<clan_variables::Entity>(db, clan_variable(clan_id, &var)).await);
    let row = clan_variables::ActiveModel {
        clan_id: Set(clan_id),
        var: Set(var),
        val: Set(val),
    };
    let insert = clan_variables::Entity::insert(row);
    insert.exec_without_returning(db).await.map(drop)
}

/// The rows of one clan variable.
fn clan_variable(clan_id: i32, var: &str) -> [Expr; 2] {
    use clan_variables::Column;
    [Column::ClanId.eq(clan_id), Column::Var.eq(var)]
}

async fn destroy_clan(db: &DatabaseConnection, clan_id: i32, leader_id: i32, leader_expiry: i64) {
    warn_err(delete::<clan_data::Entity>(db, [Clan::ClanId.eq(clan_id)]).await);
    let skills = [clan_skills::Column::ClanId.eq(clan_id)];
    warn_err(delete::<clan_skills::Entity>(db, skills).await);
    let cols = [(Char::Clanid, 0.into()), (Char::ClanPrivs, 0.into())];
    warn_err(update::<characters::Entity>(db, cols, [Char::Clanid.eq(clan_id)]).await);
    warn_err(
        set_char(
            db,
            leader_id,
            Char::ClanCreateExpiryTime,
            leader_expiry.into(),
        )
        .await,
    );
}

async fn store_clan_warehouse(db: &DatabaseConnection, clan_id: i32, items: Vec<ItemRow>) {
    warn_err(delete::<items::Entity>(db, [items::Column::OwnerId.eq(clan_id)]).await);
    for it in &items {
        warn_err(insert(db, item_row_model(clan_id, it, None)).await);
    }
    warn_err(store_item_extras(db, &items).await);
}
