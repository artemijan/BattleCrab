//! A worn item's own skills — Java `Inventory.ItemSkillsListener`,
//! `Item.giveSkillsToOwner` (run by `setItemLocation` on every equip, and by
//! `PlayerInventory.applyItemSkills` at enter-world), the armor half of
//! `RequestEnchantItem`'s success, and `Weapon.applyConditionalSkills`.
//!
//! The rows are the item's `<skill>` list: untyped (`NORMAL`) rows are granted
//! while the item is worn, `ON_ENCHANT` rows once its enchant reaches the
//! row's `type_value`, and `ON_EQUIP`/`ON_UNEQUIP` rows are cast on the wearer
//! as the item goes on or comes off. Every grant is `addSkill(skill)` with no
//! store, so they live in [`OptionSkills`]. No item skill id is in a skill
//! tree, an armor set, a henna or an agathion list on this datapack, so
//! nothing here can collide with a learned skill.
//!
//! Java quirks kept:
//! - Equipping runs `giveSkillsToOwner` first: a passive `NORMAL` row is added
//!   even when its passive conditions fail (it then lands no stats), and a
//!   passive `ON_ENCHANT` row the enchant reaches is removed and re-added.
//! - The equip listener then skips any row whose skill the wearer already
//!   knows at that level or higher, so a passive only reaches its active-skill
//!   reuse handling as an active.
//! - An active `NORMAL` row's equip lock (`equip_reuse_delay`) is set only when
//!   no reuse is running, and `ItemEquipActiveSkillReuse` then overwrites the
//!   timestamp for a skill that is neither offensive nor a transformation —
//!   only once the wearer has entered the world.
//! - Every worn item's `ON_ENCHANT` rows are re-checked on each equip, the
//!   equipped item's own included, so its active rows are stamped twice.
//! - Unequipping removes the item's rows only when no other copy of the item
//!   is still worn. Taking off an armor piece re-grants the `NORMAL` rows of
//!   the other worn items whose skills the wearer does not know, under the
//!   *removed* item's equip delay; a skill both items grant is known at that
//!   moment, so it is removed and not given back.
//! - A removed passive takes the skill's shortcuts with it (Java's stored
//!   `removeSkill`), unless the wearer is transformed or holds a cursed
//!   weapon; a removed active keeps them.
//! - Taking off any item stops every running toggle whose general conditions
//!   no longer hold.
//! - `ON_EQUIP`/`ON_UNEQUIP` rows fire from every slot except agathion slots 2
//!   to 5.
//! - An enchant success on a worn armor piece adds every `ON_ENCHANT` row the
//!   new level reaches, with no level or condition check, and resends the
//!   skill list once per row. A weapon gets its new rows only when re-worn.
//!
//! - A boss doll (`ENCHT_ATTR_RUNE`) gives its untyped passives from the
//!   bag. When one leaves, each of its passives the player knows at the
//!   doll's level or lower is removed, and `applyItemSkills` gives back what
//!   the rest still grant, so the higher of two dolls wins either way. Its
//!   active rows are never given. The port notices the bag change when the
//!   bag is next reported (an `InventoryUpdate`) or on the regen-period
//!   sweep, not inside the add or remove itself.
//! - A class change removes every item skill and gives back only the worn
//!   items' and dolls' passives; a worn item's actives return when it is
//!   worn again, its `ON_BLESSING` rows too.
//! - `ON_BLESSING` rows count only on a blessed item. Equipping one adds the
//!   rows its enchant reaches (unknown at that level, passive conditions
//!   holding) with no reuse stamp, then the every-worn pass adds every
//!   worn blessed item's rows whatever the enchant, the equipped item's
//!   own included, so the enchant gate never shows. Taking the item off never
//!   removes them: they stay until a class change or a relog, unless another
//!   worn blessed item's passive row fails its conditions on an unequip.
//!
//! Unported halves, with the reason:
//! - `ON_MAGIC_SKILL` has no rows on this datapack.
//! - `Skill.isRemovedOnUnequipWeapon` is set on no skill on this datapack.

use std::collections::BTreeMap;

use crate::data::item_data::kinds::{EtcItemType, ItemKind, ItemSkillType};
use crate::game_loop::admin::refresh_skill_list;
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use crate::model::skill::Skill;
use crate::model::skill::target::OperateType;
use crate::world::World;

/// `(slot < PAPERDOLL_AGATHION2) || (slot > PAPERDOLL_AGATHION5)`.
fn fires_equip_rows(slot: Option<usize>) -> bool {
    slot.is_none_or(|s| {
        !(PaperdollSlot::Agathion2 as usize..=PaperdollSlot::Agathion5 as usize).contains(&s)
    })
}

/// `Creature.getSkillLevel(id)`, 0 when unknown.
fn skill_level(world: &World, oid: i32, skill_id: i32) -> i32 {
    crate::game_loop::skills::cast::known_skill_level(world, oid, skill_id).unwrap_or(0)
}

/// `SkillOperateType.isActive()`: the `A`, `CA` and `DA` kinds.
fn is_active(skill: &Skill) -> bool {
    matches!(
        skill.operate_type,
        OperateType::Active | OperateType::Channeling
    )
}

fn is_passive(skill: &Skill) -> bool {
    skill.operate_type == OperateType::Passive
}

/// `Skill.isTransformation()`.
fn is_transformation(skill: &Skill) -> bool {
    matches!(skill.abnormal_type.as_str(), "TRANSFORM" | "CHANGEBODY")
}

/// `skill.checkConditions(SkillConditionScope.PASSIVE, playable, playable)`.
fn passive_conditions_hold(world: &World, oid: i32, skill: &Skill) -> bool {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .is_some_and(|inv| {
            crate::game_loop::skills::conditions::passive_stat_gate(
                skill,
                inv,
                &world.data.item_data,
            )
        })
}

/// The item's rows of one type.
fn rows(world: &World, item_id: i32, kind: ItemSkillType) -> Vec<(i32, i32, i32)> {
    world
        .data
        .item_data
        .get(item_id)
        .map(|t| {
            t.typed_skills
                .iter()
                .filter(|s| s.kind == kind)
                .map(|s| (s.skill_id, s.level, s.value))
                .collect()
        })
        .unwrap_or_default()
}

/// The item's untyped rows.
fn normal_rows(world: &World, item_id: i32) -> Vec<(i32, i32)> {
    world
        .data
        .item_data
        .get(item_id)
        .map(|t| t.item_skills.clone())
        .unwrap_or_default()
}

/// `ItemTemplate.hasSkills()`.
fn has_skills(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| !t.item_skills.is_empty() || !t.typed_skills.is_empty())
}

/// `addedSkills`: a second row for the same skill keeps the higher level.
fn keep_higher(added: &mut BTreeMap<i32, i32>, skill_id: i32, level: i32) {
    let e = added.entry(skill_id).or_insert(level);
    *e = (*e).max(level);
}

/// `Creature.hasSkillReuse(skill.getReuseHashCode())`.
fn has_skill_reuse(world: &World, oid: i32, skill: &Skill) -> bool {
    world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&oid)
        .and_then(|r| r.0.get(&skill.reuse_key()))
        .is_some_and(|r| r.until_tick > world.tick)
}

/// `Creature.addTimeStamp(skill, reuse)`.
fn add_time_stamp(world: &mut World, oid: i32, skill: &Skill, delay_ms: i32) {
    let until_tick = world.tick + crate::scheduler::ms_to_ticks(delay_ms);
    if let Some(reuses) = crate::game_loop::helpers::reuses_mut(world, oid) {
        reuses.0.insert(
            skill.reuse_key(),
            crate::model::SkillReuse {
                skill_level: skill.level,
                until_tick,
                total_ms: delay_ms,
            },
        );
    }
}

/// The equip delay half of an active row: `addTimeStamp` + `disableSkill` for
/// the item's `equip_reuse_delay`, when no reuse is running.
fn lock_for_equip_delay(world: &mut World, oid: i32, skill: &Skill, equip_delay_ms: i32) {
    if has_skill_reuse(world, oid, skill) || equip_delay_ms <= 0 {
        return;
    }
    add_time_stamp(world, oid, skill, equip_delay_ms);
    crate::game_loop::skills::cast::disable_skill(world, oid, skill, equip_delay_ms);
}

/// "Active, non offensive, skills start with reuse on equip": the skill's own
/// reuse, else `ItemEquipActiveSkillReuse`, once the wearer has entered the
/// world. True when it stamped.
fn stamp_equip_reuse(world: &mut World, oid: i32, skill: &Skill) -> bool {
    let fallback = world.cfg.character.item_equip_active_skill_reuse_ms;
    let entered = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.entered_world);
    if skill.is_bad() || is_transformation(skill) || fallback <= 0 || !entered {
        return false;
    }
    let delay = if skill.reuse_delay > 0 {
        skill.reuse_delay
    } else {
        fallback
    };
    add_time_stamp(world, oid, skill, delay);
    true
}

/// One `ON_ENCHANT` row of the equip listener (the equipped item's own pass
/// and the every-worn-item pass are the same code in Java). True when it
/// stamped a reuse.
fn grant_enchant_row(
    world: &mut World,
    oid: i32,
    added: &mut BTreeMap<i32, i32>,
    (skill_id, level, value): (i32, i32, i32),
    enchant: i32,
) -> bool {
    if skill_level(world, oid, skill_id) >= level || enchant < value {
        return false;
    }
    let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
        return false;
    };
    if is_passive(&skill) && !passive_conditions_hold(world, oid, &skill) {
        return false;
    }
    keep_higher(added, skill_id, level);
    is_active(&skill) && stamp_equip_reuse(world, oid, &skill)
}

/// One `ON_BLESSING` row of the equipped item's own pass: the
/// [`grant_enchant_row`] gates with no reuse stamp.
fn grant_blessing_row(
    world: &World,
    oid: i32,
    added: &mut BTreeMap<i32, i32>,
    (skill_id, level, value): (i32, i32, i32),
    enchant: i32,
) {
    if skill_level(world, oid, skill_id) >= level || enchant < value {
        return;
    }
    let Some(skill) = world.data.skill_data.get(skill_id, level) else {
        return;
    };
    if is_passive(skill) && !passive_conditions_hold(world, oid, skill) {
        return;
    }
    keep_higher(added, skill_id, level);
}

/// `Creature.addSkill(skill)` with no store.
fn add_skill(world: &mut World, oid: i32, skill_id: i32, level: i32) {
    crate::game_loop::skills::add_unstored_skill(world, oid, skill_id, level);
}

/// `removeSkill(skill, store, cancelEffect)` on a player: the skill leaves the
/// map whatever granted it and a cast of it is aborted; its effects stop when
/// `cancel_effect` is set or it is a toggle or a passive. The stored form
/// (`store`, a passive here) also drops its shortcuts unless the player is
/// transformed or holds a cursed weapon.
pub(crate) fn remove_skill(
    world: &mut World,
    oid: i32,
    skill_id: i32,
    store: bool,
    cancel_effect: bool,
) {
    let mut level = world
        .objects
        .get_component_mut::<OptionSkills>(&oid)
        .and_then(|o| o.0.remove(&skill_id));
    if let Some(l) = world
        .objects
        .get_component_mut::<SkillBook>(&oid)
        .and_then(|b| b.0.remove(&skill_id))
    {
        level = Some(l);
    }
    let Some(level) = level else {
        return;
    };
    if world
        .objects
        .get_component::<crate::model::components::combat::Casting>(&oid)
        .is_some_and(|c| c.0.skill_id == skill_id)
    {
        crate::game_loop::skills::cast::abort_cast(world, oid);
    }
    let stops =
        cancel_effect
            || world.data.skill_data.get(skill_id, level).is_some_and(|s| {
                matches!(s.operate_type, OperateType::Toggle | OperateType::Passive)
            });
    if stops {
        crate::game_loop::skills::effects::handle_buff_expire(world, oid, skill_id);
        for effect in crate::game_loop::skills::replace::effects_of(world, skill_id, level) {
            crate::game_loop::skills::replace::exit(world, oid, &effect);
        }
        if let Some(carrier) = crate::game_loop::skills::skill_by_id(world, skill_id, level) {
            crate::game_loop::skills::effects::stop_stat_trigger(world, oid, &carrier);
        }
    }
    if store
        && !world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.transform_id != 0 || p.cursed_weapon_equipped_id != 0)
    {
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, skill_id);
    }
}

/// `holder.getSkill().activateSkill(playable, playable, item)` for each row.
fn activate_rows(world: &mut World, oid: i32, item_id: i32, kind: ItemSkillType) {
    for (skill_id, level, _) in rows(world, item_id, kind) {
        if let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() {
            crate::game_loop::skills::cast::activate_skill(world, oid, &[oid], &skill);
        }
    }
}

fn send_cool_time(world: &World, oid: i32) {
    if let Some(reuses) = world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&oid)
    {
        let packet = crate::network::server_packets::skill_cool_time(reuses, world.tick);
        crate::game_loop::helpers::send_to_player(world, oid, packet);
    }
}

/// `Item.giveSkillsToOwner` for a worn item: its passive `NORMAL` rows (a
/// lower level of one the wearer is affected by is swapped up; one not
/// affected is added), then its passive `ON_ENCHANT` rows the enchant
/// reaches, each removed and added again. No condition is checked.
fn give_skills_to_owner(world: &mut World, oid: i32, item_id: i32, enchant: i32) {
    for (skill_id, level) in normal_rows(world, item_id) {
        let Some(passive) = world.data.skill_data.get(skill_id, level).map(is_passive) else {
            continue;
        };
        if !passive {
            continue;
        }
        if crate::game_loop::skills::abnormal::has_buff(world, oid, skill_id) {
            if skill_level(world, oid, skill_id) < level {
                remove_skill(world, oid, skill_id, false, true);
                add_skill(world, oid, skill_id, level);
            }
        } else {
            add_skill(world, oid, skill_id, level);
        }
    }
    for (skill_id, level, value) in rows(world, item_id, ItemSkillType::OnEnchant) {
        let passive = world
            .data
            .skill_data
            .get(skill_id, level)
            .is_some_and(is_passive);
        if passive && enchant >= value {
            remove_skill(world, oid, skill_id, false, true);
            add_skill(world, oid, skill_id, level);
        }
    }
}

/// `ItemSkillsListener.notifyEquiped(slot, item, inventory)`, preceded by the
/// `giveSkillsToOwner` the item's move into the paperdoll runs.
pub(crate) fn on_equip(world: &mut World, oid: i32, item_oid: i32) {
    let Some((item_id, enchant, blessed, slot)) = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| {
            inv.by_object_id(item_oid).map(|it| {
                (
                    it.item_id,
                    it.enchant_level,
                    it.blessed,
                    inv.paperdoll_slot_of(item_oid),
                )
            })
        })
    else {
        return;
    };
    give_skills_to_owner(world, oid, item_id, enchant);
    let equip_delay = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.equip_reuse_delay_ms);
    let mut added = BTreeMap::new();
    let mut update_timestamp = false;
    if has_skills(world, item_id) {
        for row in rows(world, item_id, ItemSkillType::OnEnchant) {
            update_timestamp |= grant_enchant_row(world, oid, &mut added, row, enchant);
        }
        if blessed {
            for row in rows(world, item_id, ItemSkillType::OnBlessing) {
                grant_blessing_row(world, oid, &mut added, row, enchant);
            }
        }
        for (skill_id, level) in normal_rows(world, item_id) {
            if skill_level(world, oid, skill_id) >= level {
                continue;
            }
            let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
                continue;
            };
            if is_passive(&skill) && !passive_conditions_hold(world, oid, &skill) {
                continue;
            }
            keep_higher(&mut added, skill_id, level);
            if is_active(&skill) {
                lock_for_equip_delay(world, oid, &skill, equip_delay);
                stamp_equip_reuse(world, oid, &skill);
                update_timestamp = true;
            }
        }
    }
    // "Must check all equipped items for enchant conditions."
    for (worn_id, worn_enchant, worn_blessed) in worn_items(world, oid) {
        for row in rows(world, worn_id, ItemSkillType::OnEnchant) {
            update_timestamp |= grant_enchant_row(world, oid, &mut added, row, worn_enchant);
        }
        // The blessing rows: known level and passive conditions only.
        for (skill_id, level, _) in rows(world, worn_id, ItemSkillType::OnBlessing) {
            if skill_level(world, oid, skill_id) >= level || !worn_blessed {
                continue;
            }
            let Some(skill) = world.data.skill_data.get(skill_id, level) else {
                continue;
            };
            if is_passive(skill) && !passive_conditions_hold(world, oid, skill) {
                continue;
            }
            keep_higher(&mut added, skill_id, level);
        }
    }
    if fires_equip_rows(slot) {
        activate_rows(world, oid, item_id, ItemSkillType::OnEquip);
    }
    if !added.is_empty() {
        for (&skill_id, &level) in &added {
            add_skill(world, oid, skill_id, level);
        }
        refresh_skill_list(world, oid);
    }
    if update_timestamp {
        send_cool_time(world, oid);
    }
}

/// `(item id, enchant, blessed)` of every worn item.
fn worn_items(world: &World, oid: i32) -> Vec<(i32, i32, bool)> {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.equipped_items()
                .iter()
                .map(|it| (it.item_id, it.enchant_level, it.blessed))
                .collect()
        })
        .unwrap_or_default()
}

/// `ItemSkillsListener.notifyUnequiped(slot, item, inventory)`. Takes the
/// instance, so a destroyed item can pass its snapshot; the slot it left is
/// read off the inventory's record.
pub(crate) fn on_unequip(world: &mut World, oid: i32, item: &ItemInstance) {
    let item_id = item.item_id;
    let Some(kind) = world.data.item_data.get(item_id).map(|t| t.kind) else {
        return;
    };
    let slot = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.vacated_slot(item.object_id));
    let equip_delay = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.equip_reuse_delay_ms);
    let mut added = BTreeMap::new();
    // `removedSkills.putIfAbsent(id, skill)`: the first row's skill wins.
    let mut removed: BTreeMap<i32, bool> = BTreeMap::new();
    let mut update = false;
    let mut update_timestamp = false;
    if has_skills(world, item_id) {
        // "Retain item skill if an item with the same id is still equipped."
        let remaining = world
            .objects
            .get_component::<Inventory>(&oid)
            .map_or(0, |inv| {
                inv.equipped_items()
                    .iter()
                    .filter(|it| it.item_id == item_id)
                    .count()
            });
        if remaining == 0 {
            for (skill_id, level, value) in rows(world, item_id, ItemSkillType::OnEnchant) {
                if item.enchant_level < value {
                    continue;
                }
                if let Some(skill) = world.data.skill_data.get(skill_id, level) {
                    removed.entry(skill_id).or_insert(is_passive(skill));
                    update = true;
                }
            }
            for (skill_id, level) in normal_rows(world, item_id) {
                if let Some(skill) = world.data.skill_data.get(skill_id, level) {
                    removed.entry(skill_id).or_insert(is_passive(skill));
                    update = true;
                }
            }
        }
        if kind == ItemKind::Armor {
            let others: Vec<i32> = world
                .objects
                .get_component::<Inventory>(&oid)
                .map(|inv| {
                    inv.equipped_items()
                        .iter()
                        .filter(|it| it.object_id != item.object_id)
                        .map(|it| it.item_id)
                        .collect()
                })
                .unwrap_or_default();
            for other in others {
                for (skill_id, level) in normal_rows(world, other) {
                    if skill_level(world, oid, skill_id) != 0 {
                        continue;
                    }
                    let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
                        continue;
                    };
                    keep_higher(&mut added, skill_id, level);
                    if is_active(&skill) && !has_skill_reuse(world, oid, &skill) {
                        lock_for_equip_delay(world, oid, &skill, equip_delay);
                        update_timestamp = true;
                    }
                    update = true;
                }
            }
        }
    }
    // "Must check all equipped items for enchant conditions."
    for (worn_id, worn_enchant, worn_blessed) in worn_items(world, oid) {
        for (skill_id, level, value) in rows(world, worn_id, ItemSkillType::OnEnchant) {
            if worn_enchant < value {
                continue;
            }
            let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
                continue;
            };
            if is_passive(&skill) && !passive_conditions_hold(world, oid, &skill) {
                removed.entry(skill_id).or_insert(true);
                update = true;
            }
        }
        if !worn_blessed {
            continue;
        }
        for (skill_id, level, _) in rows(world, worn_id, ItemSkillType::OnBlessing) {
            let Some(skill) = world.data.skill_data.get(skill_id, level) else {
                continue;
            };
            if is_passive(skill) && !passive_conditions_hold(world, oid, skill) {
                removed.entry(skill_id).or_insert(true);
                update = true;
            }
        }
    }
    // "Must check for toggle ... skill item conditions."
    let known: Vec<(i32, i32)> = {
        let book = world.objects.get_component::<SkillBook>(&oid);
        let options = world.objects.get_component::<OptionSkills>(&oid);
        book.into_iter()
            .flat_map(|b| b.0.iter())
            .chain(options.into_iter().flat_map(|o| o.0.iter()))
            .map(|(&id, &level)| (id, level))
            .collect()
    };
    for (skill_id, level) in known {
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        if skill.operate_type == OperateType::Toggle
            && crate::game_loop::skills::abnormal::has_buff(world, oid, skill_id)
            && !crate::game_loop::skills::conditions::general_conditions_hold(world, oid, &skill)
        {
            crate::game_loop::skills::effects::handle_buff_expire(world, oid, skill_id);
            update = true;
        }
    }
    if fires_equip_rows(slot) {
        activate_rows(world, oid, item_id, ItemSkillType::OnUnequip);
    }
    if update {
        for (&skill_id, &passive) in &removed {
            remove_skill(world, oid, skill_id, passive, true);
        }
        for (&skill_id, &level) in &added {
            add_skill(world, oid, skill_id, level);
        }
        refresh_skill_list(world, oid);
    }
    if update_timestamp {
        send_cool_time(world, oid);
    }
}

/// `RequestEnchantItem`'s success on a worn armor piece: each `ON_ENCHANT`
/// row the new level reaches is added, and the skill list resent, row by row.
pub(crate) fn on_enchant_success(world: &mut World, oid: i32, item_oid: i32) {
    let Some((item_id, enchant)) = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| {
            inv.paperdoll_slot_of(item_oid)?;
            inv.by_object_id(item_oid)
                .map(|it| (it.item_id, it.enchant_level))
        })
    else {
        return;
    };
    if world.data.item_data.get(item_id).map(|t| t.kind) != Some(ItemKind::Armor) {
        return;
    }
    for (skill_id, level, value) in rows(world, item_id, ItemSkillType::OnEnchant) {
        if enchant >= value {
            add_skill(world, oid, skill_id, level);
            refresh_skill_list(world, oid);
        }
    }
}

/// `RequestBlessOptionEnchant`'s success on a worn item: every
/// `ON_BLESSING` row added with no check, then the skill list. The port
/// also re-derives the passive stats Java's `addSkill` applies.
pub(crate) fn on_blessing(world: &mut World, oid: i32, item_id: i32) {
    for (skill_id, level, _) in rows(world, item_id, ItemSkillType::OnBlessing) {
        add_skill(world, oid, skill_id, level);
    }
    refresh_skill_list(world, oid);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// `PlayerInventory.applyItemSkills`' item-skill half at enter-world: Java's
/// inventory restore re-equips each worn item through the listener (before
/// the player has entered the world, so no `ItemEquipActiveSkillReuse`), and
/// `EnterWorld` then runs `giveSkillsToOwner` over them again.
pub(crate) fn apply_equipped(world: &mut World, oid: i32) {
    let worn: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();
    for &item_oid in &worn {
        on_equip(world, oid, item_oid);
    }
    for item_oid in worn {
        if let Some((item_id, enchant)) = world
            .objects
            .get_component::<Inventory>(&oid)
            .and_then(|inv| inv.by_object_id(item_oid))
            .map(|it| (it.item_id, it.enchant_level))
        {
            give_skills_to_owner(world, oid, item_id, enchant);
        }
    }
    reconcile_runes(world, oid);
}

/// The runes ([`EtcItemType::EnchtAttrRune`] items with untyped rows, the
/// boss dolls) whose passives a player has been given from the bag, by
/// object id. Java hangs the grant off `Item.setOwnerId`/`setItemLocation`;
/// the port compares the bag against this record wherever the bag is
/// reported (`InventoryUpdate`, the regen-period sweep, enter-world) and
/// runs Java's handlers for the instances that came or went.
#[derive(bevy_ecs::component::Component, Debug, Clone, Default)]
pub(crate) struct HeldRunes(pub(crate) BTreeMap<i32, i32>);

/// `Item.hasPassiveSkills()`'s template half: a rune with untyped rows.
fn is_passive_rune(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.etc_item_type == EtcItemType::EnchtAttrRune && !t.item_skills.is_empty())
}

/// The bag's runes, by object id (a rune is never worn).
fn bag_runes(world: &World, oid: i32) -> BTreeMap<i32, i32> {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| inv.paperdoll_slot_of(it.object_id).is_none())
                .filter(|it| is_passive_rune(world, it.item_id))
                .map(|it| (it.object_id, it.item_id))
                .collect()
        })
        .unwrap_or_default()
}

/// Give and take the bag runes' passives for the instances that arrived or
/// left since the last look. A player only.
pub(crate) fn reconcile_runes(world: &mut World, oid: i32) {
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    let now = bag_runes(world, oid);
    let before = world
        .objects
        .get_component::<HeldRunes>(&oid)
        .map(|h| h.0.clone())
        .unwrap_or_default();
    if now == before {
        return;
    }
    if world.objects.has_component::<HeldRunes>(&oid) {
        if let Some(h) = world.objects.get_component_mut::<HeldRunes>(&oid) {
            h.0 = now.clone();
        }
    } else {
        world.objects.add_components(&oid, HeldRunes(now.clone()));
    }
    for (object_id, &item_id) in &before {
        if !now.contains_key(object_id) {
            remove_skills_from_owner(world, oid, item_id);
        }
    }
    let mut gave = false;
    for (object_id, &item_id) in &now {
        if !before.contains_key(object_id) {
            give_skills_to_owner(world, oid, item_id, 0);
            gave = true;
        }
    }
    if gave {
        refresh_skill_list(world, oid);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// [`reconcile_runes`] for every player in the world, on the regen period:
/// a bag change no `InventoryUpdate` reported still settles here.
pub(crate) fn sweep_runes(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        reconcile_runes(world, oid);
    }
}

/// `Item.removeSkillsFromOwner` for a rune that left the bag: each untyped
/// passive the wearer knows at the rune's level or lower, or whose passive
/// conditions fail, is removed (an active one always is, its effects left
/// running); then `applyItemSkills` gives back what the rest still grant.
fn remove_skills_from_owner(world: &mut World, oid: i32, item_id: i32) {
    for (skill_id, level) in normal_rows(world, item_id) {
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        if is_passive(&skill) {
            let known = skill_level(world, oid, skill_id);
            if (known > 0 && known <= level) || !passive_conditions_hold(world, oid, &skill) {
                remove_skill(world, oid, skill_id, false, true);
            }
        } else {
            remove_skill(world, oid, skill_id, false, false);
        }
    }
    apply_item_skills(world, oid);
}

/// `PlayerInventory.applyItemSkills`: `giveSkillsToOwner` for every worn
/// item and every bag rune, then the worn items' soul crystal and agathion
/// grants again.
pub(crate) fn apply_item_skills(world: &mut World, oid: i32) {
    let items: Vec<(i32, i32)> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    inv.paperdoll_slot_of(it.object_id).is_some()
                        || is_passive_rune(world, it.item_id)
                })
                .map(|it| (it.item_id, it.enchant_level))
                .collect()
        })
        .unwrap_or_default();
    for (item_id, enchant) in items {
        give_skills_to_owner(world, oid, item_id, enchant);
    }
    super::ensoul::apply_equipped(world, oid);
    super::agathion::apply_equipped(world, oid);
}

/// `Player.setActiveClass`' skill half for the item skills: every skill is
/// removed, and `applyItemSkills` gives back only what `giveSkillsToOwner`
/// grants — the worn items' and bag runes' passives. A worn item's active
/// skills stay lost until it is worn again.
pub(crate) fn on_class_change(world: &mut World, oid: i32) {
    let items: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    inv.paperdoll_slot_of(it.object_id).is_some()
                        || is_passive_rune(world, it.item_id)
                })
                .map(|it| it.item_id)
                .collect()
        })
        .unwrap_or_default();
    for item_id in items {
        let ids: Vec<i32> = normal_rows(world, item_id)
            .into_iter()
            .map(|(id, _)| id)
            .chain(
                rows(world, item_id, ItemSkillType::OnEnchant)
                    .into_iter()
                    .map(|(id, ..)| id),
            )
            .collect();
        for skill_id in ids {
            remove_skill(world, oid, skill_id, false, true);
        }
    }
    // A blessing row outlives its item's unequip, so every one goes, worn
    // or not.
    let blessing_ids: std::collections::BTreeSet<i32> = world
        .data
        .item_data
        .all()
        .flat_map(|t| &t.typed_skills)
        .filter(|s| s.kind == ItemSkillType::OnBlessing)
        .map(|s| s.skill_id)
        .collect();
    for skill_id in blessing_ids {
        remove_skill(world, oid, skill_id, false, true);
    }
    apply_item_skills(world, oid);
    refresh_skill_list(world, oid);
}

/// `Weapon.applyConditionalSkills(caster, target, null, ON_CRITICAL_SKILL)`,
/// from a critical auto-attack hit: each row rolls `Rnd.get(100) < chance`,
/// then the skill's conditions (refusing with its messages) and, if they
/// hold, `activateSkill(caster, target)`.
pub(crate) fn on_critical_hit(world: &mut World, attacker: i32, target: i32) {
    let Some(weapon_id) = active_weapon_id(world, attacker) else {
        return;
    };
    let crit_rows: Vec<(i32, i32, i32)> = world
        .data
        .item_data
        .get(weapon_id)
        .map(|t| {
            t.typed_skills
                .iter()
                .filter(|s| s.kind == ItemSkillType::OnCriticalSkill)
                .map(|s| (s.skill_id, s.level, s.chance))
                .collect()
        })
        .unwrap_or_default();
    for (skill_id, level, chance) in crit_rows {
        if world.roll(100) >= chance {
            continue;
        }
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        if let Err(refusal) =
            crate::game_loop::skills::conditions::check_cast(world, attacker, &skill, target)
        {
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, attacker) {
                crate::game_loop::skills::conditions::send_refusal_lines(
                    world, client_id, attacker, &skill, target, &refusal,
                );
            }
            continue;
        }
        crate::game_loop::skills::cast::activate_skill(world, attacker, &[target], &skill);
    }
}

/// `Creature.getActiveWeaponItem()`: a player's right-hand weapon, an NPC's
/// template `rhand` when that is a weapon.
fn active_weapon_id(world: &World, oid: i32) -> Option<i32> {
    let id = match world.objects.get_component::<Inventory>(&oid) {
        Some(inv) => inv.paperdoll_item_id(PaperdollSlot::RHand),
        None => crate::game_loop::npc::npc_template(world, oid).map_or(0, |t| t.rhand),
    };
    (id > 0
        && world
            .data
            .item_data
            .get(id)
            .is_some_and(|t| t.kind == ItemKind::Weapon))
    .then_some(id)
}
