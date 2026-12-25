//! Cubics (G29) — port of `model/cubic/Cubic` + `effecthandlers/SummonCubic`.
//!
//! A cubic is a satellite that periodically casts a skill for its owner. Unlike
//! a servitor it is **not a world object**: it has no template, no position and
//! no AI, and lives entirely on the player as a [`Cubics`] component. Other
//! players see it only as an id in the owner's `CharInfo`.
//!
//! 12 of the 28 `SummonCubic` skills are learnable on this dist — which is what
//! put cubics ahead of agathions (166 skills, none of them learnable).

use crate::data::cubic_data::{CubicSkill, CubicTargetType, CubicTemplate};
use crate::game_loop::combat::target;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::distance::{within_2d, within_3d};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::world::World;

/// `SummonCubic`'s `player.getStat().getValue(Stat.MAX_CUBIC, 1)`: one cubic,
/// plus what the `CubicMastery` effect adds (Cubic Mastery 143, Superior Cubic
/// Mastery 10075, Superior Summon Mastery 11254, Superior Heavy Armor Mastery
/// 10002).
fn max_cubics(world: &World, owner_oid: i32) -> usize {
    use crate::model::stats::Stat;
    let allowed = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&owner_oid)
        .map_or(1.0, |mods| {
            (1.0 + mods.add.get(&Stat::MaxCubic).copied().unwrap_or(0.0))
                * mods.mul.get(&Stat::MaxCubic).copied().unwrap_or(1.0)
        });
    // Java compares the count with the double; a fraction allows one more.
    allowed.ceil().max(0.0) as usize
}

/// One live cubic on a player.
#[derive(Debug, Clone, Copy)]
pub struct ActiveCubic {
    pub id: i32,
    pub level: i32,
    /// Written at summon time; no reader until the cubic display packet
    /// (`ExUserInfoCubic`-shaped) stops hard-coding its count.
    #[allow(dead_code)]
    pub slot: i32,
    /// Java `isGivenByOther()`: somebody else's skill summoned it.
    pub given_by_other: bool,
    /// The cubic's own object id.
    ///
    /// Java's `Cubic extends Creature`, and **the cubic — not its owner — is
    /// the caster**: `skill.activateSkill(this, target)`, with the cubic's
    /// `getBasePAtk()`/`getBaseMAtk()` both returning the template's
    /// `power / 10`. Passing the owner instead scaled cubic damage off the
    /// *player's* m.atk, which for a levelled mage is many times the intended
    /// value (Storm Cubic level 1 is `power=282` → m.atk **28.2**).
    ///
    /// So the cubic gets a real entity carrying `CombatStats` and `Vitals`,
    /// but **no `Npc`, `Player`, `RegionCell` or `Movement`** — every store
    /// sweep in the server is anchored on one of those, so it stays invisible
    /// to visibility, targeting, movement and AI while still being a valid
    /// caster for the damage formulas.
    pub caster_oid: i32,
    /// Absolute tick the cubic expires (`duration` seconds after summon).
    /// Java's `maxCount` is read into the template and never consulted, so a
    /// cubic lives out its duration however often it acts.
    pub expires_at_tick: u64,
}

/// Java `Player.getCubics()` — keyed by cubic id so re-summoning the same cubic
/// replaces rather than stacks.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Cubics(pub Vec<ActiveCubic>);

impl Cubics {
    pub fn ids(&self) -> Vec<i32> {
        self.0.iter().map(|c| c.id).collect()
    }
}

/// `effecthandlers/SummonCubic.instant`.
///
/// Java refuses when the owner is dead, mounted or observing. Re-summoning a
/// cubic the player already has **refuses outright if the existing one is a
/// higher level** ("What do we do in such case?" in the Java, which returns);
/// otherwise it replaces it.
///
/// `source_oid` is who cast the summoning skill.
pub(crate) fn summon_cubic(
    world: &mut World,
    source_oid: i32,
    owner_oid: i32,
    cubic_id: i32,
    cubic_level: i32,
) {
    if cubic_id < 0 {
        return;
    }
    // `!effected.isPlayer() || effected.isAlikeDead()`, then
    // `inObserverMode() || isMounted()`.
    let Some(mounted) = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map(crate::model::Player::is_mounted)
    else {
        return;
    };
    if mounted
        || crate::game_loop::helpers::is_alike_dead(world, owner_oid)
        || crate::game_loop::space::observation::is_observing(world, owner_oid)
        || crate::game_loop::olympiad::is_observing(world, owner_oid)
    {
        return;
    }
    // Java looks the template up only after making room, so a missing one
    // would cost the player a cubic for nothing (J, fixed): it is asked first.
    let Some(template) = world.data.cubic_data.get(cubic_id, cubic_level).cloned() else {
        return;
    };

    let existing = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).copied());
    if let Some(old) = existing {
        // A higher-level cubic is not downgraded by re-casting a weaker one.
        if old.level > cubic_level {
            return;
        }
        remove_cubic(world, owner_oid, cubic_id);
    } else {
        // At the cap, Java drops a random existing cubic:
        // `skip((int) (count * Rnd.nextDouble()))`.
        let count = world
            .objects
            .get_component::<Cubics>(&owner_oid)
            .map(|c| c.0.len())
            .unwrap_or(0);
        if count > 0 && count >= max_cubics(world, owner_oid) {
            let pick = world.roll(count as i32) as usize;
            let victim = world
                .objects
                .get_component::<Cubics>(&owner_oid)
                .and_then(|c| c.0.get(pick).map(|c| c.id));
            if let Some(v) = victim {
                remove_cubic(world, owner_oid, v);
            }
        }
    }

    let Some(caster_oid) = spawn_cubic_caster(world, owner_oid, &template) else {
        return;
    };
    let active = ActiveCubic {
        id: cubic_id,
        level: cubic_level,
        slot: template.slot,
        given_by_other: source_oid != owner_oid,
        caster_oid,
        expires_at_tick: world.tick + (template.duration.max(0) as u64) * TICKS_PER_SECOND,
    };
    if world.objects.get_component::<Cubics>(&owner_oid).is_none() {
        world.objects.add_components(&owner_oid, Cubics::default());
    }
    if let Some(c) = world.objects.get_component_mut::<Cubics>(&owner_oid) {
        c.0.push(active);
    }

    // Java's `activate()` schedules at a *fixed rate starting immediately*
    // (`scheduleAtFixedRate(..., 0, delay)`), so the cubic acts on the same
    // tick it is summoned rather than after one delay.
    schedule_action(world, owner_oid, cubic_id, world.tick);
    broadcast_cubic_change(world, owner_oid);
}

fn schedule_action(world: &mut World, owner_oid: i32, cubic_id: i32, at_tick: u64) {
    world.scheduler.schedule(
        at_tick,
        crate::scheduler::ScheduledTask::CubicAction {
            owner_oid,
            cubic_id,
        },
    );
}

/// The cubic's stats-only caster entity.
///
/// `power / 10` is Java's, in `CubicTemplate`'s constructor — the XML value is
/// ten times the base attack, and dropping the divide would overstate every
/// cubic hit tenfold.
fn spawn_cubic_caster(world: &mut World, owner_oid: i32, template: &CubicTemplate) -> Option<i32> {
    let oid = world.alloc_object_id()?;
    let atk = template.power / 10.0;
    let mut stats = crate::model::components::stats::CombatStats::default();
    stats.p_atk = atk;
    stats.m_atk = atk;
    // `spawn` first — `add_components` silently no-ops on an id the store has
    // never seen, which is how the first draft of this ended up with a caster
    // that had no stats at all.
    world.objects.spawn(oid, stats);
    // The level link — see `CubicOf`. Without it every cast is resisted.
    world.objects.add_components(
        &oid,
        crate::model::components::summons::CubicOf {
            owner_object_id: owner_oid,
        },
    );
    // A cubic is never attacked, but the damage path reads the caster's
    // vitals; give it something alive rather than a zeroed corpse.
    world.objects.add_components(&oid, Vitals::hp_full(1, 1));
    // Position is read for range/aggro bookkeeping; the cubic floats at its
    // owner, and follows them because it is re-read at cast time.
    if let Some(pos) = maybe_position(world, owner_oid) {
        world.objects.add_components(&oid, pos);
    }
    Some(oid)
}

/// Java `Cubic.deactivate()` — drop it and tell everyone.
pub(crate) fn remove_cubic(world: &mut World, owner_oid: i32, cubic_id: i32) {
    let caster = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).map(|c| c.caster_oid));
    if let Some(c) = world.objects.get_component_mut::<Cubics>(&owner_oid) {
        c.0.retain(|c| c.id != cubic_id);
    }
    // The caster entity dies with the cubic, or it leaks one entity per summon.
    if let Some(caster) = caster {
        world.objects.despawn(&caster);
    }
    broadcast_cubic_change(world, owner_oid);
}

/// Java `Player.stopCubics()`: every cubic deactivates.
pub(crate) fn stop_cubics(world: &mut World, owner_oid: i32) {
    stop_cubics_where(world, owner_oid, |_| true);
}

/// Java `Player.stopCubicsByOthers()`.
pub(crate) fn stop_cubics_by_others(world: &mut World, owner_oid: i32) {
    stop_cubics_where(world, owner_oid, |c| c.given_by_other);
}

fn stop_cubics_where(world: &mut World, owner_oid: i32, stops: impl Fn(&ActiveCubic) -> bool) {
    let ids: Vec<i32> = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .map(|c| c.0.iter().filter(|c| stops(c)).map(|c| c.id).collect())
        .unwrap_or_default();
    for id in ids {
        remove_cubic(world, owner_oid, id);
    }
}

/// Cubics do not survive their owner leaving the world (Java drops them in
/// `deleteMe`); nothing persists them. Their caster entities go with them.
pub(crate) fn on_owner_leave_world(world: &mut World, owner_oid: i32) {
    let casters: Vec<i32> = world
        .objects
        .get_component_mut::<Cubics>(&owner_oid)
        .map(|c| c.0.drain(..).map(|c| c.caster_oid).collect())
        .unwrap_or_default();
    for caster in casters {
        world.objects.despawn(&caster);
    }
}

/// `Cubic.readyToUseSkill` — one action attempt, then reschedule.
///
/// Java runs the action at a fixed rate and expires the cubic on a timer of
/// its own (`_expireTask` after `duration`); here the next action is pulled
/// forward to the expiry tick when it would fall past it, so the cubic goes
/// at its duration and not up to one `delay` late.
pub(crate) fn handle_cubic_action(world: &mut World, owner_oid: i32, cubic_id: i32) {
    let Some(active) = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).copied())
    else {
        return; // deactivated — the chain ends.
    };
    // `Player.doDie` deactivates every cubic; this covers an owner that died
    // by a path that skipped it.
    if is_dead(world, owner_oid) || world.tick >= active.expires_at_tick {
        remove_cubic(world, owner_oid, cubic_id);
        return;
    }
    let Some(template) = world.data.cubic_data.get(cubic_id, active.level).cloned() else {
        return;
    };

    match template.target_type {
        CubicTargetType::Target => {
            action_to_current_target(world, owner_oid, active.caster_oid, &template)
        }
        CubicTargetType::BySkill => {
            action_to_target_by_skill(world, owner_oid, active.caster_oid, &template)
        }
        CubicTargetType::Heal => action_heal(world, owner_oid, active.caster_oid, &template),
        CubicTargetType::Master => {
            if let Some(skill) = choose_skill(world, &template) {
                try_to_use_skill(
                    world,
                    owner_oid,
                    active.caster_oid,
                    owner_oid,
                    &template,
                    &skill,
                );
            }
        }
    }

    let next = world.tick + (template.delay.max(1) as u64) * TICKS_PER_SECOND;
    schedule_action(world, owner_oid, cubic_id, next.min(active.expires_at_tick));
}

/// `Cubic.actionToCurrentTarget`: the chosen skill at whatever the owner has
/// selected.
fn action_to_current_target(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    template: &CubicTemplate,
) {
    let skill = choose_skill(world, template);
    if let (Some(skill), Some(target)) = (skill, target::current(world, owner_oid)) {
        try_to_use_skill(world, owner_oid, caster_oid, target, template, &skill);
    }
}

/// `Cubic.actionToTargetBySkill`: the nested skill's own `target` decides; a
/// HEAL skill runs `actionHeal`, which walks the skills afresh.
fn action_to_target_by_skill(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    template: &CubicTemplate,
) {
    let Some(skill) = choose_skill(world, template) else {
        return;
    };
    match skill.target_type.unwrap_or(CubicTargetType::Target) {
        CubicTargetType::Master => {
            try_to_use_skill(world, owner_oid, caster_oid, owner_oid, template, &skill);
        }
        CubicTargetType::Heal => action_heal(world, owner_oid, caster_oid, template),
        // Java's switch has no BY_SKILL arm: such a skill does nothing.
        CubicTargetType::BySkill => {}
        CubicTargetType::Target => {
            if let Some(target) = target::current(world, owner_oid) {
                try_to_use_skill(world, owner_oid, caster_oid, target, template, &skill);
            }
        }
    }
}

/// `Cubic.tryToUseSkill`. Unless the skill aims at the master, the target
/// goes through `skill.getTarget(owner, target, false, false, false)`: an
/// ENEMY skill needs a live target the owner may attack, so a cubic never
/// strikes a friendly player or a Folk NPC the owner has selected. A door
/// needs `canUseOnStaticObjects`; then the template's and the skill's
/// conditions and the `successRate` roll.
fn try_to_use_skill(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    selected: i32,
    template: &CubicTemplate,
    cubic_skill: &CubicSkill,
) {
    let at_master = template.target_type == CubicTargetType::Master
        || (template.target_type == CubicTargetType::BySkill
            && cubic_skill.target_type == Some(CubicTargetType::Master));
    let target = if at_master {
        Some(selected)
    } else {
        skill_by_id(world, cubic_skill.skill_id, cubic_skill.skill_level).and_then(|skill| {
            crate::game_loop::skills::cast::target::resolve_handler_target(
                world,
                owner_oid,
                selected,
                skill.target_type,
                &skill,
                false,
            )
        })
    };
    let Some(target) = target else {
        return;
    };
    if !cubic_skill.can_use_on_static_objects
        && world
            .objects
            .has_component::<crate::model::door::Door>(&target)
    {
        return;
    }
    if template_conditions_ok(world, owner_oid, target, template)
        && skill_conditions_ok(world, owner_oid, target, cubic_skill)
        && world.roll(100) < cubic_skill.success_rate
    {
        cast(world, owner_oid, caster_oid, target, cubic_skill);
    }
}

/// `Cubic.actionHeal`: one `triggerRate` roll walked over **every** skill, so
/// a skill whose `successRate` roll fails hands over to the next one. Each
/// tries the most wounded of the owner, the party and their summons that meets
/// the conditions — the Life Cubic's three heals cover the 60–90, 30–60 and
/// 0–30 % bands at 13, 33 and 53 % — and heals with chance `1 − hp share`
/// (`Rnd.nextDouble() > currentHp / maxHp`).
fn action_heal(world: &mut World, owner_oid: i32, caster_oid: i32, template: &CubicTemplate) {
    let roll = world.roll(100);
    let mut cumulative = 0;
    for skill in &template.skills {
        cumulative += skill.trigger_rate;
        if cumulative <= roll || world.roll(100) >= skill.success_rate {
            continue;
        }
        let Some(target) = heal_target(world, owner_oid, template, skill) else {
            continue;
        };
        let share = crate::game_loop::helpers::hp_fraction(world, target).unwrap_or(0.0);
        if world.roll_f64() > share {
            cast(world, owner_oid, caster_oid, target, skill);
        }
        return;
    }
}

/// `CubicTemplate.validateConditions`: the template's `<conditions>`, each
/// read against the target.
fn template_conditions_ok(
    world: &World,
    owner_oid: i32,
    target: i32,
    template: &CubicTemplate,
) -> bool {
    conditions_ok(
        world,
        owner_oid,
        target,
        template.hp_condition,
        template.range,
        template.health_percent,
    )
}

/// `CubicSkill.validateConditions`: `targetDebuff` wants a debuffed target,
/// then the skill's own conditions, read as the template's are.
fn skill_conditions_ok(world: &World, owner_oid: i32, target: i32, skill: &CubicSkill) -> bool {
    !(skill.target_debuff && !crate::game_loop::skills::instant::has_debuff(world, target))
        && conditions_ok(
            world,
            owner_oid,
            target,
            skill.hp_condition,
            skill.range,
            skill.health_percent,
        )
}

/// The three `ICubicCondition`s. `HpCondition` and `HealthCondition` read the
/// **target**'s `getCurrentHpPercent()` (an int); `RangeCondition` is the
/// owner's 2D distance to it.
fn conditions_ok(
    world: &World,
    owner_oid: i32,
    target: i32,
    hp: Option<crate::data::cubic_data::HpCondition>,
    range: Option<i32>,
    health: Option<(i32, i32)>,
) -> bool {
    let pct = crate::game_loop::helpers::current_hp_percent(world, target);
    hp.is_none_or(|c| {
        if c.greater {
            pct > c.percent
        } else {
            pct < c.percent
        }
    }) && range.is_none_or(|range| within_2d(world, owner_oid, target, range as f64))
        && health.is_none_or(|(min, max)| pct > min && pct < max)
}

/// `Cubic.chooseSkill` — cumulative `triggerRate` weights over a single
/// `Rnd.nextDouble() * 100`, so the weights are shares of 100 rather than
/// independent rolls.
fn choose_skill(world: &mut World, template: &CubicTemplate) -> Option<CubicSkill> {
    let roll = world.roll(100);
    let mut cumulative = 0;
    for s in &template.skills {
        cumulative += s.trigger_rate;
        if cumulative > roll {
            return Some(s.clone());
        }
    }
    None
}

/// `Cubic.actionHeal`'s candidates. In a party: every live creature of that
/// party within `ALT_PARTY_RANGE` (the members and their summons, whose
/// `getParty()` is their owner's); alone: the owner's servitors and pet,
/// wherever they are. The owner joins last, and the most wounded by
/// `getCurrentHpPercent()` that passes the template's and the skill's
/// conditions wins, the first on a tie.
///
/// Java sorts the dead in too and then heals nobody when one of them comes
/// out lowest ("Life Cubic should not try to heal dead targets"), so a
/// fallen member would starve the living; the dead are skipped here (J,
/// fixed).
fn heal_target(
    world: &World,
    owner_oid: i32,
    template: &CubicTemplate,
    skill: &CubicSkill,
) -> Option<i32> {
    let mut candidates = Vec::new();
    if let Some(crate::model::components::social::PartyRef(pid)) = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&owner_oid)
        .copied()
        && let Some(party) = world.parties.get(&pid)
    {
        let range = f64::from(world.cfg.character.alt_party_range);
        for &member in &party.members {
            if member != owner_oid {
                candidates.push(member);
            }
            candidates.extend(crate::game_loop::servitor::summons_of(world, member));
        }
        candidates.retain(|&oid| within_3d(world, owner_oid, oid, range));
    } else {
        candidates.extend(crate::game_loop::servitor::summons_of(world, owner_oid));
    }
    candidates.push(owner_oid);
    candidates
        .into_iter()
        .filter(|oid| !is_dead(world, *oid))
        .filter(|oid| {
            template_conditions_ok(world, owner_oid, *oid, template)
                && skill_conditions_ok(world, owner_oid, *oid, skill)
        })
        .min_by_key(|oid| crate::game_loop::helpers::current_hp_percent(world, *oid))
}

/// `Cubic.activateCubicSkill` — nothing while the owner holds a reuse for the
/// skill; otherwise the cast animation is broadcast **from the owner**, since
/// the cubic has no object id of its own, the effects land with the cubic as
/// caster, and the owner takes the skill's reuse (`addTimeStamp`).
fn cast(world: &mut World, owner_oid: i32, caster_oid: i32, target: i32, cubic_skill: &CubicSkill) {
    let Some(skill) = skill_by_id(world, cubic_skill.skill_id, cubic_skill.skill_level) else {
        return;
    };
    if crate::game_loop::skills::cast::has_skill_reuse(world, owner_oid, &skill) {
        return;
    }
    let target_pos = maybe_position(world, target);
    if let (Some(caster), Some(pos), Some(tp)) = (
        world
            .objects
            .get_component::<crate::model::Player>(&owner_oid),
        maybe_position(world, owner_oid),
        target_pos,
    ) {
        let pkt = crate::network::server_packets::magic_skill_use(
            caster,
            &pos,
            (target, tp.x, tp.y, tp.z),
            world
                .objects
                .get_component::<crate::model::components::space::GroundSkillTarget>(&owner_oid)
                .map(|g| (g.x, g.y, g.z)),
            skill.id,
            skill.level,
            skill.hit_time,
            skill.reuse_delay_group,
            skill.reuse_delay,
        );
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
    }
    // The cubic floats with its owner — keep its position current so range and
    // aggro bookkeeping resolve from where the owner actually is.
    if let Some(pos) = maybe_position(world, owner_oid)
        && let Some(p) = world.objects.get_component_mut::<Position>(&caster_oid)
    {
        *p = pos;
    }
    // `skill.activateSkill(this, target)` — **the cubic** is the caster, so the
    // damage scales off the template's power, not the owner's m.atk.
    crate::game_loop::skills::effects::apply_skill_effects(world, caster_oid, target, &skill);
    // A zero reuse stamps nothing Java's `hasSkillReuse` would ever see.
    if skill.reuse_delay > 0 {
        crate::game_loop::skills::cast::add_time_stamp(world, owner_oid, &skill, skill.reuse_delay);
    }
}

fn broadcast_cubic_change(world: &mut World, owner_oid: i32) {
    // Java: `ExUserInfoCubic` to the owner, then `broadcastCharInfo` for the
    // players around, whose `CharInfo` carries the cubic id list.
    send_user_info_cubic(world, owner_oid);
    crate::game_loop::space::visibility::refresh_char_info(world, owner_oid);
}

/// `player.sendPacket(new ExUserInfoCubic(player))`.
pub(crate) fn send_user_info_cubic(world: &World, owner_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, owner_oid) else {
        return;
    };
    let cubic_ids = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .map(Cubics::ids)
        .unwrap_or_default();
    let agathion_id = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map_or(0, |p| p.agathion_id);
    let packet = crate::network::user_info::ex_user_info_cubic(owner_oid, &cubic_ids, agathion_id);
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}

fn set_agathion(world: &mut World, player_oid: i32, npc_id: i32) -> bool {
    match world
        .objects
        .get_component_mut::<crate::model::Player>(&player_oid)
    {
        Some(p) => {
            p.agathion_id = npc_id;
            true
        }
        None => false,
    }
}

/// `effects/SummonAgathion.instant`: a player target gets the agathion, and
/// is shown it with `ExUserInfoCubic` and `broadcastCharInfo`.
pub(crate) fn summon_agathion(world: &mut World, player_oid: i32, npc_id: i32) {
    if set_agathion(world, player_oid, npc_id) {
        broadcast_cubic_change(world, player_oid);
        crate::game_loop::quests::notify_agathion(world, player_oid, npc_id, true);
    }
}

/// `effects/UnsummonAgathion.instant` on the caster: only when one is out.
pub(crate) fn unsummon_agathion(world: &mut World, player_oid: i32) {
    let out = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .map_or(0, |p| p.agathion_id);
    if out > 0 && set_agathion(world, player_oid, 0) {
        broadcast_cubic_change(world, player_oid);
        crate::game_loop::quests::notify_agathion(world, player_oid, out, false);
    }
}

/// `setAgathionId(0)` with no packet of its own, as `doDie` and the Olympiad's
/// `cleanEffects` do it.
pub(crate) fn clear_agathion(world: &mut World, player_oid: i32) {
    set_agathion(world, player_oid, 0);
}
