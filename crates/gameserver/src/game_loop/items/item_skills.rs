//! An equipped item's own skills — Java `Inventory.ItemSkillsListener`, plus
//! `Item.giveSkillsToOwner` for the enter-world pass.
//!
//! An item's `<skills>` lines carry a type ([`ItemSkillType`]):
//! - `NORMAL` skills are granted while the item is worn;
//! - `ON_ENCHANT` skills likewise, once the item reaches the line's enchant;
//! - `ON_EQUIP` / `ON_UNEQUIP` skills are fired on the wearer as the item goes
//!   on or comes off (on this dist: the agathion summons and seals, and
//!   Dismount);
//! - `ON_CRITICAL_SKILL` / `ON_MAGIC_SKILL` are weapon procs, not handled here.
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
//! - Over-grade gear grants nothing and fires no `ON_EQUIP` skill; unequip
//!   has no grade check.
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
//! - The unequip listener's stop of toggles whose conditions fail, and of
//!   `removedOnUnequipWeapon` skills (none on this dist), is not ported.
//! - Rune items (`ENCHT_ATTR_RUNE`, 158 with skills) grant their passives from
//!   the bag in Java (`hasPassiveSkills`); not ported.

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
fn is_active(skill: &Skill) -> bool {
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
    let no_items = Inventory::default();
    let inv = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .unwrap_or(&no_items);
    crate::game_loop::skills::conditions::passive_stat_gate(skill, inv, &world.data.item_data)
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
    let Some(skill) = world
        .data
        .skill_data
        .get(holder.skill_id, holder.level)
        .cloned()
    else {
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
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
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
                o.0.insert(skill.id, skill.level);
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
                if item.enchant_level >= holder.value
                    && world
                        .data
                        .skill_data
                        .get(holder.skill_id, holder.level)
                        .is_some()
                {
                    out.removed.push(holder.skill_id);
                    out.update = true;
                }
            }
            for &(skill_id, level) in &template.item_skills {
                if world.data.skill_data.get(skill_id, level).is_some() {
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
                for &(skill_id, level) in &other_template.item_skills.clone() {
                    if known_level(world, player_oid, skill_id) != 0 {
                        continue;
                    }
                    let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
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
            let Some(skill) = world.data.skill_data.get(holder.skill_id, holder.level) else {
                continue;
            };
            if is_passive(skill) && !passive_conditions_pass(world, player_oid, skill) {
                out.removed.push(holder.skill_id);
                out.update = true;
            }
        }
    }
    if fires_equip_skills(slot) {
        activate(world, player_oid, &template, ItemSkillType::OnUnequip);
    }
    if out.update {
        remove_skills(world, player_oid, &out.removed);
        if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            for skill in out.added.values() {
                o.0.insert(skill.id, skill.level);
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
        .filter_map(|h| world.data.skill_data.get(h.skill_id, h.level).cloned())
        .collect();
    for skill in skills {
        crate::game_loop::skills::effects::apply_skill_effects(
            world, player_oid, player_oid, &skill,
        );
    }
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
fn send_cool_time(world: &World, player_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        return;
    };
    let Some(reuses) = world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&player_oid)
    else {
        return;
    };
    let packet = crate::network::server_packets::skill_cool_time(reuses, world.tick);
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
            notify_equiped(world, player_oid, slot, &item, &doll, expertise, entered);
        } else {
            doll[slot] = None;
            notify_unequiped(world, player_oid, slot, &item, &doll);
        }
    }
}

/// The two enter-world halves:
/// - Java's inventory restore equips each worn item before the character's
///   skills load, so the listener runs with expertise still `NONE`: only
///   no-grade gear grants its skills and fires its `ON_EQUIP` skills, and
///   with `hasEnteredWorld()` false no equip reuse is stamped but the item's
///   own `equip_reuse_delay`.
/// - `applyItemSkills` then calls `giveSkillsToOwner` on every worn item: its
///   passive `NORMAL` skills, and its passive `ON_ENCHANT` skills at the
///   item's enchant, whatever the grade.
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

    let mut granted: Vec<(i32, i32)> = Vec::new();
    for item in worn(&doll) {
        let Some(template) = world.data.item_data.get(item.item_id) else {
            continue;
        };
        for &(skill_id, level) in &template.item_skills {
            let Some(skill) = world.data.skill_data.get(skill_id, level) else {
                continue;
            };
            if is_passive(skill) && known_level(world, player_oid, skill_id) < level {
                granted.push((skill_id, level));
            }
        }
        for holder in typed(template, ItemSkillType::OnEnchant) {
            let Some(skill) = world.data.skill_data.get(holder.skill_id, holder.level) else {
                continue;
            };
            if is_passive(skill) && item.enchant_level >= holder.value {
                granted.push((holder.skill_id, holder.level));
            }
        }
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        o.0.extend(granted);
    }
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
    let granted: Vec<(i32, i32)> = typed(template, ItemSkillType::OnEnchant)
        .filter(|h| item.enchant_level >= h.value)
        .filter(|h| world.data.skill_data.get(h.skill_id, h.level).is_some())
        .map(|h| (h.skill_id, h.level))
        .collect();
    if granted.is_empty() {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        o.0.extend(granted);
    }
    refresh_skill_list(world, player_oid);
}
