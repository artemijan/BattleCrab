//! Subclasses — `Player.addSubClass` / `Player.setActiveClass`.
//!
//! A character keeps up to `MaxSubclass` (3) extra classes, each with its
//! own level, exp, sp and learned skills. Slot 0 is the base class. Everything
//! the character *is* right now belongs to the active slot; switching writes
//! the current progress back into its slot and loads the target's.
//!
//! Each slot keeps its own learned skills (`character_skills.class_index`), so
//! a hand-learned skill survives a switch away and back.
//!
//! Hennas and shortcuts are per class index end to end (banked in
//! `hennas_by_index`/`shortcuts_by_index` on the switch, loaded and stored
//! per index). So are the stored effects and skill reuses
//! (`character_skills_save`) and the dwarven recipe book
//! (`character_recipebook`): the switch flushes the outgoing index and takes
//! the incoming one from the `ClassBank` component, which login fills for
//! every index but the active one. [`modify_subclass`] is the slot wipe and
//! replace. Not
//! modeled, with reasons: certification skills (no `subClassSkillTree`
//! exists anywhere in this dist's data — nothing to learn or wipe), and
//! Java's subclass-change lock (`_subclassLock`), which guards against two
//! threads swapping at once —
//! the port's single-threaded game loop cannot interleave two swaps.

use crate::game_loop::clans::clan_skills;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components::skills::SkillBook;
use data::model::{DUAL_CLASS_SKILLS, Player, SubClass};

/// Why an add was refused, so callers can report it (Java returns a bare
/// `false` and the caller prints its own message).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AddError {
    /// `getTotalSubClasses() == Config.MAX_SUBCLASS`.
    SlotsFull,
    /// The class is already held, as base or as another subclass.
    AlreadyHave,
    /// Not a real class id.
    UnknownClass,
}

/// `Player.addSubClass` in the lowest free slot, not a dual class: the GM
/// `//addsubclass` path.
pub(crate) fn add_subclass(
    world: &mut World,
    player_oid: i32,
    class_id: i32,
) -> Result<i32, AddError> {
    let max = world.cfg.character.max_subclass;
    let used: Vec<i32> = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.subclasses.iter().map(|s| s.class_index).collect())
        .unwrap_or_default();
    let Some(index) = (1..=max).find(|i| !used.contains(i)) else {
        return Err(AddError::SlotsFull);
    };
    add_subclass_at(world, player_oid, class_id, index, false).map(|()| index)
}

/// `Player.addSubClass(classId, classIndex, isDualClass)`.
///
/// Refuses a full set, index 0 and a taken index, as Java does. The class
/// must be a real one and not already held: Java leaves that to its callers
/// (Raina validates the pick), and a duplicate would break the slot lookups.
/// A dual class starts at `BaseDualclassLevel`, any other at
/// `BaseSubclassLevel`; both start with a full vitality pool. The slot's
/// skill book is written at once with the class's complete tree up to the
/// slot's level, as Java's `storeSkill` loop does.
pub(crate) fn add_subclass_at(
    world: &mut World,
    player_oid: i32,
    class_id: i32,
    class_index: i32,
    dual: bool,
) -> Result<(), AddError> {
    if world.data.player_templates.get(class_id).is_none() {
        return Err(AddError::UnknownClass);
    }
    let max = world.cfg.character.max_subclass;
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return Err(AddError::UnknownClass);
    };
    if p.base_class_id == class_id || p.subclasses.iter().any(|s| s.class_id == class_id) {
        return Err(AddError::AlreadyHave);
    }
    if p.subclasses.len() as i32 >= max
        || class_index <= 0
        || p.subclasses.iter().any(|s| s.class_index == class_index)
    {
        return Err(AddError::SlotsFull);
    }

    let cfg = &world.cfg.character;
    let level = if dual {
        cfg.base_dualclass_level
    } else {
        cfg.base_subclass_level
    };
    let slot = SubClass {
        class_id,
        class_index,
        level,
        exp: world.data.experience.exp_for_level(level),
        sp: 0,
        vitality_points: data::model::MAX_VITALITY_POINTS,
        dual,
    };
    let skills = new_slot_skills(world, class_id, level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.subclasses.push(slot);
        // Banked like a slot played before: the switch restores it, and the
        // save writes it under the slot's class index.
        p.skills_by_index.insert(class_index, skills);
    }
    persist_slot(world, player_oid, slot);
    Ok(())
}

/// `Player.addSubClass`'s skill loop: every skill of the class's complete
/// tree (`getCompleteClassSkillTree`) whose `getLevel` the slot's level
/// reaches, at the highest such level — forgotten-scroll and book skills
/// included — as `(id, level, enchant sub-level)` rows. Left out, as in Java:
/// Divine Inspiration unless `AutoLearnDivineInspiration`, and the ids the
/// class's own tree removes (`isRemoveSkill`).
fn new_slot_skills(world: &World, class_id: i32, level: i32) -> Vec<(i32, i32, i32)> {
    let trees = &world.data.skill_trees;
    let none = rustc_hash::FxHashMap::default();
    // `isRemoveSkill(subTemplate, id)`: the `<removeSkill>` ids of the class's
    // rows that are not `onlyReplaceByLearn`. Read off the rows themselves;
    // only an awakened class's own tree carries any.
    let mut removed: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
    for (id, max_level) in trees.all_available_skills(class_id, i32::MAX, &none, true, true) {
        for skill_level in 1..=max_level {
            if let Some(learn) = trees.skill_learn(class_id, id, skill_level) {
                removed.extend(
                    learn
                        .remove_skills
                        .iter()
                        .filter(|&&(_, only_replace)| !only_replace)
                        .map(|&(remove_id, _)| remove_id),
                );
            }
        }
    }
    let mut skills: Vec<(i32, i32, i32)> = trees
        .all_available_skills(
            class_id,
            level,
            &none,
            true,
            world.cfg.character.auto_learn_divine_inspiration,
        )
        .into_iter()
        .filter(|(id, _)| !removed.contains(id))
        .map(|(id, skill_level)| (id, skill_level, 0))
        .collect();
    skills.sort_unstable();
    skills
}

/// `Player.setActiveClass` — swap to `class_index` (0 = base class).
///
/// Order matters and mirrors Java: bank the *current* slot's progress first
/// (Java calls `store()` before touching `_classIndex`, "to avoid skill
/// effects rollover"), then load the target, then rebuild the skill list.
pub(crate) fn set_active_class(world: &mut World, player_oid: i32, class_index: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    if p.class_index == class_index {
        return false;
    }
    // "Cannot switch or change subclasses while transformed".
    if p.transform_id != 0 {
        return false;
    }
    // The target must exist: 0 is always the base class, anything else must be
    // a held slot.
    let target: Option<SubClass> = if class_index == 0 {
        None
    } else {
        match p.subclasses.iter().find(|s| s.class_index == class_index) {
            Some(s) => Some(*s),
            None => return false,
        }
    };
    let (base_class, cur_index, cur_class, cur_level, cur_exp, cur_sp, cur_vitality) = (
        p.base_class_id,
        p.class_index,
        p.class_id,
        p.level,
        p.exp,
        p.sp,
        p.vitality_points,
    );

    // A cast in flight would land against the old class's stats.
    crate::game_loop::skills::cast::stop_casting(world, player_oid);

    // `store(PlayerConfig.SUBCLASS_STORE_SKILL_COOLTIME)`, before the class
    // index moves and while the outgoing class's effects are still up: its
    // `character_skills_save` rows (the reuses always, the buffs only with
    // `SubclassStoreSkillCooltime`) and its dwarven recipe book go to the
    // database under the index being left.
    let outgoing_effects = crate::game_loop::net::store_player_for_class_switch(world, player_oid);

    // `getServitors().values().forEach(s -> s.unSummon(this))`: the
    // servitors go before the class template changes; a pet stays.
    for servitor in crate::game_loop::servitor::servitors_of(world, player_oid) {
        crate::game_loop::servitor::unsummon(world, servitor);
    }

    // The outgoing class's effects end here, before its skill book is banked,
    // so a skill an effect lent goes with it. Java's three sweeps in one:
    // everything that does not stay after death, everything that is neither a
    // necessary toggle nor irreplaceable, and every toggle. The port folds
    // `irreplaceableBuff` into `stay_after_death`, so what stays is a
    // stay-after-death effect that is not a toggle. Passives are not in
    // Java's list at all.
    //
    // Java then `restoreEffects()` for the incoming class: step 5 below.
    crate::game_loop::skills::effects::expire_buffs_where(world, player_oid, |world, buff| {
        !buff.passive
            && world
                .data
                .skill_data
                .get(buff.skill_id, buff.skill_level)
                .is_none_or(|s| {
                    !s.stay_after_death
                        || s.operate_type == data::model::skill::target::OperateType::Toggle
                })
    });
    // `stopCubics()`.
    crate::game_loop::skills::cubic::stop_cubics(world, player_oid);

    // 1. Bank the outgoing slot.
    if cur_index == 0 {
        // The base class's progress lives in the `characters` row, which the
        // ordinary player save already writes.
    } else {
        let banked = world
            .objects
            .get_component_mut::<Player>(&player_oid)
            .and_then(|p| p.subclasses.iter_mut().find(|s| s.class_index == cur_index))
            .map(|slot| {
                *slot = SubClass {
                    class_id: cur_class,
                    class_index: cur_index,
                    level: cur_level,
                    exp: cur_exp,
                    sp: cur_sp,
                    vitality_points: cur_vitality,
                    ..*slot
                };
                *slot
            });
        if let Some(banked) = banked {
            persist_slot(world, player_oid, banked);
        }
    }

    // 2. Load the incoming slot.
    let (new_class, new_level, new_exp, new_sp, new_vitality) = match target {
        Some(s) => (s.class_id, s.level, s.exp, s.sp, s.vitality_points),
        None => {
            // Back to base: its progress is whatever the base row holds, which
            // is tracked separately from the subclass slots.
            let base = world
                .objects
                .get_component::<Player>(&player_oid)
                .map(|p| (p.base_level, p.base_exp, p.base_sp, p.base_vitality_points))
                .unwrap_or((1, 0, 0, 0));
            (base_class, base.0, base.1, base.2, base.3)
        }
    };
    if cur_index == 0 {
        // Leaving the base class — stash its progress so returning restores it.
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.base_level = cur_level;
            p.base_exp = cur_exp;
            p.base_sp = cur_sp;
            p.base_vitality_points = cur_vitality;
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.class_index = class_index;
        p.class_id = new_class;
        p.level = new_level;
        p.exp = new_exp;
        p.sp = new_sp;
        p.vitality_points = new_vitality;
        // `_charges.set(0)`; the `EtcStatusUpdate` below empties the gauge.
        p.charges = 0;
    }

    // 3. Swap the skill books.
    if !swap_skill_books(world, player_oid, cur_index, class_index) {
        return false;
    }

    // 3b. Hennas and shortcuts.
    if !swap_hennas_and_shortcuts(world, player_oid, cur_index, class_index) {
        return false;
    }

    // 3c. `resetTimeStamps()` — the outgoing class's cooldowns do not follow
    //     the character onto the incoming class. They were stored under the
    //     outgoing index above and come back with it (`restoreEffects`, step
    //     5), still counting down by the wall clock, so a subclass can't be
    //     used to sit out a long reuse on the class that started it.
    if let Some(reuses) = world
        .objects
        .get_component_mut::<data::model::components::skills::Reuses>(&player_oid)
    {
        reuses.0.clear();
    }

    // 3d. `restoreRecipeBook(false)`: the dwarven book is per class index, the
    //     common one is the character's. The same step banks the outgoing
    //     index's stored effects and takes the incoming one's.
    let (incoming_buffs, incoming_reuses) =
        swap_class_bank(world, player_oid, cur_index, class_index, outgoing_effects);

    // `restoreSkills` ends with `restoreDualSkills` and the ability-skill
    // count check.
    restore_dual_skills(world, player_oid);
    crate::game_loop::skills::ability::check_ability_skill_count(world, player_oid);
    // Trandon's `onSubChange`.
    super::certification::restore(world, player_oid);

    // 4. Rebuild stats and top up the auto-granted tree for the new class.
    //    `set_level` is the same path `//setclass` uses: recompute HP/MP/stats,
    //    grant the class's reachable skills, and push the status/UserInfo/
    //    SkillList refresh.
    crate::game_loop::death::set_level(world, player_oid, new_level);
    // `set_level` normalises exp to the level floor; restore the slot's own.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
        p.sp = new_sp;
    }
    // `regiveTemporarySkills` ends with `_inventory.reloadEquippedItems()`:
    // the worn items' listeners run again against the new expertise.
    let client_id = crate::game_loop::helpers::client_for_player(world, player_oid).unwrap_or(0);
    crate::game_loop::items::reload_equipped_items(world, client_id, player_oid);
    // 5. `restoreEffects()` for the incoming class, once its skills and stats
    //    are in place: the reuses still running (Java's `time > 10`), then the
    //    stored buffs with their remaining time. Java then deletes the index's
    //    rows (`DELETE_SKILL_SAVE`): the bank entry was taken above, and the
    //    rows go here, so nothing restored once can be restored again.
    //
    //    Without `SubclassStoreSkillCooltime` Java's switch stores the reuses
    //    alone (`storeEffect(false)`), and a logout's buff rows are deleted
    //    by the login that restores them, so an inactive index never holds a
    //    buff row. One found here was written by an older build of this
    //    server and is dropped, not applied.
    let _ = world.db.send(db::DbCommand::DeleteSkillSave {
        char_id: player_oid,
        class_index,
    });
    let incoming_buffs = if world.cfg.character.subclass_store_skill_cooltime {
        incoming_buffs
    } else {
        Vec::new()
    };
    let now_ms = commons::util::now_millis();
    let now_tick = world.tick;
    if let Some(reuses) = world
        .objects
        .get_component_mut::<data::model::components::skills::Reuses>(&player_oid)
    {
        for r in &incoming_reuses {
            let remaining_ms = r.systime_ms - now_ms;
            if remaining_ms > 10 {
                reuses.0.insert(
                    r.reuse_key,
                    data::model::SkillReuse {
                        skill_level: r.skill_level,
                        until_tick: now_tick + data::model::ticks::ms_to_ticks(remaining_ms),
                        total_ms: r.reuse_delay,
                    },
                );
            }
        }
    }
    crate::game_loop::skills::effects::restore_persisted_buffs(world, player_oid, &incoming_buffs);
    // `setClassTemplate`'s `OnPlayerProfessionChange`, which Java fires on a
    // class switch as on a class change: ClanMaster's, MentorGuide's and
    // SkillTransfer's listeners.
    clan_skills::reapply_clan_advent_on_profession_change(world, player_oid);
    crate::game_loop::social::mentoring::on_profession_change(world, player_oid);
    super::skill_transfer::on_profession_change(world, player_oid);
    // `sendPacket(new EtcStatusUpdate(this))`.
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, cid, player_oid);
    }
    super::player_info::broadcast_user_info(world, player_oid);
    // The tail of Java's switch: `ShortcutInit` for the restored panel, the
    // level-up animation to everyone around, `SkillCoolTime` (the incoming
    // class's restored stamps) and `sendStorageMaxCount()`.
    crate::game_loop::client::shortcuts::send_shortcut_init(world, player_oid);
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &network::server_packets::social_action(
            player_oid,
            network::server_packets::SOCIAL_ACTION_LEVEL_UP,
        ),
    );
    if let Some(reuses) = world
        .objects
        .get_component::<data::model::components::skills::Reuses>(&player_oid)
    {
        let packet =
            network::server_packets::skill_cool_time(reuses, world.tick, &world.data.skill_data);
        crate::game_loop::helpers::send_to_player(world, player_oid, packet);
    }
    if let Some(v) = crate::game_loop::character::player_info::player_view(world, player_oid) {
        let packet = network::enter_world::ex_storage_max_count(
            v.p.race,
            v.p.is_gm(&world.data),
            &world.cfg.character,
            v.mods,
        );
        crate::game_loop::helpers::send_to_player(world, player_oid, packet);
    }
    true
}

/// Step 3 of [`set_active_class`]: swap the skill books. Java `removeSkill`s
/// everything, then `restoreSkills()` (the DB rows for the new index) +
/// `rewardSkills()` (the class's auto-granted tree on top). The port mirrors
/// that: bank the outgoing book, restore the incoming one if the slot has been
/// played before, and let `set_level` (step 4) add the auto-granted tree.
///
/// Returns `false` when the player is gone mid-swap.
fn swap_skill_books(world: &mut World, player_oid: i32, cur_index: i32, class_index: i32) -> bool {
    // `//setskill`'s grants were never stored (`addSkill(skill)`), so Java's
    // `removeSkill` sweep drops them and `restoreSkills` does not bring them
    // back on any class: put the outgoing book back to what it held before
    // the grants (the level a save would write) and forget the session.
    if let Some(session) = world
        .objects
        .remove_component::<data::model::components::skills::AdminSessionSkills>(&player_oid)
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid)
    {
        for (id, &(set, before)) in &session.0 {
            if book.0.get(id) == Some(&set) {
                match before {
                    Some(level) => book.0.insert(*id, level),
                    None => book.0.remove(id),
                };
            }
        }
    }
    let outgoing_enchants = world
        .objects
        .get_component::<data::model::components::skills::SkillEnchants>(&player_oid)
        .map(|e| e.0.clone())
        .unwrap_or_default();
    let hero_skills: Vec<(i32, i32)> = world.data.skill_trees.hero_skills().to_vec();
    // `getNobleSkillAutoGetTree`: the noble tree less the Exalted skills.
    let noble_auto_get: Vec<(i32, i32)> = world
        .data
        .skill_trees
        .noble_skills()
        .iter()
        .copied()
        .filter(|(id, _)| !DUAL_CLASS_SKILLS.contains(id))
        .collect();
    let outgoing: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .map(|b| {
            b.0.iter()
                // Certification skills are never banked: they come back from
                // their lists below (`onSubChange`). Nor are the mentoring
                // skills, which the profession-change listener grants again.
                .filter(|(id, _)| !world.data.skill_trees.is_certification_skill(**id))
                .filter(|(id, _)| !crate::game_loop::social::mentoring::is_mentoring_skill(**id))
                // Nor the hero skills: Java's `regiveTemporarySkills` grants
                // them again only while the character is still a hero.
                .filter(|(id, _)| !hero_skills.iter().any(|(h, _)| h == *id))
                // Nor the noble autoGet skills: `regiveTemporarySkills` →
                // `setNobleLevel` grants them again on every class while
                // the character is nobless.
                .filter(|(id, _)| !noble_auto_get.iter().any(|(n, _)| n == *id))
                .map(|(id, lvl)| (*id, *lvl, outgoing_enchants.get(id).copied().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();
    let incoming = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return false;
        };
        p.skills_by_index.insert(cur_index, outgoing);
        p.skills_by_index.get(&class_index).cloned()
    };
    let incoming = incoming.unwrap_or_default();
    // `regiveTemporarySkills` → `setHero(true)` while `_hero`: the hero
    // skills, on the base class only.
    let hero_on_base = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_hero && p.base_class_id == p.class_id);
    // `regiveTemporarySkills` → `setNobleLevel(_nobleLevel)` while nobless:
    // every class, a never-played slot included.
    let noble = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_noble);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid) {
        book.0.clear();
        // A slot played before restores exactly what it knew — including
        // *manually learned* skills, which re-deriving the tree would lose.
        for &(id, lvl, _) in &incoming {
            book.0.insert(id, lvl);
        }
        if hero_on_base {
            for &(id, lvl) in &hero_skills {
                book.0.insert(id, lvl);
            }
        }
        if noble {
            for &(id, lvl) in &noble_auto_get {
                book.0.insert(id, lvl);
            }
        }
    }
    // Enchant sub-levels ride the same banked rows.
    if let Some(ench) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillEnchants>(&player_oid)
    {
        ench.0.clear();
        for &(id, _, sub) in &incoming {
            if sub > 0 {
                ench.0.insert(id, sub);
            }
        }
    }
    true
}

/// Step 3b of [`set_active_class`]: hennas and shortcuts are per class index
/// too (Java clears `_henna` and calls `restoreHenna()` + `restoreShortcuts()`
/// inside the same switch). Bank the outgoing set, take the incoming one.
///
/// Returns `false` when the player is gone mid-swap.
fn swap_hennas_and_shortcuts(
    world: &mut World,
    player_oid: i32,
    cur_index: i32,
    class_index: i32,
) -> bool {
    let outgoing_henna: Vec<(i32, i32)> = world
        .objects
        .get_component::<data::model::components::skills::HennaSlots>(&player_oid)
        .map(|h| {
            h.0.iter()
                .enumerate()
                .filter_map(|(i, d)| d.map(|dye| (i as i32 + 1, dye)))
                .collect()
        })
        .unwrap_or_default();
    let outgoing_shortcuts: Vec<data::model::shortcut::Shortcut> = world
        .objects
        .get_component::<data::model::components::player::Shortcuts>(&player_oid)
        .map(|s| s.0.values().cloned().collect())
        .unwrap_or_default();
    let (incoming_henna, incoming_shortcuts) = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return false;
        };
        p.hennas_by_index.insert(cur_index, outgoing_henna.clone());
        p.shortcuts_by_index.insert(cur_index, outgoing_shortcuts);
        (
            p.hennas_by_index
                .get(&class_index)
                .cloned()
                .unwrap_or_default(),
            p.shortcuts_by_index
                .get(&class_index)
                .cloned()
                .unwrap_or_default(),
        )
    };
    // `restoreHenna`, with its expiry check on timed dyes.
    let now = commons::util::now_millis();
    let slots = {
        let empty = data::model::components::player::PlayerVariables::default();
        let vars = world
            .objects
            .get_component::<data::model::components::player::PlayerVariables>(&player_oid)
            .unwrap_or(&empty);
        data::model::components::skills::HennaSlots::restore_slots(
            &world.data.hennas,
            &incoming_henna,
            vars,
            now,
        )
    };
    if let Some(h) = world
        .objects
        .get_component_mut::<data::model::components::skills::HennaSlots>(&player_oid)
    {
        h.0 = slots;
    }
    super::henna::schedule_worn_expiries(world, player_oid, now);
    if let Some(sc) = world
        .objects
        .get_component_mut::<data::model::components::player::Shortcuts>(&player_oid)
    {
        sc.0.clear();
        for s in incoming_shortcuts {
            sc.0.insert(s.slot + s.page * 12, s);
        }
    }
    // The dye skills follow the set: the outgoing ones come off with the
    // class's skills, `restoreHenna` grants the incoming ones.
    super::henna::swap_worn_skills(world, player_oid, &outgoing_henna);
    // Henna dyes fold into `BaseStats`, so the swap has to re-fold them.
    // `apply_henna_change` also pushes `HennaInfo`, which is exactly what
    // Java's `setActiveClass` does (`restoreHenna(); sendPacket(HennaInfo)`).
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        super::henna::apply_henna_change(world, cid, player_oid);
    }
    true
}

/// The per-class-index half of `setActiveClass` that reads the database in
/// Java: `restoreRecipeBook(false)` and the rows `restoreEffects()` finds.
///
/// Banks the outgoing index's dwarven recipe book and the effect rows the
/// switch just stored for it, swaps in the incoming index's dwarven book
/// (the common book stays, it is the character's) and returns the incoming
/// index's `(buff rows, reuse rows)`. Both are *taken* from the bank: the
/// live components are the truth for the active index from here on.
fn swap_class_bank(
    world: &mut World,
    player_oid: i32,
    cur_index: i32,
    class_index: i32,
    outgoing_effects: (
        Vec<data::model::rows::SkillBuffRow>,
        Vec<data::model::rows::SkillReuseRow>,
    ),
) -> (
    Vec<data::model::rows::SkillBuffRow>,
    Vec<data::model::rows::SkillReuseRow>,
) {
    use data::model::components::commerce::RecipeBook;
    use data::model::components::skills::ClassBank;
    let outgoing_dwarven = world
        .objects
        .get_component::<RecipeBook>(&player_oid)
        .map(|b| b.dwarven.clone())
        .unwrap_or_default();
    if !world.objects.has_component::<ClassBank>(&player_oid) {
        world
            .objects
            .add_components(&player_oid, ClassBank::default());
    }
    let Some(bank) = world.objects.get_component_mut::<ClassBank>(&player_oid) else {
        return (Vec::new(), Vec::new());
    };
    bank.effects.insert(cur_index, outgoing_effects);
    bank.dwarven_recipes.insert(cur_index, outgoing_dwarven);
    let incoming_effects = bank.effects.remove(&class_index).unwrap_or_default();
    let incoming_dwarven = bank
        .dwarven_recipes
        .remove(&class_index)
        .unwrap_or_default();
    // `RecipeData.getRecipe(id)`: an id with no dwarven recipe behind it is
    // dropped, as the login path drops it.
    let mut incoming_dwarven: Vec<i32> = incoming_dwarven
        .into_iter()
        .filter(|&id| world.data.recipes.get(id).is_some_and(|r| r.is_dwarven()))
        .collect();
    // The sorted map's order.
    incoming_dwarven.sort_unstable();
    incoming_dwarven.dedup();
    if let Some(book) = world.objects.get_component_mut::<RecipeBook>(&player_oid) {
        book.dwarven = incoming_dwarven;
    } else if !incoming_dwarven.is_empty() {
        world.objects.add_components(
            &player_oid,
            RecipeBook {
                dwarven: incoming_dwarven,
                common: Vec::new(),
            },
        );
    }
    incoming_effects
}

/// `Skill 1570`, Identity Crisis: the 15-second penalty a class change
/// lays on, and the lock against the next one.
const IDENTITY_CRISIS: i32 = 1570;

/// `ClassChange.instant`'s scheduled body: the class panel's switch to slot
/// `index`, run 500 ms after the cast lands (`ScheduledTask::ClassChange`).
///
/// Its `isSubclassLocked` term never holds here: Java takes that lock only for
/// the length of `setActiveClass` / `addSubClass` / `modifySubClass`, which run
/// to completion inside one tick on the port.
pub(crate) fn class_change_skill(world: &mut World, player_oid: i32, index: i32) {
    let Some(transformed) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.transform_id != 0)
    else {
        return;
    };
    if transformed
        || crate::game_loop::skills::abnormal::has_buff(world, player_oid, IDENTITY_CRISIS)
    {
        if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
            crate::game_loop::helpers::send_message(
                world,
                cid,
                "You cannot switch your class right now!",
            );
        }
        return;
    }
    if let Some(crisis) = world.data.skill_data.get(IDENTITY_CRISIS, 1).cloned() {
        crate::game_loop::skills::effects::apply_skill_effects(
            world, player_oid, player_oid, &crisis,
        );
    }
    if crate::game_loop::olympiad::registration::is_registered_in_comp(world, player_oid) {
        crate::game_loop::olympiad::registration::unregister(world, player_oid);
    }
    let from = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.class_id);
    // Java ignores `setActiveClass`'s answer and reports either way.
    set_active_class(world, player_oid, index);
    let to = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.class_id);
    use network::server_packets::{self, SmParam, sm_ids};
    crate::game_loop::helpers::send_to_player(
        world,
        player_oid,
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_SUCCESSFULLY_SWITCHED_S1_TO_S2,
            &[SmParam::ClassId(from), SmParam::ClassId(to)],
        ),
    );
    super::player_info::broadcast_user_info(world, player_oid);
    if let Some(v) = crate::game_loop::character::player_info::player_view(world, player_oid) {
        let book = world.objects.get_component::<SkillBook>(&player_oid);
        let packets = [
            network::enter_world::ex_storage_max_count(
                v.p.race,
                v.p.is_gm(&world.data),
                &world.cfg.character,
                v.mods,
            ),
            network::enter_world::acquire_skill_list(
                v.p,
                book.unwrap_or(&SkillBook::default()),
                world
                    .objects
                    .get_component::<data::model::components::skills::ReplacedSkills>(&player_oid),
                &world.data,
                world.cfg.character.maximum_player_level,
            ),
            network::enter_world::ex_subjob_info(v.p, network::enter_world::SUBJOB_CLASS_CHANGED),
        ];
        for packet in packets {
            crate::game_loop::helpers::send_to_player(world, player_oid, packet);
        }
        // `ExAcquireAPSkillList`, then `AcquireSkillDone`.
        crate::game_loop::skills::ability::send_ap_skill_list(world, player_oid);
        crate::game_loop::helpers::send_to_player(
            world,
            player_oid,
            server_packets::acquire_skill_done(),
        );
    }
    crate::game_loop::party::membership::refresh_windows_after_class_change(world, player_oid);
}

fn persist_slot(world: &World, player_oid: i32, slot: SubClass) {
    let _ = world.db.send(db::DbCommand::StoreSubClass {
        char_id: player_oid,
        class_id: slot.class_id,
        class_index: slot.class_index,
        level: slot.level,
        exp: slot.exp,
        sp: slot.sp,
        vitality_points: slot.vitality_points,
        dual: slot.dual,
    });
}

/// `Player.modifySubClass`: wipe the slot — its
/// subclass row, banked skills, hennas and shortcuts, in memory and in the DB
/// — then add the new class into the freed index and switch to it. Returns
/// `false` (after reverting to the base class, as Java does) when the
/// replacement could not be added; **the old subclass is gone either way**,
/// which is Java's own documented behaviour ("the information about this
/// subclass will be removed from the subclass list even if false!").
pub(crate) fn modify_subclass(
    world: &mut World,
    player_oid: i32,
    class_index: i32,
    new_class_id: i32,
    dual: bool,
) -> bool {
    let Some((old_class_id, old_dual)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .and_then(|p| {
            p.subclasses
                .iter()
                .find(|s| s.class_index == class_index)
                .map(|s| (s.class_id, s.dual))
        })
    else {
        return false;
    };
    // `OnPlayerProfessionCancel`, before the class goes: SkillTransfer.
    super::skill_transfer::on_profession_cancel(world, player_oid, old_class_id);
    // A dual class takes its ability points and revelation skills with it.
    if old_dual {
        drop_dual_class_progress(world, player_oid);
    }
    // Modifying the slot you stand on: step back to base first (Java relies
    // on the post-wipe `setActiveClass` for this; the port keeps the active
    // state coherent throughout instead).
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.class_index == class_index)
        && !set_active_class(world, player_oid, 0)
    {
        return false;
    }
    // Java case 7 stops every effect of the old class before the switch.
    crate::game_loop::skills::effects::expire_active_buffs(world, player_oid);

    // The wipe: memory first, then the DB rows.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.subclasses.retain(|s| s.class_index != class_index);
        p.skills_by_index.remove(&class_index);
        p.hennas_by_index.remove(&class_index);
        p.shortcuts_by_index.remove(&class_index);
    }
    // The slot's stored effects (`DELETE_SKILL_SAVE`) and its dwarven recipe
    // book. Java keeps the recipe rows, so the replacement class would inherit
    // them: a Java bug, fixed here and in the DB wipe.
    if let Some(bank) = world
        .objects
        .get_component_mut::<data::model::components::skills::ClassBank>(&player_oid)
    {
        bank.effects.remove(&class_index);
        bank.dwarven_recipes.remove(&class_index);
    }
    let _ = world.db.send(db::DbCommand::WipeSubclassSlot {
        char_id: player_oid,
        class_index,
        old_class_id,
    });

    // The replacement lands in the freed index. Failure reverts to base, per
    // Java.
    match add_subclass_at(world, player_oid, new_class_id, class_index, dual) {
        Ok(()) => set_active_class(world, player_oid, class_index),
        Err(_) => {
            set_active_class(world, player_oid, 0);
            false
        }
    }
}

/// `PlayerVariables` keys the dual class owns (Java `PlayerVariables`).
pub(crate) const ABILITY_POINTS_DUAL_CLASS: &str = "ABILITY_POINTS_DUAL_CLASS";
pub(crate) const REVELATION_SKILL_1_DUAL_CLASS: &str = "DualclassRevelationSkill1";
pub(crate) const REVELATION_SKILL_2_DUAL_CLASS: &str = "DualclassRevelationSkill2";

/// `modifySubClass`'s dual-class branch: forget the dual class's ability
/// points and drop its two revelation skills.
fn drop_dual_class_progress(world: &mut World, player_oid: i32) {
    use data::model::components::player::PlayerVariables;
    let revelations: Vec<i32> = {
        let Some(vars) = world
            .objects
            .get_component_mut::<PlayerVariables>(&player_oid)
        else {
            return;
        };
        vars.remove(ABILITY_POINTS_DUAL_CLASS);
        vars.remove(data::model::components::player::ABILITY_POINTS_USED_DUAL_CLASS);
        [REVELATION_SKILL_1_DUAL_CLASS, REVELATION_SKILL_2_DUAL_CLASS]
            .iter()
            .map(|k| vars.get_int(k, 0))
            .filter(|&id| id != 0)
            .collect()
    };
    if revelations.is_empty() {
        return;
    }
    // `removeSkill(int)`: off the live book, and its passive with it.
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid) {
        for id in &revelations {
            book.0.remove(id);
        }
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
}

// ---------------------------------------------------------------------------
// Occupation change (`Player.setClassId`).

/// Java's class-change visual (`broadcastPacket(new MagicSkillUse(this, 5103,
/// 1, 0, 0))`) — the flash everyone nearby sees when a character advances.
const CLASS_CHANGE_EFFECT_SKILL: i32 = 5103;

use network::server_packets::sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_YOUR_THIRD_CLASS_TRANSFER_QUEST as SM_THIRD_CLASS_TRANSFER_COMPLETE;

/// `Player.setClassId` — advance (or set) the character's occupation.
///
/// **Which class id moves depends on the active slot**, and getting this wrong
/// corrupts the character: on a subclass, Java updates *that slot's* class id
/// (`getSubClasses().get(_classIndex).setClassId(id)`) and leaves the base
/// class alone. Only on the base slot does `_baseClass` follow.
///
/// It also sends what `Player.setPlayerClass` sends around the change: the
/// self-target, the class-transfer system message, the clan's member-list
/// update, `ExSubjobInfo(CLASS_CHANGED)` and the friends' class notice.
///
/// Returns `false` for an unknown class id.
pub(crate) fn set_class_id(world: &mut World, player_oid: i32, class_id: i32) -> bool {
    if world.data.player_templates.get(class_id).is_none() {
        return false;
    }
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let (index, level, clan_id) = (p.class_index, p.level, p.clan_id);

    // Java `Player.setClassId` opens with the academy block — **before** the
    // class changes, so the graduate is still an academy member when the clan
    // is paid. `THIRD_CLASS_GROUP` is CategoryData's name for the *2nd*-transfer
    // classes (the base class is the first group).
    if world
        .data
        .categories
        .contains("THIRD_CLASS_GROUP", class_id)
    {
        crate::game_loop::clans::academy::graduate(world, player_oid);
    }

    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.class_id = class_id;
        if index == 0 {
            // Base slot: the character's identity really does change.
            p.base_class_id = class_id;
            p.race = data::model::class_names::race_of_base_class(class_id, p.race);
        } else if let Some(slot) = p.subclasses.iter_mut().find(|s| s.class_index == index) {
            // Subclass slot: only that slot advances — the base class is
            // untouched. Overwriting it here would silently rewrite what the
            // character *is*.
            slot.class_id = class_id;
        }
    }
    // Persist the slot's new class so the change survives a restart.
    if index != 0
        && let Some(slot) = world
            .objects
            .get_component::<Player>(&player_oid)
            .and_then(|p| {
                p.subclasses
                    .iter()
                    .find(|s| s.class_index == index)
                    .copied()
            })
    {
        persist_slot(world, player_oid, slot);
    }

    // `setTarget(this)`.
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::combat::target::set_target(world, cid, player_oid, Some(player_oid));
    }
    // The class-transfer message, by the group of the new class.
    let transfer_sm = if world
        .data
        .categories
        .contains("FOURTH_CLASS_GROUP", class_id)
    {
        SM_THIRD_CLASS_TRANSFER_COMPLETE
    } else {
        network::server_packets::sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_A_CLASS_TRANSFER
    };
    crate::game_loop::helpers::send_sm_bare_to_player(world, player_oid, transfer_sm);

    // Java `setClassId`'s "Remove class permitted hennas" — a dye the new class
    // may not wear comes off, before the recompute below folds the remaining
    // dyes' bonuses back into `BaseStats`.
    super::henna::drop_hennas_the_class_cannot_wear(world, player_oid);

    // "Update class icon in party and clan": the party window goes out from
    // `set_level` below; the clan roster entry takes the new class and every
    // online member gets `PledgeShowMemberListUpdate`.
    let member_update = world.clans.get_mut(&clan_id).and_then(|clan| {
        let m = clan.members.iter_mut().find(|m| m.char_id == player_oid)?;
        m.class_id = class_id;
        Some(network::server_packets::pledge_show_member_list_update(
            m, true,
        ))
    });
    if let Some(pkt) = member_update {
        crate::game_loop::clans::broadcast_to_clan(world, clan_id, &pkt);
    }
    send_subjob_info(
        world,
        player_oid,
        network::enter_world::SUBJOB_CLASS_CHANGED,
    );

    // `rewardSkills()` + the stat recompute + status/UserInfo/SkillList refresh.
    // `set_level` also runs `check_player_skills`, which is Java's *only* skill
    // pruning here: `checkPlayerSkills` downgrades a skill whose level now
    // outranks the character, and does nothing at all to a skill the new class
    // cannot learn. (An admin marker used to claim Java removed those — it
    // does not; `rewardSkills` only ever adds.)
    crate::game_loop::death::set_level(world, player_oid, level);
    crate::game_loop::party::notify_party_all_to_self(world, player_oid);
    super::player_info::broadcast_user_info(world, player_oid);

    // `ClanMaster`'s `ON_PLAYER_PROFESSION_CHANGE` listener, the last of that
    // script's four. **Redundant on this port today, and ported anyway**: the
    // buff it re-lights is not currently stripped by anything on this path
    // (only the subclass-*cancel* flow calls `strip_buffs`), so it refreshes a
    // buff that is already there. It is here so that the day something on the
    // class-change path does clear effects — as Java's does — the aura comes
    // back rather than silently vanishing for every clan member who changes
    // profession.
    clan_skills::reapply_clan_advent_on_profession_change(world, player_oid);
    // MentorGuide's and SkillTransfer's `ON_PLAYER_PROFESSION_CHANGE`
    // listeners.
    crate::game_loop::social::mentoring::on_profession_change(world, player_oid);
    super::skill_transfer::on_profession_change(world, player_oid);
    // `notifyFriends(FriendStatus.MODE_CLASS)`.
    crate::game_loop::social::friends::on_class_change(world, player_oid);

    // The class-change flash, to everyone nearby including the player.
    if let Some(pos) = maybe_position(world, player_oid) {
        broadcast::broadcast_from(
            world,
            player_oid,
            &network::server_packets::magic_skill_use_raw(
                (player_oid, pos.x, pos.y, pos.z),
                (player_oid, pos.x, pos.y, pos.z),
                CLASS_CHANGE_EFFECT_SKILL,
                1,
                0,
                0,
                crate::game_loop::skills::cast::skill_world_position(world, player_oid),
            ),
        );
    }
    true
}

/// Java `Player.KNOWN_DUAL_SKILLS_VAR`: the shared dual-class skills learned
/// so far, as `id-level` pairs.
pub(crate) const KNOWN_DUAL_SKILLS_VAR: &str = "KNOWN_DUAL_SKILLS";

/// `Player.addSkill(skill, true)`'s dual-skill note: a stored learn of one of
/// [`DUAL_CLASS_SKILLS`] records its level in [`KNOWN_DUAL_SKILLS_VAR`].
pub(crate) fn note_learned_skill(world: &mut World, player_oid: i32, skill_id: i32, level: i32) {
    if !DUAL_CLASS_SKILLS.contains(&skill_id) {
        return;
    }
    let Some(vars) = world
        .objects
        .get_component_mut::<data::model::components::player::PlayerVariables>(&player_oid)
    else {
        return;
    };
    let mut known = vars.get_int_map(KNOWN_DUAL_SKILLS_VAR);
    match known.iter_mut().find(|(id, _)| *id == skill_id) {
        Some(entry) => entry.1 = level,
        None => known.push((skill_id, level)),
    }
    vars.set_int_map(KNOWN_DUAL_SKILLS_VAR, &known);
}

/// `Player.restoreDualSkills`: on the base class or the dual class, every
/// known shared dual skill is (re)learned. Returns whether the book changed.
pub(crate) fn restore_dual_skills(world: &mut World, player_oid: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    if !(p.is_dual_class_active() || !p.is_subclass_active()) {
        return false;
    }
    let known = world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&player_oid)
        .map(|v| v.get_int_map(KNOWN_DUAL_SKILLS_VAR))
        .unwrap_or_default();
    let mut changed = false;
    for (id, level) in known {
        if world.data.skill_data.get(id, level).is_none() {
            continue;
        }
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid)
            && book.0.insert(id, level) != Some(level)
        {
            changed = true;
        }
    }
    if changed {
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
    }
    changed
}

/// `player.sendPacket(new AcquireSkillList(player))`.
pub(crate) fn send_acquire_skill_list(world: &World, player_oid: i32) {
    let Some(v) = crate::game_loop::character::player_info::player_view(world, player_oid) else {
        return;
    };
    let book = world.objects.get_component::<SkillBook>(&player_oid);
    let packet = network::enter_world::acquire_skill_list(
        v.p,
        book.unwrap_or(&SkillBook::default()),
        world
            .objects
            .get_component::<data::model::components::skills::ReplacedSkills>(&player_oid),
        &world.data,
        world.cfg.character.maximum_player_level,
    );
    crate::game_loop::helpers::send_to_player(world, player_oid, packet);
}

/// `player.sendPacket(new ExSubjobInfo(player, type))`.
pub(crate) fn send_subjob_info(world: &World, player_oid: i32, info_type: u8) {
    if let Some(p) = world.objects.get_component::<Player>(&player_oid) {
        let packet = network::enter_world::ex_subjob_info(p, info_type);
        crate::game_loop::helpers::send_to_player(world, player_oid, packet);
    }
}

/// Raina's change-subclass step: the replaced slot keeps the old slot's level
/// and exp (`newClass.setExp(…)`, `setLevel(…)`). The slot is active, so the
/// player's own progress moves.
pub(crate) fn carry_progress(world: &mut World, player_oid: i32, level: i32, exp: i64) {
    crate::game_loop::death::set_level(world, player_oid, level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = exp;
    }
    super::player_info::broadcast_user_info(world, player_oid);
}

/// `restoreSubClassData`'s `SubClassHolder.setLevel` / `setExp` clamps on
/// each stored row: a level below `BaseSubclassLevel` is raised to it, and a
/// non-dual slot is held to `SubClassHolder.MAX_LEVEL` (`MaxSubclassLevel`,
/// or the table's top level minus one) and to the exp one short of the level
/// above it. The port only writes in-range rows, so this shows after a config
/// change between sessions.
pub(crate) fn clamp_restored(world: &World, subclasses: &mut [SubClass]) {
    let cfg = &world.cfg.character;
    let table_max = world.data.experience.max_level as i32;
    let max_level = if cfg.max_subclass_level < table_max {
        cfg.max_subclass_level
    } else {
        table_max - 1
    };
    let max_exp = world.data.experience.exp_for_level(max_level + 1) - 1;
    for s in subclasses {
        if !s.dual && s.level > max_level {
            s.level = max_level;
        } else if s.level < cfg.base_subclass_level {
            s.level = cfg.base_subclass_level;
        }
        if !s.dual && s.exp > max_exp {
            s.exp = max_exp;
        }
    }
}
