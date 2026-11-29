//! Augment option bonuses at runtime — Java `VariationInstance.applyBonus` /
//! `removeBonus` (`Options.apply`/`remove`), fired from the equip/unequip
//! listeners in `Inventory.equipItem`/`unEquipItemInBodySlot`.
//!
//! An augmented item carries two option ids ([`crate::data::option_data`]).
//! While it is **equipped**, each option's stat effects are folded into the
//! wearer's modifier maps, exactly as Java folds them in as a `BuffInfo` on the
//! effect list. The port carries them as **passive buffs** (the same mechanism
//! the grade-penalty and clan-skill pumps use), keyed by a synthetic negative
//! skill id so they can be removed again and never collide with a real skill.
//!
//! Also applied: the option's **passive skills**, whose own stat effects are
//! folded the same way (a passive skill is a stat pump with no icon).
//!
//! Also applied, since G15.5: the option's **active** skills (Java `addSkill`
//! → they appear on the skill bar) and its **activation** skills
//! (`attack_skill` / `magic_skill` / `critical_skill` → `addTriggerSkill`).
//!
//! Both live in their own transient components rather than the
//! [`crate::model::components::skills::SkillBook`], because Java grants them with
//! `store = false` and this port persists the whole book — an option skill
//! filed there would outlive the item. See
//! [`OptionSkills`] /
//! [`OptionTriggers`].
//!
//! The same options also come from an item's enchant level (Java
//! `Item.applyEnchantStats` / `clearEnchantStats`, the
//! [`crate::data::enchant_item_options_data`] table): applied while the item
//! is worn, cleared when it comes off or before its level changes, applied
//! again at the new level.
//!
//! Differences:
//! - Java keeps each item's applied `Options` in a list and applies them as
//!   often as it is told (an enchant success applies them twice, and the
//!   login once more after the equip listeners); here an option is one buff
//!   keyed by its id, so applying again changes nothing, and taking one item
//!   off also takes off the same option another worn item gives.

use crate::game_loop::admin::send_skill_list;
use crate::game_loop::stats::context::with_stat_ctx;
use crate::model::components::skills::{OptionSkills, OptionTriggers};
use crate::model::inventory::Inventory;
use crate::model::skill::BuffSlot;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::StatModifierEffect;
use crate::world::World;

/// Option buffs live at `OPTION_BUFF_ID_BASE - option_id`, well below any real
/// skill id, so `remove_buff` can target exactly one option's contribution.
const OPTION_BUFF_ID_BASE: i32 = -1_000_000;

fn option_buff_id(option_id: i32) -> i32 {
    OPTION_BUFF_ID_BASE - option_id
}

/// Java `VariationInstance.applyBonus` — fold both options of a newly equipped
/// augmented item into the wearer. No-op for an unaugmented item.
pub(crate) fn apply_item_options(world: &mut World, player_oid: i32, item_object_id: i32) {
    for option_id in option_ids_of(world, player_oid, item_object_id) {
        apply_option(world, player_oid, option_id);
    }
}

/// Every currently-equipped item's options, applied at enter-world.
///
/// Java reaches this through `restoreCharData` → the equip listeners; there is
/// no equivalent replay here, so it is done explicitly. Idempotent by
/// construction: each option lands as one buff keyed by
/// [`option_buff_id`], and the skill grants are map inserts.
pub(crate) fn apply_equipped_item_options(world: &mut World, player_oid: i32) {
    let equipped: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| it.is_augmented() && inv.paperdoll_slot_of(it.object_id).is_some())
                .map(|it| it.object_id)
                .collect()
        })
        .unwrap_or_default();
    for item_oid in equipped {
        apply_item_options(world, player_oid, item_oid);
    }
    // `PlayerInventory.applyItemSkills`: every worn item's enchant options.
    let worn: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| inv.paperdoll_slot_of(it.object_id).is_some())
                .map(|it| it.object_id)
                .collect()
        })
        .unwrap_or_default();
    for item_oid in worn {
        apply_enchant_stats(world, player_oid, item_oid);
    }
}

/// `Item.getEnchantOptions`'s non-zero ids for `item_id` at `enchant_level`.
pub(crate) fn enchant_option_ids(world: &World, item_id: i32, enchant_level: i32) -> Vec<i32> {
    world
        .data
        .enchant_item_options
        .options(item_id, enchant_level)
        .map(|ids| ids.into_iter().filter(|&id| id != 0).collect())
        .unwrap_or_default()
}

/// `Item.applyEnchantStats`: a worn item's options for its enchant level; an
/// id with no option is skipped.
pub(crate) fn apply_enchant_stats(world: &mut World, player_oid: i32, item_object_id: i32) {
    let Some((item_id, enchant)) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.paperdoll_slot_of(item_object_id)?;
            inv.by_object_id(item_object_id)
                .map(|it| (it.item_id, it.enchant_level))
        })
    else {
        return;
    };
    for option_id in enchant_option_ids(world, item_id, enchant) {
        if world.data.options.get(option_id).is_some() {
            apply_option(world, player_oid, option_id);
        }
    }
}

/// `Item.clearEnchantStats` for an item that was worn at `enchant_level`.
pub(crate) fn clear_enchant_stats(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    enchant_level: i32,
) {
    let ids = enchant_option_ids(world, item_id, enchant_level);
    remove_option_ids(world, player_oid, &ids);
}

/// Java `VariationInstance.removeBonus` — drop both options of an item that was
/// just unequipped (or whose augmentation was cancelled).
///
/// Reads the ids off the instance **in the bag**, so this only works while the
/// item is still there. A destroyed item is already gone by the time anything
/// can react to it — use [`remove_option_ids`] with ids captured beforehand.
pub(crate) fn remove_item_options(world: &mut World, player_oid: i32, item_object_id: i32) {
    remove_option_ids(
        world,
        player_oid,
        &option_ids_of(world, player_oid, item_object_id),
    );
}

/// [`remove_item_options`] for an item that has already left the inventory:
/// the option ids come from the caller's snapshot instead of a lookup.
///
/// Destroying a *worn* augmented item used to leak its bonuses permanently —
/// the removal ran, took the "unequipped" branch, and then found no instance to
/// read option ids from, so it removed nothing. Zeroes are ignored, so an
/// unaugmented item's `[0, 0]` is a no-op.
pub(crate) fn remove_option_ids(world: &mut World, player_oid: i32, option_ids: &[i32]) {
    for &option_id in option_ids.iter().filter(|&&id| id != 0) {
        remove_option(world, player_oid, option_id);
    }
}

/// The option ids of an inventory instance, empty when it isn't augmented.
fn option_ids_of(world: &World, player_oid: i32, item_object_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.by_object_id(item_object_id)
                .map(|it| it.augment_options())
        })
        .map(|ids| ids.into_iter().filter(|&id| id != 0).collect())
        .unwrap_or_default()
}

/// `Options.apply(player)`, narrowed to the stat half: the option's own effects
/// plus every effect of its passive skills.
pub(crate) fn apply_option(world: &mut World, player_oid: i32, option_id: i32) {
    apply_option_stats(world, player_oid, option_id);
    // `Options.apply` ends with `sendSkillList()`, whatever the option held.
    send_skill_list(world, player_oid);
}

fn apply_option_stats(world: &mut World, player_oid: i32, option_id: i32) {
    // The skill halves run first and unconditionally: an option can grant an
    // active skill or a trigger while contributing no stats at all (1793
    // `<active_skill>` rows on this dist, and plenty of options carry nothing
    // else), so they must not sit behind the `effects.is_empty()` bail below.
    apply_option_skills(world, player_oid, option_id);
    let passives = option_passives(world, option_id);
    if !passives.is_empty() {
        if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            for &(skill_id, level) in &passives {
                skills.0.insert(skill_id, level);
            }
        }
        // The passives' stats arrive with the pump, once per skill id.
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
    }

    let Some(effects) = option_effects(world, option_id) else {
        return;
    };
    if effects.is_empty() {
        return;
    }
    let buff = ActiveBuff {
        displayed: true,
        skill_id: option_buff_id(option_id),
        skill_level: 1,
        abnormal_type_client_id: 0,
        abnormal_type: String::new(),
        abnormal_level: 0,
        slot: BuffSlot::Uncapped,
        expires_at_tick: 0,
        abnormal_time: 0,
        passive: true,
        effect_flags: 0,
        item_potion: false,
        toggle: false,
        aura: false,
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effects,
        effector: 0,
        in_use: true,
        subordination_abnormal_type: "NONE".to_owned(),
        abnormal_instant: false,
        irreplaceable: false,
    };
    with_stat_ctx(world, player_oid, |ctx| ctx.apply(buff));
    crate::game_loop::skills::effects::damage::schedule_effect_icons(world, player_oid);
    // MaxHp/MaxMp/MaxCp options don't reach `recalculate_stats`, which is why
    // the buff paths all follow up with this.
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

/// `Options.remove(player)` — drop this option's contribution and rebuild.
fn remove_option(world: &mut World, player_oid: i32, option_id: i32) {
    remove_option_stats(world, player_oid, option_id);
    // `Options.remove` ends the same way.
    send_skill_list(world, player_oid);
}

fn remove_option_stats(world: &mut World, player_oid: i32, option_id: i32) {
    remove_option_skills(world, player_oid, option_id);
    // `Options.remove`'s `removeSkill` on the passives: out of the unstored map
    // (a learned copy in the book stays) and their buff with them.
    for (skill_id, _) in option_passives(world, option_id) {
        if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
            skills.0.remove(&skill_id);
        }
        let learned = world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&player_oid)
            .is_some_and(|b| b.0.contains_key(&skill_id));
        if !learned {
            with_stat_ctx(world, player_oid, |ctx| ctx.remove(skill_id));
        }
    }
    let skill_id = option_buff_id(option_id);
    with_stat_ctx(world, player_oid, |ctx| ctx.remove(skill_id));
    crate::game_loop::skills::effects::damage::schedule_effect_icons(world, player_oid);
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

/// An option's own `<effects>`. Its passive skills are not folded in: Java
/// grants them with `addSkill(skill, false)`, so they sit in the skill map and
/// pump once per skill id however many sources (the option, the item's own
/// skill rows) grant them. The port keeps them in [`OptionSkills`] for the same
/// reason, and the passive recompute pumps them.
fn option_effects(world: &World, option_id: i32) -> Option<Vec<StatModifierEffect>> {
    Some(world.data.options.get(option_id)?.effects.clone())
}

/// The option's passive skills, as `(id, level)`, when the datapack has them.
fn option_passives(world: &World, option_id: i32) -> Vec<(i32, i32)> {
    use crate::model::skill::target::OperateType;
    let Some(entry) = world.data.options.get(option_id) else {
        return Vec::new();
    };
    entry
        .passive_skills
        .iter()
        .copied()
        .filter(|&(id, level)| {
            world
                .data
                .skill_data
                .get(id, level)
                .is_some_and(|s| s.operate_type == OperateType::Passive)
        })
        .collect()
}

/// `Options.apply`'s skill half — the active skills and the activation
/// (trigger) skills.
///
/// Java grants the actives with `addSkill(skill, false)`; the `false` is
/// `store`, so they never reach `character_skills`. That distinction is
/// load-bearing here, where the whole [`crate::model::components::skills::SkillBook`]
/// is persisted: they go into [`OptionSkills`] instead.
///
/// The reuse-timestamp restore Java does alongside (`getSkillRemainingReuseTime`
/// → `addTimeStamp`/`disableSkill` + `SkillCoolTime`) is a no-op here: this
/// port keeps reuse entries keyed by skill id in `Reuses` whether or not the
/// skill is currently known, so a cooldown already survives unequip/re-equip
/// without being re-armed.
fn apply_option_skills(world: &mut World, player_oid: i32, option_id: i32) {
    let Some(entry) = world.data.options.get(option_id) else {
        return;
    };
    let actives = entry.active_skills.clone();
    let triggers = entry.triggers.clone();
    if actives.is_empty() && triggers.is_empty() {
        return;
    }
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for &(skill_id, level) in &actives {
            skills.0.insert(skill_id, level);
        }
    }
    if let Some(reg) = world
        .objects
        .get_component_mut::<OptionTriggers>(&player_oid)
    {
        // Java's `_triggerSkills` is keyed by the *triggered* skill's id, so a
        // second option granting the same proc replaces rather than doubles it.
        for trigger in &triggers {
            reg.0.insert(trigger.skill_id, *trigger);
        }
    }
}

/// `Options.remove`'s skill half.
///
/// **Java's own quirk, kept:** the removal is unconditional, so when two
/// equipped items carry options granting the *same* skill, unequipping either
/// one takes the skill away even though the other still grants it. Re-equipping
/// anything restores it. Reproducing this is deliberate — the alternative is
/// refcounting that Java does not do, which would diverge on a case the
/// datapack can actually produce.
fn remove_option_skills(world: &mut World, player_oid: i32, option_id: i32) {
    let Some(entry) = world.data.options.get(option_id) else {
        return;
    };
    let actives = entry.active_skills.clone();
    let triggers = entry.triggers.clone();
    if actives.is_empty() && triggers.is_empty() {
        return;
    }
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (skill_id, _) in &actives {
            skills.0.remove(skill_id);
        }
    }
    if let Some(reg) = world
        .objects
        .get_component_mut::<OptionTriggers>(&player_oid)
    {
        for trigger in &triggers {
            reg.0.remove(&trigger.skill_id);
        }
    }
}
