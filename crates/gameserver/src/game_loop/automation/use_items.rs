//! Auto use — port of `taskmanagers/AutoUseTaskManager`: what the auto-use
//! shortcuts switched on (`auto_shortcuts`), used every 300 ms for each
//! player in the pool.
//!
//! One pass runs, in Java's order: the **supply items** and the two
//! **potions** (outside a peace zone), the **buffs** (also outside one), and
//! then, only while auto play runs, one **attack skill** in turn at the target
//! and the **actions**. Each half is gated by its `General.ini` switch.
//!
//! **A configured entry that the player no longer has is dropped from the
//! list**, not merely skipped: Java removes the id the moment the item is gone
//! or the skill unknown.

use crate::game_loop::character::inventory;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{client_for_player, hp_pair, is_alike_dead, is_dead};
use crate::game_loop::skills::item_skills;
use crate::model::Player;
use crate::model::components::player::AutoUseSettings;
use crate::model::components::skills::{Buffs, SkillBook};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::{AffectScope, TargetType};
use crate::world::World;

/// Java's pool runs every 300 ms; the loop ticks at 100 ms.
pub(crate) const TICK_PERIOD: u64 = 3;
/// `REUSE_MARGIN_TIME`: a buff with this many seconds left is recast.
const REUSE_MARGIN_TIME: i64 = 3;
/// Spoil, which is not recast at a spoiled monster.
const SPOIL: i32 = 254;

/// `AutoUseTaskManager.AutoUse.run` — one pass over the pool. A player with
/// nothing switched on, or gone, leaves it. Gone is Java's `!isOnline() ||
/// (isInOfflineMode() && !isOfflinePlay())`: no session, an offline shop. An
/// offline player keeps one.
pub(crate) fn tick(world: &mut World) {
    let mut pool: Vec<i32> = world.auto_use_players.iter().copied().collect();
    pool.sort_unstable();
    for player_oid in pool {
        let empty = world
            .objects
            .get_component::<AutoUseSettings>(&player_oid)
            .is_none_or(AutoUseSettings::is_empty);
        if empty || client_for_player(world, player_oid).is_none() {
            stop_auto_use_task(world, player_oid);
            continue;
        }
        run_for_player(world, player_oid);
    }
}

fn run_for_player(world: &mut World, player_oid: i32) {
    // `isSitting() || hasBlockActions() || isControlBlocked() || isAlikeDead()
    // || isMounted()`, and a riding transformation.
    let blocked = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.sitting || p.is_mounted())
        || is_alike_dead(world, player_oid)
        || crate::game_loop::abnormal::is_blocked_from_actions(world, player_oid)
        || crate::game_loop::abnormal::is_control_blocked(world, player_oid);
    if blocked {
        return;
    }
    let in_peace = crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        crate::data::zone_data::ZoneKind::Peace,
    ) || crate::game_loop::space::sayune::in_sayune_zone(world, player_oid);
    let cfg = world.cfg.auto_play.clone();

    if cfg.item && !in_peace {
        use_supply_items(world, player_oid);
    }
    if cfg.potion && !in_peace {
        use_potion(world, player_oid);
    }
    if cfg.pet_potion && !in_peace {
        use_pet_potion(world, player_oid);
    }
    if !cfg.skill {
        return;
    }
    cast_buffs(world, player_oid, in_peace);
    if !crate::game_loop::automation::play::settings(world, player_oid).active {
        return;
    }
    cast_attack_skill(world, player_oid);
    use_actions(world, player_oid);
}

fn is_teleporting(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.teleporting)
}

/// The supply items: each one whose skills the player (and a live pet) is
/// not already under, whose skills are off reuse and whose conditions hold.
/// One the player no longer carries, or an olympiad-barred one during a
/// match, leaves the list.
fn use_supply_items(world: &mut World, player_oid: i32) {
    let pet = crate::game_loop::servitor::pet_of(world, player_oid).filter(|&p| !is_dead(world, p));
    let ids = setting_list(world, player_oid, |s| &s.supply_items);
    'items: for item_id in ids {
        if is_teleporting(world, player_oid) {
            break;
        }
        let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
            forget(world, player_oid, |s| {
                remove_first(&mut s.supply_items, item_id)
            });
            continue;
        };
        let Some(template) = world.data.item_data.get(item_id).cloned() else {
            continue;
        };
        if template.is_oly_restricted && crate::game_loop::olympiad::in_match(world, player_oid) {
            forget(world, player_oid, |s| {
                remove_first(&mut s.supply_items, item_id)
            });
            continue;
        }
        if !crate::game_loop::items::check_condition(world, player_oid, &template, false) {
            continue;
        }
        for (skill_id, level) in item_skills(world, item_id) {
            let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
                continue;
            };
            let blocked = |oid: i32| {
                crate::game_loop::abnormal::has_buff(world, oid, skill.id)
                    || crate::game_loop::skills::cast::is_reuse_locked(world, oid, &skill)
                    || !condition_holds(world, oid, &skill, oid)
            };
            if blocked(player_oid) || pet.is_some_and(blocked) {
                continue 'items;
            }
        }
        crate::game_loop::items::auto_use_item(world, player_oid, item_object_id, true);
    }
}

/// `getCurrentHpPercent()`: the integer percentage.
fn hp_percent(world: &World, oid: i32) -> Option<i32> {
    let (cur, max) = hp_pair(world, oid)?;
    (max > 0.0).then(|| ((cur * 100.0) / max) as i32)
}

/// The healing potion, under the window's HP percentage. A potion that has
/// run out clears the slot.
fn use_potion(world: &mut World, player_oid: i32) {
    let percent = crate::game_loop::automation::play::settings(world, player_oid).potion_percent;
    if hp_percent(world, player_oid).is_none_or(|hp| hp >= percent) {
        return;
    }
    let item_id = settings(world, player_oid).potion_item;
    drink(world, player_oid, item_id, true, |s| s.potion_item = 0);
}

/// The pet's healing potion: a live, hurt pet at or under the window's pet
/// percentage.
fn use_pet_potion(world: &mut World, player_oid: i32) {
    let Some(pet) =
        crate::game_loop::servitor::pet_of(world, player_oid).filter(|&p| !is_dead(world, p))
    else {
        return;
    };
    let percent =
        crate::game_loop::automation::play::settings(world, player_oid).pet_potion_percent;
    if hp_percent(world, pet).is_none_or(|hp| hp >= 100 || hp > percent) {
        return;
    }
    let item_id = settings(world, player_oid).pet_potion_item;
    // Java fires no `OnItemUse` for the pet potion.
    drink(world, player_oid, item_id, false, |s| s.pet_potion_item = 0);
}

fn drink(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    notify: bool,
    clear: fn(&mut AutoUseSettings),
) {
    if item_id <= 0 {
        return;
    }
    match inventory::carried_item(world, player_oid, item_id) {
        Some(item_object_id) => {
            crate::game_loop::items::auto_use_item(world, player_oid, item_object_id, notify)
        }
        None => forget(world, player_oid, clear),
    }
}

/// Who knows a skill: the player, else the servitor, else the pet. The
/// summons' skills are their template's.
fn find_skill(world: &World, player_oid: i32, skill_id: i32) -> Option<(i32, Skill)> {
    if let Some(level) = known_level(world, player_oid, skill_id) {
        return world
            .data
            .skill_data
            .get(skill_id, level)
            .cloned()
            .map(|s| (player_oid, s));
    }
    let refs = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&player_oid)?;
    [refs.servitor, refs.pet]
        .into_iter()
        .flatten()
        .find_map(|summon| {
            let npc = world
                .objects
                .get_component::<crate::model::npc::Npc>(&summon)?;
            // `summon.getKnownSkill`, then `PetSkillData.getKnownSkill`.
            let level = world
                .data
                .npc_data
                .get(npc.npc_id)?
                .skill_list
                .iter()
                .find(|(sid, _)| *sid == skill_id)
                .map(|(_, lvl)| *lvl)
                .or_else(|| {
                    world
                        .data
                        .pet_skills
                        .known_level(npc.npc_id, skill_id)
                        .filter(|&l| l > 0)
                })?;
            world
                .data
                .skill_data
                .get(skill_id, level)
                .cloned()
                .map(|s| (summon, s))
        })
}

/// The buffs: each one that `canCastBuff` allows is cast — at a friendly
/// playable target, otherwise on the caster itself, the target kept. A skill
/// nobody knows any more leaves the list. Nothing is cast in a peace zone,
/// while casting or attacking, or mid-teleport.
fn cast_buffs(world: &mut World, player_oid: i32, in_peace: bool) {
    let ids = setting_list(world, player_oid, |s| &s.buffs);
    for skill_id in ids {
        let attacking = world
            .objects
            .get_component::<crate::model::components::combat::AttackState>(&player_oid)
            .is_some_and(|a| a.attack_end_tick > world.tick);
        if in_peace
            || busy_casting(world, player_oid)
            || attacking
            || is_teleporting(world, player_oid)
        {
            break;
        }
        let Some((caster, skill)) = find_skill(world, player_oid, skill_id) else {
            forget(world, player_oid, |s| remove_first(&mut s.buffs, skill_id));
            continue;
        };
        let current = target::current(world, player_oid);
        if !can_cast_buff(world, player_oid, current, &skill) {
            continue;
        }
        let friendly = current
            .filter(|&t| crate::game_loop::helpers::is_playable(world, t))
            .map(|t| crate::game_loop::servitor::owner_of(world, t).unwrap_or(t))
            .map(|t| {
                let flag = world
                    .objects
                    .get_component::<crate::model::components::combat::PvpState>(&t)
                    .map_or(0, |s| s.flag);
                let reputation = world
                    .objects
                    .get_component::<Player>(&t)
                    .map_or(0, |p| p.reputation);
                (flag == 0 && reputation >= 0)
                    || crate::game_loop::party::same_party(world, t, player_oid)
            });
        match (current, friendly) {
            (Some(t), Some(true)) => cast_as(world, player_oid, caster, &skill, t),
            (Some(_), Some(false)) => {
                if !crate::game_loop::abnormal::has_buff(world, caster, skill.id) {
                    cast_as(world, player_oid, caster, &skill, caster);
                }
            }
            _ => cast_as(world, player_oid, caster, &skill, caster),
        }
    }
}

/// One attack skill per pass, in the list's turn, at a live hostile target
/// outside a peace zone. A guard is only fair game in the "any" and "NPC"
/// modes. A skill that cannot be used now passes the turn to the next one.
fn cast_attack_skill(world: &mut World, player_oid: i32) {
    let count = setting_list(world, player_oid, |s| &s.skills).len();
    for _ in 0..count {
        if busy_casting(world, player_oid) || is_teleporting(world, player_oid) {
            return;
        }
        let current = target::current(world, player_oid);
        let Some(skill_id) = settings_mut(world, player_oid).map(AutoUseSettings::next_skill_id)
        else {
            return;
        };
        let Some((caster, skill)) = find_skill(world, player_oid, skill_id) else {
            forget(world, player_oid, |s| {
                remove_first(&mut s.skills, skill_id);
                s.skill_index = 0;
            });
            return;
        };
        if caster != player_oid
            && crate::game_loop::skills::cast::is_skill_disabled(world, caster, &skill)
            && crate::game_loop::servitor::pet_of(world, player_oid) == Some(caster)
        {
            forget(world, player_oid, |s| s.skill_index += 1);
            return;
        }
        let Some(t) = current else {
            return;
        };
        if t == player_oid || is_dead(world, t) {
            return;
        }
        if crate::game_loop::space::zones::has_zone_flag(
            world,
            t,
            crate::data::zone_data::ZoneKind::Peace,
        ) || !target::is_auto_attackable(world, player_oid, t)
        {
            return;
        }
        let mode = crate::game_loop::automation::play::settings(world, player_oid).next_target_mode;
        if crate::game_loop::npc::npc_template(world, t).is_some_and(|tpl| tpl.is_guard())
            && mode != 3
            && mode != 0
        {
            return;
        }
        forget(world, player_oid, |s| s.skill_index += 1);
        if !can_use_magic(world, caster, Some(t), &skill) {
            continue;
        }
        if caster == player_oid {
            if let Some(cid) = client_for_player(world, player_oid) {
                crate::game_loop::skills::cast::use_magic_on(
                    world, cid, player_oid, skill.id, true, false, None,
                );
            }
        } else {
            crate::game_loop::npc::cast::cast_ordered_by_owner(world, caster, t, &skill);
        }
        return;
    }
}

/// The actions, each run as if pressed on the action bar. The bot-report
/// penalty stops them; a transformation skips what it does not allow; a
/// summon's skill action needs `canSummonCastSkill`.
fn use_actions(world: &mut World, player_oid: i32) {
    let Some(cid) = client_for_player(world, player_oid) else {
        return;
    };
    let ids = setting_list(world, player_oid, |s| &s.actions);
    for action_id in ids {
        if crate::game_loop::moderation::bot_report::is_action_blocked(world, player_oid, action_id)
        {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                cid,
                crate::network::server_packets::sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            );
            return;
        }
        if !crate::game_loop::client::actions::transform_allows(world, player_oid, action_id) {
            continue;
        }
        let Some(row) = world.data.action_data.row(action_id).cloned() else {
            continue;
        };
        if crate::game_loop::client::actions::is_pet_action(&row.handler) {
            let refs = world
                .objects
                .get_component::<crate::model::components::summons::SummonRef>(&player_oid)
                .copied()
                .unwrap_or_default();
            let Some(summon) = refs
                .pet
                .or(refs.servitor)
                .filter(|&s| !is_alike_dead(world, s))
            else {
                continue;
            };
            let skill = find_skill(world, player_oid, row.option)
                .filter(|(c, _)| *c == summon)
                .map(|(_, s)| s);
            if let Some(skill) = skill
                && !can_summon_cast_skill(world, player_oid, summon, &skill)
            {
                continue;
            }
        }
        crate::game_loop::client::actions::use_action(world, cid, player_oid, &row, action_id);
    }
}

/// `Skill.checkCondition(caster, target, false)`.
fn condition_holds(world: &World, caster: i32, skill: &Skill, target_oid: i32) -> bool {
    crate::game_loop::skills::conditions::check_cast(world, caster, skill, target_oid).is_ok()
}

/// `canCastBuff`: a summon buff needs a summon not yet under it; no buff
/// goes on a corpse unless it is meant to; the target is the playable one
/// selected, else the player, within cast range; `canUseMagic` must hold;
/// and the buff must be missing, about to run out, of a higher level, or
/// stronger than the abnormal it would replace.
fn can_cast_buff(world: &World, player_oid: i32, current: Option<i32>, skill: &Skill) -> bool {
    if skill.affect_scope == AffectScope::SummonExceptMaster
        || skill.target_type == TargetType::Summon
    {
        let Some(servitor) = world
            .objects
            .get_component::<crate::model::components::summons::SummonRef>(&player_oid)
            .and_then(|r| r.servitor)
        else {
            return false;
        };
        if crate::game_loop::abnormal::has_buff(world, servitor, skill.id) {
            return false;
        }
    }
    if let Some(t) = current
        && crate::game_loop::npc::is_creature(world, t)
        && is_alike_dead(world, t)
        && !matches!(
            skill.target_type,
            TargetType::Self_ | TargetType::NpcBody | TargetType::PcBody
        )
    {
        return false;
    }
    let playable_target = match current {
        Some(t)
            if crate::game_loop::helpers::is_playable(world, t)
                && skill.target_type != TargetType::Self_ =>
        {
            t
        }
        _ => player_oid,
    };
    if playable_target != player_oid
        && distance_3d(world, player_oid, playable_target)
            .is_none_or(|d| d > f64::from(skill.cast_range))
    {
        return false;
    }
    if !can_use_magic(world, player_oid, Some(playable_target), skill) {
        return false;
    }
    buff_wanted(world, playable_target, skill, false)
}

/// The shared tail of `canCastBuff` and `canSummonCastSkill`: compare the
/// skill with what the target already carries. `default` answers when the
/// target carries nothing of the kind (`canCastBuff` wants the skill
/// missing, `canSummonCastSkill` allows it).
fn buff_wanted(world: &World, target_oid: i32, skill: &Skill, default: bool) -> bool {
    let buffs = world.objects.get_component::<Buffs>(&target_oid);
    let by_id = buffs.and_then(|b| b.0.iter().find(|x| x.skill_id == skill.id));
    let by_type = buffs.and_then(|b| b.0.iter().find(|x| x.abnormal_type == skill.abnormal_type));
    if let Some(abnormal) = by_type {
        if let Some(own) = by_id {
            return abnormal.skill_id == own.skill_id
                && (remaining_seconds(world, own) <= REUSE_MARGIN_TIME
                    || own.skill_level < skill.level);
        }
        return abnormal.abnormal_level < skill.abnormal_level || abnormal.abnormal_type == "NONE";
    }
    default || by_id.is_none()
}

/// `BuffInfo.getTime()`: the seconds left.
fn remaining_seconds(world: &World, buff: &crate::model::skill::active_buff::ActiveBuff) -> i64 {
    (buff.expires_at_tick.saturating_sub(world.tick) / 10) as i64
}

/// `canUseMagic`: the consumed items, charges and MP are there, Spoil is not
/// recast at a spoiled monster, the skill is off reuse and its conditions
/// hold.
fn can_use_magic(world: &World, caster: i32, target_oid: Option<i32>, skill: &Skill) -> bool {
    if skill.item_consume_count > 0
        && inventory::count_of(world, caster, skill.item_consume_id)
            < i64::from(skill.item_consume_count)
    {
        return false;
    }
    if world
        .objects
        .get_component::<Player>(&caster)
        .is_some_and(|p| p.charges < skill.charge_consume_count)
    {
        return false;
    }
    let mp = skill.mp_initial_consume + skill.mp_consume;
    if mp > 0 && mp_of(world, caster) < f64::from(mp) {
        return false;
    }
    if skill.id == SPOIL
        && let Some(t) = target_oid
        && world
            .objects
            .get_component::<crate::model::npc::Npc>(&t)
            .is_some_and(|n| n.spoiler_object_id != 0)
    {
        return false;
    }
    !crate::game_loop::skills::cast::is_skill_disabled(world, caster, skill)
        && condition_holds(world, caster, skill, target_oid.unwrap_or(caster))
}

/// `canSummonCastSkill`: for a summon's action-bar skill.
fn can_summon_cast_skill(world: &World, player_oid: i32, summon: i32, skill: &Skill) -> bool {
    let current = target::current(world, player_oid);
    if skill.is_bad() && current.is_none() {
        return false;
    }
    let mp = skill.mp_consume + skill.mp_initial_consume;
    let hp = hp_pair(world, summon).map_or(0.0, |(cur, _)| cur);
    if (mp != 0 && f64::from(mp) > mp_of(world, summon).trunc())
        || (skill.hp_consume != 0 && f64::from(skill.hp_consume) > hp.trunc())
    {
        return false;
    }
    if crate::game_loop::skills::cast::is_skill_disabled(world, summon, skill) {
        return false;
    }
    if !condition_holds(world, summon, skill, current.unwrap_or(player_oid)) {
        return false;
    }
    if skill.item_consume_count > 0 {
        // The summon's own inventory: a pet's bag, nothing for a servitor.
        let has = world
            .objects
            .get_component::<crate::model::inventory::PetInventory>(&summon)
            .map_or(0, |inv| inv.0.count_of(skill.item_consume_id));
        if has < i64::from(skill.item_consume_count) {
            return false;
        }
    }
    if matches!(skill.target_type, TargetType::Self_ | TargetType::Summon) {
        let buffs = world.objects.get_component::<Buffs>(&summon);
        return buffs
            .and_then(|b| b.0.iter().find(|x| x.skill_id == skill.id))
            .is_some_and(|own| remaining_seconds(world, own) >= REUSE_MARGIN_TIME);
    }
    let mana_heal = skill
        .effects
        .iter()
        .any(|e| matches!(e, SkillEffect::ManaHealByLevel { .. }));
    let mp_percent = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&player_oid)
        .map_or(0.0, |v| v.cur_mp * 100.0 / f64::from(v.max_mp.max(1)));
    if mana_heal && mp_percent > 80.0 {
        return false;
    }
    buff_wanted(world, player_oid, skill, true)
}

fn mp_of(world: &World, oid: i32) -> f64 {
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
        .map_or(0.0, |v| v.cur_mp)
}

fn distance_3d(world: &World, a: i32, b: i32) -> Option<f64> {
    let (p, q) = (
        crate::game_loop::space::position::maybe_position(world, a)?,
        crate::game_loop::space::position::maybe_position(world, b)?,
    );
    Some(crate::geo::distance::dist3d_xyz(
        p.x, p.y, p.z, q.x, q.y, q.z,
    ))
}

/// `caster.doCast(skill)` at `target_oid`: the player through the cast
/// request with that target, a summon through its ordered cast.
fn cast_as(world: &mut World, player_oid: i32, caster: i32, skill: &Skill, target_oid: i32) {
    if caster == player_oid {
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic_on(
                world,
                cid,
                player_oid,
                skill.id,
                false,
                false,
                Some(target_oid),
            );
        }
    } else {
        crate::game_loop::npc::cast::cast_ordered_by_owner(world, caster, target_oid, skill);
    }
}

// ---------------------------------------------------------------------------
// The pool and its add / remove calls
// ---------------------------------------------------------------------------

/// `startAutoUseTask`: join the pool (once).
pub(crate) fn start_auto_use_task(world: &mut World, player_oid: i32) {
    world.auto_use_players.insert(player_oid);
}

/// `stopAutoUseTask`: the skill order restarts, and the player leaves the
/// pool only when nothing is switched on any more or they are gone.
pub(crate) fn stop_auto_use_task(world: &mut World, player_oid: i32) {
    if let Some(s) = world
        .objects
        .get_component_mut::<AutoUseSettings>(&player_oid)
    {
        s.skill_index = 0;
    }
    let empty = world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .is_none_or(AutoUseSettings::is_empty);
    if empty || client_for_player(world, player_oid).is_none() {
        world.auto_use_players.remove(&player_oid);
    }
}

/// The settings to change, created on first use.
fn settings_mut(world: &mut World, player_oid: i32) -> Option<&mut AutoUseSettings> {
    if !world.objects.has_component::<AutoUseSettings>(&player_oid) {
        if !world.objects.has_component::<Player>(&player_oid) {
            return None;
        }
        world
            .objects
            .add_components(&player_oid, AutoUseSettings::default());
    }
    world
        .objects
        .get_component_mut::<AutoUseSettings>(&player_oid)
}

/// Add to one of Java's sets.
fn insert(list: &mut Vec<i32>, id: i32) {
    if !list.contains(&id) {
        list.push(id);
    }
}

/// `Collection.remove(Integer)`: the first occurrence.
fn remove_first(list: &mut Vec<i32>, id: i32) {
    if let Some(pos) = list.iter().position(|&x| x == id) {
        list.remove(pos);
    }
}

fn add_then_start(world: &mut World, player_oid: i32, f: impl FnOnce(&mut AutoUseSettings)) {
    if let Some(s) = settings_mut(world, player_oid) {
        f(s);
    }
    start_auto_use_task(world, player_oid);
}

fn remove_then_stop(world: &mut World, player_oid: i32, f: impl FnOnce(&mut AutoUseSettings)) {
    if let Some(s) = settings_mut(world, player_oid) {
        f(s);
    }
    stop_auto_use_task(world, player_oid);
}

/// `addAutoSupplyItem`.
pub(crate) fn add_auto_supply_item(world: &mut World, player_oid: i32, item_id: i32) {
    add_then_start(world, player_oid, |s| insert(&mut s.supply_items, item_id));
}

/// `removeAutoSupplyItem`.
pub(crate) fn remove_auto_supply_item(world: &mut World, player_oid: i32, item_id: i32) {
    remove_then_stop(world, player_oid, |s| {
        remove_first(&mut s.supply_items, item_id)
    });
}

/// `setAutoPotionItem`.
pub(crate) fn set_auto_potion_item(world: &mut World, player_oid: i32, item_id: i32) {
    add_then_start(world, player_oid, |s| s.potion_item = item_id);
}

/// `removeAutoPotionItem`.
pub(crate) fn remove_auto_potion_item(world: &mut World, player_oid: i32) {
    remove_then_stop(world, player_oid, |s| s.potion_item = 0);
}

/// `setAutoPetPotionItem`.
pub(crate) fn set_auto_pet_potion_item(world: &mut World, player_oid: i32, item_id: i32) {
    add_then_start(world, player_oid, |s| s.pet_potion_item = item_id);
}

/// `removeAutoPetPotionItem`.
pub(crate) fn remove_auto_pet_potion_item(world: &mut World, player_oid: i32) {
    remove_then_stop(world, player_oid, |s| s.pet_potion_item = 0);
}

/// `addAutoBuff`.
pub(crate) fn add_auto_buff(world: &mut World, player_oid: i32, skill_id: i32) {
    add_then_start(world, player_oid, |s| insert(&mut s.buffs, skill_id));
}

/// `removeAutoBuff`.
pub(crate) fn remove_auto_buff(world: &mut World, player_oid: i32, skill_id: i32) {
    remove_then_stop(world, player_oid, |s| remove_first(&mut s.buffs, skill_id));
}

/// `addAutoSkill` — a list add, so a second shortcut of the same skill
/// enters it twice.
pub(crate) fn add_auto_skill(world: &mut World, player_oid: i32, skill_id: i32) {
    add_then_start(world, player_oid, |s| s.skills.push(skill_id));
}

/// `removeAutoSkill`.
pub(crate) fn remove_auto_skill(world: &mut World, player_oid: i32, skill_id: i32) {
    remove_then_stop(world, player_oid, |s| remove_first(&mut s.skills, skill_id));
}

/// `addAutoAction`.
pub(crate) fn add_auto_action(world: &mut World, player_oid: i32, action_id: i32) {
    add_then_start(world, player_oid, |s| insert(&mut s.actions, action_id));
}

/// `removeAutoAction`.
pub(crate) fn remove_auto_action(world: &mut World, player_oid: i32, action_id: i32) {
    remove_then_stop(world, player_oid, |s| {
        remove_first(&mut s.actions, action_id)
    });
}

// --- helpers ---------------------------------------------------------------

pub(crate) fn settings(world: &World, player_oid: i32) -> AutoUseSettings {
    world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .cloned()
        .unwrap_or_default()
}

/// One configured list, cloned alone: the loops need an owned id list, as
/// their bodies mutate `world`.
fn setting_list(
    world: &World,
    player_oid: i32,
    pick: fn(&AutoUseSettings) -> &Vec<i32>,
) -> Vec<i32> {
    world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .map(|s| pick(s).clone())
        .unwrap_or_default()
}

/// Change the settings in place, as the loop does without leaving the pool.
fn forget(world: &mut World, player_oid: i32, f: impl FnOnce(&mut AutoUseSettings)) {
    if let Some(s) = settings_mut(world, player_oid) {
        f(s);
    }
}

fn known_level(world: &World, player_oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .and_then(|b| b.0.get(&skill_id).copied())
}

fn busy_casting(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player_oid)
}
