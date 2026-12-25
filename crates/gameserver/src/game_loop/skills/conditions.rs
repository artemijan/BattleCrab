//! Skill conditions — Java `Skill.checkCondition` / `checkConditions`
//! (`handlers/skillconditionhandlers/*`), PLAN_G34_SKILL_PARITY.md §S1.
//!
//! Before this module the port enforced exactly **one** skill condition
//! (`OpExistNpc`, inline in [`super::cast`]) and ignored the rest, so 215 of the
//! 758 learnable skills on this dist fired where Java would have refused them:
//! bow skills cast bare-handed, force skills with no charges, party-only skills
//! on strangers, resurrections on the living.
//!
//! # Java's shape, and where it is checked
//!
//! `Player.useMagic` resolves the target *first*, then calls
//! `skill.checkCondition(caster, target)`, which:
//!
//! 1. lets a fake player, or a GM (unless `GMSkillRestriction`), through
//!    unconditionally;
//! 2. refuses a **bad** skill cast while mounted, unless the skill is on
//!    `MountEnabledSkillList`;
//! 3. evaluates `GENERAL` then `TARGET`, stopping at the first failure;
//! 4. on failure sends `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS` — **except**
//!    when the caster targeted themselves with a bad skill, which is silent.
//!
//! Individual handlers may send their *own* message first (the transform family
//! is the loudest), and Java sends **both**: the specific one, then the generic
//! one. The port previously sent only the specific one from its inline
//! transform block, which is why folding that block in here changes two tests.
//!
//! # Fail-open is still the default for unported names
//!
//! A `<condition>` whose name has no [`SkillCondition`] variant never reaches
//! this module — `build_condition` drops it at parse time and `SkillGaps`
//! records it. That is deliberate: turning an unimplemented condition into a
//! refusal would break more than it fixes. The census test is what stops the
//! remainder from being forgotten.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::abnormal::flags_of;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{clans, helpers};
use crate::model::components;
use crate::model::skill;

use crate::model::Player;

use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::skill::effect_flag::BLOCK_RESURRECTION;

use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// Java's `MountType` ordinals as the port stores them on `Player.mount_type`.
const MOUNT_STRIDER: u8 = 1;
const MOUNT_WYVERN: u8 = 2;

/// A refused cast: the extra line the failing condition sends on its own
/// behalf, ahead of the generic "cannot be used due to unsuitable terms".
/// `None` means the generic message is the only one — Java's silent handlers.
pub(crate) struct Refusal(pub Option<RefusalLine>);

/// Most handlers send a `SystemMessageId`; a couple use Java's plain
/// `player.sendMessage`, which is a `S1_2` system message carrying a literal
/// string.
pub(crate) enum RefusalLine {
    Sm(i16),
    /// A `SystemMessageId` whose one parameter is a player's name (`addPcName`).
    SmPc(i16, String),
    Text(&'static str),
    /// Several lines, in order (`OpSweeper`'s full inventory sends two).
    Lines(Vec<RefusalLine>),
}

fn send_refusal_line(world: &World, client_id: u32, line: &RefusalLine) {
    match line {
        RefusalLine::Sm(sm) => helpers::send_sm_bare_to_client(world, client_id, *sm),
        RefusalLine::SmPc(sm, name) => helpers::send_sm_to_client(
            world,
            client_id,
            *sm,
            &[server_packets::SmParam::PlayerName(name.clone())],
        ),
        RefusalLine::Text(text) => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_2,
            &[server_packets::SmParam::Text((*text).into())],
        ),
        RefusalLine::Lines(lines) => {
            for l in lines {
                send_refusal_line(world, client_id, l);
            }
        }
    }
}

/// Java `Skill.checkCondition(caster, target)`: GENERAL then TARGET, first
/// failure wins. `target_oid` is the **resolved** cast target, so this must run
/// after target resolution, exactly where `Player.useMagic` calls it.
///
/// Returns `Ok(())` when the cast may proceed.
pub(crate) fn check_cast(
    world: &World,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
) -> Result<(), Refusal> {
    // Java: `creature.isFakePlayer() || (creature.isGM() &&
    // !Config.GM_SKILL_RESTRICTION)`: a fake player is bound by no condition.
    //
    // `GM_SKILL_RESTRICTION` is **True** in this dist's `General.ini`, which is
    // precisely the value that *stops* a GM being exempt.
    if crate::game_loop::npc::fake_player::is_fake(world, caster_oid) {
        return Ok(());
    }
    if world
        .objects
        .get_component::<Player>(&caster_oid)
        .is_some_and(|p| p.is_gm(&world.data))
        && !world.cfg.general.gm_skill_restriction
    {
        return Ok(());
    }
    // `isMounted() && isBad()` — a mounted player may not cast an offensive
    // skill. Java exempts `MountEnabledSkillList`, which is built from
    // `Config.LIST_MOUNT_ENABLED_SKILLS`; that key is absent from this dist's
    // config, so the list is empty and no skill is exempt.
    if skill.is_bad()
        && world
            .objects
            .get_component::<Player>(&caster_oid)
            .is_some_and(Player::is_mounted)
    {
        return Err(Refusal(None));
    }
    for cond in skill
        .conditions
        .iter()
        .chain(skill.target_conditions.iter())
    {
        eval(world, caster_oid, skill, target_oid, cond)?;
    }
    Ok(())
}

/// `skill.checkConditions(SkillConditionScope.GENERAL, caster, target)`: the
/// GENERAL block alone, with no GM exemption, mount gate or message.
pub(crate) fn general_conditions_pass(
    world: &World,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
) -> bool {
    skill
        .conditions
        .iter()
        .all(|cond| eval(world, caster_oid, skill, target_oid, cond).is_ok())
}

/// `checkConditions(PASSIVE, creature, target)` — whether a passive skill's
/// stat modifiers count right now.
///
/// Java evaluates the PASSIVE scope from `CreatureStat.recalculateStats`
/// (`checkConditions(PASSIVE, _creature, _creature.getTarget())`, line 995) for
/// the stat pump, and with `(player, player)` from the item-skill grants in
/// `Inventory`/`Item`. So `target` is the creature's current selection for the
/// pump ([`passive_target`]) and the creature itself for an item grant. Every
/// condition goes through the same per-condition [`eval`] the cast path uses,
/// as Java's one handler serves both scopes.
///
/// The one condition that does not: Inner Rhythm (428) declares
/// `TargetMyParty` in a passive block. Java's `TargetMyPartySkillCondition`
/// answers it against the selection, so in Java the −10 % song/dance MP
/// discount is on only while a party member (or, with `includeMe`, oneself) is
/// selected at the last recalculation, and off with nothing selected.
///
/// Not reproduced: the condition is the *only* thing standing between Inner
/// Rhythm and the −10 % song/dance MP discount its own description promises,
/// on a skill players train for. A party condition on a passive block is a
/// datapack artefact of Java evaluating party conditions with no party
/// context, not a deliberate switch-off — reproducing it would make an
/// advertised bonus flicker with the player's selection to match what is
/// plainly a Java-side accident. So it passes here (J, fixed).
///
/// Cost: `passive_conditions` is empty on all but 84 skills of this dist, so
/// for nearly every passive this is a test of an empty slice; the carriers
/// pay one [`eval`] per condition, each a component read or two.
pub(crate) fn passive_stat_gate(
    world: &World,
    creature: i32,
    target: i32,
    skill: &skill::Skill,
) -> bool {
    skill.passive_conditions.iter().all(|c| {
        matches!(c, skill::condition::SkillCondition::TargetMyParty { .. })
            || eval(world, creature, skill, target, c).is_ok()
    })
}

/// `creature.getTarget()` as the pump hands it to [`passive_stat_gate`]: the
/// current selection, `0` for none.
pub(crate) fn passive_target(world: &World, creature: i32) -> i32 {
    crate::game_loop::combat::target::current(world, creature).unwrap_or(0)
}

/// The world-less half of [`passive_stat_gate`], for the one caller that runs
/// before the creature is in the world: `Player::from_char`'s first stat fold
/// (`model::player_load`). It answers the equipment conditions, the only ones
/// an `Inventory` can, and passes the rest; enter-world's
/// `refresh_conditioned_passives` re-runs the full gate before the player
/// acts, so a passive this lets through is taken off there if its other
/// conditions fail.
pub(crate) fn passive_equipment_gate(
    skill: &skill::Skill,
    inventory: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> bool {
    skill.passive_conditions.iter().all(|c| match c {
        skill::condition::SkillCondition::EquipWeapon { mask } => {
            weapon_mask_of(inventory, items).is_some_and(|(equipped, _)| equipped & mask != 0)
        }
        skill::condition::SkillCondition::HandedWeapon { mask, two_handed } => {
            weapon_mask_of(inventory, items)
                .is_some_and(|(equipped, lr)| equipped & mask != 0 && lr == *two_handed)
        }
        skill::condition::SkillCondition::EquipShield => {
            inventory.paperdoll_item_id(PaperdollSlot::LHand) != 0
                && items.armor_type(inventory.paperdoll_item_id(PaperdollSlot::LHand))
                    == crate::data::item_data::kinds::ArmorType::Shield
        }
        skill::condition::SkillCondition::EquipArmor { mask } => {
            wears_armor_of(inventory, items, *mask)
        }
        skill::condition::SkillCondition::EquipSigil => holds_sigil(inventory, items),
        _ => true,
    })
}

/// Send the refusal Java sends: the condition's own message (if any), then the
/// generic one, then `ActionFailed`.
pub(crate) fn send_refusal(
    world: &World,
    client_id: u32,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
    refusal: &Refusal,
) {
    send_refusal_lines(world, client_id, caster_oid, skill, target_oid, refusal);
    helpers::send_action_failed(world, client_id);
}

/// What `Skill.checkCondition` itself sends on a refusal: the condition's own
/// message (if any), then the generic one. `ActionFailed` is the casting
/// path's addition, so a trigger cast (`SkillCaster.triggerCast`) sends only
/// this.
///
/// The generic message is suppressed when the caster aimed a **bad** skill at
/// themselves — Java's `!((creature == object) && isBad())` guard, which exists
/// so the AoE-on-self resolution of an offensive skill doesn't spam the caster.
///
/// J, fixed: `OpResurrection` (on a living target), `BuildCamp` and
/// `PossessHolything` send `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS`
/// themselves and `checkCondition` sends it again, so Java shows the line
/// twice. The port sends it once.
pub(crate) fn send_refusal_lines(
    world: &World,
    client_id: u32,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
    refusal: &Refusal,
) {
    if let Some(line) = &refusal.0 {
        send_refusal_line(world, client_id, line);
    }
    if !(caster_oid == target_oid && skill.is_bad()) {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            // `Skill.checkCondition`'s `sm.addSkillName(_id)`: the id-only
            // overload, level 1.
            &[server_packets::SmParam::SkillName {
                id: skill.id,
                level: 1,
                sub_level: 0,
            }],
        );
    }
}

/// Evaluate one condition on its own — the dispatcher's per-condition step,
/// exposed so a test can exercise a single gate without building a `Skill`
/// around it. `eval` ignores the skill argument for every condition this
/// helper is used with.
#[cfg(test)]
pub(crate) fn check_for_test(
    world: &World,
    caster: i32,
    target: i32,
    conds: &[skill::condition::SkillCondition],
) -> bool {
    let skill = skill::Skill::default();
    conds
        .iter()
        .all(|c| eval(world, caster, &skill, target, c).is_ok())
}

fn eval(
    world: &World,
    caster: i32,
    skill: &skill::Skill,
    target: i32,
    cond: &skill::condition::SkillCondition,
) -> Result<(), Refusal> {
    let ok = |b: bool| if b { Ok(()) } else { Err(Refusal(None)) };
    match cond {
        // ---- equipment ---------------------------------------------------
        skill::condition::SkillCondition::EquipWeapon { mask } => {
            ok(weapon_mask(world, caster).is_some_and(|(equipped, _)| equipped & mask != 0))
        }
        skill::condition::SkillCondition::EquipShield => ok(has_shield(world, caster)),
        // Java returns on the **first** type match instead of continuing the
        // loop, so a listed weapon held in the wrong number of hands fails
        // rather than falling through to another entry. With a mask the two
        // are equivalent: match the type, then test the hand count.
        skill::condition::SkillCondition::HandedWeapon { mask, two_handed } => {
            ok(weapon_mask(world, caster)
                .is_some_and(|(equipped, lr_hand)| equipped & mask != 0 && lr_hand == *two_handed))
        }
        // ---- caster resources --------------------------------------------
        skill::condition::SkillCondition::Encumbered {
            weight_percent,
            slots_percent,
        } => ok(free_percent(world, caster)
            .is_some_and(|(slots, weight)| slots >= *slots_percent && weight >= *weight_percent)),
        skill::condition::SkillCondition::RemainVital {
            vital,
            amount,
            percent,
            affect,
        } => {
            let subject = match affect {
                skill::AffectType::Caster => Some(caster),
                skill::AffectType::Target => Some(target).filter(|t| *t != 0),
                // Java's switch covers CASTER and TARGET only and falls
                // through to `return false`, so BOTH refuses outright.
                skill::AffectType::Both => None,
            };
            ok(subject.is_some_and(|oid| {
                vital_percent(world, oid, *vital).is_some_and(|cur| percent.test(cur, *amount))
            }))
        }
        skill::condition::SkillCondition::EnergySaved { amount } => {
            ok(charges(world, caster) >= *amount)
        }
        skill::condition::SkillCondition::CanBookmarkAddSlot { slots } => {
            if helpers::player(world, caster).is_none() {
                ok(false)
            } else if crate::game_loop::character::bookmarks::slots(world, caster) + slots
                > crate::game_loop::character::bookmarks::MAX_SLOTS
            {
                Err(Refusal(Some(RefusalLine::Sm(
                    sm_ids::YOUR_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_REACHED_ITS_MAXIMUM_LIMIT,
                ))))
            } else {
                Ok(())
            }
        }
        skill::condition::SkillCondition::SoulSaved { amount } => {
            ok(helpers::player(world, caster).is_some_and(|p| p.souls >= *amount))
        }
        // Java's `isPlayable() && asPlayer().getChargedSouls() < MAX_SOULS`; a
        // summon's `asPlayer()` is null there, so only a player can pass.
        skill::condition::SkillCondition::SoulMax => ok(helpers::player(world, caster)
            .is_some_and(|p| {
                p.souls < crate::game_loop::skills::effects::souls::max_souls(world, caster)
            })),
        // The inverse, and the one with its own message: refuse *at* the cap.
        skill::condition::SkillCondition::EnergyMax { amount } => {
            if charges(world, caster) >= *amount {
                Err(Refusal(Some(RefusalLine::Sm(
                    sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY,
                ))))
            } else {
                Ok(())
            }
        }
        // ---- caster state -------------------------------------------------
        skill::condition::SkillCondition::CanEscape => {
            ok(!super::abnormal::cannot_escape(world, caster))
        }
        skill::condition::SkillCondition::InsideSiegeZone => {
            ok(in_active_siege_zone(world, caster))
        }
        skill::condition::SkillCondition::NotInUnderwater => ok(
            !crate::game_loop::space::zones::has_zone_flag(world, caster, ZoneKind::Water),
        ),
        skill::condition::SkillCondition::Mounted { kind } => {
            let want = match kind {
                skill::MountKind::Strider => MOUNT_STRIDER,
                skill::MountKind::Wyvern => MOUNT_WYVERN,
            };
            ok(helpers::player(world, caster).is_some_and(|p| p.mount_type == want))
        }
        skill::condition::SkillCondition::CheckSex { is_female } => {
            ok(helpers::player(world, caster).is_some_and(|p| p.is_female == *is_female))
        }
        skill::condition::SkillCondition::SocialClass { social_class } => {
            ok(helpers::player(world, caster).is_some_and(|p| {
                if p.clan_id == 0 {
                    return false;
                }
                let leader = is_clan_leader(world, p);
                // `-1` means leader-only; otherwise a leader passes anyway.
                leader || (*social_class != -1 && p.pledge_type >= *social_class)
            }))
        }
        skill::condition::SkillCondition::CheckLevel { min, max, affect } => {
            let subject = match affect {
                skill::AffectType::Caster => Some(caster),
                // Java's TARGET leg requires a **player**, unlike the vital one.
                skill::AffectType::Target => Some(target).filter(|t| is_player(world, *t)),
                skill::AffectType::Both => None,
            };
            ok(subject
                .and_then(|oid| helpers::level_of(world, oid))
                .is_some_and(|lvl| lvl >= *min && lvl <= *max))
        }
        skill::condition::SkillCondition::CanTransform { transform_id } => {
            can_transform(world, caster, *transform_id)
        }
        skill::condition::SkillCondition::CanSummon => {
            ok(can_summon(world, caster)).and_then(|()| not_on_air_ship(world, caster))
        }
        skill::condition::SkillCondition::CanSummonPet => can_summon_pet(world, caster),
        // `caster.isPlayer() && !isSubClassActive()`.
        skill::condition::SkillCondition::OpMainjob => {
            ok(helpers::player(world, caster).is_some_and(|p| p.class_index == 0))
        }
        // `transformId > 0 ? getTransformationId() != transformId : !isTransformed()`.
        // Only a player transforms, so any other caster passes.
        skill::condition::SkillCondition::CannotUseInTransform { transform_id } => {
            ok(helpers::player(world, caster).is_none_or(|p| {
                if *transform_id > 0 {
                    p.transform_id != *transform_id
                } else {
                    p.transform_id == 0
                }
            }))
        }
        skill::condition::SkillCondition::OpPledge { level } => ok(helpers::player(world, caster)
            .and_then(|p| world.clans.get(&p.clan_id))
            .is_some_and(|c| c.level >= *level)),
        skill::condition::SkillCondition::OpCheckResidence {
            residence_ids,
            is_within,
        } => ok(check_residence(world, caster, residence_ids, *is_within)),
        // Java adds `isAlikeDead` and checks `inObserverMode` twice; the
        // duplicate is dropped, the rest is the summon gate minus teleporting.
        skill::condition::SkillCondition::OpNeedAgathion => ok(world
            .objects
            .get_component::<crate::model::Player>(&caster)
            .is_some_and(|p| p.agathion_id != 0)),
        // `isPlayer() && !isAlikeDead() && !inObserverMode() && !isMounted()
        // && !isSpawnProtected() && !isTeleportProtected()` — not the servitor
        // gate: no `isTeleporting` leg. Teleport protection is 0 on this dist.
        skill::condition::SkillCondition::CanSummonCubic => ok(helpers::player(world, caster)
            .is_some_and(|p| !p.is_mounted())
            && !helpers::is_alike_dead(world, caster)
            && !in_observer_mode(world, caster)
            && !crate::game_loop::combat::spawn_protection::is_protected(world, caster)),
        skill::condition::SkillCondition::OpSweeper => op_sweeper(world, caster, target),
        skill::condition::SkillCondition::TargetMyMentee => {
            ok(world.objects.has_component::<crate::model::Player>(&target)
                && world.mentoring.is_pair(caster, target))
        }
        skill::condition::SkillCondition::CanSummonSiegeGolem => {
            can_summon_siege_golem(world, caster)
        }
        skill::condition::SkillCondition::BuildCamp => build_camp(world, caster),
        // ---- the narrow ones (PLAN_G34: the off-chronicle tail) -----------
        skill::condition::SkillCondition::Constant { passes } => ok(*passes),
        // `caster.getInstanceWorld()` of this template.
        skill::condition::SkillCondition::Instantzone { instance_id } => ok(world
            .instances
            .get(helpers::instance_of(world, caster))
            .is_some_and(|i| i.template_id == *instance_id)),
        skill::condition::SkillCondition::NotInstantzone => {
            ok(helpers::instance_of(world, caster) == 0)
        }
        skill::condition::SkillCondition::NotOnAirShip => ok(is_player(world, caster)
            && !crate::game_loop::space::airships::in_air_ship(world, caster)),
        skill::condition::SkillCondition::CheckAbnormal {
            abnormal_type,
            level,
            has_abnormal,
            affect,
        } => {
            // CASTER reads the caster; TARGET needs a creature target; BOTH
            // falls out of Java's switch to `return false`.
            let subject = match affect {
                skill::AffectType::Caster => Some(caster),
                skill::AffectType::Target => Some(target).filter(|t| *t != 0),
                skill::AffectType::Both => None,
            };
            ok(subject.is_some_and(|oid| {
                has_abnormal_at_least(world, oid, abnormal_type, *level) == *has_abnormal
            }))
        }
        skill::condition::SkillCondition::CheckClass {
            class_id,
            affect,
            is_within,
        } => {
            let is_class = |oid: i32| {
                helpers::player(world, oid).map(|p| *is_within == (Some(p.class_id) == *class_id))
            };
            ok(match affect {
                skill::AffectType::Caster => is_class(caster) == Some(true),
                // `(target != null) && !target.isPlayer()` → the acting
                // player's class: a summon's owner, in practice.
                skill::AffectType::Target => {
                    crate::game_loop::servitor::owner_of(world, target).and_then(is_class)
                        == Some(true)
                }
                skill::AffectType::Both => false,
            })
        }
        skill::condition::SkillCondition::CheckClassList {
            class_ids,
            affect,
            is_within,
        } => {
            let subject = match affect {
                skill::AffectType::Caster => Some(caster),
                skill::AffectType::Target => Some(target).filter(|t| *t != 0),
                skill::AffectType::Both => None,
            };
            ok(subject
                .and_then(|oid| helpers::player(world, oid))
                .is_some_and(|p| class_ids.contains(&p.class_id) == *is_within))
        }
        skill::condition::SkillCondition::CheckSkillList { skill_ids, affect } => {
            let knows_any = |oid: i32| skill_ids.iter().any(|id| knows_skill(world, oid, *id));
            ok(match affect {
                skill::AffectType::Caster => knows_any(caster),
                skill::AffectType::Target => {
                    crate::game_loop::servitor::owner_of(world, target).is_some_and(knows_any)
                }
                skill::AffectType::Both => false,
            })
        }
        skill::condition::SkillCondition::CheckCastRange { distance } => {
            ok(far_enough_and_visible(world, caster, target, *distance))
        }
        skill::condition::SkillCondition::Blink { angle, range } => {
            ok(can_blink(world, caster, *angle, *range))
        }
        skill::condition::SkillCondition::NotOlympiad => {
            ok(is_player(world, caster) && !world.olympiad.is_in_mode(caster))
        }
        skill::condition::SkillCondition::NotCursed => {
            ok(helpers::player(world, caster).is_some_and(|p| p.cursed_weapon_equipped_id == 0))
        }
        skill::condition::SkillCondition::PkCount { affect } => {
            let subject = match affect {
                skill::AffectType::Caster => Some(caster),
                skill::AffectType::Target => Some(target).filter(|t| *t != 0),
                skill::AffectType::Both => None,
            };
            ok(subject
                .and_then(|oid| helpers::player(world, oid))
                .is_some_and(|p| p.pk_kills > 0))
        }
        skill::condition::SkillCondition::TargetMyPledge => {
            let clan = clans::clan_of_or_zero(world, caster);
            ok(is_player(world, target)
                && clan != 0
                && clan == clans::clan_of_or_zero(world, target))
        }
        skill::condition::SkillCondition::PeaceZone { inside } => {
            ok(crate::game_loop::space::zones::in_zone(world, caster, ZoneKind::Peace) == *inside)
        }
        skill::condition::SkillCondition::EquipItem { item_ids, affect } => {
            let wears = |oid: i32| wears_any(world, oid, item_ids);
            let target_player = is_player(world, target);
            ok(match affect {
                skill::AffectType::Caster => wears(caster),
                skill::AffectType::Target => target_player && wears(target),
                skill::AffectType::Both => target_player && wears(target) && wears(caster),
            })
        }
        // `(target == null) || !target.isPlayer() || storeType == NONE`.
        skill::condition::SkillCondition::TargetNoPrivateStore => {
            ok(helpers::player(world, target).is_none_or(|p| p.store_type == 0))
        }
        skill::condition::SkillCondition::HaveSummon => {
            ok(crate::game_loop::servitor::first_servitor(world, caster).is_some())
        }
        skill::condition::SkillCondition::NeedSummonOrPet { npc_ids } => {
            ok(crate::game_loop::servitor::pet_of(world, caster)
                .into_iter()
                .chain(crate::game_loop::servitor::servitors_of(world, caster))
                .any(|oid| npc_ids.contains(&template_id_of(world, oid))))
        }
        // `caster.getSummonedNpcs()` — the NPCs a `SummonNpc` effect spawned
        // for this caster, which carry a `SummonerRef` back to them.
        skill::condition::SkillCondition::HaveSummonedNpc { npc_id } => {
            ok(world.npcs_with_id(*npc_id).iter().any(|oid| {
                world
                    .objects
                    .get_component::<components::summons::SummonerRef>(oid)
                    .is_some_and(|s| s.0 == caster)
            }))
        }
        skill::condition::SkillCondition::Subjob => {
            ok(helpers::player(world, caster).is_some_and(|p| p.class_index != 0))
        }
        skill::condition::SkillCondition::AffectedBySkill {
            skill_id,
            skill_level,
        } => ok(world
            .objects
            .get_component::<components::skills::Buffs>(&caster)
            .is_some_and(|b| {
                b.0.iter().any(|e| {
                    e.skill_id == *skill_id && (*skill_level <= 0 || e.skill_level >= *skill_level)
                })
            })),
        // `getBuffInfoBySkillId` → none, or below `skill_level` when set.
        skill::condition::SkillCondition::NotAffectedBySkill {
            skill_id,
            skill_level,
        } => ok(world
            .objects
            .get_component::<components::skills::Buffs>(&caster)
            .and_then(|b| b.0.iter().find(|e| e.skill_id == *skill_id))
            .is_none_or(|e| *skill_level > 0 && e.skill_level < *skill_level)),
        skill::condition::SkillCondition::CheckCrtEffect => {
            ok(crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.ex_crt_effect))
        }
        // `castleSiege.isInProgress() && castle.getZone().isInsideZone(caster)`.
        // Any listed residence counts, not only the first running siege
        // found at the spot.
        skill::condition::SkillCondition::InSiege { residence_ids } => {
            ok(maybe_position(world, caster).is_some_and(|pos| {
                world
                    .data
                    .zone_data
                    .siege_residences_at(pos.x, pos.y, pos.z)
                    .any(|id| {
                        residence_ids.contains(&id)
                            && world.sieges.get(&id).is_some_and(|s| s.in_progress)
                    })
            }))
        }
        skill::condition::SkillCondition::EquipArmor { mask } => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .is_some_and(|inv| wears_armor_of(inv, &world.data.item_data, *mask))),
        skill::condition::SkillCondition::EquipSigil => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .is_some_and(|inv| holds_sigil(inv, &world.data.item_data))),
        skill::condition::SkillCondition::EquippedCloakEnchant { amount } => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .and_then(|inv| inv.paperdoll_item(PaperdollSlot::Cloak))
            .is_some_and(|cloak| cloak.enchant_level >= *amount)),
        skill::condition::SkillCondition::ChangeWeapon => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .map(|inv| inv.paperdoll_item_id(PaperdollSlot::RHand))
            .and_then(|id| world.data.item_data.get(id))
            .is_some_and(|t| t.change_weapon_id != 0)
            && !helpers::has_item_request(world, caster)),
        // `CanSummonMultiSkillCondition`: one servitor that costs no points
        // (an ordinary `Summon`) refuses, so does a fifth, then the usual
        // summon gate, the airship (the one refusal with a line) and the
        // points cap.
        skill::condition::SkillCondition::CanSummonMulti { summon_points } => {
            let servitors = crate::game_loop::servitor::servitors_of(world, caster).len();
            let used = crate::game_loop::servitor::summon_points_used(world, caster);
            ok(can_summon(world, caster) && !(servitors == 1 && used == 0) && servitors <= 4)
                .and_then(|()| not_on_air_ship(world, caster))
                .and_then(|()| {
                    ok(used + *summon_points
                        <= crate::game_loop::servitor::max_summon_points(world, caster))
                })
        }
        skill::condition::SkillCondition::VitalityRoom { amount } => ok(is_player(world, caster)
            && crate::game_loop::character::vitality::vitality_points(world, caster) + *amount
                <= crate::model::MAX_VITALITY_POINTS),
        skill::condition::SkillCondition::CanRefuelAirship { amount } => ok(
            crate::game_loop::space::clan_airships::can_refuel(world, caster, *amount),
        ),
        skill::condition::SkillCondition::PossessHolything => {
            possess_holything(world, caster, skill, target)
        }
        skill::condition::SkillCondition::CheckFlag => check_flag(world, caster, target),
        skill::condition::SkillCondition::CallPc => call_pc(world, caster, target),
        skill::condition::SkillCondition::CanUntransform => can_untransform(world, caster),
        // ---- target state --------------------------------------------------
        skill::condition::SkillCondition::TargetPc => ok(is_player(world, target)),
        skill::condition::SkillCondition::TargetRace { race } => {
            ok(race_of(world, target) == Some(*race))
        }
        skill::condition::SkillCondition::TargetMyParty { include_me } => {
            ok(target_in_my_party(world, caster, target, *include_me))
        }
        skill::condition::SkillCondition::ConsumeBody => {
            if is_consumable_corpse(world, target) {
                Ok(())
            } else {
                Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))))
            }
        }
        skill::condition::SkillCondition::Unlock => {
            ok(is_door(world, target) || is_chest(world, target))
        }
        skill::condition::SkillCondition::Resurrection => resurrection(world, caster, target),
        skill::condition::SkillCondition::SkillAcquire {
            skill_id,
            has_learned,
        } => ok(target != 0 && knows_skill(world, target, *skill_id) == *has_learned),
        // `OpSkill` — the *caster's* own book, and the level must match
        // exactly. The negative form is "not at that level", not "absent", so
        // an Ancient Book stays usable at every level below the one it grants.
        skill::condition::SkillCondition::SkillKnown {
            skill_id,
            skill_level,
            has_learned,
        } => {
            let at_level = world
                .objects
                .get_component::<components::skills::SkillBook>(&caster)
                .and_then(|b| b.0.get(skill_id).copied())
                == Some(*skill_level);
            ok(at_level == *has_learned)
        }
        // ---- residences ----------------------------------------------------
        skill::condition::SkillCondition::Home { residence } => {
            ok(owns_residence(world, caster, *residence))
        }
        // ---- target identity -----------------------------------------------
        skill::condition::SkillCondition::TargetDoor { door_ids } => {
            ok(is_door(world, target) && door_ids.contains(&template_id_of(world, target)))
        }
        // Java re-reads `caster.getTarget()` here for a player caster rather
        // than trusting the resolved target — for a `SELF` skill like Nectar
        // (2005) those are different objects, and it is the *selection* the
        // condition is about.
        skill::condition::SkillCondition::TargetNpc { npc_ids } => {
            let actual = if is_player(world, caster) {
                crate::game_loop::combat::target::current(world, caster)
            } else {
                Some(target)
            };
            ok(actual.is_some_and(|t| {
                (is_npc(world, t) || is_door(world, t))
                    && npc_ids.contains(&template_id_of(world, t))
            }))
        }
        skill::condition::SkillCondition::Companion { kind } => ok(match kind {
            skill::condition::CompanionKind::Pet => is_pet(world, target),
            // `caster.getServitor(target.getObjectId()) != null` — *my*
            // servitor, not merely any summon.
            skill::condition::CompanionKind::MySummon => {
                super::super::servitor::servitors_of(world, caster).contains(&target)
            }
        }),
        // `OpAlignment` — `LAWFUL` is reputation >= 0, `CHAOTIC` below it. The
        // `TARGET` form requires an actual player; a monster fails it.
        skill::condition::SkillCondition::Alignment { affect, chaotic } => {
            let test = |oid: i32| {
                world
                    .objects
                    .get_component::<Player>(&oid)
                    .is_some_and(|p| (p.reputation < 0) == *chaotic)
            };
            ok(match affect {
                skill::AffectType::Caster => test(caster),
                skill::AffectType::Target => is_player(world, target) && test(target),
                // Java's switch has no `BOTH` case and falls out to `false`.
                skill::AffectType::Both => false,
            })
        }
        // ---- the pre-G34 hold-out -------------------------------------------
        skill::condition::SkillCondition::ExistNpc(c) => {
            let found = super::cast::op_exist_npc_around(world, caster, c);
            ok(if found { c.is_around } else { !c.is_around })
        }
    }
}

/// `CastleManager.getCastleByOwner(clan)` / `ClanHallData.getClanHallByClan`
/// / `FortManager.getFortByOwner` — [`SkillCondition::Home`]'s three arms.
///
/// Ownership only: Java's `OpHome` does **not** accept the siege-defender
/// fallback that `getTeleToLocation` allows, so a defender who owns no castle
/// is refused the blessed scroll even while standing on the ground it would
/// have sent them to.
fn owns_residence(world: &World, caster: i32, residence: skill::condition::ResidenceType) -> bool {
    use crate::model::skill::condition::ResidenceType;
    let Some(clan_id) = clans::clan_of(world, caster) else {
        return false;
    };
    match residence {
        ResidenceType::Castle => world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0),
        ResidenceType::ClanHall => world.clan_halls.values().any(|h| h.owner_id == clan_id),
        ResidenceType::Fortress => crate::game_loop::fort::fort_of(world, clan_id) != 0,
    }
}

/// The **template** id (`WorldObject.getId()`), which for a door is its door id
/// and for an NPC its npc id — not the runtime object id the condition lists
/// would never match.
fn template_id_of(world: &World, object_id: i32) -> i32 {
    if let Some(d) = world
        .objects
        .get_component::<crate::model::door::Door>(&object_id)
    {
        return d.door_id;
    }
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&object_id)
        .map_or(0, |n| n.npc_id)
}

fn is_npc(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::npc::Npc>(&object_id)
}

/// `WorldObject.isPet()` — a collar pet, as opposed to a summoner's servitor.
fn is_pet(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<components::summons::PetOf>(&object_id)
}

// ---------------------------------------------------------------------------
// State readers. Each is one Java accessor; kept separate so a missing piece of
// world state is one obvious `None` rather than a silently-true condition.
// ---------------------------------------------------------------------------

fn is_player(world: &World, object_id: i32) -> bool {
    object_id != 0 && world.objects.has_component::<Player>(&object_id)
}

fn charges(world: &World, object_id: i32) -> i32 {
    helpers::player(world, object_id).map_or(0, |p| p.charges)
}

/// `(equipped weapon's type mask, is it two-handed)` — Java's
/// `caster.getActiveWeaponItem()` plus the `SLOT_LR_HAND` body-part test the
/// `Op1hWeapon`/`Op2hWeapon` pair makes.
/// A pet's is its own weapon (`Pet.getActiveWeaponItem`), round 28.
fn weapon_mask(world: &World, object_id: i32) -> Option<(u32, bool)> {
    weapon_mask_of_id(
        crate::game_loop::combat::attack::active_weapon_id(world, object_id),
        &world.data.item_data,
    )
}

/// The inventory-only half, for [`passive_equipment_gate`].
fn weapon_mask_of(
    inv: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> Option<(u32, bool)> {
    weapon_mask_of_id(inv.paperdoll_item_id(PaperdollSlot::RHand), items)
}

/// The weapon `rhand`'s type mask and two-handedness; `None` for no weapon.
fn weapon_mask_of_id(rhand: i32, items: &crate::data::item_data::ItemData) -> Option<(u32, bool)> {
    if rhand == 0 {
        return None;
    }
    Some((
        items.weapon_type(rhand).mask_bit(),
        items
            .get(rhand)
            .is_some_and(|t| t.body_part & crate::data::item_data::SLOT_LR_HAND != 0),
    ))
}

/// Java `caster.getSecondaryWeaponItem().getItemType() == ArmorType.SHIELD`.
fn has_shield(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::LHand))
        .filter(|&id| id != 0)
        .is_some_and(|id| {
            world.data.item_data.armor_type(id) == crate::data::item_data::kinds::ArmorType::Shield
        })
}

/// `OpEncumbered`'s two headroom percentages, Java's
/// `calcPercent(max, current) = 100 - current*100/max`. Slots use the
/// **non-quest** inventory size.
fn free_percent(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let inv = world.objects.get_component::<Inventory>(&object_id)?;
    let slot_limit = super::super::stats::weight::inventory_limit(world, object_id).max(1);
    let load_limit = super::super::stats::weight::max_load(world, object_id).max(1);
    let used_slots = inv.non_quest_size(&world.data.item_data);
    let load = super::super::stats::weight::total_load(inv, &world.data);
    Some((
        100 - (used_slots as i32 * 100 / slot_limit),
        100 - ((load * 100 / load_limit as i64) as i32),
    ))
}

fn vital_percent(world: &World, object_id: i32, vital: skill::Vital) -> Option<i32> {
    let v = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)?;
    let (cur, max) = match vital {
        skill::Vital::Hp => (v.cur_hp, v.max_hp as f64),
        skill::Vital::Mp => (v.cur_mp, v.max_mp as f64),
        // CP is the player-only vitals extension, so an NPC has no CP
        // percentage at all — Java's `getCurrentCpPercent` is on `Playable`.
        skill::Vital::Cp => {
            let cp = world
                .objects
                .get_component::<components::stats::PlayerVitals>(&object_id)?;
            (cp.cur_cp, cp.max_cp as f64)
        }
    };
    if max <= 0.0 {
        return None;
    }
    Some((cur * 100.0 / max) as i32)
}

/// `Creature.getRace()`: the NPC template's race for a monster, the character
/// race for a player.
pub(crate) fn race_of(world: &World, object_id: i32) -> Option<crate::enums::Race> {
    if object_id == 0 {
        return None;
    }
    if let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&object_id)
    {
        return world
            .data
            .npc_data
            .get(npc.npc_id)
            .and_then(|t| t.race)
            .and_then(crate::enums::Race::from_ordinal);
    }
    helpers::player_race(world, object_id)
}

/// `TargetMyPartySkillCondition`: a player target, or a summon judged by its
/// owner (`caster == summonOwner` standing in for `caster == target`).
fn target_in_my_party(world: &World, caster: i32, target: i32, include_me: bool) -> bool {
    let target = if is_player(world, target) {
        target
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
        owner
    } else {
        return false;
    };
    let party_of = |oid: i32| {
        world
            .objects
            .get_component::<components::social::PartyRef>(&oid)
            .map(|p| p.0)
    };
    match party_of(caster) {
        // Java: no party → only self-targeting, and only when includeMe.
        None => include_me && caster == target,
        Some(mine) => {
            let same = party_of(target) == Some(mine);
            if include_me {
                same
            } else {
                same && caster != target
            }
        }
    }
}

/// `ConsumeBodySkillCondition`: a **spawned, dead** monster or summon.
/// "Spawned" is Java's `isSpawned()` — a corpse that has already decayed out of
/// the world is gone, not merely dead.
fn is_consumable_corpse(world: &World, target: i32) -> bool {
    if target == 0 {
        return false;
    }
    let monster = world
        .objects
        .get_component::<crate::model::npc::Npc>(&target)
        .and_then(|npc| world.data.npc_data.get(npc.npc_id))
        .is_some_and(|t| t.is_monster());
    // `isSummon()` — a pet or a servitor, both of which carry `ServitorOf`.
    let summon = crate::game_loop::servitor::owner_of(world, target).is_some();
    (monster || summon) && helpers::is_dead(world, target)
}

fn is_door(world: &World, target: i32) -> bool {
    target != 0
        && world
            .objects
            .has_component::<crate::model::door::Door>(&target)
}

fn is_chest(world: &World, target: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&target)
        .is_some_and(|npc| {
            world
                .data
                .npc_data
                .get(npc.npc_id)
                .is_some_and(|t| t.type_name == "Chest")
        })
}

fn knows_skill(world: &World, target: i32, skill_id: i32) -> bool {
    // `Creature.getSkillLevel(id) > 0` — an NPC's skills are its template's.
    if let Some(t) = crate::game_loop::npc::npc_template(world, target) {
        // `Pet.getSkillLevel`: a known skill counts at the pet's level —
        // `level > 70 ? 7 + (level - 70) / 5 : level / 10` — so 0 below 10.
        if let Some(pet) = world
            .objects
            .get_component::<components::summons::PetOf>(&target)
            && pet.level < 10
        {
            return false;
        }
        return t.skill_list.iter().any(|&(id, _)| id == skill_id);
    }
    // A player's `_skills` is one map: the learned book, plus the
    // `store = false` grants the port keeps beside it — item, augment and
    // soul-crystal skills (`OptionSkills`) and clan skills (`ClanSkills`).
    // `OpCheckSkillList`'s 28 augment passives on this dist name a jewel's
    // item skill, which lives in `OptionSkills`.
    world
        .objects
        .get_component::<components::skills::SkillBook>(&target)
        .is_some_and(|b| b.0.contains_key(&skill_id))
        || world
            .objects
            .get_component::<components::skills::OptionSkills>(&target)
            .is_some_and(|o| o.0.contains_key(&skill_id))
        || world
            .objects
            .get_component::<components::skills::ClanSkills>(&target)
            .is_some_and(|c| c.0.contains_key(&skill_id))
}

fn is_clan_leader(world: &World, p: &Player) -> bool {
    p.clan_id != 0
        && world
            .clans
            .get(&p.clan_id)
            .is_some_and(|c| c.leader_id == p.object_id)
}

/// `CanTransformSkillCondition`, in Java's own order. Each leg has its own
/// message; the generic refusal follows it, which is the behaviour change from
/// the inline block this replaces (that one sent only the specific message).
/// `OpSweeperSkillCondition.canUse`. Java walks `getTargetsAffected`; the one
/// carrier (Sweeper 42) is `SINGLE`, so that is the cast target. A live or
/// non-monster target leaves the answer false with no line of its own. On a
/// spoiled corpse every check sends its own line as it fails — no priority
/// rights, too old (`isOldCorpse` against
/// `CorpseConsumeSkillAllowedTimeBeforeDecay`), then YOUR_INVENTORY_IS_FULL
/// and the skill's weight line; an unspoiled corpse sends "the target is not
/// spoiled".
fn op_sweeper(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    use crate::model::npc::Npc;
    let refuse = |lines: Vec<RefusalLine>| Err(Refusal(Some(RefusalLine::Lines(lines))));
    if !is_player(world, caster) {
        return Err(Refusal(None));
    }
    let Some(npc) = world.objects.get_component::<Npc>(&target) else {
        return Err(Refusal(None));
    };
    let attackable =
        crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_attackable_class());
    if !attackable || !helpers::is_dead(world, target) {
        return Err(Refusal(None));
    }
    if npc.spoiler_object_id == 0 {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::SWEEPER_FAILED_TARGET_NOT_SPOILED,
        )]);
    }
    if !crate::game_loop::skills::effects::is_spoil_owner(world, caster, npc.spoiler_object_id) {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER,
        )]);
    }
    // `DecayTaskManager.getRemainingTime` answers `Long.MAX_VALUE` for a
    // creature with no decay pending (`decay_at_tick == 0` here), which is
    // never "old".
    let ticks_left = match npc.decay_at_tick {
        0 => u64::MAX,
        at => at.saturating_sub(world.tick),
    };
    let min_ticks =
        crate::scheduler::ms_to_ticks(world.cfg.npc.corpse_consume_skill_allowed_time_before_decay);
    if ticks_left < min_ticks {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::THE_CORPSE_IS_TOO_OLD_THE_SKILL_CANNOT_BE_USED,
        )]);
    }
    let loot = npc.sweep_items.clone().unwrap_or_default();
    if !crate::game_loop::skills::effects::sweep_fits(world, caster, &loot) {
        return refuse(vec![
            RefusalLine::Sm(sm_ids::YOUR_INVENTORY_IS_FULL),
            RefusalLine::Sm(
                sm_ids::WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE,
            ),
        ]);
    }
    Ok(())
}

fn can_transform(world: &World, caster: i32, transform_id: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `isAlikeDead() || isCursedWeaponEquipped()` — silent.
    if helpers::is_alike_dead(world, caster) || p.cursed_weapon_equipped_id != 0 {
        return Err(Refusal(None));
    }
    // `transform.isFlying() && player.getX() > World.GRACIA_MAX_X`: the flying
    // forms are for Gracia only. Java's plain `sendMessage` text.
    let flying_form = transform_id > 0
        && world
            .data
            .transforms
            .get(transform_id)
            .is_some_and(|t| t.flying);
    if flying_form
        && maybe_position(world, caster)
            .is_some_and(|pos| pos.x > crate::game_loop::space::clan_airships::GRACIA_MAX_X)
    {
        return Err(Refusal(Some(RefusalLine::Text(
            "You cannot transform in this location.",
        ))));
    }
    if p.sitting {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_TRANSFORM_WHILE_SITTING,
        ))));
    }
    if p.transform_id != 0 {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
        ))));
    }
    if world
        .objects
        .get_component::<components::stats::Speeds>(&caster)
        .is_some_and(|s| s.swimming)
    {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER,
        ))));
    }
    if p.is_mounted() {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET,
        ))));
    }
    // **Deliberate deviation, carried over from the inline block this replaces.**
    // Java has *two* transform gates: `ConditionPlayerCanTransform` (the
    // `DocumentBase` item-condition system) ends with this
    // registered-on-an-event leg, while `CanTransformSkillCondition` — the one
    // a `<skill><conditions>` block actually resolves to — does not. Java would
    // therefore let a TvT entrant transform via a skill. The port keeps the
    // stricter leg on the skill path too rather than silently opening it up;
    // the divergence is here, in one place, instead of implied by a merged
    // block. Java's own text line, not a SystemMessageId.
    if world.events.tvt.player_list.contains(&caster) {
        return Err(Refusal(Some(RefusalLine::Text(
            "You cannot transform while registered on an event.",
        ))));
    }
    Ok(())
}

/// The summon conditions' `isInAirShip` leg, the one that says why.
fn not_on_air_ship(world: &World, caster: i32) -> Result<(), Refusal> {
    if crate::game_loop::space::airships::in_air_ship(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::A_SERVITOR_OR_PET_CANNOT_BE_SUMMONED_WHILE_ON_AN_AIRSHIP,
        ))));
    }
    Ok(())
}

/// `CanSummonSkillCondition` up to its airship leg.
/// Java's `isSpawnProtected`/`isTeleportProtected` are the post-login and
/// post-teleport grace windows; the port models the teleport half only.
/// `CanSummonSkillCondition.canUse`:
///
/// ```java
/// final Player player = caster.getActingPlayer();
/// if ((player == null) || player.isSpawnProtected() || player.isTeleportProtected())
/// {
///     return false;
/// }
/// boolean canSummon = true;
/// if (player.isFlyingMounted() || player.isMounted() || player.inObserverMode() || player.isTeleporting())
/// {
///     canSummon = false;
/// }
/// else if (player.isInAirShip()) { … }
/// return canSummon;
/// ```
///
/// The **spawn-protection** bail is the one that bites here: this dist ships
/// `PlayerSpawnProtection = 600`, so a character has a ten-minute window after
/// entering the world in which Java refuses to summon at all — until they take
/// a deliberate action, which is what `spawn_protection::on_action_request`
/// clears. Twenty-four learnable skills sit behind this condition, i.e. every
/// summon in the game.
///
/// `isTeleportProtected()` is narrowed away rather than dropped:
/// `PlayerTeleportProtection` is **0** on this dist, so that window never arms.
/// The airship leg is [`not_on_air_ship`], which the caller chains after
/// this.
fn can_summon(world: &World, caster: i32) -> bool {
    if crate::game_loop::combat::spawn_protection::is_protected(world, caster) {
        return false;
    }
    helpers::player(world, caster)
        .is_some_and(|p| !p.is_mounted() && !p.teleporting && !in_observer_mode(world, caster))
}

/// Java `Player.inObserverMode()`: one flag for both spectator modes, the
/// Broadcasting Tower's ([`components::player::Observing`]) and the
/// Olympiad's ([`components::player::OlympiadObserver`]).
fn in_observer_mode(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<components::player::Observing>(&oid)
        || world
            .objects
            .has_component::<components::player::OlympiadObserver>(&oid)
}

/// `BuildCampSkillCondition`'s opening: alive, uncursed, in a clan, standing
/// in a residence whose siege is in progress, and on the attacker side of it.
/// (`CanSummonSiegeGolem` asks the same with its own messages:
/// [`can_summon_siege_golem`].)
fn siege_deployable(world: &World, caster: i32) -> bool {
    let Some(p) = helpers::player(world, caster) else {
        return false;
    };
    if helpers::is_dead(world, caster) || p.cursed_weapon_equipped_id != 0 || p.clan_id == 0 {
        return false;
    }
    // Java asks `CastleManager.getCastle(player)` / `FortManager.getFort`
    // for the residence the caster stands in, then requires that residence's
    // siege to be running with the caster's clan on the **attacker** side.
    // Here the standing-in-a-residence half is the `SiegeZone` the caster is
    // inside, which carries the residence id the siege is keyed by.
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .filter(|z| z.kind == ZoneKind::Siege)
        .any(|z| {
            world.sieges.get(&z.castle_id).is_some_and(|s| {
                s.in_progress
                    && s.clans.iter().any(|c| {
                        c.clan_id == p.clan_id
                            && c.kind == crate::model::siege::SiegeClanType::Attacker
                    })
            })
        })
}

/// `CanSummonSiegeGolemSkillCondition`. Java works out the answer and then
/// runs a message ladder that can only lower it, so a dead caster in a siege
/// that is not running still hears `INVALID_TARGET`. Standing in no castle or
/// fortress refuses silently; the castle/fortress is the one whose siege zone
/// holds the caster (`CastleManager.getCastle(player)` / `FortManager.getFort`).
fn can_summon_siege_golem(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    let able = !(helpers::is_alike_dead(world, caster)
        || p.cursed_weapon_equipped_id != 0
        || p.clan_id == 0);
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(residence) = world
        .data
        .zone_data
        .siege_residences_at(pos.x, pos.y, pos.z)
        .next()
    else {
        return Err(Refusal(None));
    };
    let siege = world.sieges.get(&residence);
    if !siege.is_some_and(|s| s.in_progress) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    // `(player.getClanId() != 0) && (getAttackerClan(clanId) == null)`.
    if p.clan_id != 0 && !siege.is_some_and(|s| s.is_attacker(p.clan_id)) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    if able { Ok(()) } else { Err(Refusal(None)) }
}

/// `BuildCampSkillCondition`: [`siege_deployable`], then the caster must be
/// the clan leader, the clan below its headquarters cap (`MaxFlags`), and the
/// caster inside a headquarters area (`ZoneId.HQ`) — refused up front, before
/// the cast and its Gemstones, with `YOU_CANNOT_SET_UP_A_BASE_HERE` for the
/// last. (Java's own refusals send `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS`
/// from the condition and again from `Skill.checkCondition`; the port sends it
/// once.)
fn build_camp(world: &World, caster: i32) -> Result<(), Refusal> {
    if !siege_deployable(world, caster) {
        return Err(Refusal(None));
    }
    let Some(clan_id) = helpers::player(world, caster).map(|p| p.clan_id) else {
        return Err(Refusal(None));
    };
    if world.clans.get(&clan_id).map(|c| c.leader_id) != Some(caster) {
        return Err(Refusal(None));
    }
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(residence) =
        crate::game_loop::siege::active_siege_residence_at(world, pos.x, pos.y, pos.z)
    else {
        return Err(Refusal(None));
    };
    let max_flags = if crate::data::zone_data::is_fort(residence) {
        world.data.fort_siege.max_flags
    } else {
        world.data.siege_settings.max_flags
    };
    if world
        .sieges
        .get(&residence)
        .is_some_and(|s| s.flag_count(clan_id) >= max_flags)
    {
        return Err(Refusal(None));
    }
    if !world.data.zone_data.in_hq_zone(pos.x, pos.y, pos.z) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE,
        ))));
    }
    Ok(())
}

/// `isInsideZone(ZoneId.SIEGE)` — the flag a siege zone hands out only while
/// its siege is active. A player carries it cached; a summon (the Siege Golem,
/// the cannons) has no cached flags and is placed by position.
fn in_active_siege_zone(world: &World, caster: i32) -> bool {
    if is_player(world, caster) {
        return crate::game_loop::space::zones::has_zone_flag(world, caster, ZoneKind::Siege);
    }
    crate::game_loop::combat::pvp::active_siege_residence(world, caster).is_some()
}

/// `EffectList.hasAbnormalType(type, i -> i.getSkill().getAbnormalLevel() >= level)`.
fn has_abnormal_at_least(world: &World, oid: i32, abnormal_type: &str, level: i32) -> bool {
    world
        .objects
        .get_component::<components::skills::Buffs>(&oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|e| e.abnormal_type == abnormal_type && e.abnormal_level >= level)
        })
}

/// `OpCheckCastRange`: `(target != null) && (calculateDistance3D(target) >=
/// distance) && GeoEngine.canSeeTarget(caster, target)`.
fn far_enough_and_visible(world: &World, caster: i32, target: i32, distance: i32) -> bool {
    let (Some(from), Some(to)) = (maybe_position(world, caster), maybe_position(world, target))
    else {
        return false;
    };
    crate::geo::distance::dist3d_xyz(from.x, from.y, from.z, to.x, to.y, to.z) >= distance as f64
        && crate::game_loop::space::position::can_see_object(world, caster, &from, target, &to)
}

/// `OpBlink`: the landing spot — `range` units from the caster at
/// `π + heading + angle` — is reachable in a straight line.
fn can_blink(world: &World, caster: i32, angle: i32, range: i32) -> bool {
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    let heading = super::affect::heading_to_degree(pos.heading).to_radians();
    let turn = std::f64::consts::PI + heading + (angle as f64).to_radians();
    let x = pos.x + (turn.cos() * range as f64) as i32;
    let y = pos.y + (turn.sin() * range as f64) as i32;
    world
        .geo_of(caster)
        .can_move_to_target(pos.x, pos.y, pos.z, x, y, pos.z)
}

/// `Inventory.isItemEquipped(id)` for any of `item_ids`.
fn wears_any(world: &World, oid: i32, item_ids: &[i32]) -> bool {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .is_some_and(|inv| {
            inv.equipped_items()
                .iter()
                .any(|i| item_ids.contains(&i.item_id))
        })
}

/// `EquipArmorSkillCondition`: the chest must be of a listed type; a full-body
/// chest settles it, otherwise the legs must match too.
fn wears_armor_of(inv: &Inventory, items: &crate::data::item_data::ItemData, mask: u8) -> bool {
    let chest = inv.paperdoll_item_id(PaperdollSlot::Chest);
    if chest == 0 || items.armor_type(chest).mask_bit() & mask == 0 {
        return false;
    }
    if items
        .get(chest)
        .is_some_and(|t| t.body_part == crate::data::item_data::SLOT_FULL_ARMOR)
    {
        return true;
    }
    let legs = inv.paperdoll_item_id(PaperdollSlot::Legs);
    legs != 0 && items.armor_type(legs).mask_bit() & mask != 0
}

/// `caster.getSecondaryWeaponItem().getItemType() == ArmorType.SIGIL`.
fn holds_sigil(inv: &Inventory, items: &crate::data::item_data::ItemData) -> bool {
    let lhand = inv.paperdoll_item_id(PaperdollSlot::LHand);
    lhand != 0 && items.armor_type(lhand) == crate::data::item_data::kinds::ArmorType::Sigil
}

/// Java's Z tolerance between the engraver and the artifact.
const HOLYTHING_MAX_Z_GAP: i32 = 45;

/// `PossessHolythingSkillCondition` — the gate on engraving a castle's Holy
/// Artifact (Imprint of Light / Darkness, Seal of Ruler).
///
/// Java works out `canTakeCastle` first (alive, uncursed, clan leader) and then
/// runs a message ladder that can only lower it, so a dead caster in the wrong
/// place still hears about the wrong place. The ladder's first rung sends the
/// generic "cannot be used due to unsuitable terms" itself; [`send_refusal`]
/// sends that line for every refusal, so it is not sent a second time here.
fn possess_holything(
    world: &World,
    caster: i32,
    skill: &skill::Skill,
    target: i32,
) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    // `CastleManager.getCastle(player)` — the castle whose grounds the caster
    // stands on — with its siege running and the caster's clan attacking.
    let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z);
    let attacking = castle_id.is_some_and(|id| {
        world.sieges.get(&id).is_some_and(|s| {
            s.in_progress
                && s.clans.iter().any(|c| {
                    c.clan_id == p.clan_id && c.kind == crate::model::siege::SiegeClanType::Attacker
                })
        })
    });
    if p.clan_id == 0 || !attacking {
        return Err(Refusal(None));
    }
    // `castle.getArtefacts().contains(target)`.
    let on_this_castle = crate::game_loop::skills::cast::is_artefact(world, target)
        && maybe_position(world, target)
            .and_then(|t| world.data.zone_data.siege_castle_at(t.x, t.y, t.z))
            == castle_id;
    if !on_this_castle {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    // `!Util.checkIfInRange(castRange, player, target, true) ||
    // Math.abs(player.getZ() - target.getZ()) > 45`.
    let near = crate::game_loop::skills::cast::in_cast_range(
        world,
        caster,
        &pos,
        target,
        skill.cast_range,
        true,
    ) && maybe_position(world, target)
        .is_some_and(|t| (pos.z - t.z).abs() <= HOLYTHING_MAX_Z_GAP);
    if !near {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
        ))));
    }
    // `!isAlikeDead() && !isCursedWeaponEquipped() && isClanLeader()`.
    let is_leader = world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.leader_id == caster);
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
        || !is_leader
    {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `OpCheckFlagSkillCondition` — the gate on Flag Display: a living, uncursed
/// leader of a clan attacking the fortress they stand in, with that fortress'
/// pole selected and no farther than 200.
fn check_flag(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    const MAX_DISTANCE: i32 = 200;
    let (Some(p), Some(pos)) = (
        helpers::player(world, caster),
        maybe_position(world, caster),
    ) else {
        return Err(Refusal(None));
    };
    let fort_id = world
        .data
        .zone_data
        .siege_fort_at(pos.x, pos.y, pos.z)
        .filter(|id| {
            world
                .sieges
                .get(id)
                .is_some_and(|s| s.in_progress && s.is_attacker(p.clan_id))
        });
    let Some(fort_id) = fort_id else {
        return Err(Refusal(None));
    };
    if crate::game_loop::fort::flagpole(world, fort_id) != Some(target) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    if !crate::game_loop::skills::cast::in_cast_range(
        world,
        caster,
        &pos,
        target,
        MAX_DISTANCE,
        true,
    ) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
        ))));
    }
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
        || !clans::is_clan_leader(world, caster)
    {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `CanUntransformSkillCondition` — may this caster drop their transform?
///
/// Two of Java's three legs refuse silently (dead, or holding a cursed weapon).
/// The third is the one the `LandingZone` kind exists for: a player in a
/// flying form has to be low enough, and the 69 landing zones are where "low
/// enough" is.
fn can_untransform(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `isAlikeDead() || isCursedWeaponEquipped()`.
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
    {
        return Err(Refusal(None));
    }
    // `isFlyingMounted()` — Java's name for a **flying transformation** (the
    // Aura Birds, Final Flying Form), not the wyvern mount.
    if p.transform_flying {
        let over_landing = maybe_position(world, caster)
            .is_some_and(|pos| world.data.zone_data.in_landing_zone(pos.x, pos.y, pos.z));
        if !over_landing {
            return Err(Refusal(Some(RefusalLine::Sm(
                sm_ids::YOU_ARE_TOO_HIGH_TO_PERFORM_THIS_ACTION_PLEASE_LOWER_YOUR_ALTITUDE_AND_TRY_AGAIN,
            ))));
        }
    }
    Ok(())
}

/// `OpCallPcSkillCondition` — Summon Friend's caster-side gate, in Java's
/// order: a dead player target, Olympiad, observing, an event, then the
/// blocked zones and a flying form.
fn call_pc(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `target.isPlayer() && target.asPlayer().isDead()`.
    if is_player(world, target) && helpers::is_dead(world, target) {
        return Err(Refusal(Some(RefusalLine::SmPc(
            sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED,
            helpers::player_name_or_empty(world, target),
        ))));
    }
    if world.olympiad.is_in_mode(caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::A_USER_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_USE_SUMMONING_OR_TELEPORTING,
        ))));
    }
    if in_observer_mode(world, caster) {
        return Err(Refusal(None));
    }
    if crate::game_loop::events::tvt::is_on_event(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA,
        ))));
    }
    // `isInsideZone(NO_SUMMON_FRIEND) || isInsideZone(JAIL) || isFlyingMounted()`
    // — plus the jail *punishment* state, which the port tracks separately from
    // the zone and which Java reaches through `PunishmentAffect` instead.
    let in_blocked_zone = crate::game_loop::space::zones::in_no_summon_friend(world, caster)
        || maybe_position(world, caster)
            .is_some_and(|pos| world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z));
    if p.jailed || in_blocked_zone || p.transform_flying {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA,
        ))));
    }
    Ok(())
}

/// `OpResurrectionSkillCondition`. Self-targeting always passes (Java returns
/// before looking at anything); otherwise the target must be a dead player who
/// is neither resurrection-blocked nor already looking at a revive prompt.
fn resurrection(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    if target == caster {
        return Ok(());
    }
    if target == 0 {
        return Err(Refusal(None));
    }
    // Whose `revive_request` gates this. For a player it's the target itself;
    // for a pet/servitor the flag lives on the **owner** (Java's
    // `player.isRevivingPet()`). Pet and servitor are one branch here because
    // both carry `ServitorOf`. Anything that is neither (a dead NPC) falls
    // through both of Java's branches with `canResurrect` still true.
    let is_player_target = helpers::player(world, target).is_some();
    let request_holder = if is_player_target {
        target
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
        owner
    } else {
        return Ok(());
    };

    if !helpers::is_dead(world, target) {
        // Java sends `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS` with the skill
        // name here on both legs, and `Skill.checkCondition` then sends the same
        // line again; the port sends it once, from `send_refusal_lines`.
        return Err(Refusal(None));
    }
    if flags_of(world, target) & BLOCK_RESURRECTION != 0 {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::REJECT_RESURRECTION))));
    }
    // The player leg is `isReviveRequested()`, any pending proposal; the
    // summon leg is the owner's `isRevivingPet()`, a proposal for the pet.
    if helpers::player(world, request_holder).is_some_and(|p| {
        p.revive_request
            .as_ref()
            .is_some_and(|r| is_player_target || r.is_pet)
    }) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::RESURRECTION_HAS_ALREADY_BEEN_PROPOSED,
        ))));
    }
    Ok(())
}

/// `CanSummonPetSkillCondition` — the collar gate, which is **not**
/// `CanSummon`'s servitor chain: the first three refusals each send their own
/// line, the rest are silent.
///
/// One leg of Java's chain cannot be reached here and is dropped rather than
/// faked: `RESTORE_PET_ON_RECONNECT` (whose `CharSummonTable` re-summon this
/// port does at login instead of holding a pending row).
/// Spawn/teleport protection is Java's first guard and is kept.
fn can_summon_pet(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    if p.teleporting {
        return Err(Refusal(None));
    }
    if crate::game_loop::servitor::pet_of(world, caster).is_some() {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_MAY_NOT_SUMMON_MULTIPLE_PETS_AT_THE_SAME_TIME,
        ))));
    }
    if world
        .objects
        .has_component::<components::commerce::Trade>(&caster)
        || helpers::has_item_request(world, caster)
        || world
            .objects
            .get_component::<crate::model::Player>(&caster)
            .is_some_and(|p| p.store_type != 0)
    {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SUMMON_DURING_A_TRADE_OR_WHILE_USING_A_PRIVATE_STORE,
        ))));
    }
    if crate::game_loop::combat::has_attack_stance(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SUMMON_DURING_COMBAT,
        ))));
    }
    not_on_air_ship(world, caster)?;
    // The silent tail: mounted, observing, teleporting (already checked).
    if p.is_mounted() || in_observer_mode(world, caster) {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `OpCheckResidenceSkillCondition` — the caster's clan must (or must not) own
/// one of these clan halls. A clanless caster, or one whose clan owns no hall,
/// is refused either way: Java returns `false` before it ever looks at
/// `isWithin`.
fn check_residence(world: &World, caster: i32, residence_ids: &[i32], is_within: bool) -> bool {
    let Some(clan_id) = helpers::player(world, caster)
        .map(|p| p.clan_id)
        .filter(|id| *id != 0)
    else {
        return false;
    };
    let Some(hall_id) = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.id)
    else {
        return false;
    };
    is_within == residence_ids.contains(&hall_id)
}
