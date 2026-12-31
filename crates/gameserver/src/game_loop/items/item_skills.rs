//! An equipped item's own skills. Grants go to the transient [`OptionSkills`],
//! never the persisted book. The listener replays the paperdoll moves the
//! `Inventory` noted; over-grade gear fires nothing in it, though its passives
//! still go on.

use data::model::Player;
use std::collections::BTreeMap;

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::character::inventory::item_and_template;
use crate::game_loop::skills::cast::{add_time_stamp, disable_skill, has_skill_reuse};
use crate::game_loop::world::World;
use data::item_data::template::{ItemSkill, ItemSkillType, ItemTemplate};
use data::model::components::skills::OptionSkills;
use data::model::inventory::{
    Inventory, ItemInstance, PAPERDOLL_TOTAL_SLOTS, PaperdollEvent, PaperdollSlot,
};
use data::model::skill::Skill;
use data::model::skill::target::OperateType;

type Doll = [Option<ItemInstance>; PAPERDOLL_TOTAL_SLOTS];

#[derive(Default)]
struct Outcome {
    added: BTreeMap<i32, Skill>,
    removed: Vec<i32>,
    update: bool,
    update_timestamp: bool,
}

fn grant_added(world: &mut World, player_oid: i32, out: &Outcome) {
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for skill in out.added.values() {
            o.grant(skill.id, skill.level, skill.sub_level);
        }
    }
    refresh_skill_list(world, player_oid);
}

pub(crate) fn forget_option_skills(world: &mut World, player_oid: i32, skill_ids: &[i32]) {
    world.comp_edit(player_oid, |granted: &mut OptionSkills| {
        granted.0.retain(|id, _| !skill_ids.contains(id));
    });
}

/// The passive pump only manages buffs of skills still known, so these must be
/// taken off by hand.
pub(crate) fn drop_skill_buffs(world: &mut World, player_oid: i32, skill_ids: &[i32]) {
    crate::game_loop::stats::context::with_stat_ctx(world, player_oid, |ctx| {
        for &id in skill_ids {
            ctx.remove(id);
        }
    });
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

fn is_passive(skill: &Skill) -> bool {
    skill.operate_type == OperateType::Passive
}

pub(crate) fn is_active(skill: &Skill) -> bool {
    matches!(
        skill.operate_type,
        OperateType::Active | OperateType::Channeling
    )
}

fn is_transformation(skill: &Skill) -> bool {
    skill.abnormal_type == "TRANSFORM" || skill.abnormal_type == "CHANGEBODY"
}

fn known_level(world: &World, player_oid: i32, skill_id: i32) -> i32 {
    crate::game_loop::skills::cast::known_skill_level(world, player_oid, skill_id).unwrap_or(0)
}

fn passive_conditions_pass(world: &World, player_oid: i32, skill: &Skill) -> bool {
    crate::game_loop::skills::conditions::passive_stat_gate(world, player_oid, player_oid, skill)
}

fn put_max(added: &mut BTreeMap<i32, Skill>, skill: Skill) {
    match added.get(&skill.id) {
        Some(existing) if existing.level >= skill.level => {}
        _ => {
            added.insert(skill.id, skill);
        }
    }
}

fn holder_skill<'a>(world: &'a World, holder: &ItemSkill) -> Option<&'a Skill> {
    crate::game_loop::skills::skill_variant(world, holder.skill_id, holder.level, holder.sub_level)
}

fn typed(template: &ItemTemplate, kind: ItemSkillType) -> impl Iterator<Item = &ItemSkill> {
    template.typed_skills.iter().filter(move |s| s.kind == kind)
}

fn fires_equip_skills(slot: usize) -> bool {
    !(PaperdollSlot::Agathion2 as usize..=PaperdollSlot::Agathion5 as usize).contains(&slot)
}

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
        let Some(skill) =
            crate::game_loop::skills::skill_variant(world, skill_id, level, sub).cloned()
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
        grant_added(world, player_oid, &out);
    }
    if out.update_timestamp {
        send_cool_time(world, player_oid);
    }
}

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
        if !others.iter().any(|o| o.item_id == item.item_id) {
            for holder in typed(&template, ItemSkillType::OnEnchant) {
                if item.enchant_level >= holder.value && holder_skill(world, holder).is_some() {
                    out.removed.push(holder.skill_id);
                    out.update = true;
                }
            }
            for &(skill_id, level) in &template.item_skills {
                let sub = template.normal_sub_level(skill_id, level);
                if crate::game_loop::skills::skill_variant(world, skill_id, level, sub).is_some() {
                    out.removed.push(skill_id);
                    out.update = true;
                }
            }
        }
        if template.kind == data::item_data::kinds::ItemKind::Armor {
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
                    let Some(skill) =
                        crate::game_loop::skills::skill_variant(world, skill_id, level, sub)
                            .cloned()
                    else {
                        continue;
                    };
                    if is_active(&skill) && !has_skill_reuse(world, player_oid, &skill) {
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
            let Some(skill) = crate::game_loop::skills::skill_variant(
                world,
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
    if stop_failed_toggles(world, player_oid) {
        out.update = true;
    }
    if fires_equip_skills(slot) {
        activate(world, player_oid, &template, ItemSkillType::OnUnequip);
    }
    if out.update {
        remove_skills(world, player_oid, &out.removed);
        grant_added(world, player_oid, &out);
    }
    if out.update_timestamp {
        send_cool_time(world, player_oid);
    }
}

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

/// `trigger` is the finished skill, for `ON_MAGIC_SKILL` procs.
pub(crate) fn apply_conditional_skills(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    trigger: Option<&Skill>,
    kind: ItemSkillType,
) {
    use crate::game_loop::skills::conditions;
    let procs: Vec<ItemSkill> = {
        let weapon = crate::game_loop::combat::attack::active_weapon_id(world, caster_oid);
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
                    == data::model::formulas::physical::SHIELD_PERFECT
            {
                continue;
            }
        }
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
                network::server_packets::sm_ids::S1_HAS_BEEN_ACTIVATED,
                &[skill.name_param()],
            );
        }
    }
}

fn notify_npcs_of_proc(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use data::model::components::space::Position;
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
        .filter(|oid| world.comp_is::<Position>(*oid, |p| at.distance_2d(p) <= 1000.0))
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
            false,
        );
    }
}

fn stop_failed_toggles(world: &mut World, player_oid: i32) -> bool {
    let mut known: Vec<(i32, i32, i32)> = Vec::new();
    if let Some(book) = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&player_oid)
    {
        known.extend(book.0.iter().map(|(&id, &lvl)| (id, lvl, 0)));
    }
    if let Some(o) = world.objects.get_component::<OptionSkills>(&player_oid) {
        known.extend(o.0.iter().map(|(&id, &lvl)| (id, lvl, o.sub_level(id))));
    }
    let failed: Vec<i32> = known
        .into_iter()
        .filter_map(|(id, lvl, sub)| crate::game_loop::skills::skill_variant(world, id, lvl, sub))
        .filter(|s| {
            s.operate_type == OperateType::Toggle
                && crate::game_loop::skills::effects::maybe_buff_level(world, player_oid, s.id)
                    .is_some()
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
    drop_skill_buffs(world, player_oid, skill_ids);
}

pub(crate) fn send_cool_time(world: &World, player_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        return;
    };
    let Some(reuses) = world
        .objects
        .get_component::<data::model::components::skills::Reuses>(&player_oid)
    else {
        return;
    };
    let packet =
        network::server_packets::skill_cool_time(reuses, world.tick, &world.data.skill_data);
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}

fn entered_world(world: &World, player_oid: i32) -> bool {
    world.comp_is::<Player>(player_oid, |p| p.entered_world)
}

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
            // The passives go on before the listener runs, whatever the grade.
            let granted = give_skills_to_owner(world, player_oid, &item);
            grant_each(world, player_oid, granted);
            notify_equiped(world, player_oid, slot, &item, &doll, expertise, entered);
        } else {
            doll[slot] = None;
            notify_unequiped(world, player_oid, slot, &item, &doll);
        }
    }
}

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

/// At load only no-grade gear runs the listener, as expertise is still none;
/// then every worn item and every bag rune gives its passives whatever the
/// grade.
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
    grant_each(world, player_oid, granted);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
        inv.take_bag_changed();
    }
    sync_rune_skills(world, player_oid);
}

fn rune_grants(world: &World, inv: &Inventory) -> rustc_hash::FxHashMap<i32, i32> {
    let mut out = rustc_hash::FxHashMap::default();
    for item in inv.items() {
        if inv.paperdoll_slot_of(item.object_id).is_some() {
            continue;
        }
        let Some(template) = world.data.item_data.get(item.item_id) else {
            continue;
        };
        if template.etc_item_type != data::item_data::kinds::EtcItemType::EnchtAttrRune {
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

pub(crate) fn sync_rune_skills(world: &mut World, player_oid: i32) {
    use data::model::components::skills::RuneSkills;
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
        .map_or_default(|r| r.0.clone());
    if want == had {
        return;
    }
    let gone: Vec<i32> = had
        .iter()
        .filter(|(id, lvl)| want.get(id) != Some(lvl))
        .map(|(&id, _)| id)
        .collect();
    remove_skills(world, player_oid, &gone);
    if !gone.is_empty() {
        let worn_items: Vec<ItemInstance> = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .map_or_default(|inv| worn(&doll_of(inv)));
        let mut back = Vec::new();
        for item in &worn_items {
            back.extend(give_skills_to_owner(world, player_oid, item));
        }
        grant_each(world, player_oid, back);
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

pub(crate) fn sync_rune_skills_sweep(world: &mut World) {
    let changed: Vec<i32> = world
        .in_game_player_oids()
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

/// `skills` are `(id, level, sub_level)`. The skill list is not sent.
fn grant_each(world: &mut World, player_oid: i32, skills: Vec<(i32, i32, i32)>) {
    world.comp_edit(player_oid, |known: &mut OptionSkills| {
        for (id, level, sub) in skills {
            known.grant(id, level, sub);
        }
    });
}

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
        let Some(skill) = crate::game_loop::skills::skill_variant(world, skill_id, level, sub)
        else {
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

/// Only for armor: a weapon gains its `ON_ENCHANT` skills on its next equip.
pub(crate) fn on_armor_enchanted(world: &mut World, player_oid: i32, item_oid: i32) {
    let Some((item, template)) = item_and_template(world, player_oid, item_oid) else {
        return;
    };
    if template.kind != data::item_data::kinds::ItemKind::Armor {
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
    grant_each(world, player_oid, granted);
    refresh_skill_list(world, player_oid);
}
