//! The character write paths that do not go through a `DbCommand` arm:
//! creation, the full `store_player` flush, and deletion.

use super::super::CreateResult;
use super::super::NewCharacter;
use super::super::PlayerSaveData;
use super::{insert_or_warn, item_row_model, today};
use crate::health::write_failed;
use commons::util::now_millis;
use entities::entity;

use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::ActiveValue::Unchanged;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::DatabaseTransaction;
use entities::sea_orm::DbErr;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::sea_query::{Expr, ExprTrait, Func};
use entities::sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, TransactionTrait,
};
use tracing::error;
use tracing::info;

/// One `character_shortcuts` row upsert. A slot is keyed by (char, page, slot,
/// class index), so re-saving the same slot overwrites what it holds rather
/// than colliding. Left un-`exec`ed so callers can run it on the pool or
/// inside a save transaction.
fn shortcut_upsert(
    char_id: i32,
    class_index: i32,
    slot: i32,
    page: i32,
    kind: i32,
    shortcut_id: i32,
    level: i32,
    sub_level: i32,
) -> entities::sea_orm::Insert<entity::character_shortcuts::ActiveModel> {
    entity::character_shortcuts::Entity::insert(entity::character_shortcuts::ActiveModel {
        char_id: Set(char_id),
        slot: Set(slot),
        page: Set(page),
        r#type: Set(Some(kind)),
        shortcut_id: Set(Some(shortcut_id.into())),
        level: Set(level),
        sub_level: Set(sub_level),
        class_index: Set(class_index),
    })
    .on_conflict(
        OnConflict::columns([
            entity::character_shortcuts::Column::CharId,
            entity::character_shortcuts::Column::Slot,
            entity::character_shortcuts::Column::Page,
            entity::character_shortcuts::Column::ClassIndex,
        ])
        .update_columns([
            entity::character_shortcuts::Column::Type,
            entity::character_shortcuts::Column::ShortcutId,
            entity::character_shortcuts::Column::Level,
        ])
        .to_owned(),
    )
}
async fn upsert_shortcut(
    db: &DatabaseConnection,
    char_id: i32,
    slot: i32,
    page: i32,
    kind: i32,
    shortcut_id: i32,
    level: i32,
) {
    let res = shortcut_upsert(char_id, 0, slot, page, kind, shortcut_id, level, 0)
        .exec(db)
        .await;
    if let Err(e) = res {
        write_failed("upsert_shortcut", &e);
    }
}
/// One `character_macroses` row upsert, keyed by (char, macro id) so re-saving
/// a macro overwrites it. Left un-`exec`ed so callers can run it on the pool or
/// inside a save transaction, like [`shortcut_upsert`].
fn macro_upsert(
    char_id: i32,
    m: &data::model::shortcut::Macro,
) -> entities::sea_orm::Insert<entity::character_macroses::ActiveModel> {
    entity::character_macroses::Entity::insert(entity::character_macroses::ActiveModel {
        char_id: Set(char_id),
        id: Set(m.id),
        icon: Set(Some(m.icon)),
        name: Set(Some(m.name.clone())),
        descr: Set(Some(m.descr.clone())),
        acronym: Set(Some(m.acronym.clone())),
        commands: Set(Some(data::model::shortcut::encode_commands(&m.commands))),
    })
    .on_conflict(
        OnConflict::columns([
            entity::character_macroses::Column::CharId,
            entity::character_macroses::Column::Id,
        ])
        .update_columns([
            entity::character_macroses::Column::Icon,
            entity::character_macroses::Column::Name,
            entity::character_macroses::Column::Descr,
            entity::character_macroses::Column::Acronym,
            entity::character_macroses::Column::Commands,
        ])
        .to_owned(),
    )
}
async fn upsert_macro(db: &DatabaseConnection, char_id: i32, m: &data::model::shortcut::Macro) {
    let res = macro_upsert(char_id, m).exec(db).await;
    if let Err(e) = res {
        write_failed("upsert_macro", &e);
    }
}
/// Case-insensitive character-name existence check (`getIdByName`).
pub(crate) async fn name_exists(db: &DatabaseConnection, name: &str) -> bool {
    // Case-insensitivity is the point of this query — two characters may not
    // differ only by case. `lower()` rather than SQLite's `COLLATE NOCASE`,
    // which PostgreSQL lacks; for ASCII names the two agree.
    entity::characters::Entity::find()
        .filter(
            Expr::expr(Func::lower(Expr::col(entity::characters::Column::CharName)))
                .eq(name.to_lowercase()),
        )
        .count(db)
        .await
        .unwrap_or(0)
        > 0
}
/// `CharacterCreate`'s first two checks under the `CharInfoTable` lock, in
/// Java's order: the account's character count, then the name. `Ok` carries
/// the count (the new character's slot).
pub(crate) async fn create_checks(
    db: &DatabaseConnection,
    max_characters: i32,
    account: &str,
    name: &str,
) -> Result<i64, CreateResult> {
    let count = entity::characters::Entity::find()
        .filter(entity::characters::Column::AccountName.eq(account))
        .count(db)
        .await
        .unwrap_or(0) as i64;
    if max_characters > 0 && count >= max_characters as i64 {
        return Err(CreateResult::TooMany);
    }
    if name_exists(db, name).await {
        return Err(CreateResult::NameExists);
    }
    Ok(count)
}

pub(crate) async fn create_character(
    db: &DatabaseConnection,
    next_id: &mut i64,
    max_characters: i32,
    data: &NewCharacter,
) -> CreateResult {
    let count = match create_checks(db, max_characters, &data.account, &data.name).await {
        Ok(count) => count,
        Err(refusal) => return refusal,
    };

    let char_id = *next_id;
    *next_id += 1;
    // Columns the template does not set keep their DDL defaults, exactly as the
    // old INSERT's column list did. `createDate` is SQLite's `date('now')`.
    let row = entity::characters::ActiveModel {
        account_name: Set(Some(data.account.clone())),
        char_id: Set(char_id as i32),
        char_name: Set(data.name.clone()),
        level: Set(Some(data.level)),
        max_hp: Set(Some(data.max_hp)),
        cur_hp: Set(Some(f64::from(data.max_hp).into())),
        max_cp: Set(Some(0)),
        cur_cp: Set(Some(0.0.into())),
        max_mp: Set(Some(data.max_mp)),
        cur_mp: Set(Some(f64::from(data.max_mp).into())),
        face: Set(Some(data.face)),
        hair_style: Set(Some(data.hair_style)),
        hair_color: Set(Some(data.hair_color)),
        sex: Set(Some(data.sex)),
        heading: Set(Some(0)),
        x: Set(Some(data.x)),
        y: Set(Some(data.y)),
        z: Set(Some(data.z)),
        exp: Set(Some(data.exp)),
        sp: Set(0),
        reputation: Set(Some(0)),
        race: Set(Some(data.race)),
        classid: Set(Some(data.class_id)),
        base_class: Set(data.class_id),
        deletetime: Set(0),
        title: Set(Some(String::new())),
        accesslevel: Set(Some(0)),
        online: Set(Some(0)),
        char_slot: Set(Some(count as i32)),
        last_access: Set(now_millis()),
        create_date: Set(today()),
        vitality_points: Set(data.vitality_points),
        ..Default::default()
    };
    if let Err(e) = entity::characters::Entity::insert(row).exec(db).await {
        error!("DB thread: character insert failed: {e}");
        return CreateResult::Fail;
    }

    // Seed the recommendation row: Java `Player.create` grants rec_left=20,
    // persisted to `character_reco_bonus` when the freshly-created character
    // disconnects back to the lobby.
    insert_or_warn(
        db,
        entity::character_reco_bonus::Entity::insert(entity::character_reco_bonus::ActiveModel {
            char_id: Set(char_id as i32),
            rec_have: Set(0),
            rec_left: Set(20),
            time_left: Set(0),
        }),
    )
    .await;

    // Initial skills (character_skills).
    for (skill_id, skill_level) in &data.skills {
        insert_or_warn(
            db,
            entity::character_skills::Entity::insert(entity::character_skills::ActiveModel {
                char_id: Set(char_id as i32),
                skill_id: Set(*skill_id),
                skill_level: Set(*skill_level),
                skill_sub_level: Set(0),
                class_index: Set(0),
            }),
        )
        .await;
    }

    // Initial equipment + starting adena. The item_id → object_id map feeds
    // ITEM shortcut resolution below (first occurrence wins, like Java
    // `getItemByItemId`).
    let mut item_object_ids: rustc_hash::FxHashMap<i32, i64> = rustc_hash::FxHashMap::default();
    for item in &data.items {
        let item_object_id = *next_id;
        *next_id += 1;
        item_object_ids
            .entry(item.item_id)
            .or_insert(item_object_id);
        let (loc, loc_data) = match item.paperdoll_index {
            Some(slot) => ("PAPERDOLL", slot as i32),
            None => ("INVENTORY", 0),
        };
        insert_or_warn(
            db,
            entity::items::Entity::insert(entity::items::ActiveModel {
                owner_id: Set(Some(char_id as i32)),
                object_id: Set(item_object_id as i32),
                item_id: Set(Some(item.item_id)),
                count: Set(item.count),
                enchant_level: Set(Some(0)),
                loc: Set(Some(loc.to_string())),
                loc_data: Set(Some(loc_data)),
                custom_type1: Set(Some(0)),
                custom_type2: Set(Some(0)),
                mana_left: Set(-1),
                time: Set(0),
                ..Default::default()
            }),
        )
        .await;
    }

    // Initial shortcuts + macro presets (`InitialShortcutData.
    // registerAllShortcuts` — persistence only; there's no in-world session to
    // echo packets to at creation).
    for sc in &data.shortcuts {
        let shortcut_id = if sc.kind == data::model::shortcut::ShortcutType::Item {
            // ITEM entries reference an item id; skip ones the new character
            // didn't actually receive (Java `continue`s).
            match item_object_ids.get(&sc.id) {
                Some(&object_id) => object_id as i32,
                None => continue,
            }
        } else {
            sc.id
        };
        upsert_shortcut(
            db,
            char_id as i32,
            sc.slot,
            sc.page,
            sc.kind.ordinal(),
            shortcut_id,
            sc.level,
        )
        .await;
    }
    for m in &data.macros {
        upsert_macro(db, char_id as i32, m).await;
    }
    for (var, val) in &data.variables {
        insert_or_warn(
            db,
            entity::character_variables::Entity::insert(entity::character_variables::ActiveModel {
                char_id: Set(char_id as i32),
                var: Set(var.clone()),
                val: Set(val.clone()),
            }),
        )
        .await;
    }
    info!(
        "Created character '{}' ({}) for account {} with {} initial skill(s), {} item(s).",
        data.name,
        char_id,
        data.account,
        data.skills.len(),
        data.items.len()
    );
    CreateResult::Ok
}
/// Java `Player.storeCharBase` (narrowed to the tracked columns, see
/// [`PlayerSnapshot`]) + `updateOnlineStatus` — the character leaves the world,
/// so `online=0` and `lastAccess=now` in the same write.
/// Flush a whole player to the database in one transaction — the only path that
/// writes character-owned gameplay state (memory-first model). Reconciles the
/// `characters` row plus every child table (items, skills, shortcuts, macros,
/// quests) so a single flush captures pickups, drops, equips, skill changes,
/// shortcut/macro edits and quest progress made since the last flush. Child
/// tables are rewritten wholesale (delete-this-owner + re-insert), which is
/// atomic inside the transaction and doubles as the delete path — anything no
/// longer in memory is gone from the DB after the flush.
///
/// An error drops (rolls back) the transaction, leaving the last good save. A
/// temporary one (`commons::db::is_transient`: disk full, database locked) is
/// tried again until it works, because after a logout this is the only copy of
/// the character's last minutes. The DB thread waits meanwhile, on purpose:
/// commands stay in order, so nobody can load the character as it was before.
pub(crate) async fn store_player(db: &DatabaseConnection, s: &PlayerSaveData) {
    store_players(db, std::slice::from_ref(s)).await;
}
/// [`store_player`] for characters that passed items between them since their
/// last save: all of them in one transaction, so a crash leaves every item with
/// its old owner or its new one, never with both. An error rolls all of them
/// back.
pub(crate) async fn store_players(db: &DatabaseConnection, saves: &[PlayerSaveData]) {
    let ids: Vec<i32> = saves.iter().map(|s| s.base.object_id).collect();
    let mut attempt = 0;
    loop {
        match store_players_tx(db, saves).await {
            Ok(()) => {
                if attempt > 0 {
                    info!("store_player: chars {ids:?} saved after {attempt} retries");
                }
                return;
            }
            Err(e) if commons::db::is_transient(&e) => {
                crate::health::save_retries().incr();
                error!("store_player: chars {ids:?} not saved yet, will retry: {e}");
                tokio::time::sleep(crate::health::retry_delay(attempt)).await;
                attempt = attempt.saturating_add(1);
            }
            Err(e) => {
                crate::health::writes_failed().incr();
                error!("store_player: flush for chars {ids:?} failed (rolled back): {e}");
                return;
            }
        }
    }
}
/// One transaction over every save in `saves`. The item rows of all of them go
/// before any is written back, so a row whose object id changed hands inside
/// the group never meets its old self.
async fn store_players_tx(db: &DatabaseConnection, saves: &[PlayerSaveData]) -> Result<(), DbErr> {
    let tx = db.begin().await?;
    for s in saves {
        delete_item_rows(&tx, s).await?;
    }
    for s in saves {
        store_player_rows(&tx, s).await?;
    }
    tx.commit().await
}
/// Drop the `items` rows a save replaces: the character's own, not the ones
/// stored elsewhere under its id (`character_item_rows`).
///
/// Skipped wholesale under `UpdateItemsOnCharStore = False`, which is Java's
/// `autoSave` gate — the rows then survive untouched until a path that
/// writes them directly (logout, a trade, an enchant) does so.
async fn delete_item_rows(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    if s.store_items {
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::OwnerId.eq(s.base.object_id))
            .filter(super::character_item_rows())
            .exec(tx)
            .await?;
    }
    Ok(())
}
/// Write one character's rows inside the caller's transaction, its old `items`
/// rows already gone ([`delete_item_rows`]).
async fn store_player_rows(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    let char_id = s.base.object_id;

    store_char_base(tx, s).await?;

    // items (inventory + equipped): `Inventory::to_rows` is the whole owned set.
    if s.store_items {
        for it in &s.items {
            entity::items::Entity::insert(item_row_model(char_id, it, None))
                .exec(tx)
                .await?;
        }
    }

    super::store_item_extras(tx, &s.items).await?;

    store_skills_and_hennas(tx, s).await?;

    // Java `insertNewRecipeData`: a common recipe is the character's
    // (`classIndex = 0`, `type = 0`), a dwarven one belongs to the class index
    // that registered it (`type = 1`). So the flush replaces the common rows
    // and the active index's dwarven rows, and leaves the other indexes'
    // dwarven books alone.
    entity::character_recipebook::Entity::delete_many()
        .filter(entity::character_recipebook::Column::CharId.eq(char_id))
        .filter(entity::character_recipebook::Column::Type.ne(1))
        .exec(tx)
        .await?;
    entity::character_recipebook::Entity::delete_many()
        .filter(entity::character_recipebook::Column::CharId.eq(char_id))
        .filter(entity::character_recipebook::Column::ClassIndex.eq(s.class_index))
        .filter(entity::character_recipebook::Column::Type.eq(1))
        .exec(tx)
        .await?;
    for (list_id, is_dwarven) in &s.recipe_book {
        entity::character_recipebook::Entity::insert(entity::character_recipebook::ActiveModel {
            char_id: Set(char_id),
            id: Set((*list_id).into()),
            class_index: Set(if *is_dwarven { s.class_index } else { 0 }),
            r#type: Set(if *is_dwarven { 1 } else { 0 }),
        })
        .exec(tx)
        .await?;
    }

    entity::character_variables::Entity::delete_many()
        .filter(entity::character_variables::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    for (var, val) in &s.variables {
        entity::character_variables::Entity::insert(entity::character_variables::ActiveModel {
            char_id: Set(char_id),
            var: Set(var.clone()),
            val: Set(val.clone()),
        })
        .exec(tx)
        .await?;
    }

    for pet in &s.pets {
        upsert_pet(tx, char_id, pet).await?;
    }

    store_summons(tx, s).await;

    entity::character_shortcuts::Entity::delete_many()
        .filter(entity::character_shortcuts::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    let mut sc_idx: Vec<(i32, &Vec<data::model::shortcut::Shortcut>)> =
        s.shortcuts_by_index.iter().map(|(i, v)| (*i, v)).collect();
    sc_idx.push((s.class_index, &s.shortcuts));
    for (class_index, shortcuts) in sc_idx {
        for sc in shortcuts {
            shortcut_upsert(
                char_id,
                class_index,
                sc.slot,
                sc.page,
                sc.kind.ordinal(),
                sc.id,
                sc.level,
                sc.sub_level,
            )
            .exec(tx)
            .await?;
        }
    }

    entity::character_macroses::Entity::delete_many()
        .filter(entity::character_macroses::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    for m in &s.macros {
        macro_upsert(char_id, m).exec(tx).await?;
    }

    entity::character_tpbookmark::Entity::delete_many()
        .filter(entity::character_tpbookmark::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    for b in &s.bookmarks {
        entity::character_tpbookmark::Entity::insert(entity::character_tpbookmark::ActiveModel {
            char_id: Set(char_id),
            id: Set(b.id),
            x: Set(b.x),
            y: Set(b.y),
            z: Set(b.z),
            icon: Set(b.icon),
            tag: Set(Some(b.tag.clone())),
            name: Set(b.name.clone()),
        })
        .exec(tx)
        .await?;
    }

    entity::character_quests::Entity::delete_many()
        .filter(entity::character_quests::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    for (name, qs) in &s.quests {
        use data::model::quest::{STATE_VAR, state};
        if qs.state == state::CREATED && qs.vars.is_empty() {
            continue;
        }
        entity::character_quests::Entity::insert(entity::character_quests::ActiveModel {
            char_id: Set(char_id),
            name: Set(name.clone()),
            var: Set(STATE_VAR.to_string()),
            value: Set(Some(state::name(qs.state).to_string())),
        })
        .exec(tx)
        .await?;
        for (var, value) in &qs.vars {
            entity::character_quests::Entity::insert(entity::character_quests::ActiveModel {
                char_id: Set(char_id),
                name: Set(name.clone()),
                var: Set(var.clone()),
                value: Set(Some(value.clone())),
            })
            .exec(tx)
            .await?;
        }
    }

    store_skill_reuses(tx, s).await
}
/// The `characters` row and its `character_reco_bonus` row.
async fn store_char_base(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    let b = &s.base;
    let char_id = s.base.object_id;
    // characters row (Java storeCharBase). Columns left `NotSet` keep their
    // stored values, which is what the old UPDATE's column list did.
    entity::characters::ActiveModel {
        char_id: Unchanged(char_id),
        level: Set(Some(b.level)),
        max_hp: Set(Some(b.max_hp)),
        cur_hp: Set(Some(b.cur_hp.into())),
        max_cp: Set(Some(b.max_cp)),
        cur_cp: Set(Some(b.cur_cp.into())),
        max_mp: Set(Some(b.max_mp)),
        cur_mp: Set(Some(b.cur_mp.into())),
        face: Set(Some(b.face)),
        hair_style: Set(Some(b.hair_style)),
        hair_color: Set(Some(b.hair_color)),
        sex: Set(Some(b.sex)),
        heading: Set(Some(b.heading)),
        x: Set(Some(b.x)),
        y: Set(Some(b.y)),
        z: Set(Some(b.z)),
        exp: Set(Some(b.exp)),
        sp: Set(b.sp),
        reputation: Set(Some(b.reputation)),
        pvpkills: Set(Some(b.pvp_kills)),
        pkkills: Set(Some(b.pk_kills)),
        raidboss_points: Set(b.raidboss_points),
        race: Set(Some(b.race)),
        classid: Set(Some(b.class_id)),
        base_class: Set(b.base_class_id),
        vitality_points: Set(b.vitality_points),
        pccafe_points: Set(b.pccafe_points),
        fame: Set(b.fame),
        bookmarkslot: Set(b.bookmark_slot),
        title: Set(Some(b.title.clone())),
        title_color: Set(b.title_color),
        char_name: Set(b.name.clone()),
        faction: Set(b.faction),
        exp_before_death: Set(Some(b.exp_before_death)),
        nobless: Set(i32::from(b.noble) + i32::from(b.exalted)),
        online: Set(Some(b.online)),
        onlinetime: Set(Some(i32::try_from(b.online_time).unwrap_or(i32::MAX))),
        last_access: Set(now_millis()),
        ..Default::default()
    }
    .update(tx)
    .await?;

    // character_reco_bonus (Java `Player.storeRecommendations`). `time_left` is
    // always 0, as `ExVoteSystemInfo` sends no bonus time either.
    entity::character_reco_bonus::Entity::insert(entity::character_reco_bonus::ActiveModel {
        char_id: Set(char_id),
        rec_have: Set(b.rec_have),
        rec_left: Set(b.rec_left),
        time_left: Set(0),
    })
    .on_conflict(
        OnConflict::column(entity::character_reco_bonus::Column::CharId)
            .update_columns([
                entity::character_reco_bonus::Column::RecHave,
                entity::character_reco_bonus::Column::RecLeft,
                entity::character_reco_bonus::Column::TimeLeft,
            ])
            .to_owned(),
    )
    .exec(tx)
    .await?;
    Ok(())
}

/// `character_skills` and `character_hennas` for every class index, and the
/// `character_subclasses` progress columns.
async fn store_skills_and_hennas(
    tx: &DatabaseTransaction,
    s: &PlayerSaveData,
) -> Result<(), DbErr> {
    let char_id = s.base.object_id;
    entity::character_skills::Entity::delete_many()
        .filter(entity::character_skills::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;

    entity::character_hennas::Entity::delete_many()
        .filter(entity::character_hennas::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    let mut henna_idx: Vec<(i32, &Vec<(i32, i32)>)> =
        s.hennas_by_index.iter().map(|(i, v)| (*i, v)).collect();
    henna_idx.push((s.class_index, &s.hennas));
    for (class_index, hennas) in henna_idx {
        for (slot, symbol_id) in hennas {
            entity::character_hennas::Entity::insert(entity::character_hennas::ActiveModel {
                char_id: Set(char_id),
                symbol_id: Set(Some(*symbol_id)),
                slot: Set(*slot),
                class_index: Set(class_index),
            })
            .on_conflict(
                OnConflict::columns([
                    entity::character_hennas::Column::CharId,
                    entity::character_hennas::Column::Slot,
                    entity::character_hennas::Column::ClassIndex,
                ])
                .update_column(entity::character_hennas::Column::SymbolId)
                .to_owned(),
            )
            .exec(tx)
            .await?;
        }
    }
    // Java `storeCharSub`: `UPDATE character_subclasses SET exp, sp, level,
    // vitality_points, class_id, dual_class WHERE charId AND class_index`.
    for sub in &s.subclasses {
        entity::character_subclasses::Entity::update_many()
            .col_expr(
                entity::character_subclasses::Column::Exp,
                Expr::value(sub.exp),
            )
            .col_expr(
                entity::character_subclasses::Column::Sp,
                Expr::value(sub.sp),
            )
            .col_expr(
                entity::character_subclasses::Column::Level,
                Expr::value(sub.level),
            )
            .col_expr(
                entity::character_subclasses::Column::VitalityPoints,
                Expr::value(sub.vitality_points),
            )
            .col_expr(
                entity::character_subclasses::Column::ClassId,
                Expr::value(sub.class_id),
            )
            .col_expr(
                entity::character_subclasses::Column::DualClass,
                Expr::value(i32::from(sub.dual)),
            )
            .filter(entity::character_subclasses::Column::CharId.eq(char_id))
            .filter(entity::character_subclasses::Column::ClassIndex.eq(sub.class_index))
            .exec(tx)
            .await?;
    }
    let mut per_index: Vec<(i32, &Vec<(i32, i32, i32)>)> =
        s.skills_by_index.iter().map(|(i, v)| (*i, v)).collect();
    per_index.push((s.class_index, &s.skills));
    for (class_index, skills) in per_index {
        for (skill_id, level, sub_level) in skills {
            entity::character_skills::Entity::insert(entity::character_skills::ActiveModel {
                char_id: Set(char_id),
                skill_id: Set(*skill_id),
                skill_level: Set(*level),
                skill_sub_level: Set(*sub_level),
                class_index: Set(class_index),
            })
            .on_conflict(
                OnConflict::columns([
                    entity::character_skills::Column::CharId,
                    entity::character_skills::Column::SkillId,
                    entity::character_skills::Column::ClassIndex,
                ])
                .update_columns([
                    entity::character_skills::Column::SkillLevel,
                    entity::character_skills::Column::SkillSubLevel,
                ])
                .to_owned(),
            )
            .exec(tx)
            .await?;
        }
    }
    Ok(())
}

/// The servitor rows and the summons' saved effects — all best-effort.
async fn store_summons(tx: &DatabaseTransaction, s: &PlayerSaveData) {
    let char_id = s.base.object_id;
    // Summons are best-effort, as they were before: a servitor that fails to
    // persist costs a resummon, and must not roll back the character save.
    let _ = entity::character_summons::Entity::delete_many()
        .filter(entity::character_summons::Column::OwnerId.eq(char_id))
        .exec(tx)
        .await;
    // `summonId` is part of the key and Java stores the servitor's object
    // id; the port rebuilds servitors by recasting, so the row's index keeps
    // two servitors of one skill apart.
    for (index, summon) in s.summons.iter().enumerate() {
        let _ = entity::character_summons::Entity::insert(entity::character_summons::ActiveModel {
            owner_id: Set(char_id),
            summon_id: Set(index as i32),
            summon_skill_id: Set(summon.summon_skill_id),
            cur_hp: Set(Some(summon.cur_hp)),
            cur_mp: Set(Some(summon.cur_mp)),
            time: Set(summon.remaining_secs),
        })
        .exec(tx)
        .await;
    }

    // `Summon.storeEffect`: what the summons were put away with, best-effort
    // like the rows above. The servitor rows belong to the owner and are
    // replaced as a set; a pet's belong to its collar, so only the collars
    // this character holds a `pets` row or an entry for are rewritten.
    let _ = entity::character_summon_skills_save::Entity::delete_many()
        .filter(entity::character_summon_skills_save::Column::OwnerId.eq(char_id))
        .exec(tx)
        .await;
    for (&(class_index, summon_skill_id), buffs) in &s.summon_effects.servitors {
        for (i, buff) in buffs.iter().enumerate() {
            let _ = entity::character_summon_skills_save::Entity::insert(
                entity::character_summon_skills_save::ActiveModel {
                    owner_id: Set(char_id),
                    owner_class_index: Set(class_index),
                    summon_skill_id: Set(summon_skill_id),
                    skill_id: Set(buff.skill_id),
                    skill_level: Set(buff.skill_level),
                    skill_sub_level: Set(0),
                    remaining_time: Set(buff.remaining_time_secs),
                    buff_index: Set(i as i32 + 1),
                },
            )
            .exec(tx)
            .await;
        }
    }
    let collars: Vec<i32> = s
        .pets
        .iter()
        .map(|p| p.collar_object_id)
        .chain(s.summon_effects.pets.keys().copied())
        .collect();
    if !collars.is_empty() {
        let _ = entity::character_pet_skills_save::Entity::delete_many()
            .filter(entity::character_pet_skills_save::Column::PetObjItemId.is_in(collars))
            .exec(tx)
            .await;
    }
    for (&collar, buffs) in &s.summon_effects.pets {
        for (i, buff) in buffs.iter().enumerate() {
            let _ = entity::character_pet_skills_save::Entity::insert(
                entity::character_pet_skills_save::ActiveModel {
                    pet_obj_item_id: Set(collar),
                    skill_id: Set(buff.skill_id),
                    skill_level: Set(buff.skill_level),
                    skill_sub_level: Set(0),
                    remaining_time: Set(buff.remaining_time_secs),
                    buff_index: Set(i as i32 + 1),
                },
            )
            .exec(tx)
            .await;
        }
    }
}

/// `character_skills_save` (buffs and skill reuses) and
/// `character_item_reuse_save`.
async fn store_skill_reuses(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    let char_id = s.base.object_id;
    entity::character_skills_save::Entity::delete_many()
        .filter(entity::character_skills_save::Column::CharId.eq(char_id))
        .filter(entity::character_skills_save::Column::ClassIndex.eq(s.class_index))
        .exec(tx)
        .await?;
    // A buff whose own cooldown still runs is one row that carries both, as Java
    // writes it: the table's key is the skill, whichever half it belongs to, so
    // a second row would fail the whole flush.
    let reuse_of = |b: &data::model::rows::SkillBuffRow| {
        s.skill_reuses
            .iter()
            .find(|r| (r.reuse_key, r.skill_level) == (b.skill_id, b.skill_level))
    };
    for (i, b) in s.skill_buffs.iter().enumerate() {
        let reuse = reuse_of(b);
        entity::character_skills_save::Entity::insert(entity::character_skills_save::ActiveModel {
            char_id: Set(char_id),
            skill_id: Set(b.skill_id),
            skill_level: Set(b.skill_level),
            skill_sub_level: Set(0),
            remaining_time: Set(b.remaining_time_secs),
            reuse_delay: Set(reuse.map_or(0, |r| r.reuse_delay)),
            systime: Set(reuse.map_or(0, |r| r.systime_ms)),
            restore_type: Set(0),
            class_index: Set(s.class_index),
            buff_index: Set(i as i32 + 1),
            suppressed_time: Set(b.suppressed_secs),
        })
        .exec(tx)
        .await?;
    }
    let buff_rows = s.skill_buffs.len() as i32;
    let alone = s.skill_reuses.iter().filter(|r| {
        !s.skill_buffs
            .iter()
            .any(|b| (r.reuse_key, r.skill_level) == (b.skill_id, b.skill_level))
    });
    for (i, r) in alone.enumerate() {
        entity::character_skills_save::Entity::insert(entity::character_skills_save::ActiveModel {
            char_id: Set(char_id),
            skill_id: Set(r.reuse_key),
            skill_level: Set(r.skill_level),
            skill_sub_level: Set(0),
            remaining_time: Set(-1),
            reuse_delay: Set(r.reuse_delay),
            systime: Set(r.systime_ms),
            restore_type: Set(1),
            class_index: Set(s.class_index),
            buff_index: Set(buff_rows + i as i32 + 1),
            suppressed_time: Set(0),
        })
        .exec(tx)
        .await?;
    }

    // `storeItemReuseDelay`: replace the character's rows.
    entity::character_item_reuse_save::Entity::delete_many()
        .filter(entity::character_item_reuse_save::Column::CharId.eq(char_id))
        .exec(tx)
        .await?;
    for r in &s.item_reuses {
        entity::character_item_reuse_save::Entity::insert(
            entity::character_item_reuse_save::ActiveModel {
                char_id: Set(char_id),
                item_id: Set(r.item_id),
                item_obj_id: Set(r.item_object_id),
                reuse_delay: Set(r.reuse_delay),
                systime: Set(r.systime_ms),
            },
        )
        .exec(tx)
        .await?;
    }
    Ok(())
}
/// Character count + pending-deletion timestamps for the login server's
/// `ReplyCharacters` (Java `LoginServerThread.getCharsOnServer`). Mirrors
/// [`load_characters`]: a character whose deletion timer has **expired** is
/// purged and excluded, so the login server-select count never exceeds the
/// char-select list the client sees on entry (the port has no separate global
/// expired-char sweep, so counting raw rows would over-report).
pub(crate) async fn count_characters(db: &DatabaseConnection, account: &str) -> (u8, Vec<i64>) {
    let rows = entity::characters::Entity::find()
        .filter(entity::characters::Column::AccountName.eq(account))
        .all(db)
        .await
        .unwrap_or_default();
    // `getCharsOnServer` counts every row and lists every non-zero
    // `deletetime`, expired or not, so the login screen over-reports until a
    // character list load (`CharSelectionInfo.restoreChar`) purges the expired
    // row. J, fixed: the expired row is purged here too, so the count matches
    // the character list the client will see.
    let now = now_millis();
    let mut count: u8 = 0;
    let mut del_times = Vec::new();
    for row in &rows {
        if row.deletetime > 0 && now > row.deletetime {
            delete_char(db, row.char_id).await; // restoreChar: purge expired
            continue;
        }
        count = count.saturating_add(1);
        if row.deletetime != 0 {
            del_times.push(row.deletetime); // still counting down toward deletion
        }
    }
    (count, del_times)
}

/// Java `GameClient.deleteCharByObjId`: the character's rows in every table
/// Java clears, in Java's order, then the `characters` row. The tables have
/// no foreign keys, so before this a deleted character left all of them
/// behind.
///
/// Fixed (F15): `character_daily_rewards` goes too. Java leaves it, and a
/// reused object id would inherit the completed missions. `mods_wedding` is
/// skipped, as Java skips it with `AllowWedding` off (the port has no
/// wedding mod).
pub(crate) async fn delete_char(db: &DatabaseConnection, char_id: i32) {
    delete_char_social_and_book_rows(db, char_id).await;
    delete_char_skill_and_class_rows(db, char_id).await;
    delete_char_items(db, char_id).await;
    delete_char_remaining_rows(db, char_id).await;
}

/// [`delete_char`], part 1 of 4: contacts and friends (both directions),
/// hennas, macros, quests, teleport bookmarks and the recipe book.
async fn delete_char_social_and_book_rows(db: &DatabaseConnection, char_id: i32) {
    use entity::*;
    if let Err(e) = character_contacts::Entity::delete_many()
        .filter(
            character_contacts::Column::CharId
                .eq(char_id)
                .or(character_contacts::Column::ContactId.eq(char_id)),
        )
        .exec(db)
        .await
    {
        write_failed("delete_char character_contacts", &e);
    }
    if let Err(e) = character_friends::Entity::delete_many()
        .filter(
            character_friends::Column::CharId
                .eq(char_id)
                .or(character_friends::Column::FriendId.eq(char_id)),
        )
        .exec(db)
        .await
    {
        write_failed("delete_char character_friends", &e);
    }
    if let Err(e) = character_hennas::Entity::delete_many()
        .filter(character_hennas::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_hennas", &e);
    }
    if let Err(e) = character_macroses::Entity::delete_many()
        .filter(character_macroses::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_macroses", &e);
    }
    if let Err(e) = character_quests::Entity::delete_many()
        .filter(character_quests::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_quests", &e);
    }
    if let Err(e) = character_tpbookmark::Entity::delete_many()
        .filter(character_tpbookmark::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_tpbookmark", &e);
    }
    if let Err(e) = character_recipebook::Entity::delete_many()
        .filter(character_recipebook::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_recipebook", &e);
    }
}

/// [`delete_char`], part 2 of 4: shortcuts, skills and saved skills,
/// sub-classes, and the hero and noble rows.
async fn delete_char_skill_and_class_rows(db: &DatabaseConnection, char_id: i32) {
    use entity::*;
    if let Err(e) = character_shortcuts::Entity::delete_many()
        .filter(character_shortcuts::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_shortcuts", &e);
    }
    if let Err(e) = character_skills::Entity::delete_many()
        .filter(character_skills::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_skills", &e);
    }
    if let Err(e) = character_skills_save::Entity::delete_many()
        .filter(character_skills_save::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_skills_save", &e);
    }
    if let Err(e) = character_subclasses::Entity::delete_many()
        .filter(character_subclasses::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_subclasses", &e);
    }
    if let Err(e) = heroes::Entity::delete_many()
        .filter(heroes::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char heroes", &e);
    }
    if let Err(e) = olympiad_nobles::Entity::delete_many()
        .filter(olympiad_nobles::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char olympiad_nobles", &e);
    }
}

/// [`delete_char`], part 3 of 4: the rows keyed by the character's item
/// object ids (pets, augments, special abilities, elementals, item variables),
/// then the items themselves.
async fn delete_char_items(db: &DatabaseConnection, char_id: i32) {
    use entity::*;
    // Java's `IN (SELECT object_id FROM items WHERE owner_id=?)`, in two steps.
    let item_ids: Vec<i32> = items::Entity::find()
        .filter(items::Column::OwnerId.eq(char_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.object_id)
        .collect();
    if !item_ids.is_empty() {
        if let Err(e) = pets::Entity::delete_many()
            .filter(pets::Column::ItemObjId.is_in(item_ids.clone()))
            .exec(db)
            .await
        {
            write_failed("delete_char pets", &e);
        }
        if let Err(e) = item_variations::Entity::delete_many()
            .filter(item_variations::Column::ItemId.is_in(item_ids.clone()))
            .exec(db)
            .await
        {
            write_failed("delete_char item_variations", &e);
        }
        if let Err(e) = item_special_abilities::Entity::delete_many()
            .filter(item_special_abilities::Column::ObjectId.is_in(item_ids.clone()))
            .exec(db)
            .await
        {
            write_failed("delete_char item_special_abilities", &e);
        }
        if let Err(e) = entity::item_elementals::Entity::delete_many()
            .filter(entity::item_elementals::Column::ItemId.is_in(item_ids.clone()))
            .exec(db)
            .await
        {
            write_failed("delete_char item_elementals", &e);
        }
        if let Err(e) = item_variables::Entity::delete_many()
            .filter(item_variables::Column::Id.is_in(item_ids))
            .exec(db)
            .await
        {
            write_failed("delete_char item_variables", &e);
        }
    }
    if let Err(e) = items::Entity::delete_many()
        .filter(items::Column::OwnerId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char items", &e);
    }
}

/// [`delete_char`], part 4 of 4: merchant lease, recommendation bonus,
/// instance times, variables and daily rewards, then the `characters` row.
async fn delete_char_remaining_rows(db: &DatabaseConnection, char_id: i32) {
    use entity::*;
    if let Err(e) = merchant_lease::Entity::delete_many()
        .filter(merchant_lease::Column::PlayerId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char merchant_lease", &e);
    }
    if let Err(e) = character_reco_bonus::Entity::delete_many()
        .filter(character_reco_bonus::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_reco_bonus", &e);
    }
    if let Err(e) = character_instance_time::Entity::delete_many()
        .filter(character_instance_time::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_instance_time", &e);
    }
    if let Err(e) = character_variables::Entity::delete_many()
        .filter(character_variables::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_variables", &e);
    }
    if let Err(e) = character_daily_rewards::Entity::delete_many()
        .filter(character_daily_rewards::Column::CharId.eq(char_id))
        .exec(db)
        .await
    {
        write_failed("delete_char character_daily_rewards", &e);
    }
    if let Err(e) = characters::Entity::delete_by_id(char_id).exec(db).await {
        write_failed("delete_char", &e);
    }
}

/// One `pets` row, inserted or updated (Java `Pet.storeMe`).
pub(crate) async fn upsert_pet<C: entities::sea_orm::ConnectionTrait>(
    c: &C,
    char_id: i32,
    pet: &data::model::rows::PetRow,
) -> Result<(), DbErr> {
    use entities::sea_orm::sea_query::OnConflict;
    entity::pets::Entity::insert(entity::pets::ActiveModel {
        item_obj_id: Set(pet.collar_object_id),
        name: Set(pet.name.clone()),
        level: Set(pet.level),
        cur_hp: Set(Some(pet.cur_hp.into())),
        cur_mp: Set(Some(pet.cur_mp.into())),
        exp: Set(Some(pet.exp)),
        sp: Set(Some(pet.sp)),
        fed: Set(Some(pet.fed)),
        owner_id: Set(char_id),
        restore: Set(if pet.restore { "true" } else { "false" }.to_string()),
    })
    .on_conflict(
        OnConflict::column(entity::pets::Column::ItemObjId)
            .update_columns([
                entity::pets::Column::Name,
                entity::pets::Column::Level,
                entity::pets::Column::CurHp,
                entity::pets::Column::CurMp,
                entity::pets::Column::Exp,
                entity::pets::Column::Sp,
                entity::pets::Column::Fed,
                entity::pets::Column::OwnerId,
                entity::pets::Column::Restore,
            ])
            .to_owned(),
    )
    .exec(c)
    .await?;
    Ok(())
}
