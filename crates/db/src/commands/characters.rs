//! Character, account and sub-class writes — the `DbCommand` arms that
//! touch a player's own rows.

use super::super::DbCommand;
use super::super::DbEvent;
use super::super::EventTx;
use super::super::count_characters;
use super::super::delete_char;
use super::super::name_exists;
use super::super::reload;
use super::super::store_player;
use super::super::store_players;
use super::super::warn_err;
use super::set_char_col;
use entities::entity;
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::sea_query::CaseStatement;
use entities::sea_orm::sea_query::Expr;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    match cmd {
        DbCommand::MarkDelete {
            client_id,
            account,
            char_id,
            delete_time,
        } => mark_delete(db, event_tx, client_id, account, char_id, delete_time).await,
        DbCommand::RestoreCharacter {
            client_id,
            account,
            char_id,
        } => restore_character(db, event_tx, client_id, account, char_id).await,
        DbCommand::DeleteCharacter { char_id } => delete_char(db, char_id).await,
        DbCommand::CountCharacters { account } => send_char_count(db, event_tx, account).await,
        DbCommand::CheckNameCreatable { client_id, name } => {
            check_name_creatable(db, event_tx, client_id, name).await
        }
        DbCommand::DeleteQuestRows {
            char_id,
            quest_names,
        } => delete_quest_rows(db, char_id, quest_names).await,
        DbCommand::StorePlayer { save } => store_player(db, &save).await,
        DbCommand::StorePlayers { saves } => store_players(db, &saves).await,
        DbCommand::WipeSubclassSlot {
            char_id,
            class_index,
            old_class_id,
        } => wipe_subclass_slot(db, char_id, class_index, old_class_id).await,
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
            store_sub_class(
                db,
                char_id,
                data::model::SubClass {
                    class_id,
                    class_index,
                    level,
                    exp,
                    sp,
                    vitality_points,
                    dual,
                },
            )
            .await
        }
        DbCommand::UpdateOnlineStatus { char_id, online } => {
            update_online_status(db, char_id, online).await
        }
        DbCommand::SetAccessLevel { char_id, level } => set_access_level(db, char_id, level).await,
        DbCommand::LoadSecondaryAuth { client_id, account } => {
            load_secondary_auth(db, event_tx, client_id, account).await
        }
        DbCommand::StoreAccountVar {
            account_name,
            var,
            value,
        } => store_account_var(db, account_name, var, value).await,
        DbCommand::DeleteCharVarForAll { var } => delete_char_var_for_all(db, var).await,
        DbCommand::DeleteAccountVar { account_name, var } => {
            delete_account_var(db, account_name, var).await
        }
        DbCommand::DeleteAccountVarForAll { var } => delete_account_var_for_all(db, var).await,
        DbCommand::StoreDailyMission {
            char_id,
            reward_id,
            status,
            progress,
            last_completed,
        } => store_daily_mission(db, char_id, reward_id, status, progress, last_completed).await,
        DbCommand::DeleteCharVar { char_id, var } => delete_char_var(db, char_id, var).await,
        DbCommand::StoreCharVar {
            char_id,
            var,
            value,
        } => store_char_var(db, char_id, var, value).await,
        DbCommand::StorePremium {
            account_name,
            enddate,
        } => store_premium(db, account_name, enddate).await,
        DbCommand::DeletePremium { account_name } => delete_premium(db, account_name).await,
        DbCommand::StoreBufferScheme {
            object_id,
            scheme_name,
            skills,
        } => store_buffer_scheme(db, object_id, scheme_name, skills).await,
        DbCommand::DeleteBufferScheme {
            object_id,
            scheme_name,
        } => delete_buffer_scheme(db, object_id, scheme_name).await,
        DbCommand::StoreFavorite {
            fav_id,
            player_id,
            title,
            bypass,
            add_date,
        } => store_favorite(db, fav_id, player_id, title, bypass, add_date).await,
        DbCommand::DeleteFavorite { player_id, fav_id } => {
            delete_favorite(db, player_id, fav_id).await
        }
        DbCommand::ResetRecommends => reset_recommends(db).await,
        DbCommand::ResetWorldChatPoints => reset_world_chat_points(db).await,
        DbCommand::DeleteCharacterVariableEverywhere { var } => {
            delete_char_var_for_all(db, var).await
        }
        DbCommand::ResetDailySkillReuse { skill_ids } => {
            reset_daily_skill_reuse(db, skill_ids).await
        }
        DbCommand::ResetDailyItemReuse { item_ids } => reset_daily_item_reuse(db, item_ids).await,
        DbCommand::ResetVitality { weekly } => reset_vitality(db, weekly).await,
        DbCommand::RepairCharacter { char_name } => repair_character(db, char_name).await,
        DbCommand::MoveOfflineCharacter {
            client_id,
            char_name,
            x,
            y,
            z,
        } => move_offline_character(db, event_tx, client_id, char_name, (x, y, z)).await,
        _ => unreachable!("`db::commands::handle` routed a non-characters command here"),
    }
}

pub(super) async fn mark_delete(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
    char_id: i32,
    delete_time: i64,
) {
    set_char_col(
        db,
        char_id,
        entity::characters::Column::Deletetime,
        delete_time.into(),
    )
    .await;
    reload(db, event_tx, client_id, account, true).await;
}

pub(super) async fn restore_character(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
    char_id: i32,
) {
    set_char_col(
        db,
        char_id,
        entity::characters::Column::Deletetime,
        0.into(),
    )
    .await;
    reload(db, event_tx, client_id, account, true).await;
}

pub(super) async fn send_char_count(db: &DatabaseConnection, event_tx: &EventTx, account: String) {
    let (count, del_times) = count_characters(db, &account).await;
    let _ = event_tx.send(DbEvent::CharCount {
        account,
        count,
        del_times,
    });
}

pub(super) async fn check_name_creatable(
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

pub(super) async fn update_online_status(db: &DatabaseConnection, char_id: i32, online: i32) {
    warn_err(
        entity::characters::Entity::update_many()
            .col_expr(entity::characters::Column::Online, Expr::value(online))
            .col_expr(
                entity::characters::Column::LastAccess,
                Expr::value(commons::util::now_millis()),
            )
            .filter(entity::characters::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn set_all_offline(db: &DatabaseConnection) {
    warn_err(
        entity::characters::Entity::update_many()
            .col_expr(entity::characters::Column::Online, Expr::value(0))
            .filter(entity::characters::Column::Online.ne(0))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_quest_rows(
    db: &DatabaseConnection,
    char_id: i32,
    quest_names: Vec<String>,
) {
    warn_err(
        entity::character_quests::Entity::delete_many()
            .filter(entity::character_quests::Column::CharId.eq(char_id))
            .filter(entity::character_quests::Column::Name.is_in(quest_names))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_skill_save(db: &DatabaseConnection, char_id: i32, class_index: i32) {
    warn_err(
        entity::character_skills_save::Entity::delete_many()
            .filter(entity::character_skills_save::Column::CharId.eq(char_id))
            .filter(entity::character_skills_save::Column::ClassIndex.eq(class_index))
            .exec(db)
            .await,
    );
}

pub(super) async fn wipe_subclass_slot(
    db: &DatabaseConnection,
    char_id: i32,
    class_index: i32,
    old_class_id: i32,
) {
    warn_err(
        entity::character_subclasses::Entity::delete_many()
            .filter(entity::character_subclasses::Column::CharId.eq(char_id))
            .filter(entity::character_subclasses::Column::ClassId.eq(old_class_id))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_skills::Entity::delete_many()
            .filter(entity::character_skills::Column::CharId.eq(char_id))
            .filter(entity::character_skills::Column::ClassIndex.eq(class_index))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_hennas::Entity::delete_many()
            .filter(entity::character_hennas::Column::CharId.eq(char_id))
            .filter(entity::character_hennas::Column::ClassIndex.eq(class_index))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_shortcuts::Entity::delete_many()
            .filter(entity::character_shortcuts::Column::CharId.eq(char_id))
            .filter(entity::character_shortcuts::Column::ClassIndex.eq(class_index))
            .exec(db)
            .await,
    );
    // `DELETE_SKILL_SAVE`: the slot's stored effects and reuses.
    warn_err(
        entity::character_skills_save::Entity::delete_many()
            .filter(entity::character_skills_save::Column::CharId.eq(char_id))
            .filter(entity::character_skills_save::Column::ClassIndex.eq(class_index))
            .exec(db)
            .await,
    );
    // The slot's dwarven recipe book. Java leaves these rows behind, so the
    // class that replaces the slot inherits the old class's dwarven recipes:
    // a Java bug, fixed here. A subclass index is never 0, so the common
    // recipes (`classIndex = 0`) are out of reach.
    warn_err(
        entity::character_recipebook::Entity::delete_many()
            .filter(entity::character_recipebook::Column::CharId.eq(char_id))
            .filter(entity::character_recipebook::Column::ClassIndex.eq(class_index))
            .filter(entity::character_recipebook::Column::Type.eq(1))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_sub_class(
    db: &DatabaseConnection,
    char_id: i32,
    slot: data::model::SubClass,
) {
    warn_err(
        entity::character_subclasses::Entity::insert(entity::character_subclasses::ActiveModel {
            char_id: Set(char_id),
            class_id: Set(slot.class_id),
            exp: Set(slot.exp),
            sp: Set(slot.sp),
            level: Set(slot.level),
            vitality_points: Set(slot.vitality_points),
            class_index: Set(slot.class_index),
            dual_class: Set(i32::from(slot.dual)),
        })
        .on_conflict(
            OnConflict::columns([
                entity::character_subclasses::Column::CharId,
                entity::character_subclasses::Column::ClassId,
            ])
            .update_columns([
                entity::character_subclasses::Column::Exp,
                entity::character_subclasses::Column::Sp,
                entity::character_subclasses::Column::Level,
                entity::character_subclasses::Column::ClassIndex,
                entity::character_subclasses::Column::VitalityPoints,
                entity::character_subclasses::Column::DualClass,
            ])
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn set_access_level(db: &DatabaseConnection, char_id: i32, level: i32) {
    set_char_col(
        db,
        char_id,
        entity::characters::Column::Accesslevel,
        level.into(),
    )
    .await;
}

/// `SecondaryPasswordAuth.loadPassword`: `SELECT var, value FROM
/// account_gsdata WHERE account_name=? AND var LIKE 'secauth_%'`, keeping the
/// two rows it reads. An unreadable table answers with neither, as Java's
/// catch leaves the fields at their defaults.
pub(super) async fn load_secondary_auth(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
) {
    use crate::{SECAUTH_VAR_PWD, SECAUTH_VAR_WTE};
    let rows = entity::account_gsdata::Entity::find()
        .filter(entity::account_gsdata::Column::AccountName.eq(account))
        .filter(entity::account_gsdata::Column::Var.starts_with("secauth_"))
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

pub(super) async fn store_account_var(
    db: &DatabaseConnection,
    account_name: String,
    var: String,
    value: String,
) {
    warn_err(
        entity::account_gsdata::Entity::insert(entity::account_gsdata::ActiveModel {
            account_name: Set(account_name),
            var: Set(var),
            value: Set(value),
        })
        .on_conflict(
            OnConflict::columns([
                entity::account_gsdata::Column::AccountName,
                entity::account_gsdata::Column::Var,
            ])
            .update_column(entity::account_gsdata::Column::Value)
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn store_char_var(
    db: &DatabaseConnection,
    char_id: i32,
    var: String,
    value: String,
) {
    // The table has no unique key, so replace by delete + insert
    // (Java `REMOVE_UNCLAIMED_POINTS` then `INSERT_UNCLAIMED_POINTS`).
    warn_err(
        entity::character_variables::Entity::delete_many()
            .filter(entity::character_variables::Column::CharId.eq(char_id))
            .filter(entity::character_variables::Column::Var.eq(var.clone()))
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_variables::Entity::insert(entity::character_variables::ActiveModel {
            char_id: Set(char_id),
            var: Set(var),
            val: Set(value),
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn store_premium(db: &DatabaseConnection, account_name: String, enddate: i64) {
    warn_err(
        entity::account_premium::Entity::insert(entity::account_premium::ActiveModel {
            account_name: Set(account_name),
            enddate: Set(enddate),
        })
        .on_conflict(
            OnConflict::column(entity::account_premium::Column::AccountName)
                .update_column(entity::account_premium::Column::Enddate)
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_premium(db: &DatabaseConnection, account_name: String) {
    warn_err(
        entity::account_premium::Entity::delete_by_id(account_name)
            .exec(db)
            .await,
    );
}

pub(super) async fn store_buffer_scheme(
    db: &DatabaseConnection,
    object_id: i32,
    scheme_name: String,
    skills: String,
) {
    warn_err(
        entity::buffer_schemes::Entity::insert(entity::buffer_schemes::ActiveModel {
            object_id: Set(object_id),
            scheme_name: Set(scheme_name),
            skills: Set(skills),
        })
        .on_conflict(
            OnConflict::columns([
                entity::buffer_schemes::Column::ObjectId,
                entity::buffer_schemes::Column::SchemeName,
            ])
            .update_column(entity::buffer_schemes::Column::Skills)
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_buffer_scheme(
    db: &DatabaseConnection,
    object_id: i32,
    scheme_name: String,
) {
    warn_err(
        entity::buffer_schemes::Entity::delete_by_id((object_id, scheme_name))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_favorite(
    db: &DatabaseConnection,
    fav_id: i32,
    player_id: i32,
    title: String,
    bypass: String,
    add_date: String,
) {
    warn_err(
        entity::bbs_favorites::Entity::insert(entity::bbs_favorites::ActiveModel {
            fav_id: Set(fav_id),
            player_id: Set(player_id),
            fav_title: Set(title),
            fav_bypass: Set(bypass),
            fav_add_date: Set(add_date),
        })
        .on_conflict(
            OnConflict::column(entity::bbs_favorites::Column::FavId)
                .update_columns([
                    entity::bbs_favorites::Column::PlayerId,
                    entity::bbs_favorites::Column::FavTitle,
                    entity::bbs_favorites::Column::FavBypass,
                    entity::bbs_favorites::Column::FavAddDate,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_favorite(db: &DatabaseConnection, player_id: i32, fav_id: i32) {
    warn_err(
        entity::bbs_favorites::Entity::delete_many()
            .filter(entity::bbs_favorites::Column::PlayerId.eq(player_id))
            .filter(entity::bbs_favorites::Column::FavId.eq(fav_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_recommends(db: &DatabaseConnection) {
    // Java `DailyTaskManager.resetRecommends`: rec_left → 0 for
    // everyone; rec_have → 0 for those at/under 20, else -20.
    warn_err(
        entity::character_reco_bonus::Entity::update_many()
            .col_expr(entity::character_reco_bonus::Column::RecLeft, 0.into())
            .col_expr(entity::character_reco_bonus::Column::RecHave, 0.into())
            .filter(entity::character_reco_bonus::Column::RecHave.lte(20))
            .exec(db)
            .await,
    );
    // `ExprTrait` is imported here rather than at module scope: it
    // adds `min`/`max`/`add` to *every* type, which shadows the
    // `Ord` ones everywhere else in this file.
    use entities::sea_orm::sea_query::ExprTrait as _;
    warn_err(
        entity::character_reco_bonus::Entity::update_many()
            .col_expr(entity::character_reco_bonus::Column::RecLeft, 0.into())
            .col_expr(
                entity::character_reco_bonus::Column::RecHave,
                Expr::col(entity::character_reco_bonus::Column::RecHave).sub(20),
            )
            .filter(entity::character_reco_bonus::Column::RecHave.gt(20))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_daily_mission(
    db: &DatabaseConnection,
    char_id: i32,
    reward_id: i32,
    status: i32,
    progress: i32,
    last_completed: i64,
) {
    use entity::character_daily_rewards as t;
    warn_err(
        t::Entity::insert(t::ActiveModel {
            char_id: Set(char_id),
            reward_id: Set(reward_id),
            status: Set(status),
            progress: Set(progress),
            last_completed: Set(last_completed),
        })
        .on_conflict(
            entities::sea_orm::sea_query::OnConflict::columns([
                t::Column::CharId,
                t::Column::RewardId,
            ])
            .update_columns([
                t::Column::Status,
                t::Column::Progress,
                t::Column::LastCompleted,
            ])
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_account_var(db: &DatabaseConnection, account_name: String, var: String) {
    warn_err(
        entity::account_gsdata::Entity::delete_many()
            .filter(entity::account_gsdata::Column::AccountName.eq(account_name))
            .filter(entity::account_gsdata::Column::Var.eq(var))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_account_var_for_all(db: &DatabaseConnection, var: String) {
    warn_err(
        entity::account_gsdata::Entity::delete_many()
            .filter(entity::account_gsdata::Column::Var.eq(var))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_char_var_for_all(db: &DatabaseConnection, var: String) {
    warn_err(
        entity::character_variables::Entity::delete_many()
            .filter(entity::character_variables::Column::Var.eq(var))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_char_var(db: &DatabaseConnection, char_id: i32, var: String) {
    warn_err(
        entity::character_variables::Entity::delete_many()
            .filter(entity::character_variables::Column::CharId.eq(char_id))
            .filter(entity::character_variables::Column::Var.eq(var))
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_world_chat_points(db: &DatabaseConnection) {
    // Java `resetWorldChatPoints`:
    // `UPDATE character_variables SET val = 0 WHERE var = ?`,
    // unfiltered by character exactly as upstream.
    warn_err(
        entity::character_variables::Entity::update_many()
            .col_expr(entity::character_variables::Column::Val, "0".into())
            .filter(
                entity::character_variables::Column::Var
                    .eq(data::model::components::player::WORLD_CHAT_USED),
            )
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_daily_skill_reuse(db: &DatabaseConnection, skill_ids: Vec<i32>) {
    warn_err(
        entity::character_skills_save::Entity::delete_many()
            .filter(entity::character_skills_save::Column::SkillId.is_in(skill_ids))
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_daily_item_reuse(db: &DatabaseConnection, item_ids: Vec<i32>) {
    warn_err(
        entity::character_item_reuse_save::Entity::delete_many()
            .filter(entity::character_item_reuse_save::Column::ItemId.is_in(item_ids))
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_vitality(db: &DatabaseConnection, weekly: bool) {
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
    warn_err(
        entity::characters::Entity::update_many()
            .col_expr(
                entity::characters::Column::VitalityPoints,
                refill(entity::characters::Column::VitalityPoints, weekly),
            )
            .exec(db)
            .await,
    );
    warn_err(
        entity::character_subclasses::Entity::update_many()
            .col_expr(
                entity::character_subclasses::Column::VitalityPoints,
                refill(entity::character_subclasses::Column::VitalityPoints, weekly),
            )
            .exec(db)
            .await,
    );
}

/// `AdminTeleport.changeCharacterPosition`: move an offline character's
/// stored position, and report whether any row changed.
pub(super) async fn move_offline_character(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_name: String,
    (x, y, z): (i32, i32, i32),
) {
    let moved = entity::characters::Entity::update_many()
        .col_expr(entity::characters::Column::X, x.into())
        .col_expr(entity::characters::Column::Y, y.into())
        .col_expr(entity::characters::Column::Z, z.into())
        .filter(entity::characters::Column::CharName.eq(&char_name))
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

pub(super) async fn repair_character(db: &DatabaseConnection, char_name: String) {
    // Java `AdminRepairChar`, verbatim. Best-effort: each statement
    // is independent, keyed by name / resolved id.
    warn_err(
        entity::characters::Entity::update_many()
            .col_expr(entity::characters::Column::X, (-84318).into())
            .col_expr(entity::characters::Column::Y, 244579.into())
            .col_expr(entity::characters::Column::Z, (-3730).into())
            .filter(entity::characters::Column::CharName.eq(&char_name))
            .exec(db)
            .await,
    );
    let obj_id = entity::characters::Entity::find()
        .filter(entity::characters::Column::CharName.eq(&char_name))
        .one(db)
        .await
        .ok()
        .flatten()
        .map(|c| c.char_id);
    if let Some(obj_id) = obj_id {
        warn_err(
            entity::character_shortcuts::Entity::delete_many()
                .filter(entity::character_shortcuts::Column::CharId.eq(obj_id))
                .exec(db)
                .await,
        );
        // J, fixed: Java's `UPDATE items SET loc="INVENTORY" WHERE owner_id=?`
        // also pulls the warehouse, freight and mail items into the bag;
        // the repair is for the equipped ones.
        warn_err(
            entity::items::Entity::update_many()
                .col_expr(entity::items::Column::Loc, "INVENTORY".into())
                .filter(entity::items::Column::OwnerId.eq(obj_id))
                .filter(entity::items::Column::Loc.eq("PAPERDOLL"))
                .exec(db)
                .await,
        );
    }
}
