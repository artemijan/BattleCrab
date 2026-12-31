use super::super::CreateResult;
use super::super::NewCharacter;
use super::super::PlayerSaveData;
use super::{
    delete, insert, item_row_model, load_or_empty, store_item_extras, today, update, upsert,
    warn_err,
};
use crate::health::write_failed;
use commons::number::ToNumber;
use commons::util::now_millis;
use data::model::rows::SkillBuffRow;
use data::model::shortcut::Macro;
use entities::entity::{
    character_contacts, character_daily_rewards, character_friends, character_hennas,
    character_instance_time, character_item_reuse_save, character_macroses,
    character_pet_skills_save, character_quests, character_recipebook, character_reco_bonus,
    character_shortcuts, character_skills, character_skills_save, character_subclasses,
    character_summon_skills_save, character_summons, character_tpbookmark, character_variables,
    characters, heroes, item_elementals, item_special_abilities, item_variables, item_variations,
    items, merchant_lease, olympiad_nobles, pets,
};

use entities::sea_orm::ActiveValue::{Set, Unchanged};
use entities::sea_orm::sea_query::{Expr, ExprTrait, Func, OnConflict};
use entities::sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr,
    EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, TransactionTrait,
};
use tracing::error;
use tracing::info;

/// Not an [`upsert`]: the stored `sub_level` must stay.
async fn upsert_shortcut(
    c: &impl ConnectionTrait,
    row: character_shortcuts::Model,
) -> Result<(), DbErr> {
    use character_shortcuts::{Column, Entity};
    let same_slot = OnConflict::columns([
        Column::CharId,
        Column::Slot,
        Column::Page,
        Column::ClassIndex,
    ])
    .update_columns([Column::Type, Column::ShortcutId, Column::Level])
    .to_owned();
    let insert = Entity::insert(row.into_active_model()).on_conflict(same_slot);
    insert.exec(c).await.map(drop)
}
async fn upsert_macro(c: &impl ConnectionTrait, char_id: i32, m: &Macro) -> Result<(), DbErr> {
    let row = character_macroses::Model {
        char_id,
        id: m.id,
        icon: Some(m.icon),
        name: Some(m.name.clone()),
        descr: Some(m.descr.clone()),
        acronym: Some(m.acronym.clone()),
        commands: Some(data::model::shortcut::encode_commands(&m.commands)),
    };
    upsert(c, row).await
}
pub(crate) async fn name_exists(db: &DatabaseConnection, name: &str) -> bool {
    // `lower()`, not SQLite's `COLLATE NOCASE`, which PostgreSQL lacks.
    characters::Entity::find()
        .filter(
            Expr::expr(Func::lower(Expr::col(characters::Column::CharName)))
                .eq(name.to_lowercase()),
        )
        .count(db)
        .await
        .unwrap_or(0)
        > 0
}
pub(crate) async fn create_checks(
    db: &DatabaseConnection,
    max_characters: i32,
    account: &str,
    name: &str,
) -> Result<i64, CreateResult> {
    let count = characters::Entity::find()
        .filter(characters::Column::AccountName.eq(account))
        .count(db)
        .await
        .unwrap_or(0)
        .to_i64();
    if max_characters > 0 && count >= i64::from(max_characters) {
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

    // No object id may go past the last one: it would come out negative.
    let item_count = data.items.len();
    let Ok(last_id) = i32::try_from(*next_id + item_count.to_i64()) else {
        error!("IdManager: Ran out of valid ids.");
        return CreateResult::Fail;
    };
    let char_id = last_id - item_count.to_i32();
    *next_id = i64::from(last_id) + 1;
    let row = characters::ActiveModel {
        account_name: Set(Some(data.account.clone())),
        char_id: Set(char_id),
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
        char_slot: Set(Some(count.to_i32())),
        last_access: Set(now_millis()),
        create_date: Set(today()),
        vitality_points: Set(data.vitality_points),
        ..Default::default()
    };
    if let Err(e) = characters::Entity::insert(row).exec(db).await {
        error!("DB thread: character insert failed: {e}");
        return CreateResult::Fail;
    }

    let recommendations = character_reco_bonus::Model {
        char_id,
        rec_have: 0,
        rec_left: 20,
        time_left: 0,
    };
    warn_err(insert(db, recommendations).await);

    for &(skill_id, skill_level) in &data.skills {
        let row = character_skills::Model {
            char_id,
            skill_id,
            skill_level,
            skill_sub_level: 0,
            class_index: 0,
        };
        warn_err(insert(db, row).await);
    }

    let mut item_object_ids: rustc_hash::FxHashMap<i32, i32> = rustc_hash::FxHashMap::default();
    for (item, item_object_id) in data.items.iter().zip((char_id..=last_id).skip(1)) {
        item_object_ids
            .entry(item.item_id)
            .or_insert(item_object_id);
        let (loc, loc_data) = match item.paperdoll_index {
            Some(slot) => ("PAPERDOLL", slot.to_i32()),
            None => ("INVENTORY", 0),
        };
        let row = items::ActiveModel {
            owner_id: Set(Some(char_id)),
            object_id: Set(item_object_id),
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
        };
        warn_err(insert(db, row).await);
    }

    for sc in &data.shortcuts {
        let shortcut_id = if sc.kind == data::model::shortcut::ShortcutType::Item {
            match item_object_ids.get(&sc.id) {
                Some(&object_id) => object_id,
                None => continue,
            }
        } else {
            sc.id
        };
        let row = character_shortcuts::Model {
            char_id,
            slot: sc.slot,
            page: sc.page,
            r#type: Some(sc.kind.ordinal()),
            shortcut_id: Some(shortcut_id.into()),
            level: sc.level,
            sub_level: 0,
            class_index: 0,
        };
        if let Err(e) = upsert_shortcut(db, row).await {
            write_failed("upsert_shortcut", &e);
        }
    }
    for m in &data.macros {
        if let Err(e) = upsert_macro(db, char_id, m).await {
            write_failed("upsert_macro", &e);
        }
    }
    for (var, val) in &data.variables {
        let row = character_variables::Model {
            char_id,
            var: var.clone(),
            val: val.clone(),
        };
        warn_err(insert(db, row).await);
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
/// A temporary error is retried until it succeeds, since after a logout this is
/// the only copy. The DB thread blocks meanwhile on purpose: commands stay in
/// order, so nobody can load the old state.
pub(crate) async fn store_player(db: &DatabaseConnection, s: &PlayerSaveData) {
    store_players(db, std::slice::from_ref(s)).await;
}
/// All in one transaction, so a crash leaves each traded item with its old
/// owner or its new one, never both.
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
/// The item rows of every save are deleted before any is written back, so a row
/// that changed owner inside the group never collides with its old self.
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
/// Skipped under `UpdateItemsOnCharStore = False`: the rows then stay until a
/// logout, trade or enchant writes them.
async fn delete_item_rows(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    if s.store_items {
        let own = [
            items::Column::OwnerId.eq(s.base.object_id),
            super::character_item_rows().into(),
        ];
        delete::<items::Entity>(tx, own).await?;
    }
    Ok(())
}
async fn store_player_rows(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    use character_recipebook::Column as Recipe;

    let char_id = s.base.object_id;

    store_char_base(tx, s).await?;

    if s.store_items {
        for it in &s.items {
            insert(tx, item_row_model(char_id, it, None)).await?;
        }
    }

    store_item_extras(tx, &s.items).await?;

    store_skills_and_hennas(tx, s).await?;

    // A common recipe belongs to the character and a dwarven one to its class
    // index: replace only the common rows and the active index's dwarven rows.
    let common = [Recipe::CharId.eq(char_id), Recipe::Type.ne(1)];
    delete::<character_recipebook::Entity>(tx, common).await?;
    let dwarven = [
        Recipe::CharId.eq(char_id),
        Recipe::ClassIndex.eq(s.class_index),
        Recipe::Type.eq(1),
    ];
    delete::<character_recipebook::Entity>(tx, dwarven).await?;
    for &(list_id, is_dwarven) in &s.recipe_book {
        let row = character_recipebook::Model {
            char_id,
            id: list_id.into(),
            class_index: if is_dwarven { s.class_index } else { 0 },
            r#type: i32::from(is_dwarven),
        };
        insert(tx, row).await?;
    }

    let old = [character_variables::Column::CharId.eq(char_id)];
    delete::<character_variables::Entity>(tx, old).await?;
    for (var, val) in &s.variables {
        let row = character_variables::Model {
            char_id,
            var: var.clone(),
            val: val.clone(),
        };
        insert(tx, row).await?;
    }

    for pet in &s.pets {
        upsert_pet(tx, char_id, pet).await?;
    }

    store_summons(tx, s).await;

    let old = [character_shortcuts::Column::CharId.eq(char_id)];
    delete::<character_shortcuts::Entity>(tx, old).await?;
    for (class_index, shortcuts) in every_index(&s.shortcuts_by_index, s.class_index, &s.shortcuts)
    {
        for sc in shortcuts {
            let row = character_shortcuts::Model {
                char_id,
                slot: sc.slot,
                page: sc.page,
                r#type: Some(sc.kind.ordinal()),
                shortcut_id: Some(sc.id.into()),
                level: sc.level,
                sub_level: sc.sub_level,
                class_index,
            };
            upsert_shortcut(tx, row).await?;
        }
    }

    let old = [character_macroses::Column::CharId.eq(char_id)];
    delete::<character_macroses::Entity>(tx, old).await?;
    for m in &s.macros {
        upsert_macro(tx, char_id, m).await?;
    }

    let old = [character_tpbookmark::Column::CharId.eq(char_id)];
    delete::<character_tpbookmark::Entity>(tx, old).await?;
    for b in &s.bookmarks {
        let row = character_tpbookmark::Model {
            char_id,
            id: b.id,
            x: b.x,
            y: b.y,
            z: b.z,
            icon: b.icon,
            tag: Some(b.tag.clone()),
            name: b.name.clone(),
        };
        insert(tx, row).await?;
    }

    let old = [character_quests::Column::CharId.eq(char_id)];
    delete::<character_quests::Entity>(tx, old).await?;
    for (name, qs) in &s.quests {
        use data::model::quest::{STATE_VAR, state};
        if qs.state == state::CREATED && qs.vars.is_empty() {
            continue;
        }
        let row = |var: &str, value: &str| character_quests::Model {
            char_id,
            name: name.clone(),
            var: var.to_string(),
            value: Some(value.to_string()),
        };
        insert(tx, row(STATE_VAR, state::name(qs.state))).await?;
        for (var, value) in &qs.vars {
            insert(tx, row(var, value)).await?;
        }
    }

    store_skill_reuses(tx, s).await
}
fn every_index<'a, T>(
    stored: &'a rustc_hash::FxHashMap<i32, Vec<T>>,
    active: i32,
    live: &'a [T],
) -> impl Iterator<Item = (i32, &'a [T])> {
    let stored = stored.iter().map(|(&index, rows)| (index, &rows[..]));
    stored.chain([(active, live)])
}
async fn store_char_base(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    let b = &s.base;
    let char_id = s.base.object_id;
    characters::ActiveModel {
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

    let recommendations = character_reco_bonus::Model {
        char_id,
        rec_have: b.rec_have,
        rec_left: b.rec_left,
        time_left: 0,
    };
    upsert(tx, recommendations).await
}

async fn store_skills_and_hennas(
    tx: &DatabaseTransaction,
    s: &PlayerSaveData,
) -> Result<(), DbErr> {
    let char_id = s.base.object_id;
    let old = [character_skills::Column::CharId.eq(char_id)];
    delete::<character_skills::Entity>(tx, old).await?;

    let old = [character_hennas::Column::CharId.eq(char_id)];
    delete::<character_hennas::Entity>(tx, old).await?;
    for (class_index, hennas) in every_index(&s.hennas_by_index, s.class_index, &s.hennas) {
        for &(slot, symbol_id) in hennas {
            let row = character_hennas::Model {
                char_id,
                symbol_id: Some(symbol_id),
                slot,
                class_index,
            };
            upsert(tx, row).await?;
        }
    }
    for sub in &s.subclasses {
        use character_subclasses::Column;
        let cols = [
            (Column::Exp, sub.exp.into()),
            (Column::Sp, sub.sp.into()),
            (Column::Level, sub.level.into()),
            (Column::VitalityPoints, sub.vitality_points.into()),
            (Column::ClassId, sub.class_id.into()),
            (Column::DualClass, i32::from(sub.dual).into()),
        ];
        let slot = [
            Column::CharId.eq(char_id),
            Column::ClassIndex.eq(sub.class_index),
        ];
        update::<character_subclasses::Entity>(tx, cols, slot).await?;
    }
    for (class_index, skills) in every_index(&s.skills_by_index, s.class_index, &s.skills) {
        for &(skill_id, skill_level, skill_sub_level) in skills {
            let row = character_skills::Model {
                char_id,
                skill_id,
                skill_level,
                skill_sub_level,
                class_index,
            };
            upsert(tx, row).await?;
        }
    }
    Ok(())
}

async fn store_summons(tx: &DatabaseTransaction, s: &PlayerSaveData) {
    let char_id = s.base.object_id;
    // Summons are best-effort: a failure here must not roll back the character
    // save.
    let old = [character_summons::Column::OwnerId.eq(char_id)];
    let _ = delete::<character_summons::Entity>(tx, old).await;
    // The row's index, not an object id, keeps two servitors of one skill
    // apart.
    for (index, summon) in s.summons.iter().enumerate() {
        let row = character_summons::Model {
            owner_id: char_id,
            summon_id: index.to_i32(),
            summon_skill_id: summon.summon_skill_id,
            cur_hp: Some(summon.cur_hp),
            cur_mp: Some(summon.cur_mp),
            time: summon.remaining_secs,
        };
        let _ = insert(tx, row).await;
    }

    // A pet's rows belong to its collar, so only the collars this character
    // holds are rewritten.
    let old = [character_summon_skills_save::Column::OwnerId.eq(char_id)];
    let _ = delete::<character_summon_skills_save::Entity>(tx, old).await;
    for (&(owner_class_index, summon_skill_id), buffs) in &s.summon_effects.servitors {
        for (i, buff) in buffs.iter().enumerate() {
            let row = character_summon_skills_save::Model {
                owner_id: char_id,
                owner_class_index,
                summon_skill_id,
                skill_id: buff.skill_id,
                skill_level: buff.skill_level,
                skill_sub_level: 0,
                remaining_time: buff.remaining_time_secs,
                buff_index: i.to_i32() + 1,
            };
            let _ = insert(tx, row).await;
        }
    }
    let collars: Vec<i32> = s
        .pets
        .iter()
        .map(|p| p.collar_object_id)
        .chain(s.summon_effects.pets.keys().copied())
        .collect();
    if !collars.is_empty() {
        let old = [character_pet_skills_save::Column::PetObjItemId.is_in(collars)];
        let _ = delete::<character_pet_skills_save::Entity>(tx, old).await;
    }
    for (&collar, buffs) in &s.summon_effects.pets {
        for (i, buff) in buffs.iter().enumerate() {
            let row = character_pet_skills_save::Model {
                pet_obj_item_id: collar,
                skill_id: buff.skill_id,
                skill_level: buff.skill_level,
                skill_sub_level: 0,
                remaining_time: buff.remaining_time_secs,
                buff_index: i.to_i32() + 1,
            };
            let _ = insert(tx, row).await;
        }
    }
}

async fn store_skill_reuses(tx: &DatabaseTransaction, s: &PlayerSaveData) -> Result<(), DbErr> {
    let char_id = s.base.object_id;
    let old = [
        character_skills_save::Column::CharId.eq(char_id),
        character_skills_save::Column::ClassIndex.eq(s.class_index),
    ];
    delete::<character_skills_save::Entity>(tx, old).await?;
    // A buff whose own cooldown still runs is one row carrying both: the key is
    // the skill, so a second row would fail the whole flush.
    let reuse_of = |b: &SkillBuffRow| {
        s.skill_reuses
            .iter()
            .find(|r| (r.reuse_key, r.skill_level) == (b.skill_id, b.skill_level))
    };
    let buffs = s.skill_buffs.iter().map(|b| {
        let reuse = reuse_of(b);
        character_skills_save::Model {
            char_id,
            skill_id: b.skill_id,
            skill_level: b.skill_level,
            skill_sub_level: 0,
            remaining_time: b.remaining_time_secs,
            reuse_delay: reuse.map_or(0, |r| r.reuse_delay),
            systime: reuse.map_or(0, |r| r.systime_ms),
            restore_type: 0,
            class_index: s.class_index,
            buff_index: 0,
            suppressed_time: b.suppressed_secs,
        }
    });
    let alone = s.skill_reuses.iter().filter(|r| {
        !s.skill_buffs
            .iter()
            .any(|b| (r.reuse_key, r.skill_level) == (b.skill_id, b.skill_level))
    });
    let reuses = alone.map(|r| character_skills_save::Model {
        char_id,
        skill_id: r.reuse_key,
        skill_level: r.skill_level,
        skill_sub_level: 0,
        remaining_time: -1,
        reuse_delay: r.reuse_delay,
        systime: r.systime_ms,
        restore_type: 1,
        class_index: s.class_index,
        buff_index: 0,
        suppressed_time: 0,
    });
    for (mut row, buff_index) in buffs.chain(reuses).zip(1..) {
        row.buff_index = buff_index;
        insert(tx, row).await?;
    }

    let old = [character_item_reuse_save::Column::CharId.eq(char_id)];
    delete::<character_item_reuse_save::Entity>(tx, old).await?;
    for r in &s.item_reuses {
        let row = character_item_reuse_save::Model {
            char_id,
            item_id: r.item_id,
            item_obj_id: r.item_object_id,
            reuse_delay: r.reuse_delay,
            systime: r.systime_ms,
        };
        insert(tx, row).await?;
    }
    Ok(())
}
/// Expired deletions are purged here, so the count matches the character list
/// the client will see.
pub(crate) async fn count_characters(db: &DatabaseConnection, account: &str) -> (u8, Vec<i64>) {
    let rows = characters::Entity::find()
        .filter(characters::Column::AccountName.eq(account))
        .all(db)
        .await
        .unwrap_or_default();
    let now = now_millis();
    let mut count: u8 = 0;
    let mut del_times = Vec::new();
    for row in &rows {
        if row.deletetime > 0 && now > row.deletetime {
            delete_char(db, row.char_id).await;
            continue;
        }
        count = count.saturating_add(1);
        if row.deletetime != 0 {
            del_times.push(row.deletetime);
        }
    }
    (count, del_times)
}

/// The tables have no foreign keys: every per-character table must be cleared
/// here, or a reused object id inherits the rows.
pub(crate) async fn delete_char(db: &DatabaseConnection, char_id: i32) {
    async fn purge<E: EntityTrait>(db: &DatabaseConnection, theirs: Expr) {
        if let Err(e) = delete::<E>(db, [theirs]).await {
            write_failed(&format!("delete_char {}", E::default().table_name()), &e);
        }
    }
    let contacts = {
        use character_contacts::Column;
        Column::CharId.eq(char_id).or(Column::ContactId.eq(char_id))
    };
    purge::<character_contacts::Entity>(db, contacts).await;
    let friends = {
        use character_friends::Column;
        Column::CharId.eq(char_id).or(Column::FriendId.eq(char_id))
    };
    purge::<character_friends::Entity>(db, friends).await;
    purge::<character_hennas::Entity>(db, character_hennas::Column::CharId.eq(char_id)).await;
    purge::<character_macroses::Entity>(db, character_macroses::Column::CharId.eq(char_id)).await;
    purge::<character_quests::Entity>(db, character_quests::Column::CharId.eq(char_id)).await;
    purge::<character_tpbookmark::Entity>(db, character_tpbookmark::Column::CharId.eq(char_id))
        .await;
    purge::<character_recipebook::Entity>(db, character_recipebook::Column::CharId.eq(char_id))
        .await;
    purge::<character_shortcuts::Entity>(db, character_shortcuts::Column::CharId.eq(char_id)).await;
    purge::<character_skills::Entity>(db, character_skills::Column::CharId.eq(char_id)).await;
    purge::<character_skills_save::Entity>(db, character_skills_save::Column::CharId.eq(char_id))
        .await;
    purge::<character_subclasses::Entity>(db, character_subclasses::Column::CharId.eq(char_id))
        .await;
    purge::<heroes::Entity>(db, heroes::Column::CharId.eq(char_id)).await;
    purge::<olympiad_nobles::Entity>(db, olympiad_nobles::Column::CharId.eq(char_id)).await;
    let own_items = items::Column::OwnerId.eq(char_id);
    let query = items::Entity::find().filter(own_items.clone());
    let item_ids: Vec<i32> = load_or_empty(db, query, |i| i.object_id).await;
    if !item_ids.is_empty() {
        let ids = || item_ids.iter().copied();
        purge::<pets::Entity>(db, pets::Column::ItemObjId.is_in(ids())).await;
        purge::<item_variations::Entity>(db, item_variations::Column::ItemId.is_in(ids())).await;
        let abilities = item_special_abilities::Column::ObjectId.is_in(ids());
        purge::<item_special_abilities::Entity>(db, abilities).await;
        purge::<item_elementals::Entity>(db, item_elementals::Column::ItemId.is_in(ids())).await;
        purge::<item_variables::Entity>(db, item_variables::Column::Id.is_in(ids())).await;
    }
    purge::<items::Entity>(db, own_items).await;

    purge::<merchant_lease::Entity>(db, merchant_lease::Column::PlayerId.eq(char_id)).await;
    purge::<character_reco_bonus::Entity>(db, character_reco_bonus::Column::CharId.eq(char_id))
        .await;
    purge::<character_instance_time::Entity>(
        db,
        character_instance_time::Column::CharId.eq(char_id),
    )
    .await;
    purge::<character_variables::Entity>(db, character_variables::Column::CharId.eq(char_id)).await;
    purge::<character_daily_rewards::Entity>(
        db,
        character_daily_rewards::Column::CharId.eq(char_id),
    )
    .await;
    if let Err(e) = characters::Entity::delete_by_id(char_id).exec(db).await {
        write_failed("delete_char", &e);
    }
}

pub(crate) async fn upsert_pet(
    c: &impl ConnectionTrait,
    char_id: i32,
    pet: &data::model::rows::PetRow,
) -> Result<(), DbErr> {
    let row = pets::Model {
        item_obj_id: pet.collar_object_id,
        name: pet.name.clone(),
        level: pet.level,
        cur_hp: Some(pet.cur_hp.into()),
        cur_mp: Some(pet.cur_mp.into()),
        exp: Some(pet.exp),
        sp: Some(pet.sp),
        fed: Some(pet.fed),
        owner_id: char_id,
        restore: pet.restore.to_string(),
    };
    upsert(c, row).await
}
