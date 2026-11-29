//! Character, account and sub-class writes — the `DbCommand` arms that
//! touch a player's own rows.

use super::super::DbEvent;
use super::super::EventTx;
use super::super::count_characters;
use super::super::name_exists;
use super::super::reload;
use super::super::warn_err;
use super::set_char_col;
use models::entity;
use models::sea_orm::ActiveValue::Set;
use models::sea_orm::DatabaseConnection;
use models::sea_orm::sea_query::CaseStatement;
use models::sea_orm::sea_query::Expr;
use models::sea_orm::sea_query::OnConflict;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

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
}

pub(super) async fn store_sub_class(
    db: &DatabaseConnection,
    char_id: i32,
    class_id: i32,
    class_index: i32,
    level: i32,
    exp: i64,
    sp: i64,
) {
    warn_err(
        entity::character_subclasses::Entity::insert(entity::character_subclasses::ActiveModel {
            char_id: Set(char_id),
            class_id: Set(class_id),
            exp: Set(exp),
            sp: Set(sp),
            level: Set(level),
            vitality_points: Set(0),
            class_index: Set(class_index),
            dual_class: Set(0),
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

pub(super) async fn insert_first_rebirth(db: &DatabaseConnection, char_id: i32) {
    use entity::rebirth_system::{ActiveModel, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            char_id: Set(char_id),
            rebirth_count: Set(1),
            selected_skills: Set(String::new()),
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn update_rebirth_count(db: &DatabaseConnection, char_id: i32, count: i32) {
    use entity::rebirth_system::{Column, Entity};
    warn_err(
        Entity::update_many()
            .col_expr(Column::RebirthCount, count.into())
            .filter(Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_rebirth_skills(db: &DatabaseConnection, char_id: i32, skills: String) {
    use entity::rebirth_system::{Column, Entity};
    warn_err(
        Entity::update_many()
            .col_expr(Column::SelectedSkills, skills.into())
            .filter(Column::CharId.eq(char_id))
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
    use models::sea_orm::sea_query::ExprTrait as _;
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

pub(super) async fn reset_world_chat_points(db: &DatabaseConnection) {
    // Java `resetWorldChatPoints`:
    // `UPDATE character_variables SET val = 0 WHERE var = ?`,
    // unfiltered by character exactly as upstream.
    warn_err(
        entity::character_variables::Entity::update_many()
            .col_expr(entity::character_variables::Column::Val, "0".into())
            .filter(
                entity::character_variables::Column::Var
                    .eq(crate::model::components::player::WORLD_CHAT_USED),
            )
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_daily_mission(db: &DatabaseConnection, reward_id: i32) {
    warn_err(
        entity::character_daily_rewards::Entity::delete_many()
            .filter(entity::character_daily_rewards::Column::RewardId.eq(reward_id))
            .filter(entity::character_daily_rewards::Column::Status.eq(3))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_instance_time(
    db: &DatabaseConnection,
    char_id: i32,
    template_id: i32,
    time: i64,
) {
    warn_err(
        entity::character_instance_time::Entity::insert(
            entity::character_instance_time::ActiveModel {
                char_id: Set(char_id),
                instance_id: Set(template_id),
                time: Set(time),
            },
        )
        .on_conflict(
            OnConflict::columns([
                entity::character_instance_time::Column::CharId,
                entity::character_instance_time::Column::InstanceId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn delete_instance_time(db: &DatabaseConnection, char_id: i32, template_id: i32) {
    warn_err(
        entity::character_instance_time::Entity::delete_many()
            .filter(entity::character_instance_time::Column::CharId.eq(char_id))
            .filter(entity::character_instance_time::Column::InstanceId.eq(template_id))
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

pub(super) async fn delete_account_vars_with_prefix(db: &DatabaseConnection, prefix: String) {
    warn_err(
        entity::account_gsdata::Entity::delete_many()
            .filter(entity::account_gsdata::Column::Var.starts_with(prefix))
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

pub(super) async fn store_collection(
    db: &DatabaseConnection,
    account_name: String,
    item_id: i32,
    collection_id: i32,
    index: i32,
) {
    warn_err(
        entity::collections::Entity::insert(entity::collections::ActiveModel {
            account_name: Set(account_name),
            item_id: Set(item_id),
            collection_id: Set(collection_id),
            index: Set(index),
        })
        .on_conflict(
            OnConflict::columns([
                entity::collections::Column::AccountName,
                entity::collections::Column::CollectionId,
                entity::collections::Column::Index,
            ])
            .update_column(entity::collections::Column::ItemId)
            .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn replace_prisoners(db: &DatabaseConnection, rows: Vec<crate::db::PrisonerRow>) {
    use entity::prisoners::{ActiveModel, Entity};
    warn_err(Entity::delete_many().exec(db).await);
    for r in rows {
        warn_err(
            Entity::insert(ActiveModel {
                char_id: Set(r.char_id),
                sentence_time: Set(r.sentence_time),
                time_spent: Set(r.time_spent),
                zone_id: Set(r.zone_id),
                bail_amount: Set(0),
            })
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn store_relics(
    db: &DatabaseConnection,
    account_name: String,
    rows: Vec<crate::db::RelicRow>,
) {
    use entity::relics::{ActiveModel, Column, Entity};
    for r in rows {
        warn_err(
            Entity::insert(ActiveModel {
                account_name: Set(account_name.clone()),
                relic_id: Set(r.relic_id),
                relic_level: Set(r.level),
                relic_count: Set(r.count),
                relic_index: Set(r.index),
                relic_summon_time: Set(r.summon_time),
            })
            .on_conflict(
                OnConflict::columns([Column::AccountName, Column::RelicId, Column::RelicIndex])
                    .update_columns([
                        Column::RelicLevel,
                        Column::RelicCount,
                        Column::RelicSummonTime,
                    ])
                    .to_owned(),
            )
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn store_relic_collections(
    db: &DatabaseConnection,
    account_name: String,
    rows: Vec<crate::db::RelicCollectionRow>,
) {
    use entity::relic_collections::{ActiveModel, Column, Entity};
    for r in rows {
        warn_err(
            Entity::insert(ActiveModel {
                account_name: Set(account_name.clone()),
                relic_id: Set(r.relic_id),
                relic_level: Set(r.level),
                relic_collection_id: Set(r.collection_id),
                index: Set(r.index),
            })
            .on_conflict(
                OnConflict::columns([
                    Column::AccountName,
                    Column::RelicCollectionId,
                    Column::Index,
                ])
                .update_columns([Column::RelicId, Column::RelicLevel])
                .to_owned(),
            )
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn store_collection_favorites(
    db: &DatabaseConnection,
    account_name: String,
    collection_ids: Vec<i32>,
) {
    warn_err(
        entity::collection_favorites::Entity::delete_many()
            .filter(entity::collection_favorites::Column::AccountName.eq(account_name.clone()))
            .exec(db)
            .await,
    );
    if collection_ids.is_empty() {
        return;
    }
    // A favourite added twice is one row (Java's `REPLACE INTO`).
    let mut ids = collection_ids;
    ids.sort_unstable();
    ids.dedup();
    warn_err(
        entity::collection_favorites::Entity::insert_many(ids.into_iter().map(|collection_id| {
            entity::collection_favorites::ActiveModel {
                account_name: Set(account_name.clone()),
                collection_id: Set(collection_id),
            }
        }))
        .exec(db)
        .await,
    );
}

pub(super) async fn load_purge_ranking(db: &DatabaseConnection, event_tx: &EventTx) {
    let rows = entity::character_purge::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    let by_category = (1..=9)
        .map(|category| {
            let mut ranked: Vec<(i32, i32)> = rows
                .iter()
                .filter(|r| r.category == category)
                .map(|r| (r.char_id, r.points + r.keys * 1_000_000))
                .collect();
            // `ORDER BY total DESC`; the character id breaks ties.
            ranked.sort_by_key(|&(char_id, total)| (std::cmp::Reverse(total), char_id));
            (category, ranked)
        })
        .collect();
    let _ = event_tx.send(DbEvent::PurgeRankingLoaded { by_category });
}

/// `RankManager`'s query limit.
const RANK_LIMIT: usize = 500;

pub(super) async fn load_character_ranking(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    since: i64,
) {
    use entity::characters::Column as C;
    // `(start - lastAccess < 30 days) AND accesslevel = 0 AND level > 39`.
    let mut rows = entity::characters::Entity::find()
        .filter(C::LastAccess.gt(since))
        .filter(C::Accesslevel.eq(0))
        .filter(C::Level.gt(39))
        .all(db)
        .await
        .unwrap_or_default();
    // `ORDER BY exp DESC, onlinetime DESC`, NULLs last as in MySQL; the
    // character id breaks the remaining ties.
    rows.sort_by_key(|r| {
        (
            std::cmp::Reverse(r.exp),
            std::cmp::Reverse(r.onlinetime),
            r.char_id,
        )
    });
    // The place in the same ordering over one race or one base class, within
    // that query's own 500.
    let place = |keep: &dyn Fn(&entity::characters::Model) -> bool, char_id: i32| {
        rows.iter()
            .filter(|r| keep(r))
            .take(RANK_LIMIT)
            .position(|r| r.char_id == char_id)
            .map_or(0, |i| i as i32 + 1)
    };
    let ranked = rows
        .iter()
        .take(RANK_LIMIT)
        .map(|r| {
            let race = r.race.unwrap_or_default();
            crate::db::CharRankRow {
                char_id: r.char_id,
                name: r.char_name.clone(),
                level: r.level.unwrap_or_default(),
                class_id: r.base_class,
                race,
                clan_id: r.clanid.unwrap_or_default(),
                race_rank: place(&|o| o.race == r.race, r.char_id),
                class_rank: place(&|o| o.base_class == r.base_class, r.char_id),
            }
        })
        .collect();
    // `SELECT_CHARACTERS_PVP`: the same characters by `kills DESC,
    // onlinetime DESC`; the race place is still the exp one.
    let mut by_kills: Vec<&entity::characters::Model> = rows.iter().collect();
    by_kills.sort_by_key(|r| {
        (
            std::cmp::Reverse(r.kills),
            std::cmp::Reverse(r.onlinetime),
            r.char_id,
        )
    });
    let pvp = by_kills
        .into_iter()
        .take(RANK_LIMIT)
        .map(|r| crate::db::PvpRankRow {
            char_id: r.char_id,
            name: r.char_name.clone(),
            level: r.level.unwrap_or_default(),
            class_id: r.base_class,
            race: r.race.unwrap_or_default(),
            clan_id: r.clanid.unwrap_or_default(),
            kills: r.kills,
            deaths: r.deaths,
            points: r.pvpkills.unwrap_or_default(),
            race_rank: place(&|o| o.race == r.race, r.char_id),
        })
        .collect();
    let lists = crate::db::RankingRows {
        chars: ranked,
        pvp,
        clans: load_clan_ranking(db).await,
        olympiad: load_olympiad_ranking(db).await,
        heroes: load_hero_ranking(db).await,
        pets: load_pet_ranking(db, since).await,
    };
    let _ = event_tx.send(DbEvent::CharacterRankingLoaded {
        lists: Box::new(lists),
    });
}

/// `heroes`' `(count, legend_count)` by character, every row
/// (`Hero.getCompleteHeroes`).
async fn hero_counts(db: &DatabaseConnection) -> std::collections::HashMap<i32, (i32, i32)> {
    entity::heroes::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|h| (h.char_id, (h.count, h.legend_count)))
        .collect()
}

/// `GET_CURRENT_CYCLE_DATA`: every noble with a character, by points (the
/// character id breaks ties), the first 500.
async fn load_olympiad_ranking(db: &DatabaseConnection) -> Vec<crate::db::OlyRankRow> {
    let mut nobles = entity::olympiad_nobles::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    nobles.sort_by_key(|n| (std::cmp::Reverse(n.olympiad_points), n.char_id));
    let chars = characters_by_id(db, nobles.iter().map(|n| n.char_id).collect()).await;
    let heroes = hero_counts(db).await;
    nobles
        .into_iter()
        .filter_map(|n| {
            let c = chars.get(&n.char_id)?;
            let (hero_count, legend_count) = heroes.get(&n.char_id).copied().unwrap_or_default();
            Some(crate::db::OlyRankRow {
                char_id: n.char_id,
                name: c.char_name.clone(),
                clan_id: c.clanid.unwrap_or_default(),
                level: c.level.unwrap_or_default(),
                class_id: c.base_class,
                won: n.competitions_won,
                lost: n.competitions_lost,
                drawn: n.competitions_drawn,
                points: n.olympiad_points,
                hero_count,
                legend_count,
            })
        })
        .take(RANK_LIMIT)
        .collect()
}

/// `RankManager.GET_HEROES`: the crowned heroes (`played = 1`) of access
/// level 0 with a last-cycle record, by that cycle's points then base class,
/// the first 500.
async fn load_hero_ranking(db: &DatabaseConnection) -> Vec<crate::db::HeroRankRow> {
    let heroes = entity::heroes::Entity::find()
        .filter(entity::heroes::Column::Played.eq(1))
        .all(db)
        .await
        .unwrap_or_default();
    let ids: Vec<i32> = heroes.iter().map(|h| h.char_id).collect();
    let chars = characters_by_id(db, ids.clone()).await;
    let eom: std::collections::HashMap<i32, entity::olympiad_nobles_eom::Model> =
        entity::olympiad_nobles_eom::Entity::find()
            .filter(entity::olympiad_nobles_eom::Column::CharId.is_in(ids))
            .all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|n| (n.char_id, n))
            .collect();
    let mut rows: Vec<(i32, crate::db::HeroRankRow)> = heroes
        .iter()
        .filter_map(|h| {
            let c = chars.get(&h.char_id)?;
            let n = eom.get(&h.char_id)?;
            (c.accesslevel == Some(0)).then(|| {
                (
                    h.char_id,
                    crate::db::HeroRankRow {
                        name: c.char_name.clone(),
                        clan_id: c.clanid.unwrap_or_default(),
                        race: c.race.unwrap_or_default(),
                        male: c.sex != Some(1),
                        base_class: c.base_class,
                        level: c.level.unwrap_or_default(),
                        legend_count: h.legend_count,
                        won: n.competitions_won,
                        lost: n.competitions_lost,
                        drawn: n.competitions_drawn,
                        points: n.olympiad_points,
                    },
                )
            })
        })
        .collect();
    rows.sort_by_key(|(id, r)| (std::cmp::Reverse(r.points), r.base_class, *id));
    rows.into_iter().take(RANK_LIMIT).map(|(_, r)| r).collect()
}

/// `SELECT_PETS`: pets above level 39 with an evolve row and their collar,
/// whose access-level-0 owner was seen since `since`, by pet exp then the
/// owner's online time (the collar breaks ties), the first 500.
async fn load_pet_ranking(db: &DatabaseConnection, since: i64) -> Vec<crate::db::PetRankRow> {
    let pets = entity::pets::Entity::find()
        .filter(entity::pets::Column::Level.gt(39))
        .all(db)
        .await
        .unwrap_or_default();
    let collars: Vec<i32> = pets.iter().map(|p| p.item_obj_id).collect();
    let evolved: std::collections::HashSet<i64> = entity::pet_evolves::Entity::find()
        .filter(entity::pet_evolves::Column::ItemObjId.is_in(collars.iter().map(|&c| i64::from(c))))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.item_obj_id)
        .collect();
    let items: std::collections::HashMap<i32, i32> = entity::items::Entity::find()
        .filter(entity::items::Column::ObjectId.is_in(collars))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|i| (i.object_id, i.item_id.unwrap_or_default()))
        .collect();
    let owners = characters_by_id(db, pets.iter().map(|p| p.owner_id).collect()).await;
    let mut rows: Vec<(&entity::pets::Model, &entity::characters::Model, i32)> = pets
        .iter()
        .filter(|p| evolved.contains(&i64::from(p.item_obj_id)))
        .filter_map(|p| {
            let owner = owners.get(&p.owner_id)?;
            let item_id = *items.get(&p.item_obj_id)?;
            (owner.last_access > since && owner.accesslevel == Some(0))
                .then_some((p, owner, item_id))
        })
        .collect();
    rows.sort_by_key(|(p, o, _)| {
        (
            std::cmp::Reverse(p.exp),
            std::cmp::Reverse(o.onlinetime),
            p.item_obj_id,
        )
    });
    rows.into_iter()
        .take(RANK_LIMIT)
        .map(|(p, o, item_id)| crate::db::PetRankRow {
            item_obj_id: p.item_obj_id,
            item_id,
            name: p.name.clone(),
            level: p.level,
            owner_id: o.char_id,
            owner_name: o.char_name.clone(),
            owner_race: o.race.unwrap_or_default(),
            owner_level: o.level.unwrap_or_default(),
            clan_id: o.clanid.unwrap_or_default(),
        })
        .collect()
}

async fn characters_by_id(
    db: &DatabaseConnection,
    ids: Vec<i32>,
) -> std::collections::HashMap<i32, entity::characters::Model> {
    entity::characters::Entity::find()
        .filter(entity::characters::Column::CharId.is_in(ids))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.char_id, c))
        .collect()
}

/// `ExOlympiadMyRankingInfo`'s queries.
pub(super) async fn load_olympiad_my_ranking(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_id: i32,
    class_id: i32,
) {
    // `WHERE class_id = ? ORDER BY olympiad_points DESC, competitions_won
    // DESC LIMIT 500`; the character id breaks the remaining ties.
    fn place(mut rows: Vec<(i32, i32, i32, i32, i32)>, char_id: i32) -> crate::db::OlyPlace {
        rows.sort_by_key(|&(id, points, won, ..)| {
            (std::cmp::Reverse(points), std::cmp::Reverse(won), id)
        });
        rows.iter()
            .take(RANK_LIMIT)
            .position(|r| r.0 == char_id)
            .map_or((0, 0, 0, 0, 0), |i| {
                let (_, points, won, lost, drawn) = rows[i];
                (i as i32 + 1, won, lost, drawn, points)
            })
    }
    let current = entity::olympiad_nobles::Entity::find()
        .filter(entity::olympiad_nobles::Column::ClassId.eq(class_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|n| {
            (
                n.char_id,
                n.olympiad_points,
                n.competitions_won,
                n.competitions_lost,
                n.competitions_drawn,
            )
        })
        .collect();
    let previous = entity::olympiad_nobles_eom::Entity::find()
        .filter(entity::olympiad_nobles_eom::Column::ClassId.eq(class_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|n| {
            (
                n.char_id,
                n.olympiad_points,
                n.competitions_won,
                n.competitions_lost,
                n.competitions_drawn,
            )
        })
        .collect();
    let hero = hero_counts(db)
        .await
        .get(&char_id)
        .copied()
        .unwrap_or_default();
    let _ = event_tx.send(DbEvent::OlympiadMyRankingLoaded {
        client_id,
        current: place(current, char_id),
        previous: place(previous, char_id),
        hero,
    });
}

/// `SELECT_CLANS`: clans not being dissolved whose leader is of access level
/// 0 and still in the clan, by `exp DESC` (NULLs last, as in MySQL; the
/// clan id breaks ties), the first 500.
async fn load_clan_ranking(db: &DatabaseConnection) -> Vec<crate::db::ClanRankRow> {
    use entity::clan_data::Column as K;
    let mut clans = entity::clan_data::Entity::find()
        .filter(K::DissolvingExpiryTime.eq(0))
        .all(db)
        .await
        .unwrap_or_default();
    clans.sort_by_key(|c| (std::cmp::Reverse(c.exp), c.clan_id));
    let leader_ids: Vec<i32> = clans.iter().filter_map(|c| c.leader_id).collect();
    let leaders: std::collections::HashMap<i32, entity::characters::Model> =
        entity::characters::Entity::find()
            .filter(entity::characters::Column::CharId.is_in(leader_ids))
            .filter(entity::characters::Column::Accesslevel.eq(0))
            .all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|c| (c.char_id, c))
            .collect();
    clans
        .into_iter()
        .filter_map(|c| {
            let leader = leaders.get(&c.leader_id?)?;
            (leader.clanid == Some(c.clan_id)).then(|| crate::db::ClanRankRow {
                clan_id: c.clan_id,
                clan_name: c.clan_name.clone().unwrap_or_default(),
                clan_level: c.clan_level.unwrap_or_default(),
                leader_name: leader.char_name.clone(),
                leader_level: leader.level.unwrap_or_default(),
                exp: i64::from(c.exp.unwrap_or_default()),
            })
        })
        .take(RANK_LIMIT)
        .collect()
}

pub(super) async fn store_ranking_history(
    db: &DatabaseConnection,
    char_id: i32,
    day: i32,
    ranking: i32,
    exp: i64,
    oldest_day: i32,
) {
    use entity::character_ranking_history::{ActiveModel, Column, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            char_id: Set(char_id),
            day: Set(day),
            ranking: Set(ranking),
            exp: Set(exp),
        })
        .on_conflict(
            OnConflict::columns([Column::CharId, Column::Day])
                .update_columns([Column::Ranking, Column::Exp])
                .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
    warn_err(
        Entity::delete_many()
            .filter(Column::CharId.eq(char_id))
            .filter(Column::Day.lt(oldest_day))
            .exec(db)
            .await,
    );
}

pub(super) async fn load_ranking_history(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_id: i32,
) {
    use entity::character_ranking_history::{Column, Entity};
    use models::sea_orm::QueryOrder;
    let rows = Entity::find()
        .filter(Column::CharId.eq(char_id))
        .order_by_desc(Column::Day)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.day, r.ranking, r.exp))
        .collect();
    let _ = event_tx.send(DbEvent::RankingHistoryLoaded {
        client_id,
        char_id,
        rows,
    });
}

pub(super) async fn delete_purge_row(db: &DatabaseConnection, char_id: i32, category: i32) {
    warn_err(
        entity::character_purge::Entity::delete_many()
            .filter(entity::character_purge::Column::CharId.eq(char_id))
            .filter(entity::character_purge::Column::Category.eq(category))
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

pub(super) async fn delete_skill_save_for_all(db: &DatabaseConnection, skill_id: i32) {
    warn_err(
        entity::character_skills_save::Entity::delete_many()
            .filter(entity::character_skills_save::Column::SkillId.eq(skill_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_item_reuse_for_all(db: &DatabaseConnection, item_id: i32) {
    warn_err(
        entity::character_item_reuse_save::Entity::delete_many()
            .filter(entity::character_item_reuse_save::Column::ItemId.eq(item_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn reset_vitality(db: &DatabaseConnection, weekly: bool) {
    // Java `resetVitalityDaily`/`resetVitalityWeekly` — both the
    // `characters` and `character_subclasses` rows. `MAX/4` is added
    // uncapped (as Java does); the read-side clamp hides any overflow.
    const MAX: i32 = crate::model::MAX_VITALITY_POINTS;
    // `ExprTrait` is imported here rather than at module scope: it
    // adds `min`/`max`/`add` to *every* type, which shadows the
    // `Ord` ones everywhere else in this file.
    use models::sea_orm::sea_query::ExprTrait as _;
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
        warn_err(
            entity::items::Entity::update_many()
                .col_expr(entity::items::Column::Loc, "INVENTORY".into())
                .filter(entity::items::Column::OwnerId.eq(obj_id))
                .exec(db)
                .await,
        );
    }
}

/// `AdminTeleport.changeCharacterPosition`'s statement. `updated` is
/// `getUpdateCount()`, `None` for the `SQLException` branch.
pub(super) async fn set_offline_position(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    char_name: String,
    (x, y, z): (i32, i32, i32),
) {
    let updated = entity::characters::Entity::update_many()
        .col_expr(entity::characters::Column::X, x.into())
        .col_expr(entity::characters::Column::Y, y.into())
        .col_expr(entity::characters::Column::Z, z.into())
        .filter(entity::characters::Column::CharName.eq(&char_name))
        .exec(db)
        .await
        .ok()
        .map(|r| r.rows_affected);
    let _ = event_tx.send(DbEvent::OfflinePositionSet {
        client_id,
        char_name,
        x,
        y,
        z,
        updated,
    });
}

/// `PetNameTable.doesPetNameExist` (`CHECK_PET_NAME`): a `pets` row with this
/// name whose collar item is of the given id. Java answers `false` on a SQL
/// error, as this does on a failed read.
pub(super) async fn check_pet_name(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    pet_oid: i32,
    name: String,
    collar_item_id: i32,
) {
    let collars: Vec<i32> = entity::pets::Entity::find()
        .filter(entity::pets::Column::Name.eq(name.as_str()))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.item_obj_id)
        .collect();
    let exists = !collars.is_empty()
        && entity::items::Entity::find()
            .filter(entity::items::Column::ObjectId.is_in(collars))
            .filter(entity::items::Column::ItemId.eq(collar_item_id))
            .one(db)
            .await
            .ok()
            .flatten()
            .is_some();
    let _ = event_tx.send(DbEvent::PetNameChecked {
        client_id,
        pet_oid,
        name,
        exists,
    });
}

/// `SecondaryPasswordAuth.loadPassword`: `secauth_pwd` is the hash and
/// `secauth_wte` the wrong attempts. A count that does not parse is Java's
/// `NumberFormatException`, which ends the read there.
pub(super) async fn load_secondary_auth(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
) {
    let rows = entity::account_gsdata::Entity::find()
        .filter(entity::account_gsdata::Column::AccountName.eq(account))
        .filter(entity::account_gsdata::Column::Var.like("secauth_%"))
        .all(db)
        .await
        .unwrap_or_default();
    let (mut password, mut wrong_attempts) = (None, None);
    for row in rows {
        match row.var.as_str() {
            "secauth_pwd" => password = Some(row.value),
            "secauth_wte" => match row.value.parse() {
                Ok(n) => wrong_attempts = Some(n),
                Err(_) => break,
            },
            _ => {}
        }
    }
    let _ = event_tx.send(DbEvent::SecondaryAuthLoaded {
        client_id,
        password,
        wrong_attempts,
    });
}
