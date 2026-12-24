//! An equipped item's own skills — Java `Inventory.ItemSkillsListener`, plus
//! `Item.giveSkillsToOwner` for the enter-world pass.
//!
//! An item's `<skills>` lines carry a type ([`ItemSkillType`]):
//! - `NORMAL` skills are granted while the item is worn;
//! - `ON_ENCHANT` skills likewise, once the item reaches the line's enchant;
//! - `ON_EQUIP` / `ON_UNEQUIP` skills are fired on the wearer as the item goes
//!   on or comes off (on this dist: the agathion summons and seals, and
//!   Dismount);
//! - `ON_CRITICAL_SKILL` / `ON_MAGIC_SKILL` are the worn weapon's procs
//!   ([`apply_conditional_skills`]), on a critical auto-attack hit and on a
//!   finished skill's every live target.
//!
//! Java grants with `addSkill(skill, false)` (`store = false`), so the skills
//! go into the transient [`OptionSkills`] beside the augment, soul crystal and
//! agathion grants. Their stats come from the passive pump, which reads that
//! component.
//!
//! Java runs the listener inside `setPaperdollItem`. The port's `Inventory`
//! cannot reach the world, so it notes each move
//! ([`Inventory::take_paperdoll_events`]) and [`run_paperdoll_events`] replays
//! them, in order, with the paperdoll as it stood at each move. A path that
//! only refreshes a worn item (an enchant, an augment) moves nothing, so the
//! listener does not run for it, as in Java.
//!
//! Kept from Java:
//! - Over-grade gear's listener grants nothing and fires no `ON_EQUIP`
//!   skill; unequip has no grade check. Its passives still go on: the equip's
//!   `setItemLocation(PAPERDOLL)` runs `giveSkillsToOwner` first, with no
//!   grade check, and sends no skill list.
//! - The skills an unequip takes away go by id, so when another worn item
//!   grants the same skill, it goes too. The armor branch that hands back the
//!   other items' `NORMAL` skills skips any skill still known at that moment,
//!   which includes the ones about to be removed.
//! - A charm in agathion slots 2–5 fires neither `ON_EQUIP` nor `ON_UNEQUIP`.
//!
//! Not reproduced:
//! - Java's skill map is one map, so removing an item skill whose id the
//!   player has also learned removes the learned one until relog. Here the
//!   learned skill lives in the persisted `SkillBook`, which item removal does
//!   not touch.
//! - The unequip listener's stop of `removedOnUnequipWeapon` skills: none on
//!   this dist sets it. (Its stop of toggles whose conditions fail is ported.)
//! - Rune items (`ENCHT_ATTR_RUNE`, 158 with skills) hold their passives from
//!   the bag (`hasPassiveSkills`): Java's `setItemLocation` / `setOwnerId`
//!   run `giveSkillsToOwner` / `removeSkillsFromOwner` on every move. Here
//!   [`sync_rune_skills`] re-derives them from the bag, after any change the
//!   `Inventory` notes, once per tick — the item audit's pattern, as the
//!   bag's ~70 mutation sites share no world-aware hook. The result is
//!   Java's: a rune leaving takes its passives, then `applyItemSkills` gives
//!   back what the other runes and the worn items still grant.

use std::collections::BTreeMap;

use crate::data::item_data::template::{ItemSkill, ItemSkillType, ItemTemplate};
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::skills::cast::{add_time_stamp, disable_skill, has_skill_reuse};
use crate::model::components::skills::OptionSkills;
use crate::model::inventory::{
    Inventory, ItemInstance, PAPERDOLL_TOTAL_SLOTS, PaperdollEvent, PaperdollSlot,
};
use crate::model::skill::Skill;
use crate::model::skill::target::OperateType;
use crate::world::World;

/// The paperdoll as one move of a batch saw it.
type Doll = [Option<ItemInstance>; PAPERDOLL_TOTAL_SLOTS];

/// What one listener call decided, applied at its end as Java does.
#[derive(Default)]
struct Outcome {
    added: BTreeMap<i32, Skill>,
    removed: Vec<i32>,
    update: bool,
    update_timestamp: bool,
}

fn is_passive(skill: &Skill) -> bool {
    skill.operate_type == OperateType::Passive
}

/// `SkillOperateType.isActive()`: the A and CA types.
pub(crate) fn is_active(skill: &Skill) -> bool {
    matches!(
        skill.operate_type,
        OperateType::Active | OperateType::Channeling
    )
}

/// `Skill.isTransformation()`.
fn is_transformation(skill: &Skill) -> bool {
    skill.abnormal_type == "TRANSFORM" || skill.abnormal_type == "CHANGEBODY"
}

/// `player.getSkillLevel(id)`, 0 when unknown.
fn known_level(world: &World, player_oid: i32, skill_id: i32) -> i32 {
    crate::game_loop::skills::cast::known_skill_level(world, player_oid, skill_id).unwrap_or(0)
}

/// `skill.checkConditions(SkillConditionScope.PASSIVE, player, player)`.
fn passive_conditions_pass(world: &World, player_oid: i32, skill: &Skill) -> bool {
    crate::game_loop::skills::conditions::passive_stat_gate(world, player_oid, player_oid, skill)
}

/// The `existingSkill.getLevel() < skill.getLevel()` merge into `addedSkills`.
fn put_max(added: &mut BTreeMap<i32, Skill>, skill: Skill) {
    match added.get(&skill.id) {
        Some(existing) if existing.level >= skill.level => {}
        _ => {
            added.insert(skill.id, skill);
        }
    }
}

/// `ItemSkillHolder.getSkill()`: `SkillData.getSkill(id, level, subLevel)`.
fn holder_skill<'a>(world: &'a World, holder: &ItemSkill) -> Option<&'a Skill> {
    world
        .data
        .skill_data
        .get_enchanted(holder.skill_id, holder.level, holder.sub_level)
}

fn typed(template: &ItemTemplate, kind: ItemSkillType) -> impl Iterator<Item = &ItemSkill> {
    template.typed_skills.iter().filter(move |s| s.kind == kind)
}

/// `(slot < PAPERDOLL_AGATHION2) || (slot > PAPERDOLL_AGATHION5)`.
fn fires_equip_skills(slot: usize) -> bool {
    !(PaperdollSlot::Agathion2 as usize..=PaperdollSlot::Agathion5 as usize).contains(&slot)
}

/// Each distinct item on the doll, in slot order — Java's walk of the
/// equipped items, where a two-slot item counts once.
fn worn(doll: &Doll) -> Vec<ItemInstance> {
    let mut out: Vec<ItemInstance> = Vec::new();
    for it in doll.iter().flatten() {
        if !out.iter().any(|o| o.object_id == it.object_id) {
            out.push(*it);
        }
    }
    out
}

fn doll_of(inv: &Inventory) -> Doll {
    std::array::from_fn(|slot| {
        PaperdollSlot::from_index(slot).and_then(|s| inv.paperdoll_item(s).copied())
    })
}

/// "Active, non offensive, skills start with reuse on equip."
fn stamp_equip_active_reuse(
    world: &mut World,
    player_oid: i32,
    skill: &Skill,
    entered: bool,
) -> bool {
    let fallback = world.cfg.character.item_equip_active_skill_reuse_ms;
    if !skill.is_bad() && !is_transformation(skill) && fallback > 0 && entered {
        let delay = if skill.reuse_delay > 0 {
            skill.reuse_delay
        } else {
            fallback
        };
        add_time_stamp(world, player_oid, skill, delay);
        return true;
    }
    false
}

/// One `ON_ENCHANT` line on a worn item, as both the item's own block and the
/// all-equipped block of `notifyEquiped` read it.
fn equip_enchant_skill(
    world: &mut World,
    player_oid: i32,
    holder: &ItemSkill,
    enchant: i32,
    entered: bool,
    out: &mut Outcome,
) {
    if known_level(world, player_oid, holder.skill_id) >= holder.level || enchant < holder.value {
        return;
    }
    let Some(skill) = holder_skill(world, holder).cloned() else {
        return;
    };
    if is_passive(&skill) && !passive_conditions_pass(world, player_oid, &skill) {
        return;
    }
    if is_active(&skill) && stamp_equip_active_reuse(world, player_oid, &skill, entered) {
        out.update_timestamp = true;
    }
    put_max(&mut out.added, skill);
}

/// `ItemSkillsListener.notifyEquiped(slot, item)`. `expertise` is the
/// wearer's expertise level as the gate reads it.
fn notify_equiped(
    world: &mut World,
    player_oid: i32,
    slot: usize,
    item: &ItemInstance,
    doll: &Doll,
    expertise: i32,
    entered: bool,
) {
    let Some(template) = world.data.item_data.get(item.item_id).cloned() else {
        return;
    };
    if template.crystal_type.level() > expertise {
        return;
    }
    let mut out = Outcome::default();
    for holder in typed(&template, ItemSkillType::OnEnchant) {
        equip_enchant_skill(
            world,
            player_oid,
            holder,
            item.enchant_level,
            entered,
            &mut out,
        );
    }
    for &(skill_id, level) in &template.item_skills {
        if known_level(world, player_oid, skill_id) >= level {
            continue;
        }
        let sub = template.normal_sub_level(skill_id, level);
        let Some(skill) = world
            .data
            .skill_data
            .get_enchanted(skill_id, level, sub)
            .cloned()
        else {
            continue;
        };
        if is_passive(&skill) && !passive_conditions_pass(world, player_oid, &skill) {
            continue;
        }
        if is_active(&skill) {
            if !has_skill_reuse(world, player_oid, &skill) && template.equip_reuse_delay_ms > 0 {
                add_time_stamp(world, player_oid, &skill, template.equip_reuse_delay_ms);
                disable_skill(world, player_oid, &skill, template.equip_reuse_delay_ms);
            }
            stamp_equip_active_reuse(world, player_oid, &skill, entered);
            out.update_timestamp = true;
        }
        put_max(&mut out.added, skill);
    }
    for equipped in worn(doll) {
        let Some(other) = world.data.item_data.get(equipped.item_id).cloned() else {
            continue;
        };
        for holder in typed(&other, ItemSkillType::OnEnchant) {
            equip_enchant_skill(
                world,
                player_oid,
                holder,
                equipped.enchant_level,
                entered,
                &mut out,
            );
        }
    }
    if fires_equip_skills(slot) {
        activate(world, player_oid, &template, ItemSkillType::OnEquip);
    }
    if !out.added.is_empty() {
        if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            for skill in out.added.values() {
                o.grant(skill.id, skill.level, skill.sub_level);
            }
        }
        refresh_skill_list(world, player_oid);
    }
    if out.update_timestamp {
        send_cool_time(world, player_oid);
    }
}

/// `ItemSkillsListener.notifyUnequiped(slot, item)`.
fn notify_unequiped(
    world: &mut World,
    player_oid: i32,
    slot: usize,
    item: &ItemInstance,
    doll: &Doll,
) {
    let Some(template) = world.data.item_data.get(item.item_id).cloned() else {
        return;
    };
    let mut out = Outcome::default();
    let others = worn(doll);
    if !template.item_skills.is_empty() || !template.typed_skills.is_empty() {
        // "Retain item skill if an item with the same id is still equipped."
        if !others.iter().any(|o| o.item_id == item.item_id) {
            for holder in typed(&template, ItemSkillType::OnEnchant) {
                if item.enchant_level >= holder.value && holder_skill(world, holder).is_some() {
                    out.removed.push(holder.skill_id);
                    out.update = true;
                }
            }
            for &(skill_id, level) in &template.item_skills {
                let sub = template.normal_sub_level(skill_id, level);
                if world
                    .data
                    .skill_data
                    .get_enchanted(skill_id, level, sub)
                    .is_some()
                {
                    out.removed.push(skill_id);
                    out.update = true;
                }
            }
        }
        if template.kind == crate::data::item_data::kinds::ItemKind::Armor {
            for other in others.iter().filter(|o| o.object_id != item.object_id) {
                let Some(other_template) = world.data.item_data.get(other.item_id) else {
                    continue;
                };
                let other_template = other_template.clone();
                for &(skill_id, level) in &other_template.item_skills {
                    if known_level(world, player_oid, skill_id) != 0 {
                        continue;
                    }
                    let sub = other_template.normal_sub_level(skill_id, level);
                    let Some(skill) = world
                        .data
                        .skill_data
                        .get_enchanted(skill_id, level, sub)
                        .cloned()
                    else {
                        continue;
                    };
                    if is_active(&skill) && !has_skill_reuse(world, player_oid, &skill) {
                        // The unequipped item's delay, as Java reads it.
                        if template.equip_reuse_delay_ms > 0 {
                            add_time_stamp(
                                world,
                                player_oid,
                                &skill,
                                template.equip_reuse_delay_ms,
                            );
                            disable_skill(world, player_oid, &skill, template.equip_reuse_delay_ms);
                        }
                        out.update_timestamp = true;
                    }
                    put_max(&mut out.added, skill);
                    out.update = true;
                }
            }
        }
    }
    for equipped in &others {
        let Some(other) = world.data.item_data.get(equipped.item_id).cloned() else {
            continue;
        };
        for holder in typed(&other, ItemSkillType::OnEnchant) {
            if equipped.enchant_level < holder.value {
                continue;
            }
            let Some(skill) = world.data.skill_data.get_enchanted(
                holder.skill_id,
                holder.level,
                holder.sub_level,
            ) else {
                continue;
            };
            if is_passive(skill) && !passive_conditions_pass(world, player_oid, skill) {
                out.removed.push(holder.skill_id);
                out.update = true;
            }
        }
    }
    // "Must check for toggle … item conditions": a running toggle whose
    // GENERAL conditions no longer hold stops. (`isRemovedOnUnequipWeapon`
    // is set by no skill on this dist.)
    if stop_failed_toggles(world, player_oid) {
        out.update = true;
    }
    if fires_equip_skills(slot) {
        activate(world, player_oid, &template, ItemSkillType::OnUnequip);
    }
    if out.update {
        remove_skills(world, player_oid, &out.removed);
        if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            for skill in out.added.values() {
                o.grant(skill.id, skill.level, skill.sub_level);
            }
        }
        refresh_skill_list(world, player_oid);
    }
    if out.update_timestamp {
        send_cool_time(world, player_oid);
    }
}

/// `forEachSkill(type, holder -> holder.getSkill().activateSkill(player,
/// player, item))`: the effects land on the wearer at once, with no cast.
fn activate(world: &mut World, player_oid: i32, template: &ItemTemplate, kind: ItemSkillType) {
    let skills: Vec<Skill> = typed(template, kind)
        .filter_map(|h| holder_skill(world, h).cloned())
        .collect();
    for skill in skills {
        crate::game_loop::skills::effects::apply_skill_effects(
            world, player_oid, player_oid, &skill,
        );
    }
}

/// `Weapon.applyConditionalSkills(caster, target, trigger, type)`: each
/// proc of the worn weapon rolls its chance and, if its conditions hold,
/// lands on `target` at once (`activateSkill`). `trigger` is the finished
/// skill for `ON_MAGIC_SKILL`, which must match the proc's good / bad side
/// and magic flag, must not be a toggle, and a bad proc is stopped by a
/// perfect shield block; the player hears "$s1 has been activated" and the
/// NPCs within 1000 see the proc.
pub(crate) fn apply_conditional_skills(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    trigger: Option<&Skill>,
    kind: ItemSkillType,
) {
    use crate::game_loop::skills::conditions;
    let procs: Vec<ItemSkill> = {
        let Some(inv) = world.objects.get_component::<Inventory>(&caster_oid) else {
            return;
        };
        let weapon = inv.paperdoll_item_id(PaperdollSlot::RHand);
        let Some(template) = world.data.item_data.get(weapon) else {
            return;
        };
        typed(template, kind).copied().collect()
    };
    for holder in procs {
        let Some(skill) = holder_skill(world, &holder).cloned() else {
            continue;
        };
        if world.roll(100) >= holder.chance {
            continue;
        }
        if kind == ItemSkillType::OnMagicSkill {
            let Some(trigger) = trigger else {
                continue;
            };
            if trigger.is_bad() != skill.is_bad()
                || (trigger.magic_type == 1) != (skill.magic_type == 1)
                || trigger.operate_type == OperateType::Toggle
            {
                continue;
            }
            if skill.is_bad()
                && crate::game_loop::combat::roll_shield_use(world, caster_oid, target_oid)
                    == crate::model::formulas::physical::SHIELD_PERFECT
            {
                continue;
            }
        }
        // `skill.checkCondition(caster, target)`, whose refusal lines reach
        // the player.
        if let Err(refusal) = conditions::check_cast(world, caster_oid, &skill, target_oid) {
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, caster_oid)
            {
                conditions::send_refusal_lines(
                    world, client_id, caster_oid, &skill, target_oid, &refusal,
                );
            }
            continue;
        }
        crate::game_loop::skills::cast::activate_on_target(world, caster_oid, target_oid, &skill);
        crate::game_loop::skills::cast::apply_self_effects(world, caster_oid, &skill);
        if kind == ItemSkillType::OnMagicSkill {
            notify_npcs_of_proc(world, caster_oid, target_oid, &skill);
            crate::game_loop::helpers::send_sm_to_player(
                world,
                caster_oid,
                crate::network::server_packets::sm_ids::S1_HAS_BEEN_ACTIVATED,
                &[crate::network::server_packets::SmParam::SkillName {
                    id: skill.id,
                    level: skill.level,
                }],
            );
        }
    }
}

/// `OnNpcSkillSee` for every NPC within 1000 of the caster.
fn notify_npcs_of_proc(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use crate::model::components::space::Position;
    let Some(at) = world
        .objects
        .get_component::<Position>(&caster_oid)
        .copied()
    else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, caster_oid) else {
        return;
    };
    let witnesses: Vec<(i32, i32)> = world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|oid| {
            world
                .objects
                .get_component::<Position>(oid)
                .is_some_and(|p| at.distance_2d(p) <= 1000.0)
        })
        .filter_map(|oid| crate::game_loop::npc::npc_id_of(world, oid).map(|id| (oid, id)))
        .collect();
    for (oid, npc_id) in witnesses {
        crate::game_loop::quests::notify_skill_see(
            world,
            caster_oid,
            oid,
            npc_id,
            skill.id,
            skill.level,
            &[target_oid],
        );
    }
}

/// `player.getAllSkills()` filtered to the toggles running, whose GENERAL
/// conditions now fail: each stops (`stopSkillEffects(REMOVED, id)`).
/// Whether any did.
fn stop_failed_toggles(world: &mut World, player_oid: i32) -> bool {
    let mut known: Vec<(i32, i32, i32)> = Vec::new();
    if let Some(book) = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&player_oid)
    {
        known.extend(book.0.iter().map(|(&id, &lvl)| (id, lvl, 0)));
    }
    if let Some(o) = world.objects.get_component::<OptionSkills>(&player_oid) {
        known.extend(o.0.iter().map(|(&id, &lvl)| (id, lvl, o.sub_level(id))));
    }
    let failed: Vec<i32> = known
        .into_iter()
        .filter_map(|(id, lvl, sub)| world.data.skill_data.get_enchanted(id, lvl, sub))
        .filter(|s| {
            s.operate_type == OperateType::Toggle
                && crate::game_loop::skills::cast::buff_level(world, player_oid, s.id).is_some()
                && !crate::game_loop::skills::conditions::general_conditions_pass(
                    world, player_oid, s, player_oid,
                )
        })
        .map(|s| s.id)
        .collect();
    for &id in &failed {
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, id);
    }
    !failed.is_empty()
}

/// `player.removeSkill(skill, false, …)` for each id. The pump buff goes too:
/// the passive pump only manages buffs whose skill is still known.
fn remove_skills(world: &mut World, player_oid: i32, skill_ids: &[i32]) {
    if skill_ids.is_empty() {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for id in skill_ids {
            o.0.remove(id);
            o.1.remove(id);
        }
    }
    crate::game_loop::stats::context::with_stat_ctx(world, player_oid, |ctx| {
        for &id in skill_ids {
            ctx.remove(id);
        }
    });
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

/// `player.sendPacket(new SkillCoolTime(player))`.
pub(crate) fn send_cool_time(world: &World, player_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        return;
    };
    let Some(reuses) = world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&player_oid)
    else {
        return;
    };
    let packet =
        crate::network::server_packets::skill_cool_time(reuses, world.tick, &world.data.skill_data);
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}

fn entered_world(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.entered_world)
}

/// Run the listener for every paperdoll move the owner's inventory has noted,
/// in order, each against the paperdoll as it stood at that move.
pub(crate) fn run_paperdoll_events(world: &mut World, player_oid: i32) {
    let Some((events, mut doll)) = world
        .objects
        .get_component_mut::<Inventory>(&player_oid)
        .map(|inv| (inv.take_paperdoll_events(), doll_of(inv)))
    else {
        return;
    };
    if events.is_empty() {
        return;
    }
    // Wind the doll back to before the first move.
    for e in events.iter().rev() {
        doll[e.slot] = if e.equipped { None } else { Some(e.item) };
    }
    let expertise = crate::game_loop::skills::expertise::expertise_level(world, player_oid);
    let entered = entered_world(world, player_oid);
    for PaperdollEvent {
        slot,
        item,
        equipped,
    } in events
    {
        if equipped {
            doll[slot] = Some(item);
            // `setItemLocation(PAPERDOLL)` runs `giveSkillsToOwner` before the
            // listeners: the passives go on whatever the grade.
            let granted = give_skills_to_owner(world, player_oid, &item);
            if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
                for (id, level, sub) in granted {
                    o.grant(id, level, sub);
                }
            }
            notify_equiped(world, player_oid, slot, &item, &doll, expertise, entered);
        } else {
            doll[slot] = None;
            notify_unequiped(world, player_oid, slot, &item, &doll);
        }
    }
}

/// `Inventory.reloadEquippedItems`'s `ItemSkillsListener` half: for every
/// worn item, `notifyUnequiped` then `notifyEquiped`, with the item still on
/// the paperdoll (so its own skills are retained by the "same id still
/// equipped" rule, and an expertise that now allows an item adds them).
/// Returns the worn object ids, in paperdoll order, for the caller's other
/// listeners.
pub(crate) fn reload_equipped(world: &mut World, player_oid: i32) -> Vec<i32> {
    let Some(doll) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(doll_of)
    else {
        return Vec::new();
    };
    let expertise = crate::game_loop::skills::expertise::expertise_level(world, player_oid);
    let entered = entered_world(world, player_oid);
    let mut seen = Vec::new();
    for (slot, item) in doll.iter().enumerate() {
        let Some(item) = item else {
            continue;
        };
        if seen.contains(&item.object_id) {
            continue;
        }
        seen.push(item.object_id);
        notify_unequiped(world, player_oid, slot, item, &doll);
        notify_equiped(world, player_oid, slot, item, &doll, expertise, entered);
    }
    seen
}

/// The enter-world halves:
/// - Java's inventory restore equips each worn item before the character's
///   skills load, so the listener runs with expertise still `NONE`: only
///   no-grade gear grants its skills and fires its `ON_EQUIP` skills, and
///   with `hasEnteredWorld()` false no equip reuse is stamped but the item's
///   own `equip_reuse_delay`.
/// - `applyItemSkills` then calls `giveSkillsToOwner` on every worn item: its
///   passive `NORMAL` skills, and its passive `ON_ENCHANT` skills at the
///   item's enchant, whatever the grade; and on every rune in the bag.
///
/// `giveSkillsToOwner` replaces a passive the player is affected by only when
/// the item's level is higher; one the player is not affected by is added
/// whatever level is known. The port treats "affected" as "known".
pub(crate) fn apply_at_enter_world(world: &mut World, player_oid: i32) {
    let Some(mut doll_now) = world
        .objects
        .get_component_mut::<Inventory>(&player_oid)
        .map(|inv| {
            // The load filled the paperdoll; whatever it noted is not a move.
            inv.take_paperdoll_events();
            doll_of(inv)
        })
    else {
        return;
    };
    let mut doll: Doll = [None; PAPERDOLL_TOTAL_SLOTS];
    for slot in 0..PAPERDOLL_TOTAL_SLOTS {
        let Some(item) = doll_now[slot].take() else {
            continue;
        };
        if doll.iter().flatten().any(|o| o.object_id == item.object_id) {
            continue;
        }
        doll[slot] = Some(item);
        notify_equiped(world, player_oid, slot, &item, &doll, 0, false);
    }

    let mut granted: Vec<(i32, i32, i32)> = Vec::new();
    for item in worn(&doll) {
        granted.extend(give_skills_to_owner(world, player_oid, &item));
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (id, level, sub) in granted {
            o.grant(id, level, sub);
        }
    }
    // …and every rune in the bag.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
        inv.take_bag_changed();
    }
    sync_rune_skills(world, player_oid);
}

/// The passives the runes in the bag grant now: each `ENCHT_ATTR_RUNE`'s
/// passive `NORMAL` skills, the highest level per id.
fn rune_grants(world: &World, inv: &Inventory) -> std::collections::HashMap<i32, i32> {
    let mut out = std::collections::HashMap::new();
    for item in inv.items() {
        if inv.paperdoll_slot_of(item.object_id).is_some() {
            continue;
        }
        let Some(template) = world.data.item_data.get(item.item_id) else {
            continue;
        };
        if template.etc_item_type != crate::data::item_data::kinds::EtcItemType::EnchtAttrRune {
            continue;
        }
        for &(skill_id, level) in &template.item_skills {
            if world
                .data
                .skill_data
                .get(skill_id, level)
                .is_some_and(is_passive)
            {
                let at = out.entry(skill_id).or_insert(level);
                *at = (*at).max(level);
            }
        }
    }
    out
}

/// Bring the rune passives in line with the bag: the ones no rune grants any
/// more are taken (and the worn items' passives given back, as
/// `applyItemSkills` does), the new or higher ones go on. No skill list is
/// sent: Java's `addSkill(skill, false)` sends none either.
pub(crate) fn sync_rune_skills(world: &mut World, player_oid: i32) {
    use crate::model::components::skills::RuneSkills;
    let Some(want) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| rune_grants(world, inv))
    else {
        return;
    };
    let had = world
        .objects
        .get_component::<RuneSkills>(&player_oid)
        .map(|r| r.0.clone())
        .unwrap_or_default();
    if want == had {
        return;
    }
    let gone: Vec<i32> = had
        .iter()
        .filter(|(id, lvl)| want.get(id) != Some(lvl))
        .map(|(&id, _)| id)
        .collect();
    remove_skills(world, player_oid, &gone);
    // `applyItemSkills`: the worn items' passives come back.
    if !gone.is_empty() {
        let worn_items: Vec<ItemInstance> = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .map(|inv| worn(&doll_of(inv)))
            .unwrap_or_default();
        let mut back = Vec::new();
        for item in &worn_items {
            back.extend(give_skills_to_owner(world, player_oid, item));
        }
        if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            for (id, level, sub) in back {
                o.grant(id, level, sub);
            }
        }
    }
    let grants: Vec<(i32, i32)> = want
        .iter()
        .filter(|&(&id, &lvl)| {
            known_level(world, player_oid, id) < lvl || had.get(&id) != Some(&lvl)
        })
        .map(|(&id, &lvl)| (id, lvl))
        .collect();
    if !world.objects.has_component::<OptionSkills>(&player_oid) {
        world
            .objects
            .add_components(&player_oid, OptionSkills::default());
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (id, lvl) in grants {
            let at = o.0.entry(id).or_insert(lvl);
            *at = (*at).max(lvl);
        }
    }
    world.objects.add_components(&player_oid, RuneSkills(want));
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
}

/// The per-tick sweep: every in-game player whose bag changed.
pub(crate) fn sync_rune_skills_sweep(world: &mut World) {
    let changed: Vec<i32> = world
        .clients
        .values()
        .filter_map(|cs| match cs {
            crate::session::ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        })
        .filter(|oid| {
            world
                .objects
                .get_component::<Inventory>(oid)
                .is_some_and(Inventory::bag_changed)
        })
        .collect();
    for oid in changed {
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
            inv.take_bag_changed();
        }
        sync_rune_skills(world, oid);
    }
}

/// `Item.giveSkillsToOwner` for a worn item: its passive `NORMAL` skills the
/// player does not know at that level, and its passive `ON_ENCHANT` skills at
/// the item's enchant, whatever the grade. The grants, `(id, level,
/// subLevel)`, for `OptionSkills`.
fn give_skills_to_owner(
    world: &World,
    player_oid: i32,
    item: &ItemInstance,
) -> Vec<(i32, i32, i32)> {
    let mut granted = Vec::new();
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return granted;
    };
    for &(skill_id, level) in &template.item_skills {
        let sub = template.normal_sub_level(skill_id, level);
        let Some(skill) = world.data.skill_data.get_enchanted(skill_id, level, sub) else {
            continue;
        };
        if is_passive(skill) && known_level(world, player_oid, skill_id) < level {
            granted.push((skill_id, level, sub));
        }
    }
    for holder in typed(template, ItemSkillType::OnEnchant) {
        let Some(skill) = holder_skill(world, holder) else {
            continue;
        };
        if is_passive(skill) && item.enchant_level >= holder.value {
            granted.push((holder.skill_id, holder.level, holder.sub_level));
        }
    }
    granted
}

/// `RequestEnchantItem`'s success branch for a worn armor piece: each
/// `ON_ENCHANT` skill whose enchant it now reaches, added with no other check
/// ("Add skills bestowed from +4 armor"). A weapon gains its `ON_ENCHANT`
/// skills only on its next equip.
pub(crate) fn on_armor_enchanted(world: &mut World, player_oid: i32, item_oid: i32) {
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(item_oid))
        .copied()
    else {
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    if template.kind != crate::data::item_data::kinds::ItemKind::Armor {
        return;
    }
    let granted: Vec<(i32, i32, i32)> = typed(template, ItemSkillType::OnEnchant)
        .filter(|h| item.enchant_level >= h.value)
        .filter(|h| holder_skill(world, h).is_some())
        .map(|h| (h.skill_id, h.level, h.sub_level))
        .collect();
    if granted.is_empty() {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (id, level, sub) in granted {
            o.grant(id, level, sub);
        }
    }
    refresh_skill_list(world, player_oid);
}
