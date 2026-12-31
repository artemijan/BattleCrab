//! Character, account and sub-class writes — the `DbCommand` arms that
//! touch a player's own rows.

use crate::{
    DbCommand, DbEvent, EventTx, count_characters, delete, delete_char, insert, name_exists,
    reload, store_player, store_players, update, update_by_id, upsert, warn_err,
};
use data::model::components::player::WORLD_CHAT_USED;
use entities::entity::characters::{self, Column as Char};
use entities::entity::{
    account_gsdata, account_premium, bbs_favorites, buffer_schemes, character_daily_rewards,
    character_hennas, character_item_reuse_save, character_quests, character_recipebook,
    character_reco_bonus, character_shortcuts, character_skills, character_skills_save,
    character_subclasses, character_variables, items,
};
use entities::sea_orm::sea_query::{CaseStatement, Expr};
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::MarkDelete {
            client_id,
            account,
            char_id,
            delete_time,
        } => {
            warn_err(set_char(db, char_id, [(Char::Deletetime, delete_time.into())]).await);
            return reload(db, event_tx, client_id, account, true).await;
        }
        DbCommand::RestoreCharacter {
            client_id,
            account,
            char_id,
        } => {
            warn_err(set_char(db, char_id, [(Char::Deletetime, 0.into())]).await);
            return reload(db, event_tx, client_id, account, true).await;
        }
        DbCommand::DeleteCharacter { char_id } => return delete_char(db, char_id).await,
        DbCommand::CountCharacters { account } => {
            return send_char_count(db, event_tx, account).await;
        }
        DbCommand::CheckNameCreatable { client_id, name } => {
            return check_name_creatable(db, event_tx, client_id, name).await;
        }
        DbCommand::DeleteQuestRows {
            char_id,
            quest_names,
        } => {
            use character_quests::Column;
            let rows = [Column::CharId.eq(char_id), Column::Name.is_in(quest_names)];
            delete::<character_quests::Entity>(db, rows).await
        }
        DbCommand::StorePlayer { save } => return store_player(db, &save).await,
        DbCommand::StorePlayers { saves } => return store_players(db, &saves).await,
        DbCommand::WipeSubclassSlot {
            char_id,
            class_index,
            old_class_id,
        } => return wipe_subclass_slot(db, char_id, class_index, old_class_id).await,
        DbCommand::DeleteSkillSave {
            char_id,
            class_index,
        } => delete_skill_save(db, char_id, class_index).await,
        DbCommand::StoreSubClass {
            char_id,
            class_id,
            class_index,
            level,
            exp,
            sp,
            vitality_points,
            dual,
        } => {
            let row = character_subclasses::Model {
                char_id,
                class_id,
                exp,
                sp,
                level,
                vitality_points,
                class_index,
                dual_class: i32::from(dual),
            };
            upsert(db, row).await
        }
        DbCommand::UpdateOnlineStatus { char_id, online } => {
            let cols = [
                (Char::Online, online.into()),
                (Char::LastAccess, commons::util::now_millis().into()),
            ];
            set_char(db, char_id, cols).await
        }
        DbCommand::SetAccessLevel { char_id, level } => {
            set_char(db, char_id, [(Char::Accesslevel, level.into())]).await
        }
        DbCommand::StoreDailyMission {
            char_id,
            reward_id,
            status,
            progress,
            last_completed,
        } => {
            let row = character_daily_rewards::Model {
                char_id,
                reward_id,
                status,
                progress,
                last_completed,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteCharVar { char_id, var } => {
            delete::<character_variables::Entity>(db, char_var(char_id, &var)).await
        }
        DbCommand::StoreCharVar {
            char_id,
            var,
            value,
        } => {
            // The table has no unique key, so replace by delete + insert
            // (Java `REMOVE_UNCLAIMED_POINTS` then `INSERT_UNCLAIMED_POINTS`).
            warn_err(delete::<character_variables::Entity>(db, char_var(char_id, &var)).await);
            let row = character_variables::Model {
                char_id,
                var,
                val: value,
            };
            insert(db, row).await
        }
        DbCommand::DeleteCharVarForAll { var }
        | DbCommand::DeleteCharacterVariableEverywhere { var } => {
            let rows = [character_variables::Column::Var.eq(var)];
            delete::<character_variables::Entity>(db, rows).await
        }
        DbCommand::ResetRecommends => return reset_recommends(db).await,
        DbCommand::ResetWorldChatPoints => {
            // Java `resetWorldChatPoints`:
            // `UPDATE character_variables SET val = 0 WHERE var = ?`,
            // unfiltered by character exactly as upstream.
            use character_variables::Column;
            let used = [Column::Var.eq(WORLD_CHAT_USED)];
            update::<character_variables::Entity>(db, [(Column::Val, "0".into())], used).await
        }
        DbCommand::ResetDailySkillReuse { skill_ids } => {
            let rows = [character_skills_save::Column::SkillId.is_in(skill_ids)];
            delete::<character_skills_save::Entity>(db, rows).await
        }
        DbCommand::ResetDailyItemReuse { item_ids } => {
            let rows = [character_item_reuse_save::Column::ItemId.is_in(item_ids)];
            delete::<character_item_reuse_save::Entity>(db, rows).await
        }
        DbCommand::ResetVitality { weekly } => return reset_vitality(db, weekly).await,
        DbCommand::RepairCharacter { char_name } => return repair_character(db, &char_name).await,
        DbCommand::MoveOfflineCharacter {
            client_id,
            char_name,
            x,
            y,
            z,
        } => {
            return move_offline_character(db, event_tx, client_id, char_name, (x, y, z)).await;
        }
        account_command => write_account(db, event_tx, account_command).await,
    };
    warn_err(written);
}

/// The other half of [`handle`]: what belongs to an account, and the buffer
/// schemes and favorites.
async fn write_account(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    cmd: DbCommand,
) -> Result<(), DbErr> {
    match cmd {
        DbCommand::LoadSecondaryAuth { client_id, account } => {
            load_secondary_auth(db, event_tx, client_id, account).await;
            Ok(())
        }
        DbCommand::StoreAccountVar {
            account_name,
            var,
            value,
        } => {
            let row = account_gsdata::Model {
                account_name,
                var,
                value,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteAccountVar { account_name, var } => {
            use account_gsdata::Column;
            let row = [Column::AccountName.eq(account_name), Column::Var.eq(var)];
            delete::<account_gsdata::Entity>(db, row).await
        }
        DbCommand::DeleteAccountVarForAll { var } => {
            delete::<account_gsdata::Entity>(db, [account_gsdata::Column::Var.eq(var)]).await
        }
        DbCommand::StorePremium {
            account_name,
            enddate,
        } => {
            let row = account_premium::Model {
                account_name,
                enddate,
            };
            upsert(db, row).await
        }
        DbCommand::DeletePremium { account_name } => {
            let row = account_premium::Entity::delete_by_id(account_name);
            row.exec(db).await.map(drop)
        }
        DbCommand::StoreBufferScheme {
            object_id,
            scheme_name,
            skills,
        } => {
            let row = buffer_schemes::Model {
                object_id,
                scheme_name,
                skills,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteBufferScheme {
            object_id,
            scheme_name,
        } => {
            let row = buffer_schemes::Entity::delete_by_id((object_id, scheme_name));
            row.exec(db).await.map(drop)
        }
        DbCommand::StoreFavorite {
            fav_id,
            player_id,
            title,
            bypass,
            add_date,
        } => {
            let row = bbs_favorites::Model {
                fav_id,
                player_id,
                fav_title: title,
                fav_bypass: bypass,
                fav_add_date: add_date,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteFavorite { player_id, fav_id } => {
            use bbs_favorites::Column;
            let row = [Column::PlayerId.eq(player_id), Column::FavId.eq(fav_id)];
            delete::<bbs_favorites::Entity>(db, row).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-characters command here"),
    }
}

async fn set_char(
    db: &DatabaseConnection,
    char_id: i32,
    cols: impl IntoIterator<Item = (Char, Expr)>,
) -> Result<(), DbErr> {
    update_by_id::<characters::Entity>(db, char_id, cols).await
}

async fn send_char_count(db: &DatabaseConnection, event_tx: &EventTx, account: String) {
    let (count, del_times) = count_characters(db, &account).await;
    let _ = event_tx.send(DbEvent::CharCount {
        account,
        count,
        del_times,
    });
}

async fn check_name_creatable(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    name: String,
) {
    // RequestCharacterNameCreatable: NAME_ALREADY_EXISTS=2,
    // INVALID_LENGTH=3, creatable=-1 (validity was checked already).
    let result = if name_exists(db, &name).await {
        2
    } else if name.chars().count() > 16 {
        3
    } else {
        -1
    };
    let _ = event_tx.send(DbEvent::NameCreatable { client_id, result });
}

pub(super) async fn set_all_offline(db: &DatabaseConnection) {
    let offline = [(Char::Online, 0.into())];
    warn_err(update::<characters::Entity>(db, offline, [Char::Online.ne(0)]).await);
}

async fn delete_skill_save(
    db: &DatabaseConnection,
    char_id: i32,
    class_index: i32,
) -> Result<(), DbErr> {
    use character_skills_save::Column;
    let rows = [
        Column::CharId.eq(char_id),
        Column::ClassIndex.eq(class_index),
    ];
    delete::<character_skills_save::Entity>(db, rows).await
}

/// The rows of one character variable.
fn char_var(char_id: i32, var: &str) -> [Expr; 2] {
    use character_variables::Column;
    [Column::CharId.eq(char_id), Column::Var.eq(var)]
}

async fn wipe_subclass_slot(
    db: &DatabaseConnection,
    char_id: i32,
    class_index: i32,
    old_class_id: i32,
) {
    use character_recipebook::Column as Recipe;
    use character_subclasses::Column as Sub;
    let subclass = [Sub::CharId.eq(char_id), Sub::ClassId.eq(old_class_id)];
    warn_err(delete::<character_subclasses::Entity>(db, subclass).await);
    let of_slot = [
        character_skills::Column::CharId.eq(char_id),
        character_skills::Column::ClassIndex.eq(class_index),
    ];
    warn_err(delete::<character_skills::Entity>(db, of_slot).await);
    let of_slot = [
        character_hennas::Column::CharId.eq(char_id),
        character_hennas::Column::ClassIndex.eq(class_index),
    ];
    warn_err(delete::<character_hennas::Entity>(db, of_slot).await);
    let of_slot = [
        character_shortcuts::Column::CharId.eq(char_id),
        character_shortcuts::Column::ClassIndex.eq(class_index),
    ];
    warn_err(delete::<character_shortcuts::Entity>(db, of_slot).await);
    // `DELETE_SKILL_SAVE`: the slot's stored effects and reuses.
    warn_err(delete_skill_save(db, char_id, class_index).await);
    // The slot's dwarven recipe book. Java leaves these rows behind, so the
    // class that replaces the slot inherits the old class's dwarven recipes:
    // a Java bug, fixed here. A subclass index is never 0, so the common
    // recipes (`classIndex = 0`) are out of reach.
    let dwarven = [
        Recipe::CharId.eq(char_id),
        Recipe::ClassIndex.eq(class_index),
        Recipe::Type.eq(1),
    ];
    warn_err(delete::<character_recipebook::Entity>(db, dwarven).await);
}

/// `SecondaryPasswordAuth.loadPassword`: `SELECT var, value FROM
/// account_gsdata WHERE account_name=? AND var LIKE 'secauth_%'`, keeping the
/// two rows it reads. An unreadable table answers with neither, as Java's
/// catch leaves the fields at their defaults.
async fn load_secondary_auth(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
) {
    use crate::{SECAUTH_VAR_PWD, SECAUTH_VAR_WTE};
    let rows = account_gsdata::Entity::find()
        .filter(account_gsdata::Column::AccountName.eq(account))
        .filter(account_gsdata::Column::Var.starts_with("secauth_"))
        .all(db)
        .await
        .unwrap_or_default();
    let value_of = |var: &str| rows.iter().find(|r| r.var == var).map(|r| r.value.clone());
    let _ = event_tx.send(DbEvent::SecondaryAuthLoaded {
        client_id,
        password: value_of(SECAUTH_VAR_PWD),
        wrong_attempts: value_of(SECAUTH_VAR_WTE),
    });
}

async fn reset_recommends(db: &DatabaseConnection) {
    // `ExprTrait` is imported here rather than at module scope: it
    // adds `min`/`max`/`add` to *every* type, which shadows the
    // `Ord` ones everywhere else in this file.
    use character_reco_bonus::{Column, Entity};
    use entities::sea_orm::sea_query::ExprTrait as _;
    // Java `DailyTaskManager.resetRecommends`: rec_left → 0 for
    // everyone; rec_have → 0 for those at/under 20, else -20.
    for (have, who) in [
        (0.into(), Column::RecHave.lte(20)),
        (Expr::col(Column::RecHave).sub(20), Column::RecHave.gt(20)),
    ] {
        let cols = [(Column::RecLeft, 0.into()), (Column::RecHave, have)];
        warn_err(update::<Entity>(db, cols, [who]).await);
    }
}

async fn reset_vitality(db: &DatabaseConnection, weekly: bool) {
    // Java `resetVitalityDaily`/`resetVitalityWeekly` — both the
    // `characters` and `character_subclasses` rows. `MAX/4` is added
    // uncapped (as Java does); the read-side clamp hides any overflow.
    const MAX: i32 = 140_000;
    // `ExprTrait` is imported here rather than at module scope: it
    // adds `min`/`max`/`add` to *every* type, which shadows the
    // `Ord` ones everywhere else in this file.
    use entities::sea_orm::sea_query::ExprTrait as _;
    // Daily adds a quarter of the cap unless the pool is already
    // full; weekly refills it outright.
    fn refill<C: ColumnTrait>(col: C, weekly: bool) -> Expr {
        if weekly {
            Expr::value(MAX)
        } else {
            CaseStatement::new()
                .case(Expr::col(col).eq(MAX), Expr::col(col))
                .finally(Expr::col(col).add(MAX / 4))
                .into()
        }
    }
    let points = Char::VitalityPoints;
    let cols = [(points, refill(points, weekly))];
    warn_err(update::<characters::Entity>(db, cols, []).await);
    let points = character_subclasses::Column::VitalityPoints;
    let cols = [(points, refill(points, weekly))];
    warn_err(update::<character_subclasses::Entity>(db, cols, []).await);
}

/// `AdminTeleport.changeCharacterPosition`: move an offline character's
/// stored position, and report whether any row changed.
async fn move_offline_character(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_name: String,
    (x, y, z): (i32, i32, i32),
) {
    let moved = characters::Entity::update_many()
        .col_expr(Char::X, x.into())
        .col_expr(Char::Y, y.into())
        .col_expr(Char::Z, z.into())
        .filter(Char::CharName.eq(&char_name))
        .exec(db)
        .await
        .is_ok_and(|r| r.rows_affected > 0);
    let _ = event_tx.send(DbEvent::OfflineCharacterMoved {
        client_id,
        char_name,
        x,
        y,
        z,
        moved,
    });
}

/// Java `AdminRepairChar`, verbatim. Best-effort: each statement is
/// independent, keyed by name / resolved id.
async fn repair_character(db: &DatabaseConnection, char_name: &str) {
    let town = [
        (Char::X, (-84318).into()),
        (Char::Y, 244_579.into()),
        (Char::Z, (-3730).into()),
    ];
    warn_err(update::<characters::Entity>(db, town, [Char::CharName.eq(char_name)]).await);
    let found = characters::Entity::find()
        .filter(Char::CharName.eq(char_name))
        .one(db)
        .await;
    let Ok(Some(characters::Model { char_id, .. })) = found else {
        return;
    };
    let shortcuts = [character_shortcuts::Column::CharId.eq(char_id)];
    warn_err(delete::<character_shortcuts::Entity>(db, shortcuts).await);
    // J, fixed: Java's `UPDATE items SET loc="INVENTORY" WHERE owner_id=?`
    // also pulls the warehouse, freight and mail items into the bag;
    // the repair is for the equipped ones.
    let worn = [
        items::Column::OwnerId.eq(char_id),
        items::Column::Loc.eq("PAPERDOLL"),
    ];
    let taken_off = [(items::Column::Loc, "INVENTORY".into())];
    warn_err(update::<items::Entity>(db, taken_off, worn).await);
}
