//! Slot 0 is the base class. Skills, hennas, shortcuts, stored effects, reuses
//! and the dwarven recipe book are kept per class index.

use crate::game_loop::clans::clan_skills;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::SkillBook;
use data::model::{DUAL_CLASS_SKILLS, Player, SubClass};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AddError {
    SlotsFull,
    AlreadyHave,
    UnknownClass,
}

pub(crate) fn add_subclass(
    world: &mut World,
    player_oid: i32,
    class_id: i32,
) -> Result<i32, AddError> {
    let max = world.cfg.character.max_subclass;
    let used: Vec<i32> = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or_default(|p| p.subclasses.iter().map(|s| s.class_index).collect());
    let Some(index) = (1..=max).find(|i| !used.contains(i)) else {
        return Err(AddError::SlotsFull);
    };
    add_subclass_at(world, player_oid, class_id, index, false).map(|()| index)
}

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
    if p.subclasses.len().to_i32() >= max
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
        p.skills_by_index.insert(class_index, skills);
    }
    persist_slot(world, player_oid, slot);
    Ok(())
}

fn new_slot_skills(world: &World, class_id: i32, level: i32) -> Vec<(i32, i32, i32)> {
    let trees = &world.data.skill_trees;
    let none = rustc_hash::FxHashMap::default();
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

/// The current slot is banked before the target is loaded, so that skill
/// effects do not roll over.
pub(crate) fn set_active_class(world: &mut World, player_oid: i32, class_index: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    if p.class_index == class_index {
        return false;
    }
    if p.transform_id != 0 {
        return false;
    }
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

    // Stored before the class index moves, while the outgoing class's effects
    // are still up.
    let outgoing_effects = crate::game_loop::net::store_player_for_class_switch(world, player_oid);

    // Servitors are unsummoned before the class template changes; a pet stays.
    for servitor in crate::game_loop::servitor::servitors_of(world, player_oid) {
        crate::game_loop::servitor::unsummon(world, servitor);
    }

    // Effects end before the skill book is banked, so that a skill an effect
    // lent goes with it. Only stay-after-death effects that are not toggles
    // stay.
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
    crate::game_loop::skills::cubic::stop_cubics(world, player_oid);

    if cur_index == 0 {
        // The base class's progress lives in the `characters` row, written by
        // the ordinary player save.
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

    let (new_class, new_level, new_exp, new_sp, new_vitality) = if let Some(s) = target {
        (s.class_id, s.level, s.exp, s.sp, s.vitality_points)
    } else {
        let base = world
            .objects
            .get_component::<Player>(&player_oid)
            .map_or((1, 0, 0, 0), |p| {
                (p.base_level, p.base_exp, p.base_sp, p.base_vitality_points)
            });
        (base_class, base.0, base.1, base.2, base.3)
    };
    if cur_index == 0
        && let Some(p) = world.objects.get_component_mut::<Player>(&player_oid)
    {
        p.base_level = cur_level;
        p.base_exp = cur_exp;
        p.base_sp = cur_sp;
        p.base_vitality_points = cur_vitality;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.class_index = class_index;
        p.class_id = new_class;
        p.level = new_level;
        p.exp = new_exp;
        p.sp = new_sp;
        p.vitality_points = new_vitality;
        p.charges = 0;
    }

    if !swap_skill_books(world, player_oid, cur_index, class_index) {
        return false;
    }

    if !swap_hennas_and_shortcuts(world, player_oid, cur_index, class_index) {
        return false;
    }

    // Cooldowns stay with their class and come back with it, still counting
    // down by the wall clock, so switching cannot sit out a reuse.
    if let Some(reuses) = world
        .objects
        .get_component_mut::<data::model::components::skills::Reuses>(&player_oid)
    {
        reuses.0.clear();
    }

    let (incoming_buffs, incoming_reuses) =
        swap_class_bank(world, player_oid, cur_index, class_index, outgoing_effects);

    restore_dual_skills(world, player_oid);
    crate::game_loop::skills::ability::check_ability_skill_count(world, player_oid);
    super::certification::restore(world, player_oid);

    crate::game_loop::death::set_level(world, player_oid, new_level);
    // `set_level` sets exp to the level's floor; restore the slot's own.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
        p.sp = new_sp;
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, player_oid).unwrap_or(0);
    crate::game_loop::items::reload_equipped_items(world, client_id, player_oid);
    // The index's rows are deleted once taken, so that nothing can be restored
    // twice.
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
    clan_skills::reapply_clan_advent_on_profession_change(world, player_oid);
    crate::game_loop::social::mentoring::on_profession_change(world, player_oid);
    super::skill_transfer::on_profession_change(world, player_oid);
    crate::game_loop::helpers::send_etc_status_update(world, player_oid);
    super::player_info::broadcast_user_info(world, player_oid);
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
    super::player_info::send_storage_max_count(world, player_oid);
    true
}

fn swap_skill_books(world: &mut World, player_oid: i32, cur_index: i32, class_index: i32) -> bool {
    // `//setskill` grants are never stored, so they are undone before the book
    // is banked.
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
        .comp_opt::<data::model::components::skills::SkillEnchants>(player_oid)
        .map_or_default(|e| e.0.clone());
    let hero_skills: Vec<(i32, i32)> = world.data.skill_trees.hero_skills().to_vec();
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
        .map_or_default(|b| {
            b.0.iter()
                // Certification, mentoring, hero and noble skills are never
                // banked: each is granted again from its own source, only while
                // the character still qualifies.
                .filter(|(id, _)| !world.data.skill_trees.is_certification_skill(**id))
                .filter(|(id, _)| !crate::game_loop::social::mentoring::is_mentoring_skill(**id))
                .filter(|(id, _)| !hero_skills.iter().any(|(h, _)| h == *id))
                .filter(|(id, _)| !noble_auto_get.iter().any(|(n, _)| n == *id))
                .map(|(id, lvl)| (*id, *lvl, outgoing_enchants.get(id).copied().unwrap_or(0)))
                .collect()
        });
    let incoming = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return false;
        };
        p.skills_by_index.insert(cur_index, outgoing);
        p.skills_by_index.get(&class_index).cloned()
    };
    let incoming = incoming.unwrap_or_default();
    // Hero skills are given on the base class only.
    let hero_on_base = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_hero && p.base_class_id == p.class_id);
    let noble = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_noble);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid) {
        book.0.clear();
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

fn swap_hennas_and_shortcuts(
    world: &mut World,
    player_oid: i32,
    cur_index: i32,
    class_index: i32,
) -> bool {
    let outgoing_henna: Vec<(i32, i32)> = world
        .objects
        .get_component::<data::model::components::skills::HennaSlots>(&player_oid)
        .map_or_default(|h| {
            h.0.iter()
                .enumerate()
                .filter_map(|(i, d)| d.map(|dye| (i.to_i32() + 1, dye)))
                .collect()
        });
    let outgoing_shortcuts: Vec<data::model::shortcut::Shortcut> = world
        .objects
        .get_component::<data::model::components::player::Shortcuts>(&player_oid)
        .map_or_default(|s| s.0.values().copied().collect());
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
    let now = commons::util::now_millis();
    let slots = {
        let vars =
            world.comp_or_default::<data::model::components::player::PlayerVariables>(player_oid);
        data::model::components::skills::HennaSlots::restore_slots(
            &world.data.hennas,
            &incoming_henna,
            &vars,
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
    super::henna::swap_worn_skills(world, player_oid, &outgoing_henna);
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        super::henna::apply_henna_change(world, cid, player_oid);
    }
    true
}

/// The incoming index's rows are taken out of the bank: for the active index
/// the live components are the truth. The common recipe book stays with the
/// character.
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
        .map_or_default(|b| b.dwarven.clone());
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
    let mut incoming_dwarven: Vec<i32> = incoming_dwarven
        .into_iter()
        .filter(|&id| {
            world
                .data
                .recipes
                .get(id)
                .is_some_and(data::recipe_data::RecipeHolder::is_dwarven)
        })
        .collect();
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

const IDENTITY_CRISIS: i32 = 1570;

pub(crate) fn class_change_skill(world: &mut World, player_oid: i32, index: i32) {
    use network::server_packets::{self, SmParam, sm_ids};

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
    set_active_class(world, player_oid, index);
    let to = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.class_id);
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
        let packets = [
            super::player_info::storage_max_count(world, &v),
            acquire_skill_list_packet(world, player_oid, v.p),
            network::enter_world::ex_subjob_info(v.p, network::enter_world::SUBJOB_CLASS_CHANGED),
        ];
        for packet in packets {
            crate::game_loop::helpers::send_to_player(world, player_oid, packet);
        }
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

/// Returns `false`, back on the base class, when the replacement could not be
/// added; the old subclass is gone either way.
pub(crate) fn modify_subclass(
    world: &mut World,
    player_oid: i32,
    class_index: i32,
    new_class_id: i32,
    dual: bool,
) -> bool {
    let subs = world.comp_opt::<Player>(player_oid).map(|p| &p.subclasses);
    let Some(old) = subs.and_then(|s| s.iter().find(|s| s.class_index == class_index)) else {
        return false;
    };
    let (old_class_id, old_dual) = (old.class_id, old.dual);
    super::skill_transfer::on_profession_cancel(world, player_oid, old_class_id);
    if old_dual {
        drop_dual_class_progress(world, player_oid);
    }
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.class_index == class_index)
        && !set_active_class(world, player_oid, 0)
    {
        return false;
    }
    crate::game_loop::skills::effects::expire_active_buffs(world, player_oid);

    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.subclasses.retain(|s| s.class_index != class_index);
        p.skills_by_index.remove(&class_index);
        p.hennas_by_index.remove(&class_index);
        p.shortcuts_by_index.remove(&class_index);
    }
    // The recipe rows are wiped too, or the replacement class would inherit
    // them.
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

    if let Ok(()) = add_subclass_at(world, player_oid, new_class_id, class_index, dual) {
        set_active_class(world, player_oid, class_index)
    } else {
        set_active_class(world, player_oid, 0);
        false
    }
}

pub(crate) const ABILITY_POINTS_DUAL_CLASS: &str = "ABILITY_POINTS_DUAL_CLASS";
pub(crate) const REVELATION_SKILL_1_DUAL_CLASS: &str = "DualclassRevelationSkill1";
pub(crate) const REVELATION_SKILL_2_DUAL_CLASS: &str = "DualclassRevelationSkill2";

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
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid) {
        for id in &revelations {
            book.0.remove(id);
        }
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
}

const CLASS_CHANGE_EFFECT_SKILL: i32 = 5103;

use network::server_packets::sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_YOUR_THIRD_CLASS_TRANSFER_QUEST as SM_THIRD_CLASS_TRANSFER_COMPLETE;

/// On a subclass only that slot's class id changes; the base class follows only
/// on the base slot. `false` for an unknown class id.
pub(crate) fn set_class_id(world: &mut World, player_oid: i32, class_id: i32) -> bool {
    if world.data.player_templates.get(class_id).is_none() {
        return false;
    }
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let (index, level, clan_id) = (p.class_index, p.level, p.clan_id);

    // Must run before the class changes, so that the graduate is still an
    // academy member when the clan is paid. `THIRD_CLASS_GROUP` holds the
    // 2nd-transfer classes.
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
            p.base_class_id = class_id;
            p.race = data::model::class_names::race_of_base_class(class_id, p.race);
        } else if let Some(slot) = p.subclasses.iter_mut().find(|s| s.class_index == index) {
            slot.class_id = class_id;
        }
    }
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

    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::combat::target::set_target(world, cid, player_oid, Some(player_oid));
    }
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

    // Dyes the new class may not wear come off before the recompute below folds
    // the rest into `BaseStats`.
    super::henna::drop_hennas_the_class_cannot_wear(world, player_oid);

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

    // Skills the new class cannot learn are kept; the only pruning is
    // `check_player_skills` lowering levels the character no longer reaches.
    crate::game_loop::death::set_level(world, player_oid, level);
    crate::game_loop::party::notify_party_all_to_self(world, player_oid);
    super::player_info::broadcast_user_info(world, player_oid);

    clan_skills::reapply_clan_advent_on_profession_change(world, player_oid);
    crate::game_loop::social::mentoring::on_profession_change(world, player_oid);
    super::skill_transfer::on_profession_change(world, player_oid);
    crate::game_loop::social::friends::notify_friends(
        world,
        player_oid,
        network::server_packets::friend_status_mode::CLASS,
        class_id,
    );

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

pub(crate) const KNOWN_DUAL_SKILLS_VAR: &str = "KNOWN_DUAL_SKILLS";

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

pub(super) fn put_in_book(
    world: &mut World,
    player_oid: i32,
    skills: impl IntoIterator<Item = (i32, i32)>,
) -> bool {
    let mut changed = false;
    for (id, level) in skills {
        if world.data.skill_data.get(id, level).is_none() {
            continue;
        }
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player_oid)
            && book.0.insert(id, level) != Some(level)
        {
            changed = true;
        }
    }
    changed
}

pub(crate) fn restore_dual_skills(world: &mut World, player_oid: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    if !p.is_dual_class_active() && p.is_subclass_active() {
        return false;
    }
    let known = world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&player_oid)
        .map_or_default(|v| v.get_int_map(KNOWN_DUAL_SKILLS_VAR));
    let changed = put_in_book(world, player_oid, known);
    if changed {
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
    }
    changed
}

fn acquire_skill_list_packet(world: &World, player_oid: i32, player: &Player) -> Vec<u8> {
    network::enter_world::acquire_skill_list(
        player,
        world
            .comp_opt::<SkillBook>(player_oid)
            .unwrap_or(&SkillBook::default()),
        world.comp_opt::<data::model::components::skills::ReplacedSkills>(player_oid),
        &world.data,
        world.cfg.character.maximum_player_level,
    )
}

pub(crate) fn send_acquire_skill_list(world: &World, player_oid: i32) {
    let Some(v) = crate::game_loop::character::player_info::player_view(world, player_oid) else {
        return;
    };
    let packet = acquire_skill_list_packet(world, player_oid, v.p);
    crate::game_loop::helpers::send_to_player(world, player_oid, packet);
}

pub(crate) fn send_subjob_info(world: &World, player_oid: i32, info_type: u8) {
    if let Some(p) = world.objects.get_component::<Player>(&player_oid) {
        let packet = network::enter_world::ex_subjob_info(p, info_type);
        crate::game_loop::helpers::send_to_player(world, player_oid, packet);
    }
}

pub(crate) fn carry_progress(world: &mut World, player_oid: i32, level: i32, exp: i64) {
    crate::game_loop::death::set_level(world, player_oid, level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = exp;
    }
    super::player_info::broadcast_user_info(world, player_oid);
}

pub(crate) fn clamp_restored(world: &World, subclasses: &mut [SubClass]) {
    let cfg = &world.cfg.character;
    let table_max = i32::from(world.data.experience.max_level);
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
