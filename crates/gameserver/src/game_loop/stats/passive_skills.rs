//! Armor-conditioned passive skills — the `ConditionUsingItemType` (`<armorType>`)
//! effects on passive skills whose stat contribution depends on the worn armor.
//!
//! Java applies a passive skill's effects when it's learned (`Player.addSkill` →
//! `EffectList`) and re-checks each effect's condition on every stat recompute.
//! The only passives that reach the ported stat engine so far are the mystic
//! robe passives — **Spellcraft (163)** (`+50%` casting speed in a robe, `−50%`
//! in non-robe armor) and **Magician's Movement (118)** (`−20%` atk speed in
//! non-robe armor).
//!
//! Enter-world folds these in up front (`Player::from_char` →
//! [`data::model::equip_conditions::conditioned_passive_buffs`], so the first `UserInfo` already
//! carries them). This runs afterward, on every equip/unequip, to re-evaluate
//! the conditions as a robe is worn or removed — mirroring [`expertise`].
//! No-op when the applicable set is unchanged; sends the changed stats'
//! `UserInfo` blocks when it flips.

use crate::game_loop::world::World;
use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook};
use data::model::inventory::Inventory;
use data::model::skill::condition::SkillCondition;
use data::model::skill::effects::StatModifierEffect;

/// Re-derive the armor-conditioned passive buffs from the player's known
/// passives versus currently-worn gear and (re)apply them: Java's
/// `recalculateStats(true)`, ending in `broadcastModifiedStats` — a masked
/// `UserInfo` carrying only the blocks of the stats that moved (a robe swap
/// moving casting/attack speed sends the multiplier and stats blocks) and the
/// `CharInfo` to onlookers; nothing when no stat moved. Call after any
/// equip/unequip.
///
/// When the pump changed nothing no stat can have moved, so the diff (and the
/// servitor refresh it ends in) is skipped: this runs on every equip and, for
/// a Final Frenzy carrier, on every HP change.
pub(crate) fn refresh_conditioned_passives(world: &mut World, object_id: i32) {
    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    if recompute_conditioned_passives(world, object_id) {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world, object_id, before,
        );
    }
    // Java's stat update ends with `refreshExpertisePenalty`, which is how a
    // `CrystalGradeModify` passive coming or going moves the penalty. A no-op
    // when nothing changed.
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

/// [`refresh_conditioned_passives`] for a caller that already moved the stats
/// itself (an option or dye taking its pump buff away) before the re-pump:
/// `before` is its snapshot from ahead of that, so the diff covers both.
pub(crate) fn refresh_conditioned_passives_since(
    world: &mut World,
    object_id: i32,
    before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) {
    recompute_conditioned_passives(world, object_id);
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    // Java's stat update ends with `refreshExpertisePenalty`, which is how a
    // `CrystalGradeModify` passive coming or going moves the penalty. A no-op
    // when nothing changed.
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

/// The HP-conditioned half of the same mechanism —
/// `AbstractConditionalHpEffect`'s `ON_CREATURE_HP_CHANGE` listener, which
/// forces a stat recompute whenever `currentHpPercent <= hpPercent` flips.
///
/// Java attaches that listener per effect; the port calls this from the paths
/// that actually move a player's HP. The gate up front is what keeps it free
/// for everyone else: only **Final Frenzy (290)** and **Final Fortress (291)**
/// are learnable carriers on this dist, so for every other character this is a
/// single pass over the skill book with no allocation and no recompute.
/// A live buff with such an effect (Frenzy 176) is a carrier too.
///
/// The same goes for a passive gated on `RemainHpPer` (Wondrous Hunt Dye
/// 21366, Good/Bad of Life 22175, State of the Mind 22176). Java re-reads that
/// condition only when something else recalculates the stats: it has no HP
/// listener for the passive scope, so a passive meant for "below 30 % HP"
/// stays off as the bar drops until the next buff or equip change. That is a
/// stale-state bug, fixed here: the HP paths re-run the pump for a carrier, as
/// they do for Final Frenzy.
pub(crate) fn refresh_on_hp_change(world: &mut World, object_id: i32) {
    use data::model::skill::effects::SkillEffect;
    // The same paths are Java's `ON_CREATURE_HP_CHANGE` notifications.
    crate::game_loop::skills::effects::fire_hp_change_triggers(world, object_id);
    let carries = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .is_some_and(|book| {
            book.0.iter().any(|(&id, &level)| {
                world.data.skill_data.get(id, level).is_some_and(|s| {
                    s.effects
                        .iter()
                        .any(|e| matches!(e, SkillEffect::StatModifier(m) if m.hp_percent > 0))
                })
            })
        })
        || holds_passive_where(world, object_id, |s| {
            s.passive_conditions.iter().any(|c| {
                matches!(
                    c,
                    SkillCondition::RemainVital {
                        vital: data::model::skill::Vital::Hp,
                        ..
                    }
                )
            })
        })
        || holds_buff_where(world, object_id, |m| m.hp_percent > 0);
    if !carries {
        return;
    }
    refresh_conditioned_passives(world, object_id);
}

/// Java's `EffectList.updateEffectList` ends in `recalculateStats`, so every
/// buff that lands on or leaves a creature re-reads every passive's
/// `<passiveConditions>` — `OpCheckAbnormal` (Guardian Binding Cover 19249,
/// the Circlet Spirit Stone pair 35121/35122) most of all, and with it the
/// conditions whose own inputs have no recalculation of their own in Java
/// (`OpSocialClass`, `OpAlignment`, `CanUseInBattlefield`, a `TARGET` form
/// read off the selection).
///
/// Called from the two places a player's buff list changes (a buff landing,
/// a buff finishing), and from `remove_player_skill` — Java's `removeSkill`
/// recalculates too, which is how `OpCheckSkillList` (Momentum Master 10324
/// needs one of its listed attacks) turns a passive off when the skill it
/// names goes. Only a player who holds a passive with such a condition pays
/// for the re-pump: for everyone else this is one pass over the skill book,
/// the option grants and the clan grants, looking at each passive's condition
/// list, which is empty for all but a handful of skills.
///
/// The clan side also re-reads here on a clan-leader handover
/// (`force_new_leader`) and when clan or residence skills are taken away.
pub(crate) fn refresh_world_gated_passives(world: &mut World, object_id: i32) {
    if holds_passive_where(world, object_id, |s| {
        s.passive_conditions.iter().any(needs_world)
    }) {
        refresh_conditioned_passives(world, object_id);
    }
}

/// A passive condition the stat gate needs the world for — anything but the
/// equipment ones (re-read on every equip already) and `TargetMyParty`, which
/// [`crate::game_loop::skills::conditions::passive_stat_gate`] passes.
fn needs_world(c: &SkillCondition) -> bool {
    !matches!(
        c,
        SkillCondition::EquipWeapon { .. }
            | SkillCondition::HandedWeapon { .. }
            | SkillCondition::EquipShield
            | SkillCondition::EquipArmor { .. }
            | SkillCondition::EquipSigil
            | SkillCondition::TargetMyParty { .. }
    )
}

/// Whether `object_id` holds a skill `pred` picks out among the three sets the
/// pump manages: learned, an item / augment / soul crystal grant, or a clan /
/// residence / siege grant.
pub(crate) fn holds_passive_where(
    world: &World,
    object_id: i32,
    pred: impl Fn(&data::model::skill::Skill) -> bool,
) -> bool {
    let book = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .into_iter()
        .flat_map(|b| b.0.iter().map(|(&id, &level)| (id, level, 0)));
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .into_iter()
        .flat_map(|o| o.0.iter().map(|(&id, &level)| (id, level, o.sub_level(id))));
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .into_iter()
        .flat_map(|c| c.0.iter().map(|(&id, &level)| (id, level, 0)));
    book.chain(options)
        .chain(clan)
        .filter_map(|(id, level, sub)| {
            crate::game_loop::skills::skill_variant(world, id, level, sub)
        })
        .any(pred)
}

/// Re-derive the armor-conditioned passive contributions in place, **without**
/// sending any packet. Returns whether the applied set actually changed (so a
/// caller that will broadcast its own stat update — e.g. `set_level`'s
/// `UserInfo` on a delevel — doesn't send a redundant second one). Callers that
/// aren't already refreshing the client use [`refresh_conditioned_passives`].
pub(crate) fn recompute_conditioned_passives(world: &mut World, object_id: i32) -> bool {
    // `AddSkillBySkill.pump`, which Java runs on every recalc: it edits the
    // book the passive diff below reads.
    let book_changed = crate::game_loop::skills::added::refresh(world, object_id);
    // Rate-carrying passives (`MagicMpCost`/`Reuse`) live in their own tables,
    // not in `StatModifiers`, so they are rebuilt here rather than riding the
    // buff diff below — which returns early when the *stat* set is unchanged
    // and would skip them. Idempotent, so the extra calls cost nothing.
    crate::game_loop::skills::effects::refresh_passive_skill_rates(world, object_id);

    // --- read phase: the buffs that should be applied now, and the ones that
    // currently are (passive buffs whose skill is in the book, among the
    // option grants or among the clan grants — the expertise penalty buffs
    // 6209/6213 are none of these, so they're left alone). ---
    let Some(book) = world.objects.get_component::<SkillBook>(&object_id) else {
        return false;
    };
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return false;
    };
    let no_options = OptionSkills::default();
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .unwrap_or(&no_options);
    // Java keeps the clan, residence and siege skills in the same `_skills`
    // map (`addSkill(skill, false)`), so `recalculateStats` gates and pumps
    // them like any passive: Residence Guard / Dominion (32123/32124) count
    // for the clan leader only.
    let no_clan = ClanSkills::default();
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .unwrap_or(&no_clan);
    // `NightStatModify.pump` reads `GameTimeTaskManager.isNight()`: Shadow
    // Sense (294) grants its accuracy only at night.
    let night = data::model::game_time::is_night_at(world.now_millis());
    // `AbstractConditionalHpEffect` reads the live HP percentage, so this
    // recompute is also what turns Final Frenzy / Final Fortress on and off as
    // the bar crosses 30 %.
    let hp_percent = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&object_id)
        .map(|v| data::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp))
        .unwrap_or(100);
    // `checkConditions(PASSIVE, _creature, _creature.getTarget())`, every
    // condition kind, against the current selection.
    let target = crate::game_loop::skills::conditions::passive_target(world, object_id);
    let desired = data::model::equip_conditions::conditioned_passive_buffs(
        &world.data,
        book,
        &[(&options.0, Some(&options.1)), (&clan.0, None)],
        inventory,
        hp_percent,
        night,
        |skill| {
            crate::game_loop::skills::conditions::passive_stat_gate(world, object_id, target, skill)
        },
    );
    let desired_pairs: Vec<(i32, Vec<StatModifierEffect>)> = desired
        .iter()
        .map(|b| (b.skill_id, b.effects.clone()))
        .collect();

    let current: Vec<(i32, Vec<StatModifierEffect>)> =
        crate::game_loop::skills::effects::buffs_snapshot(world, object_id, |buff| {
            (buff.passive
                && (book.0.contains_key(&buff.skill_id)
                    || options.0.contains_key(&buff.skill_id)
                    || clan.0.contains_key(&buff.skill_id)))
            .then(|| (buff.skill_id, buff.effects.clone()))
        });
    if same_buff_set(&current, &desired_pairs) {
        // A raised skill still wants Java's `broadcastUserInfo`.
        return refold_conditioned_buffs(world, object_id) || book_changed;
    }

    // The universe to remove before re-adding: everything currently applied plus
    // everything now desired (so a passive that just lost all its effects, e.g.
    // a robe removed, still gets its stale buff dropped).
    let mut managed_ids: Vec<i32> = current.iter().map(|(id, _)| *id).collect();
    for b in &desired {
        if !managed_ids.contains(&b.skill_id) {
            managed_ids.push(b.skill_id);
        }
    }

    // --- apply phase: drop the managed passive buffs, re-add those that apply.
    // `remove_buff`/`apply_buff` rebuild the modifier maps from the remaining
    // buffs, composing with the expertise penalty buffs (distinct skill ids). ---
    let swapped = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        for &skill_id in &managed_ids {
            ctx.remove(skill_id);
        }
        for buff in desired {
            ctx.apply(buff);
        }
    });
    if swapped.is_none() {
        return false;
    }
    // Max HP/MP/CP live on a separate path from `recalculate_stats` (they are
    // cached on `Vitals`/`PlayerVitals` rather than derived per read), so a
    // passive carrying `MaxHp`/`MaxMp`/`MaxCp` only reaches the bar through
    // this call — the same follow-up `apply_skill_effects` and the clan-skill
    // pump already make. Without it the modifier sits in `StatModifiers`
    // unnoticed until some *other* recompute folds it in, which is how a
    // cursed weapon's `+MaxCp` first appeared at the moment the curse *ended*.
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
    true
}

/// The live buffs' half: Java tests an effect's conditions in its `pump`, on
/// every recalculation, so Rage 94 gives its bonus only while a fitting weapon
/// is in hand and Frenzy 176 only at low HP. Returns whether there was such a
/// buff to fold again.
fn refold_conditioned_buffs(world: &mut World, object_id: i32) -> bool {
    if !holds_buff_where(world, object_id, |m| {
        m.armor_condition != 0 || m.weapon_condition != 0 || m.two_handed || m.hp_percent > 0
    }) {
        return false;
    }
    crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| ctx.rebuild());
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
    true
}

/// Whether a live buff in use has an effect `pred` picks out.
fn holds_buff_where(
    world: &World,
    object_id: i32,
    pred: impl Fn(&StatModifierEffect) -> bool,
) -> bool {
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)
        .is_some_and(|buffs| {
            buffs
                .0
                .iter()
                .any(|b| b.in_use && !b.passive && b.effects.iter().any(&pred))
        })
}

/// Order-insensitive equality of two `(skill_id, effects)` buff sets.
fn same_buff_set(
    a: &[(i32, Vec<StatModifierEffect>)],
    b: &[(i32, Vec<StatModifierEffect>)],
) -> bool {
    a.len() == b.len() && a.iter().all(|entry| b.contains(entry))
}
