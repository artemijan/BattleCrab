//! Reading a character back out — the selection-screen list and the full
//! per-character row set enter-world needs.

use super::super::CharData;
use super::super::DailyMissionRow;
use super::super::DbEvent;
use super::super::EventTx;
use super::super::FriendInfo;
use super::super::ItemReuseRow;
use super::super::ItemRow;
use super::super::PetRow;
use super::super::SkillBuffRow;
use super::super::SkillReuseRow;
use super::super::SummonRow;
use super::account::{
    load_account_var, load_account_vars, load_collection_favorites, load_collections,
    load_relic_collections, load_relics,
};
use super::character_store::delete_char;
use super::{BLESSED_VAR, TRANSMOG_VAR, VISUAL_ID_VAR, VISUAL_STONE_VAR};
use commons::util::now_millis;
use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use tracing::warn;

pub(crate) async fn reload(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    account: String,
    send_list: bool,
) {
    let chars = load_characters(db, &account).await;
    let _ = event_tx.send(DbEvent::CharactersLoaded {
        client_id,
        account,
        chars,
        send_list,
    });
}
/// Java `CharInfoTable` — the offline character name -> id table. Mail is
/// addressed by name to characters who need not be online; nothing else in the
/// port needs this, so it is loaded once and maintained on creation/deletion.
pub(crate) async fn load_char_infos(db: &DatabaseConnection) -> Vec<crate::db::CharInfoRow> {
    entity::characters::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| crate::db::CharInfoRow {
            char_id: row.char_id,
            name: row.char_name,
            level: row.level.unwrap_or(1),
            class_id: row.classid.unwrap_or(0),
        })
        .collect()
}
/// `RESTORE_CHAR_SUBCLASSES` — a character's subclass slots.
async fn load_subclasses(db: &DatabaseConnection, char_id: i32) -> Vec<crate::model::SubClass> {
    entity::character_subclasses::Entity::find()
        .filter(entity::character_subclasses::Column::CharId.eq(char_id))
        .order_by_asc(entity::character_subclasses::Column::ClassIndex)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| crate::model::SubClass {
            class_id: row.class_id,
            class_index: row.class_index,
            level: row.level,
            exp: row.exp,
            sp: row.sp,
        })
        .collect()
}
/// `loadCharacterSelectInfo`: rows for an account, expired deletions purged.
async fn load_characters(db: &DatabaseConnection, account: &str) -> Vec<CharData> {
    let rows = match entity::characters::Entity::find()
        .filter(entity::characters::Column::AccountName.eq(account))
        .order_by_asc(entity::characters::Column::CreateDate)
        .all(db)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!("DB thread: load_characters failed: {e}");
            return Vec::new();
        }
    };

    // Account-scoped prime (NCoin) balance — same for every char on the
    // account. Best-effort: absent table/row → 0 (Java `restoreMe` catch).
    let prime_points = load_account_var(db, account, "PRIME_POINTS")
        .await
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    let account_vars = load_account_vars(db, account).await;

    let now = now_millis();
    let mut out = Vec::new();
    for (slot, row) in rows.iter().enumerate() {
        let delete_time = row.deletetime;
        let object_id = row.char_id;
        if delete_time > 0 && now > delete_time {
            delete_char(db, object_id).await; // restoreChar: purge expired
            continue;
        }
        out.push(char_data_of(db, row, slot as i32, prime_points, &account_vars).await);
    }
    // Characters marked for deletion are listed last in the lobby; the stable
    // sort keeps createDate order within each group. Slots are the list
    // positions the client will send back, so renumber after sorting.
    out.sort_by_key(|c| c.delete_time > 0);
    for (slot, c) in out.iter_mut().enumerate() {
        c.char_slot = slot as i32;
    }
    out
}
/// Everything hanging off one `characters` row, as the `CharData` the lobby and
/// the offline-shop restore both consume. Split out of `load_characters` so a
/// single character can be loaded by id without going through an account.
async fn char_data_of(
    db: &DatabaseConnection,
    row: &entity::characters::Model,
    slot: i32,
    prime_points: i32,
    account_vars: &[(String, String)],
) -> CharData {
    {
        let object_id = row.char_id;
        let delete_time = row.deletetime;
        let items = load_items(db, object_id).await;
        let skills_by_index = load_skills(db, object_id).await;
        let subclasses = load_subclasses(db, object_id).await;
        let class_id_now = row.classid.unwrap_or(0);
        // Java keeps the *active* class in `characters.classid`; the index is
        // whichever subclass slot carries it (0 when it's the base class).
        let active_index = subclasses
            .iter()
            .find(|s| s.class_id == class_id_now)
            .map(|s| s.class_index)
            .unwrap_or(0);
        let hennas_by_index = load_hennas(db, object_id).await;
        let account = row.account_name.as_deref().unwrap_or_default();
        let collections = load_collections(db, account).await;
        let collection_favorites = load_collection_favorites(db, account).await;
        let relics = load_relics(db, account).await;
        let relic_collections = load_relic_collections(db, account).await;
        let transmogs = load_transmogs(db, object_id, account).await;
        let recipe_book = load_recipe_book(db, object_id).await;
        let variables = load_variables(db, object_id).await;
        let pets = load_pets(db, object_id).await;
        let summons = load_summons(db, object_id).await;
        let daily_missions = load_daily_missions(db, object_id).await;
        let purge = load_purge(db, object_id).await;
        let (challenge_points, challenge_recharges) = load_challenge_points(db, object_id).await;
        let henna_potens = load_henna_potens(db, object_id).await;
        let spirits = load_spirits(db, object_id).await;
        let aden_lab = load_aden_lab(db, object_id).await;
        let random_craft = load_random_craft(db, object_id).await;
        let achievement_box = load_achievement_box(db, object_id).await;
        let hunt_pass = load_hunt_pass(db, account).await;
        let prisoner = load_prisoner(db, object_id).await;
        let item_restore = load_item_restore(db, object_id).await;
        let shortcuts_by_index = load_shortcuts(db, object_id).await;
        let macros = load_macros(db, object_id).await;
        let friends = load_friends(db, object_id).await;
        let contacts = load_contacts(db, object_id, &row.char_name).await;
        let surveillances = load_surveillances(db, object_id).await;
        let premium_items = load_premium_items(db, object_id).await;
        let quests = load_quests(db, object_id).await;
        let skill_reuses = load_skill_reuses(db, object_id, active_index).await;
        let item_reuses = load_item_reuses(db, object_id).await;
        let skill_buffs = load_skill_buffs(db, object_id, active_index).await;
        let (rec_have, rec_left) = load_reco_bonus(db, object_id).await;
        CharData {
            object_id,
            name: row.char_name.clone(),
            account_name: row.account_name.clone().unwrap_or_default(),
            level: row.level.unwrap_or(0),
            max_hp: row.max_hp.unwrap_or(0),
            cur_hp: row.cur_hp.map(f64::from).unwrap_or(0.0),
            max_mp: row.max_mp.unwrap_or(0),
            cur_mp: row.cur_mp.map(f64::from).unwrap_or(0.0),
            cur_cp: row.cur_cp.map(f64::from).unwrap_or(0.0),
            face: row.face.unwrap_or(0),
            hair_style: row.hair_style.unwrap_or(0),
            hair_color: row.hair_color.unwrap_or(0),
            sex: row.sex.unwrap_or(0),
            x: row.x.unwrap_or(0),
            y: row.y.unwrap_or(0),
            z: row.z.unwrap_or(0),
            exp: row.exp.unwrap_or(0),
            sp: row.sp,
            reputation: row.reputation.unwrap_or(0),
            pk_kills: row.pkkills.unwrap_or(0),
            raidboss_points: row.raidboss_points,
            pvp_kills: row.pvpkills.unwrap_or(0),
            total_kills: row.kills,
            total_deaths: row.deaths,
            rec_have,
            rec_left,
            clan_id: row.clanid.unwrap_or(0),
            clan_privs: row.clan_privs.unwrap_or(0),
            clan_create_expiry_time: row.clan_create_expiry_time,
            clan_join_expiry_time: row.clan_join_expiry_time,
            create_date: row.create_date.clone(),
            power_grade: row.power_grade.unwrap_or(0),
            pledge_type: row.subpledge,
            lvl_joined_academy: row.lvl_joined_academy,
            apprentice: row.apprentice,
            sponsor: row.sponsor,
            race: row.race.unwrap_or(0),
            class_id: class_id_now,
            base_class_id: row.base_class,
            delete_time,
            last_access: row.last_access,
            vitality_points: row.vitality_points,
            pccafe_points: row.pccafe_points,
            title: row.title.clone().unwrap_or_default(),
            title_color: row.title_color,
            faction: row.faction,
            language: row.language.clone(),
            transmogs,
            // `characters.expBeforeDeath` → the live delta. Java's `restoreExp`
            // computes `(_expBeforeDeath - getExp())` at restore time, so the
            // subtraction belongs here rather than at the write.
            lost_exp_on_death: (row.exp_before_death.unwrap_or(0) - row.exp.unwrap_or(0)).max(0),
            prime_points,
            account_vars: account_vars.to_vec(),
            collections,
            collection_favorites,
            relics,
            relic_collections,
            aden_lab,
            random_craft,
            achievement_box,
            hunt_pass,
            prisoner,
            item_restore,
            access_level: row.accesslevel.unwrap_or(0),
            noble: row.nobless == 1,
            subclasses,
            char_slot: slot,
            items,
            // The active class index is whichever subclass row matches the
            // `characters.classid` we just loaded; base class → 0.
            skills: skills_by_index
                .get(&active_index)
                .cloned()
                .unwrap_or_default(),
            skills_by_index,
            hennas: hennas_by_index
                .get(&active_index)
                .cloned()
                .unwrap_or_default(),
            hennas_by_index,
            recipe_book,
            variables,
            pets,
            summons,
            daily_missions,
            purge,
            challenge_points,
            challenge_recharges,
            henna_potens,
            spirits,
            shortcuts: shortcuts_by_index
                .get(&active_index)
                .cloned()
                .unwrap_or_default(),
            shortcuts_by_index,
            macros,
            friends,
            contacts,
            surveillances,
            premium_items,
            quests,
            skill_reuses,
            item_reuses,
            skill_buffs,
        }
    }
}
/// One character by id, with every child collection — the offline-shop restore
/// needs a full `CharData` for a character it reaches through
/// `character_offline_trade`, not through an account's list.
pub(super) async fn load_character(db: &DatabaseConnection, char_id: i32) -> Option<CharData> {
    let row = entity::characters::Entity::find_by_id(char_id)
        .one(db)
        .await
        .ok()??;
    let prime_points = match row.account_name.as_deref() {
        Some(account) => load_account_var(db, account, "PRIME_POINTS")
            .await
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0),
        None => 0,
    };
    let account_vars = match row.account_name.as_deref() {
        Some(account) => load_account_vars(db, account).await,
        None => Vec::new(),
    };
    Some(char_data_of(db, &row, 0, prime_points, &account_vars).await)
}
/// A character's `character_skills` rows (Java: `Player.restoreSkills`,
/// called for every row shown in `CharSelectionInfo` — same treatment as
/// `load_items`).
async fn load_skills(
    db: &DatabaseConnection,
    owner_id: i32,
) -> std::collections::HashMap<i32, Vec<(i32, i32, i32)>> {
    let rows = entity::character_skills::Entity::find()
        .filter(entity::character_skills::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default();
    let mut out: std::collections::HashMap<i32, Vec<(i32, i32, i32)>> =
        std::collections::HashMap::new();
    for row in rows {
        out.entry(row.class_index).or_default().push((
            row.skill_id,
            row.skill_level,
            row.skill_sub_level,
        ));
    }
    out
}
/// A character's `character_hennas` rows (Java `Player.restoreHenna`) as
/// `(slot, symbol_id)`. `class_index = 0` — no subclasses on this dist.
async fn load_hennas(
    db: &DatabaseConnection,
    owner_id: i32,
) -> std::collections::HashMap<i32, Vec<(i32, i32)>> {
    let rows = entity::character_hennas::Entity::find()
        .filter(entity::character_hennas::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default();
    let mut out: std::collections::HashMap<i32, Vec<(i32, i32)>> = std::collections::HashMap::new();
    for row in rows {
        let (slot, sym) = (row.slot, row.symbol_id.unwrap_or(0));
        if (1..=3).contains(&slot) && sym != 0 {
            out.entry(row.class_index).or_default().push((slot, sym));
        }
    }
    out
}
/// A character's `character_recipebook` rows (Java `Player.restoreRecipeBook`)
/// as recipe-*list* ids. The dwarven/common split (the `type` column) is
/// re-derived from `RecipeData` on the game thread, so the DB layer just
/// returns the ids. `classIndex = 0` — no subclasses on this dist.
/// `Transmog.LOAD_SQL` for both owners the config can name: the rows under
/// the character id (`false`) and under the account (`true`), by item id.
async fn load_transmogs(db: &DatabaseConnection, char_id: i32, account: &str) -> Vec<(bool, i32)> {
    let char_owner = char_id.to_string();
    entity::character_transmogs::Entity::find()
        .filter(
            entity::character_transmogs::Column::Owner
                .is_in([char_owner.clone(), account.to_string()]),
        )
        .order_by_asc(entity::character_transmogs::Column::ItemId)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.owner != char_owner, r.item_id))
        .collect()
}

async fn load_recipe_book(db: &DatabaseConnection, owner_id: i32) -> Vec<i32> {
    entity::character_recipebook::Entity::find()
        .filter(entity::character_recipebook::Column::CharId.eq(owner_id))
        .filter(entity::character_recipebook::Column::ClassIndex.eq(0))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| row.id as i32)
        .collect()
}
/// A character's `character_variables` rows (Java `PlayerVariables.restoreMe`)
/// as `(var, val)` pairs. Values stay strings — the component parses on read,
/// like Java's `StatSet` getters.
async fn load_variables(db: &DatabaseConnection, owner_id: i32) -> Vec<(String, String)> {
    entity::character_variables::Entity::find()
        .filter(entity::character_variables::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.var, row.val))
        .collect()
}
/// `AbstractDailyMissionHandler.getPlayerEntry`'s select, for every mission
/// at once.
async fn load_daily_missions(db: &DatabaseConnection, owner_id: i32) -> Vec<DailyMissionRow> {
    entity::character_daily_rewards::Entity::find()
        .filter(entity::character_daily_rewards::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| DailyMissionRow {
            reward_id: r.reward_id,
            status: r.status,
            progress: r.progress,
            last_completed: r.last_completed,
        })
        .collect()
}

/// `restoreChallengePoints`.
async fn load_challenge_points(
    db: &DatabaseConnection,
    owner_id: i32,
) -> (Vec<(i32, i32)>, Vec<(i32, i32, i32)>) {
    let points = entity::enchant_challenge_points::Entity::find()
        .filter(entity::enchant_challenge_points::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.group_id, r.points))
        .collect();
    let recharges = entity::enchant_challenge_points_recharges::Entity::find()
        .filter(entity::enchant_challenge_points_recharges::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.group_id, r.option_index, r.count))
        .collect();
    (points, recharges)
}

/// `tryLoadSpirits`' rows.
async fn load_spirits(db: &DatabaseConnection, owner_id: i32) -> Vec<crate::db::SpiritRow> {
    entity::character_spirits::Entity::find()
        .filter(entity::character_spirits::Column::CharId.eq(owner_id))
        .order_by_asc(entity::character_spirits::Column::Type)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::db::SpiritRow {
            spirit_type: r.r#type,
            level: r.level,
            stage: r.stage,
            experience: r.experience,
            attack_points: r.attack_points,
            defense_points: r.defense_points,
            crit_rate_points: r.crit_rate_points,
            crit_damage_points: r.crit_damage_points,
            in_use: r.in_use == 1,
        })
        .collect()
}

/// `AdenLaboratoryManager.restorePlayerData`'s rows, by boss.
async fn load_aden_lab(db: &DatabaseConnection, char_id: i32) -> Vec<crate::db::AdenLabRow> {
    entity::aden_laboratory::Entity::find()
        .filter(entity::aden_laboratory::Column::CharId.eq(char_id))
        .order_by_asc(entity::aden_laboratory::Column::BossId)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::db::AdenLabRow {
            boss_id: r.boss_id,
            unlocked_page: r.unlocked_page,
            opened_cards: r.opened_cards_count,
            drawn_options: r.special_drawn_options,
            confirmed_options: r.special_confirmed_options,
            transcend_level: r.transcend_level,
        })
        .collect()
}

/// `PlayerRandomCraft.restore`'s row.
async fn load_random_craft(
    db: &DatabaseConnection,
    char_id: i32,
) -> Option<crate::db::RandomCraftRow> {
    let r = entity::character_random_craft::Entity::find_by_id(char_id)
        .one(db)
        .await
        .ok()??;
    Some(crate::db::RandomCraftRow {
        full_points: r.random_craft_full_points,
        points: r.random_craft_points,
        sayha_roll: r.sayha_roll != 0,
        slots: [
            (
                r.item_1_id,
                r.item_1_count,
                r.item_1_locked != 0,
                r.item_1_lock_left,
            ),
            (
                r.item_2_id,
                r.item_2_count,
                r.item_2_locked != 0,
                r.item_2_lock_left,
            ),
            (
                r.item_3_id,
                r.item_3_count,
                r.item_3_locked != 0,
                r.item_3_lock_left,
            ),
            (
                r.item_4_id,
                r.item_4_count,
                r.item_4_locked != 0,
                r.item_4_lock_left,
            ),
            (
                r.item_5_id,
                r.item_5_count,
                r.item_5_locked != 0,
                r.item_5_lock_left,
            ),
        ],
    })
}

/// `AchievementBoxHolder.restore`'s row.
async fn load_achievement_box(
    db: &DatabaseConnection,
    char_id: i32,
) -> Option<crate::db::AchievementBoxRow> {
    let r = entity::achievement_box::Entity::find_by_id(char_id)
        .one(db)
        .await
        .ok()??;
    Some(crate::db::AchievementBoxRow {
        box_owned: r.box_owned,
        monster_points: r.monster_point,
        pvp_points: r.pvp_point,
        pending_slot: r.pending_box,
        open_time: r.open_time,
        slots: [
            (r.box_state_slot_1, r.boxtype_slot_1),
            (r.box_state_slot_2, r.boxtype_slot_2),
            (r.box_state_slot_3, r.boxtype_slot_3),
            (r.box_state_slot_4, r.boxtype_slot_4),
        ],
    })
}

/// `HuntPass.restoreHuntPass`'s row, by account.
async fn load_hunt_pass(db: &DatabaseConnection, account: &str) -> Option<crate::db::HuntPassRow> {
    let r = entity::huntpass::Entity::find_by_id(account.to_string())
        .one(db)
        .await
        .ok()??;
    Some(crate::db::HuntPassRow {
        current_step: r.current_step,
        points: r.points,
        reward_step: r.reward_step,
        premium: r.is_premium != 0,
        premium_reward_step: r.premium_reward_step,
        sayha_available: r.sayha_points_available,
        sayha_used: r.sayha_points_used,
        reward_alert: r.unclaimed_reward != 0,
    })
}

/// `restoreItemPenaltyList`: `SELECT * FROM item_restore WHERE ownerId=?`,
/// no order, so the table's own.
async fn load_item_restore(
    db: &DatabaseConnection,
    owner_id: i32,
) -> Vec<crate::db::ItemRestoreRow> {
    entity::item_restore::Entity::find()
        .filter(entity::item_restore::Column::OwnerId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::db::ItemRestoreRow {
            object_id: r.object_id,
            killer_obj: r.killer_obj,
            date_lost: r.date_lost,
        })
        .collect()
}

/// `PrisonManager.loadPrisonerFromDB`'s row.
async fn load_prisoner(db: &DatabaseConnection, char_id: i32) -> Option<crate::db::PrisonerRow> {
    let r = entity::prisoners::Entity::find_by_id(char_id)
        .one(db)
        .await
        .ok()??;
    Some(crate::db::PrisonerRow {
        char_id: r.char_id,
        zone_id: r.zone_id,
        sentence_time: r.sentence_time,
        time_spent: r.time_spent,
    })
}

/// `restoreDyePoten`'s rows, in slot order.
async fn load_henna_potens(
    db: &DatabaseConnection,
    owner_id: i32,
) -> Vec<(i32, i32, i32, i32, i32)> {
    entity::character_potens::Entity::find()
        .filter(entity::character_potens::Column::CharId.eq(owner_id))
        .order_by_asc(entity::character_potens::Column::SlotPosition)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            (
                r.slot_position,
                r.poten_id,
                r.enchant_level,
                r.enchant_exp,
                r.unlock_slot,
            )
        })
        .collect()
}

async fn load_purge(db: &DatabaseConnection, owner_id: i32) -> Vec<crate::db::PurgeRow> {
    entity::character_purge::Entity::find()
        .filter(entity::character_purge::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::db::PurgeRow {
            category: r.category,
            points: r.points,
            keys: r.keys,
            remaining_keys: r.remaining_keys,
        })
        .collect()
}

/// Every pet this character owns (Java `Pet.restore`, hoisted from per-summon
/// to per-login — see `PlayerPets`). Java reads one row by collar object id at
/// summon time; loading the whole set here keeps the summon path off the DB
/// thread and costs one extra query per login.
/// The servitor this character had out at logout, if any (Java
/// `CharSummonTable.LOAD_SUMMON`).
async fn load_summons(db: &DatabaseConnection, owner_id: i32) -> Vec<SummonRow> {
    let rows = entity::character_summons::Entity::find()
        .filter(entity::character_summons::Column::OwnerId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default();
    let mut out = Vec::new();
    for row in rows {
        out.push(SummonRow {
            summon_skill_id: row.summon_skill_id,
            cur_hp: row.cur_hp.unwrap_or(0),
            cur_mp: row.cur_mp.unwrap_or(0),
            remaining_secs: row.time,
            buffs: load_summon_buffs(db, owner_id, row.summon_skill_id).await,
        });
    }
    out
}
/// A servitor's saved buffs (Java `Servitor.RESTORE_SKILL_SAVE`), ordered by
/// `buff_index` so they come back in the order they were applied — which
/// matters for the buff-slot cap.
async fn load_summon_buffs(
    db: &DatabaseConnection,
    owner_id: i32,
    summon_skill_id: i32,
) -> Vec<SkillBuffRow> {
    entity::character_summon_skills_save::Entity::find()
        .filter(entity::character_summon_skills_save::Column::OwnerId.eq(owner_id))
        .filter(entity::character_summon_skills_save::Column::OwnerClassIndex.eq(0))
        .filter(entity::character_summon_skills_save::Column::SummonSkillId.eq(summon_skill_id))
        .order_by_asc(entity::character_summon_skills_save::Column::BuffIndex)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| SkillBuffRow {
            skill_id: row.skill_id,
            skill_level: row.skill_level,
            remaining_time_secs: row.remaining_time,
        })
        .collect()
}
async fn load_pets(db: &DatabaseConnection, owner_id: i32) -> Vec<PetRow> {
    let mut pets = entity::pets::Entity::find()
        .filter(entity::pets::Column::OwnerId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| PetRow {
            evolve: None,
            skills: Vec::new(),
            collar_object_id: row.item_obj_id,
            name: row.name.unwrap_or_default(),
            level: row.level,
            cur_hp: row.cur_hp.map(f64::from).unwrap_or(0.0),
            cur_mp: row.cur_mp.map(f64::from).unwrap_or(0.0),
            exp: row.exp.unwrap_or(0),
            sp: row.sp.unwrap_or(0),
            fed: row.fed.unwrap_or(0),
            restore: row.restore == "true",
        })
        .collect::<Vec<_>>();
    if pets.is_empty() {
        return pets;
    }
    let ids: Vec<i32> = pets.iter().map(|p| p.collar_object_id).collect();
    // `Player.restorePetEvolvesByItem`: one row per collar, joined to `pets`.
    for row in entity::pet_evolves::Entity::find()
        .filter(entity::pet_evolves::Column::ItemObjId.is_in(ids.iter().map(|&i| i64::from(i))))
        .all(db)
        .await
        .unwrap_or_default()
    {
        if let Some(pet) = pets
            .iter_mut()
            .find(|p| i64::from(p.collar_object_id) == row.item_obj_id)
        {
            pet.evolve = Some((row.index, row.level));
        }
    }
    // `Pet.restoreSkills`: every row, in key order, so a later level of the
    // same skill replaces an earlier one as `addSkill` does.
    for row in entity::pet_skills::Entity::find()
        .filter(entity::pet_skills::Column::PetObjItemId.is_in(ids))
        .order_by_asc(entity::pet_skills::Column::SkillId)
        .order_by_asc(entity::pet_skills::Column::SkillLevel)
        .all(db)
        .await
        .unwrap_or_default()
    {
        if let Some(pet) = pets
            .iter_mut()
            .find(|p| p.collar_object_id == row.pet_obj_item_id)
        {
            match pet.skills.iter_mut().find(|(id, _)| *id == row.skill_id) {
                Some(s) => s.1 = row.skill_level,
                None => pet.skills.push((row.skill_id, row.skill_level)),
            }
        }
    }
    pets
}
/// A character's `character_skills_save` reuse rows for the **active** class
/// index (Java `restoreEffects`, `restore_type = 1` half). Already-expired rows (`systime <= now`) are
/// dropped here; the survivors carry the absolute `systime` and the game side
/// converts it to a game tick when the character enters the world. Buff rows
/// (restore_type 0) are loaded separately by [`load_skill_buffs`].
async fn load_skill_reuses(
    db: &DatabaseConnection,
    owner_id: i32,
    class_index: i32,
) -> Vec<SkillReuseRow> {
    let now = now_millis();
    entity::character_skills_save::Entity::find()
        .filter(entity::character_skills_save::Column::CharId.eq(owner_id))
        .filter(entity::character_skills_save::Column::ClassIndex.eq(class_index))
        .filter(entity::character_skills_save::Column::RestoreType.eq(1))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            (row.systime > now).then_some(SkillReuseRow {
                reuse_key: row.skill_id,
                skill_level: row.skill_level,
                reuse_delay: row.reuse_delay,
                systime_ms: row.systime,
            })
        })
        .collect()
}
/// A character's `character_item_reuse_save` rows (Java `restoreItemReuse`'s
/// select). Java deletes them right after the restore; here the rows are
/// loaded with the whole character list, before the character is chosen, so
/// they stay until the next store rewrites them.
async fn load_item_reuses(db: &DatabaseConnection, owner_id: i32) -> Vec<ItemReuseRow> {
    entity::character_item_reuse_save::Entity::find()
        .filter(entity::character_item_reuse_save::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| ItemReuseRow {
            item_id: row.item_id,
            item_obj_id: row.item_obj_id,
            reuse_delay: row.reuse_delay,
            systime_ms: row.systime,
        })
        .collect()
}

/// A character's `character_skills_save` **buff** rows for the **active** class
/// index (Java `restoreEffects`, `restore_type = 0` half), in `buff_index`
/// order so the buff bar comes back in the order it was stored.
///
/// No expiry filtering happens here, unlike [`load_skill_reuses`]: a buff's
/// `remaining_time` is relative and its countdown is frozen while the character
/// is offline, so there is no elapsed time to compare against. Rows with a
/// non-positive remaining time are dropped since they'd restore an
/// already-dead buff.
async fn load_skill_buffs(
    db: &DatabaseConnection,
    owner_id: i32,
    class_index: i32,
) -> Vec<SkillBuffRow> {
    entity::character_skills_save::Entity::find()
        .filter(entity::character_skills_save::Column::CharId.eq(owner_id))
        .filter(entity::character_skills_save::Column::ClassIndex.eq(class_index))
        .filter(entity::character_skills_save::Column::RestoreType.eq(0))
        .order_by_asc(entity::character_skills_save::Column::BuffIndex)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            (row.remaining_time > 0).then_some(SkillBuffRow {
                skill_id: row.skill_id,
                skill_level: row.skill_level,
                remaining_time_secs: row.remaining_time,
            })
        })
        .collect()
}
/// A character's recommendation counters (Java `Player.loadRecommendations`).
/// Returns `(rec_have, rec_left)`; `(0, 0)` when the row is absent, matching
/// Java's field defaults for a character whose `character_reco_bonus` row
/// hasn't been written yet.
async fn load_reco_bonus(db: &DatabaseConnection, owner_id: i32) -> (i32, i32) {
    match entity::character_reco_bonus::Entity::find_by_id(owner_id)
        .one(db)
        .await
    {
        Ok(Some(row)) => (row.rec_have, row.rec_left),
        _ => (0, 0),
    }
}
/// A character's `character_shortcuts` rows (Java `ShortCuts.restoreMe` —
/// the inventory verification half runs on the game thread, in
/// `Player::from_char`). `characterType` isn't stored; restore hardcodes 1
/// like Java. `shared_reuse_group` starts at the -1 default; `from_char`
/// fills it for EtcItem shortcuts.
async fn load_shortcuts(
    db: &DatabaseConnection,
    owner_id: i32,
) -> std::collections::HashMap<i32, Vec<crate::model::shortcut::Shortcut>> {
    let rows = entity::character_shortcuts::Entity::find()
        .filter(entity::character_shortcuts::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default();
    let mut out: std::collections::HashMap<i32, Vec<crate::model::shortcut::Shortcut>> =
        std::collections::HashMap::new();
    for row in rows {
        out.entry(row.class_index)
            .or_default()
            .push(crate::model::shortcut::Shortcut {
                slot: row.slot,
                page: row.page,
                kind: crate::model::shortcut::ShortcutType::from_ordinal(row.r#type.unwrap_or(0)),
                id: row.shortcut_id.unwrap_or(0) as i32,
                level: row.level,
                character_type: 1,
                shared_reuse_group: -1,
                auto_use: false,
            });
    }
    out
}
/// `character_friends.relation` — the one table stores two lists. Java writes
/// the friend rows with the column defaulted (`INSERT ... (charId, friendId)`)
/// and the block rows with an explicit `1`.
pub(crate) const FRIEND_RELATION: i32 = 0;
/// A character's `character_friends` rows joined with each friend's
/// character row — the name/level/class snapshot Java reads through
/// `CharInfoTable` on demand (`memo` unused).
///
/// **`relation = 0` is load-bearing**, as in Java's
/// `SELECT friendId FROM character_friends WHERE charId=? AND relation=0`. The
/// same table stores the *block* list at `relation = 1`
/// ([`load_block_list`]); without the filter every blocked character would
/// come back as a friend.
async fn load_friends(db: &DatabaseConnection, owner_id: i32) -> Vec<FriendInfo> {
    // The join is two reads instead of one: `character_friends` declares no
    // foreign key, so there is no relation to traverse — and a friend list is a
    // handful of rows.
    let ids: Vec<i32> = entity::character_friends::Entity::find()
        .filter(entity::character_friends::Column::CharId.eq(owner_id))
        .filter(entity::character_friends::Column::Relation.eq(FRIEND_RELATION))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| row.friend_id)
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    characters_by_id(db, ids)
        .await
        .into_iter()
        .map(|row| FriendInfo {
            char_id: row.char_id,
            name: row.char_name,
            level: row.level.unwrap_or(0),
            class_id: row.classid.unwrap_or(0),
        })
        .collect()
}
/// `Player.restoreSurveillanceList`: the target ids, skipping the owner's own.
async fn load_surveillances(db: &DatabaseConnection, owner_id: i32) -> Vec<i32> {
    entity::character_surveillances::Entity::find()
        .filter(entity::character_surveillances::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| r.target_id)
        .filter(|&id| id != owner_id)
        .collect()
}

/// `ContactList.restore`: each `character_contacts` row's name
/// (`CharInfoTable.getNameById`), skipping a character that is gone, one
/// with the owner's own name, and the owner.
async fn load_contacts(db: &DatabaseConnection, owner_id: i32, owner_name: &str) -> Vec<String> {
    let ids: Vec<i32> = entity::character_contacts::Entity::find()
        .filter(entity::character_contacts::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| row.contact_id)
        .filter(|&id| id != owner_id)
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    characters_by_id(db, ids)
        .await
        .into_iter()
        .map(|row| row.char_name)
        .filter(|name| name != owner_name)
        .collect()
}

/// `Player.loadPremiumItemList`.
async fn load_premium_items(
    db: &DatabaseConnection,
    owner_id: i32,
) -> Vec<(i32, i32, i64, String)> {
    entity::character_premium_items::Entity::find()
        .filter(entity::character_premium_items::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.item_num, r.item_id, r.item_count, r.item_sender))
        .collect()
}

/// A character's `character_quests` rows grouped by quest name (Java
/// `Quest.playerEnter`): the `<state>` rows define which quests exist, the
/// remaining rows fill each one's variable map. Vars for a quest without a
/// state row are orphans — Java warns (or deletes with
/// `AUTODELETE_INVALID_QUEST_DATA`); we drop them from the load.
async fn load_quests(
    db: &DatabaseConnection,
    owner_id: i32,
) -> std::collections::HashMap<String, crate::model::quest::QuestState> {
    use crate::model::quest::{QuestState, STATE_VAR, state};
    let rows = entity::character_quests::Entity::find()
        .filter(entity::character_quests::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default();
    let mut out: std::collections::HashMap<String, QuestState> = std::collections::HashMap::new();
    for row in rows.iter().filter(|r| r.var == STATE_VAR) {
        out.insert(
            row.name.clone(),
            QuestState {
                state: state::from_name(row.value.as_deref().unwrap_or_default()),
                ..Default::default()
            },
        );
    }
    for row in rows.iter().filter(|r| r.var != STATE_VAR) {
        if let Some(qs) = out.get_mut(&row.name) {
            qs.vars
                .insert(row.var.clone(), row.value.clone().unwrap_or_default());
        }
    }
    out
}
/// The `characters` rows for a set of char ids — the manual half of every
/// `LEFT JOIN characters` Java writes.
///
/// There is no FK to follow here (Java reaches these fields through
/// `CharInfoTable` for the same reason), so a loader fetches its own rows and
/// matches in memory. A deleted character simply has no row, and every caller
/// turns that into empty display values rather than dropping the record —
/// which is exactly what the LEFT part of Java's join does.
///
/// Callers guard on an empty id set before calling: `is_in([])` is a valid
/// query that returns nothing, but it is still a round trip.
pub(super) async fn characters_by_id(
    db: &DatabaseConnection,
    ids: impl IntoIterator<Item = i32>,
) -> Vec<entity::characters::Model> {
    entity::characters::Entity::find()
        .filter(entity::characters::Column::CharId.is_in(ids))
        .all(db)
        .await
        .unwrap_or_default()
}
/// A character's `character_macroses` rows (Java `MacroList.restoreMe`),
/// commands decoded from the `type,d1,d2[,cmd];…` column encoding.
async fn load_macros(db: &DatabaseConnection, owner_id: i32) -> Vec<crate::model::shortcut::Macro> {
    entity::character_macroses::Entity::find()
        .filter(entity::character_macroses::Column::CharId.eq(owner_id))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::model::shortcut::Macro {
            id: r.id,
            icon: r.icon.unwrap_or(0),
            name: r.name.unwrap_or_default(),
            descr: r.descr.unwrap_or_default(),
            acronym: r.acronym.unwrap_or_default(),
            commands: crate::model::shortcut::decode_commands(
                r.commands.as_deref().unwrap_or_default(),
            ),
        })
        .collect()
}
/// A character's `items` rows (Java: `PlayerInventory.restore`, called for
/// every row shown in `CharSelectionInfo`, not just the entered character).
pub(super) async fn load_items(db: &DatabaseConnection, owner_id: i32) -> Vec<ItemRow> {
    // Java `PlayerInventory.restore` orders by `loc_data` so a client's saved
    // inventory arrangement (`RequestSaveInventoryOrder`) survives relog.
    let rows = entity::items::Entity::find()
        .filter(entity::items::Column::OwnerId.eq(owner_id))
        .filter(entity::items::Column::Loc.is_in(super::CHARACTER_ITEM_LOCS))
        .order_by_asc(entity::items::Column::LocData)
        .all(db)
        .await
        .unwrap_or_default();
    item_rows(db, rows).await
}

/// `items` rows with their augmentations and soul crystal options.
pub(super) async fn item_rows(
    db: &DatabaseConnection,
    rows: Vec<entity::items::Model>,
) -> Vec<ItemRow> {
    // Augmentations (Java `Item.restoreAttributes`): object_id → (mineral, o1, o2, o3).
    let variations: std::collections::HashMap<i32, (i32, i32, i32, i32)> =
        entity::item_variations::Entity::find()
            .filter(entity::item_variations::Column::ItemId.is_in(rows.iter().map(|r| r.object_id)))
            .all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.item_id, (r.mineral_id, r.option1, r.option2, r.option3)))
            .collect();
    // Soul crystal options (Java `Item.restoreSpecialAbilities`), filed by
    // `addSpecialAbility`'s slot bounds in `ORDER BY position`. The bounds that
    // need the datapack — the option exists, the template has the slot, the
    // item is equipable — are applied by `items::ensoul::restore` once the rows
    // reach the game thread.
    let mut ensouls: std::collections::HashMap<i32, ([i32; 2], i32)> =
        std::collections::HashMap::new();
    for a in entity::item_special_abilities::Entity::find()
        .filter(
            entity::item_special_abilities::Column::ObjectId
                .is_in(rows.iter().map(|r| r.object_id)),
        )
        .order_by_asc(entity::item_special_abilities::Column::Position)
        .all(db)
        .await
        .unwrap_or_default()
    {
        let slots = ensouls.entry(a.object_id).or_default();
        match (a.r#type, a.position) {
            (1, p @ 0..=1) => slots.0[p as usize] = a.option_id,
            (2, 0) => slots.1 = a.option_id,
            _ => {}
        }
    }
    // `ItemVariables.BLESSED`.
    let blessed: std::collections::HashSet<i32> = entity::item_variables::Entity::find()
        .filter(entity::item_variables::Column::Id.is_in(rows.iter().map(|r| r.object_id)))
        .filter(entity::item_variables::Column::Var.eq(BLESSED_VAR))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.val.trim().eq_ignore_ascii_case("true"))
        .map(|v| v.id)
        .collect();
    // `ItemVariables.TRANSMOG_ID`.
    let transmogs: std::collections::HashMap<i32, i32> = entity::item_variables::Entity::find()
        .filter(entity::item_variables::Column::Id.is_in(rows.iter().map(|r| r.object_id)))
        .filter(entity::item_variables::Column::Var.eq(TRANSMOG_VAR))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.val.trim().parse().ok().map(|t| (v.id, t)))
        .collect();
    // `ItemVariables.VISUAL_ID` and `VISUAL_APPEARANCE_STONE_ID`.
    let mut visuals: std::collections::HashMap<i32, (i32, i32)> = std::collections::HashMap::new();
    for v in entity::item_variables::Entity::find()
        .filter(entity::item_variables::Column::Id.is_in(rows.iter().map(|r| r.object_id)))
        .filter(entity::item_variables::Column::Var.is_in([VISUAL_ID_VAR, VISUAL_STONE_VAR]))
        .all(db)
        .await
        .unwrap_or_default()
    {
        let Ok(n) = v.val.trim().parse::<i32>() else {
            continue;
        };
        let entry = visuals.entry(v.id).or_default();
        if v.var == VISUAL_ID_VAR {
            entry.0 = n;
        } else {
            entry.1 = n;
        }
    }
    // Java `Item.restoreAttributes`' elementals: `SELECT elemType,elemValue
    // ... WHERE itemId=?` with no order, which the `(itemId, elemType)` key
    // returns by type; a -1 type or value is skipped, as is a type no
    // element has.
    let mut elementals: std::collections::HashMap<i32, crate::model::inventory::Elementals> =
        std::collections::HashMap::new();
    for e in entity::item_elementals::Entity::find()
        .filter(entity::item_elementals::Column::ItemId.is_in(rows.iter().map(|r| r.object_id)))
        .order_by_asc(entity::item_elementals::Column::ItemId)
        .order_by_asc(entity::item_elementals::Column::ElemType)
        .all(db)
        .await
        .unwrap_or_default()
    {
        if e.elem_value == -1 {
            continue;
        }
        if let Some(&element) = usize::try_from(e.elem_type)
            .ok()
            .and_then(|i| crate::model::stats::Element::ALL.get(i))
        {
            elementals
                .entry(e.item_id)
                .or_default()
                .set(element, e.elem_value);
        }
    }
    rows.into_iter()
        .map(|r| {
            let (augment_mineral, augment_option1, augment_option2, augment_option3) = variations
                .get(&r.object_id)
                .copied()
                .unwrap_or((0, 0, 0, 0));
            let (ensoul_options, ensoul_special_option) =
                ensouls.get(&r.object_id).copied().unwrap_or_default();
            ItemRow {
                object_id: r.object_id,
                item_id: r.item_id.unwrap_or(0),
                count: r.count,
                enchant_level: r.enchant_level.unwrap_or(0),
                loc: r.loc.unwrap_or_default(),
                loc_data: r.loc_data.unwrap_or(0),
                custom_type1: r.custom_type1.unwrap_or(0),
                custom_type2: r.custom_type2.unwrap_or(0),
                mana_left: r.mana_left,
                time: r.time as i32,
                augment_mineral,
                augment_option1,
                augment_option2,
                augment_option3,
                ensoul_options,
                ensoul_special_option,
                transmog_id: transmogs.get(&r.object_id).copied().unwrap_or(0),
                blessed: blessed.contains(&r.object_id),
                visual_id: visuals.get(&r.object_id).map_or(0, |v| v.0),
                visual_stone_id: visuals.get(&r.object_id).map_or(0, |v| v.1),
                elementals: elementals.get(&r.object_id).copied().unwrap_or_default(),
            }
        })
        .collect()
}
