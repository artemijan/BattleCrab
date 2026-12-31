//! Augment option bonuses at runtime — Java `VariationInstance.applyBonus` /
//! `removeBonus` (`Options.apply`/`remove`), fired from the equip/unequip
//! listeners in `Inventory.equipItem`/`unEquipItemInBodySlot`.
//!
//! An augmented item carries two option ids ([`data::option_data`]).
//! While it is **equipped**, each option's stat effects are folded into the
//! wearer's modifier maps, exactly as Java folds them in as a `BuffInfo` on the
//! effect list. The port carries them as **passive buffs** (the same mechanism
//! the grade-penalty and clan-skill pumps use), keyed by a synthetic negative
//! skill id so they can be removed again and never collide with a real skill.
//!
//! Round 17: the option's `AttackTrait`/`DefenceTrait` effects (340 + 672
//! options) are merged onto the wearer's trait tables alongside that buff and
//! unmerged with it.
//!
//! Also applied: the option's **passive skills**, granted like the actives
//! (Java `addSkill(skill, false)` for both): they go into [`OptionSkills`],
//! so the conditioned passive pump applies every effect kind they carry under
//! their own `<passiveConditions>`, and they show in the skill list. Round 13:
//! the port used to fold only their `StatModifier` effects into the option
//! buff and drop a non-passive one (skills 13700, 28009, 28013 are A2).
//!
//! Also applied, since G15.5: the option's **active** skills (Java `addSkill`
//! → they appear on the skill bar) and its **activation** skills
//! (`attack_skill` / `magic_skill` / `critical_skill` → `addTriggerSkill`).
//!
//! Both live in their own transient components rather than the
//! [`data::model::components::skills::SkillBook`], because Java grants them with
//! `store = false` and this port persists the whole book — an option skill
//! filed there would outlive the item. See
//! [`OptionSkills`] /
//! [`OptionTriggers`].

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::skills::effects::{
    merge_attack_traits, merge_defence_traits, remove_attack_traits, remove_defence_traits,
};
use crate::game_loop::stats::context::with_stat_ctx;
use crate::game_loop::world::World;
use data::model::components::skills::{Buffs, OptionSkills, OptionTriggers};
use data::model::inventory::Inventory;
use data::model::skill::BuffSlot;
use data::model::skill::active_buff::ActiveBuff;
use data::option_data::OptionEntry;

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
/// [`option_buff_id`] (a re-apply replaces it, traits included), and the skill
/// grants are map inserts.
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
    // `Options.remove(player)` per id — drop its contribution and rebuild.
    for &option_id in option_ids.iter().filter(|&&id| id != 0) {
        // `recalculateStats(true)`'s copy of the old maps, from before the
        // option's buff and pump buffs go.
        let before = crate::game_loop::character::player_info::stat_snapshot(world, player_oid);
        remove_option_skills(world, player_oid, option_id);
        drop_option_buff(world, player_oid, option_id);
        crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
        close_recalculation(world, player_oid, option_id, before);
    }
}

/// `Options.apply(player)` for one option id — the enchant options' entry.
/// No-op for an id `OptionData` does not know.
pub(crate) fn apply_option_id(world: &mut World, player_oid: i32, option_id: i32) {
    if world.data.options.get(option_id).is_some() {
        apply_option(world, player_oid, option_id);
    }
}

/// The two option ids of an inventory instance, empty when it isn't augmented.
fn option_ids_of(world: &World, player_oid: i32, item_object_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.by_object_id(item_object_id)
                .map(|it| (it.augment_option1, it.augment_option2))
        })
        .map(|(a, b)| [a, b].into_iter().filter(|&id| id != 0).collect())
        .unwrap_or_default()
}

/// `Options.apply(player)`: the skill halves, then the option's own effects —
/// stat modifiers as one passive buff, and (round 17) its `AttackTrait` /
/// `DefenceTrait` effects merged onto the wearer's trait tables, as Java's
/// `BuffInfo.initializeEffects` runs their `onStart`.
///
/// Java's `EffectList.addOption` keeps **one** info per option id: a second
/// apply of the same id replaces the first. The port used to push a second
/// passive buff (stats doubled while both items were worn). **J, fixed:** the
/// replaced Java info is only `setInUse(false)` — its `onExit` never runs, so a
/// trait option applied twice left one copy of its traits on the player for
/// good. Here the old copy is unmerged before the new one lands.
fn apply_option(world: &mut World, player_oid: i32, option_id: i32) {
    // `recalculateStats(true)`'s copy of the old maps.
    let before = crate::game_loop::character::player_info::stat_snapshot(world, player_oid);
    apply_option_effects(world, player_oid, option_id);
    close_recalculation(world, player_oid, option_id, before);
}

/// `player.getStat().recalculateStats(true)`, the last step of
/// `Options.apply` / `Options.remove`: the passive pump when the option
/// grants passive skills (the port's pump is only the passives'; the option's
/// own buff is already in or out), then `broadcastModifiedStats` with the
/// blocks of the stats that moved since `before`.
fn close_recalculation(
    world: &mut World,
    player_oid: i32,
    option_id: i32,
    before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) {
    let pumps = world
        .data
        .options
        .get(option_id)
        .is_some_and(|e| !e.passive_skills.is_empty());
    if pumps {
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives_since(
            world, player_oid, before,
        );
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world, player_oid, before,
        );
    }
}

/// [`apply_option`] up to its closing recalculation.
fn apply_option_effects(world: &mut World, player_oid: i32, option_id: i32) {
    // The skill halves run first and unconditionally: an option can grant an
    // active skill or a trigger while contributing no stats at all (1793
    // `<active_skill>` rows on this dist, and plenty of options carry nothing
    // else), so they must not sit behind the `has_effects` bail below.
    apply_option_skills(world, player_oid, option_id);

    let Some(entry) = world.data.options.get(option_id) else {
        return;
    };
    if !entry.has_effects() {
        return;
    }
    let effects = entry.effects.clone();
    let attack_traits = entry.attack_traits.clone();
    let defence_traits = entry.defence_traits.clone();
    drop_option_buff(world, player_oid, option_id);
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
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effector_oid: 0,
        in_use: true,
        hide_start_message: false,
        sub_level: 0,
        aura: false,
        effects,
    };
    with_stat_ctx(world, player_oid, |ctx| ctx.apply(buff));
    // `AttackTrait.onStart` / `DefenceTrait.onStart`.
    merge_attack_traits(world, player_oid, &attack_traits);
    merge_defence_traits(world, player_oid, &defence_traits);
    // MaxHp/MaxMp/MaxCp options don't reach `recalculate_stats`, which is why
    // the buff paths all follow up with this.
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

/// `EffectList.removeOption` for one option id: unmerge its traits
/// (`onExit`) and take its stat buff off. A no-op when the option is not on,
/// so the traits are never unmerged without having been merged.
fn drop_option_buff(world: &mut World, player_oid: i32, option_id: i32) {
    let skill_id = option_buff_id(option_id);
    let on = world
        .objects
        .get_component::<Buffs>(&player_oid)
        .is_some_and(|b| b.0.iter().any(|x| x.skill_id == skill_id));
    if !on {
        return;
    }
    if let Some(entry) = world.data.options.get(option_id) {
        let attack_traits = entry.attack_traits.clone();
        let defence_traits = entry.defence_traits.clone();
        remove_attack_traits(world, player_oid, &attack_traits);
        remove_defence_traits(world, player_oid, &defence_traits);
    }
    with_stat_ctx(world, player_oid, |ctx| ctx.remove(skill_id));
}

/// The option, when it gives any skill at all.
fn option_with_skills(world: &World, option_id: i32) -> Option<OptionEntry> {
    let entry = world.data.options.get(option_id)?;
    let skills = !entry.active_skills.is_empty()
        || !entry.passive_skills.is_empty()
        || !entry.triggers.is_empty();
    skills.then(|| entry.clone())
}

/// `Options.apply`'s skill half — the active and passive skills and the
/// activation (trigger) skills.
///
/// Java grants the actives with `addSkill(skill, false)`; the `false` is
/// `store`, so they never reach `character_skills`. That distinction is
/// load-bearing here, where the whole [`data::model::components::skills::SkillBook`]
/// is persisted: they go into [`OptionSkills`] instead.
///
/// The reuse-timestamp restore Java does alongside (`getSkillRemainingReuseTime`
/// → `addTimeStamp`/`disableSkill`) is a no-op here: this port keeps reuse
/// entries keyed by skill id in `Reuses` whether or not the skill is currently
/// known, so a cooldown already survives unequip/re-equip without being
/// re-armed. The `SkillCoolTime` Java sends whenever one of the granted skills
/// is active is sent (round 17), so the client redraws a cooldown still
/// running on a re-equipped weapon's skill.
fn apply_option_skills(world: &mut World, player_oid: i32, option_id: i32) {
    let Some(OptionEntry {
        active_skills: actives,
        passive_skills: passives,
        triggers,
        ..
    }) = option_with_skills(world, option_id)
    else {
        return;
    };
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for &(skill_id, level) in actives.iter().chain(&passives) {
            skills.grant(skill_id, level, 0);
        }
    }
    // `addSkill`'s `updateTimeStamp`: set by any active skill granted.
    let update_timestamp = actives.iter().chain(&passives).any(|&(id, level)| {
        world
            .data
            .skill_data
            .get(id, level)
            .is_some_and(crate::game_loop::items::item_skills::is_active)
    });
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
    // The passives pump in the caller's closing `recalculateStats(true)`.
    // Java sends it from inside `addSkill`, ahead of the closing skill list.
    if update_timestamp {
        crate::game_loop::items::item_skills::send_cool_time(world, player_oid);
    }
    refresh_skill_list(world, player_oid);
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
    let Some(OptionEntry {
        active_skills: actives,
        passive_skills: passives,
        triggers,
        ..
    }) = option_with_skills(world, option_id)
    else {
        return;
    };
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (skill_id, _) in actives.iter().chain(&passives) {
            skills.0.remove(skill_id);
        }
    }
    if !passives.is_empty() {
        // `removeSkill(skill, false, true)`: the pump buff goes with it (the
        // passive pump only manages buffs whose skill is still known). The
        // re-pump is the caller's closing `recalculateStats(true)`.
        with_stat_ctx(world, player_oid, |ctx| {
            for (skill_id, _) in &passives {
                ctx.remove(*skill_id);
            }
        });
    }
    if let Some(reg) = world
        .objects
        .get_component_mut::<OptionTriggers>(&player_oid)
    {
        for trigger in &triggers {
            reg.0.remove(&trigger.skill_id);
        }
    }
    refresh_skill_list(world, player_oid);
}
