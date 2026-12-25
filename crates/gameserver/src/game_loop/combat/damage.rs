use super::attacker_display_name;
use super::is_npc_oid;
use super::refresh_attack_stance;
use crate::game_loop::net::broadcast;
use crate::game_loop::quests::DamageReturn;
use crate::game_loop::skills::cast::break_cast;
use crate::game_loop::space::position;
use crate::game_loop::{helpers, npc};
use crate::model::components::combat::Casting;
use crate::model::components::stats::PlayerVitals;
use crate::model::components::stats::Speeds;
use crate::model::components::stats::Vitals;
use crate::model::formulas;
use crate::model::npc::NpcAi;
use crate::model::npc::NpcIntention;
use crate::model::npc::{AggroList, Npc};
use crate::model::stats::BaseStat;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// What Java's `reduceCurrentHp(amount, attacker, skill, isDOT, directlyToHp,
/// critical, reflect)` carries besides the amount — the context its
/// `OnCreatureDamageDealt`/`OnCreatureDamageReceived` events publish, which is
/// all the damage triggers read.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DamageHit {
    /// `isDOT`.
    pub dot: bool,
    /// `skill != null`.
    pub skill: bool,
    /// `skill.isMagic()` — picks the crit line `sendDamageMessage` sends.
    pub magic: bool,
    pub critical: bool,
    pub reflect: bool,
    /// The skill's `getCastRange()` (0 with no skill): a player hit by a skill
    /// with a cast range takes nothing from an attacker who cannot see them.
    pub cast_range: i32,
    /// The skill's id (0 with no skill), for the `ExDamagePopUp` icon.
    pub skill_id: i32,
    /// The call is the three-argument `reduceCurrentHp(amount, attacker,
    /// skill)` overload, which `Summon` and `Doppelganger` override to tell
    /// the owner what their creature took. `doAttack`'s calls are not.
    pub overload: bool,
    /// `directlyToHp` — a player's CP does not soak the hit. Backstab's
    /// `doAttack` is the one skill caller that sets it.
    pub direct_to_hp: bool,
}

impl DamageHit {
    /// A skill hit: every other flag false. A three-argument
    /// `reduceCurrentHp(amount, attacker, skill)` also sets `overload`.
    pub(crate) const SKILL: Self = Self {
        dot: false,
        skill: true,
        magic: false,
        critical: false,
        reflect: false,
        cast_range: 0,
        skill_id: 0,
        overload: false,
        direct_to_hp: false,
    };
}

/// `Creature.reduceCurrentHp`'s amount after the damage events: the
/// `DAMAGE_LIMIT` cap (a GM attacker is exempt), then the PvP/PvE damage-taken
/// stats, each floored at -80 %. A player hit by a skill with a cast range
/// takes 0 when the attacker has no line of sight to them.
pub(crate) fn damage_taken(
    world: &World,
    attacker: i32,
    target: i32,
    amount: f64,
    hit: DamageHit,
) -> f64 {
    use crate::model::stats::Stat;
    let mut amount = amount;
    if !helpers::is_gm(world, attacker) {
        let cap = helpers::stat_add(world, target, Stat::DamageLimit);
        if cap > 0.0 {
            amount = amount.min(cap);
        }
    }
    let taken = |stat: Stat| (100.0 + helpers::stat_add(world, target, stat).max(-80.0)) / 100.0;
    amount *= if helpers::is_playable(world, attacker) {
        taken(Stat::PvpDamageTaken)
    } else {
        taken(Stat::PveDamageTaken)
    };
    let attacker_npc = npc::npc_template(world, attacker);
    if attacker_npc.is_some_and(|t| t.is_raid()) || npc::minions::is_raid_minion(world, attacker) {
        amount *= taken(Stat::PveDamageTakenRaid);
    } else if attacker_npc.is_some_and(|t| t.is_monster()) {
        amount *= taken(Stat::PveDamageTakenMonster);
    }
    if !is_npc_oid(target)
        && !hit.dot
        && hit.skill
        && hit.cast_range > 0
        && let (Some(from), Some(to)) = (
            position::maybe_position(world, attacker),
            position::maybe_position(world, target),
        )
        && !position::can_see_object(world, attacker, &from, target, &to)
    {
        amount = 0.0;
    }
    amount
}

/// `CreatureStatus.reduceHp` / `PlayerStatus.reduceHp`: a GM whose access
/// level may not give damage deals none. `asPlayer()` is the owner for a
/// summon.
pub(crate) fn gm_cannot_give_damage(world: &World, attacker: i32) -> bool {
    let player = if world
        .objects
        .has_component::<crate::model::Player>(&attacker)
    {
        Some(attacker)
    } else {
        crate::game_loop::servitor::owner_of(world, attacker)
    };
    player
        .and_then(|p| world.objects.get_component::<crate::model::Player>(&p))
        .is_some_and(|p| p.is_gm(&world.data) && !p.access_level_def(&world.data).give_damage)
}

/// The two events at the top of Java `Creature.reduceCurrentHp`, ahead of the
/// damage cap, the PvP/PvE damage-taken modifiers and the HP-block check in
/// `reduceHp`: `OnCreatureDamageDealt` on the attacker, then
/// `OnCreatureDamageReceived` on the victim. Returns the listeners'
/// `DamageReturn`, if any: a script's terminate or override, or the
/// `AbsorbDamage` override.
pub(crate) fn fire_damage_events(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<DamageReturn> {
    crate::game_loop::skills::effects::fire_damage_dealt_triggers(
        world, attacker, target, damage, hit,
    );
    crate::game_loop::skills::effects::fire_damage_received_triggers(
        world, target, attacker, damage, hit,
    );
    crate::game_loop::skills::effects::triggers::fire_death_blow_triggers(
        world, target, attacker, damage,
    );
    let script = crate::game_loop::quests::dispatch::notify_damage_received(
        world, target, attacker, damage, hit.skill,
    );
    script.or_else(|| {
        crate::game_loop::skills::effects::absorb_damage(world, target, attacker, damage, hit)
            .map(DamageReturn::Override)
    })
}

/// `Creature.doAttack`'s opening multiplier, ahead of the counter, the magic
/// reflect and the absorbs: on a hit that is neither a DoT nor a reflect, the
/// attacker's `REAR_DAMAGE_RATE` when it stands behind the target
/// (`isBehind`). Java's `IMMOBILE_DAMAGE_*` pair, which sits just above it,
/// has no carrier on this dist and no stat here.
///
/// Both doAttack ports call it: the auto-attack before
/// [`apply_attack_damage`], the skill hit at the top of `apply_skill_damage`.
pub(crate) fn do_attack_multipliers(
    world: &World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
) -> f64 {
    use crate::model::stats::Stat;
    let mut damage = damage;
    if !is_dot {
        let pos = |oid| {
            world
                .objects
                .get_component::<crate::model::components::space::Position>(&oid)
                .copied()
        };
        if let (Some(a), Some(t)) = (pos(attacker), pos(target))
            && crate::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading)
                == crate::model::movement::Position::Back
        {
            damage *= helpers::stat_mul(world, attacker, Stat::RearDamageRate);
        }
    }
    damage
}

/// Damage application shared by auto-attacks (and reusable by future physical
/// skills): route to the right victim kind, waking NPC AI / breaking player
/// casts / killing at 0 HP. `is_dot` is Java `CreatureStatus.reduceHp`'s
/// `isDOT` — the one exemption from `HP_BLOCK` (Celestial Shield, …) besides
/// a skill's own HP cost, which never reaches this shared path at all.
/// Java `Creature.doAttack`'s tail — the on-hit reactions that wrap the plain
/// HP reduction: the attacker's **vampiric absorb** before the damage lands,
/// and the target's **damage reflect** after.
///
/// Separate from [`apply_physical_damage`] because that is the
/// `reduceCurrentHp` analog, and Java's own non-attack damage sources (a
/// `DamageZone` tick) call *that* directly — a lava pool neither feeds a
/// vampire nor gets reflected.
///
/// `skill_magic` is `None` for an auto-attack and `Some(is_magic)` for a skill
/// hit; both gates need it (`skill == null` for the absorb,
/// `skill.isMagic()` for the reflect's defence cap).
pub(crate) fn apply_attack_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
    critical: bool,
    skill_magic: Option<bool>,
    cast_range: i32,
) {
    let hit = DamageHit {
        dot: is_dot,
        skill: skill_magic.is_some(),
        magic: skill_magic == Some(true),
        critical,
        reflect: false,
        cast_range,
        // `apply_skill_damage` sets the hit's skill around this call.
        skill_id: world.quest_attack_skill.unwrap_or(0),
        overload: false,
        direct_to_hp: false,
    };
    apply_attack_hit(world, attacker, target, damage, hit);
}

/// [`apply_attack_damage`] with the whole `doAttack` context supplied — what
/// a skill hit needs to pass Backstab's `directlyToHp`.
pub(crate) fn apply_attack_hit(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    // "Check if fake players should aggro each other." — the whole
    // `doAttack` is skipped.
    if crate::game_loop::npc::fake_player::spares(world, attacker, target) {
        return;
    }
    let skill_magic = hit.skill.then_some(hit.magic);
    // `doAttack`: `target.getAI().clientStartAutoAttack()` — an attackable
    // NPC target draws (the player side is `player_receive_damage`'s).
    super::npc_client_start_auto_attack(world, target);
    // `doAttack`: `target.getAI().notifyAction(ATTACKED, this)` ahead of the
    // damage — for a player, `PlayerAI.onActionAttacked` sends the servitors
    // in the defending stance after the attacker.
    if attacker != target && world.objects.has_component::<crate::model::Player>(&target) {
        crate::game_loop::servitor::defend_owner(world, target, attacker);
    }
    // …then `getAI().clientStartAutoAttack()` for an attackable NPC attacker.
    super::npc_client_start_auto_attack(world, attacker);
    absorb_damage_to_hp(world, attacker, target, damage, skill_magic);
    absorb_damage_to_mp(world, attacker, target, damage, skill_magic);
    apply_physical_damage(world, attacker, target, damage, hit);
    reflect_damage(world, attacker, target, damage, hit, skill_magic);
    attack_break(world, target, damage);
}

/// `Creature.doAttack`'s "Absorb HP from the damage inflicted" block.
///
/// Java's gates, in order: not in PvP unless `VampiricAttackAffectsPvP`, and
/// not on a skill unless `VampiricAttackWorkWithSkills` — **False** on this
/// dist, so Vampiric Rage feeds off auto-attacks only. A bow drains like any
/// other weapon: the "Do not absorb if weapon is ranged" guard of older Java
/// is gone at this revision.
///
/// The absorbed amount is clamped three times: by the healer's missing HP, by
/// the victim's *current* HP (you cannot drain more than is there), and by the
/// victim's `ABSORB_DAMAGE_DEFENCE` multiplier.
fn absorb_damage_to_hp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    skill_magic: Option<bool>,
) {
    use crate::model::components::stats::{StatModifiers, Vitals};
    use crate::model::stats::Stat;
    // Java has no DoT gate here: a DoT tick is a `doAttack` too (round 23).
    if skill_magic.is_some() && !world.cfg.character.vampiric_attack_works_with_skills {
        return;
    }
    // `isPvP` here is Java's narrow one: a *playable* hitting a *playable*
    // (a pet or servitor counts) or a fake player.
    // `target.isFakePlayer()` counts as a playable target.
    let is_pvp = helpers::is_playable(world, attacker)
        && (helpers::is_playable(world, target)
            || crate::game_loop::npc::fake_player::is_fake(world, target));
    if is_pvp && !world.cfg.character.vampiric_attack_affects_pvp {
        return;
    }

    let Some(mods) = world.objects.get_component::<StatModifiers>(&attacker) else {
        return;
    };
    let absorb_percent =
        crate::model::stat_finalize::finalize(mods, Stat::AbsorbDamagePercent, 0.0);
    if absorb_percent <= 0.0 {
        return;
    }
    let vampiric_sum = crate::model::stat_finalize::finalize(mods, Stat::VampiricSum, 0.0);
    // `VampiricChanceFinalizer`: `min(1, vampiricSum / (absorbPercent·100) / 100)`.
    let chance = (vampiric_sum / (absorb_percent * 100.0) / 100.0).min(1.0);
    if world.roll_f64() >= chance {
        return;
    }

    let Some(healer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    // Java's first `min` uses **`getMaxRecoverableHp()`**, not `getMaxHp()`:
    // `Math.min(absorbHpPercent * damage, _stat.getMaxRecoverableHp() - _status.getCurrentHp())`.
    // `LimitHp`'s learnable carriers (Noblesse Harmony 1326, Noblesse Symphony
    // 1327) therefore cap what a vampiric swing can drain back, the same way
    // they cap a heal. (`HpDrain.instant` is the exception that proves it — that
    // handler reads plain `getMaxHp()`, and the asymmetry is Java's.)
    let recoverable = crate::game_loop::skills::effects::max_recoverable(
        world,
        attacker,
        Stat::MaxRecoverableHp,
        healer.max_hp as f64,
    );
    let missing = recoverable - healer.cur_hp;
    let victim_hp = world
        .objects
        .get_component::<Vitals>(&target)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0);
    // Java truncates to `int` at each step, so the two `min`s are integer ones.
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_hp.trunc());
    // `absorbDamage *= target.getStat().getValue(ABSORB_DAMAGE_DEFENCE, 1)` —
    // read off the **victim**, after both `min`s. It is live: *Blood Siphon
    // Resistance* (14765) grants it and sits on 891 templates, four of them
    // spawned (Queen Shyeed, Plague Golem, Flamestone Giant, Uruka). See
    // [`Stat::AbsorbDamageDefence`] for why a "resistance" makes the target
    // *better* to drain — that direction is Java's, not a porting slip.
    absorbed *= crate::model::stat_finalize::finalize(
        world
            .objects
            .get_component::<StatModifiers>(&target)
            .unwrap_or(&StatModifiers::default()),
        Stat::AbsorbDamageDefence,
        1.0,
    );
    if absorbed <= 0.0 {
        return;
    }
    helpers::absorb_into_hp(world, attacker, absorbed);
    crate::game_loop::skills::effects::broadcast_vitals(world, attacker);
}

/// `Creature.reduceCurrentHp`'s "Absorb MP from the damage inflicted" block —
/// `MpVampiricAttack` (Weapon Mastery 250), the MP twin of
/// [`absorb_damage_to_hp`].
///
/// **The two gates are shaped opposite ways and that is not a typo.** HP
/// vampirism asks `skill == null || VAMPIRIC_ATTACK_WORKS_WITH_SKILLS` — it
/// works with *melee* and needs a config to reach skills. MP vampirism asks
/// `skill != null || MP_VAMPIRIC_ATTACK_WORKS_WITH_MELEE` — it works with
/// *skills* and needs a config to reach melee. Both configs are off on this
/// dist, so Weapon Mastery drains MP on skill hits only.
fn absorb_damage_to_mp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    skill_magic: Option<bool>,
) {
    use crate::model::components::stats::{StatModifiers, Vitals};
    use crate::model::stats::Stat;
    // Java has no DoT gate here: a DoT tick is a `doAttack` too (round 23).
    if skill_magic.is_none() && !world.cfg.character.mp_vampiric_attack_work_with_melee {
        return;
    }
    let is_pvp = helpers::is_playable(world, attacker)
        && (helpers::is_playable(world, target)
            || crate::game_loop::npc::fake_player::is_fake(world, target));
    if is_pvp && !world.cfg.character.mp_vampiric_attack_affects_pvp {
        return;
    }
    let Some(mods) = world.objects.get_component::<StatModifiers>(&attacker) else {
        return;
    };
    let absorb_percent =
        crate::model::stat_finalize::finalize(mods, Stat::AbsorbManaDamagePercent, 0.0);
    if absorb_percent <= 0.0 {
        return;
    }
    let vampiric_sum = crate::model::stat_finalize::finalize(mods, Stat::MpVampiricSum, 0.0);
    // `MpVampiricChanceFinalizer`: `min(1, sum / (percent·100) / 100)`.
    let chance = (vampiric_sum / (absorb_percent * 100.0) / 100.0).min(1.0);
    if world.roll_f64() >= chance {
        return;
    }
    let Some(drainer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    // Java caps at `getMaxRecoverableMp() - getCurrentMp()`.
    let (max_mp, cur_mp) = (f64::from(drainer.max_mp), drainer.cur_mp);
    let missing = crate::game_loop::skills::effects::max_recoverable(
        world,
        attacker,
        crate::model::stats::Stat::MaxRecoverableMp,
        max_mp,
    ) - cur_mp;
    let victim_mp = world
        .objects
        .get_component::<Vitals>(&target)
        .map(|v| v.cur_mp)
        .unwrap_or(0.0);
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_mp.trunc());
    if absorbed <= 0.0 {
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&attacker) {
        v.cur_mp = (v.cur_mp + absorbed).min(v.max_mp as f64);
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, attacker);
}

/// `Creature.doAttack`'s reflect block: the target bounces
/// `REFLECT_DAMAGE_PERCENT`% of what it just took back at the attacker.
///
/// **"When killing blow is made, the target doesn't reflect"** — Java skips the
/// whole block when the target died or is HP-blocked (a Celestial Shield
/// bearer bounces nothing), and skips DoT ticks and reflected damage itself
/// (no infinite ping-pong). The bounced amount is capped by the target's
/// max HP and then by its own defence: `mDef · 1.5` for a magic skill, `pDef`
/// otherwise.
fn reflect_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
    skill_magic: Option<bool>,
) {
    use crate::model::components::stats::{CombatStats, StatModifiers, Vitals};
    use crate::model::stats::Stat;
    if hit.dot || hit.reflect || damage <= 0.0 {
        return;
    }
    if helpers::is_dead(world, target)
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
    {
        return;
    }
    let target_is_player = !is_npc_oid(target);
    let limit = if target_is_player {
        world.cfg.character.player_reflect_percent_limit
    } else {
        world.cfg.character.non_player_reflect_percent_limit
    };
    let Some(mods) = world.objects.get_component::<StatModifiers>(&target) else {
        return;
    };
    // The target's `REFLECT_DAMAGE_PERCENT` less the attacker's
    // `REFLECT_DAMAGE_PERCENT_DEFENSE` (`DamageShieldResist`), then the clamp.
    let percent = crate::model::stat_finalize::finalize(mods, Stat::ReflectDamagePercent, 0.0)
        - helpers::stat_value(world, attacker, Stat::ReflectDamagePercentDefense, 0.0);
    let percent = percent.min(limit);
    if percent <= 0.0 {
        return;
    }
    let mut reflected = ((percent / 100.0) * damage).trunc();
    let (max_hp, p_def, m_def) = {
        let v = world.objects.get_component::<Vitals>(&target);
        let cs = world.objects.get_component::<CombatStats>(&target);
        (
            v.map(|v| v.max_hp as f64).unwrap_or(0.0),
            cs.map(|c| c.p_def).unwrap_or(0.0),
            cs.map(|c| c.m_def).unwrap_or(0.0),
        )
    };
    reflected = reflected.min(max_hp);
    // Java holds `reflectedDamage` in an `int`, so the magic cap's
    // `(int) Math.min(reflectedDamage, mDef * 1.5)` truncates the fractional
    // half — a 25.06 mDef caps at 37, not 37.59.
    reflected = if skill_magic == Some(true) {
        reflected.min(m_def * 1.5)
    } else {
        reflected.min(p_def)
    }
    .trunc();
    if reflected <= 0.0 {
        return;
    }
    // `target.doAttack(reflectedDamage, this, skill, isDOT, directlyToHp,
    // critical, true)` — the hit's own skill and criticality ride along, and
    // the `reflect` flag is what stops this from bouncing back again. It is a
    // `doAttack` (round 23): the reflector's absorbs run on it and it can
    // break the attacker's cast.
    apply_attack_hit(
        world,
        target,
        attacker,
        reflected,
        DamageHit {
            reflect: true,
            ..hit
        },
    );
}

/// Java `Creature.reduceCurrentHp`, routed to the victim kind. `hit` is the
/// call's own context: reflect, zone and counter damage each pass what Java
/// hands there (zone damage a null skill, a counter its triggering skill).
///
/// It ends with the attacker's `sendDamageMessage` for the amount that landed,
/// after the HP cut and any death.
pub(crate) fn apply_physical_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    let landed = if is_npc_oid(target) {
        npc_receive_damage(world, target, attacker, damage, hit)
    } else {
        // `Creature.reduceCurrentHp`: `if (isPlayer() && isFakeDeath() &&
        // Config.FAKE_DEATH_DAMAGE_STAND && amount > 0) stopFakeDeath(true)`.
        // With the key off a rogue could feign death and soak a whole fight
        // from the floor, which is why this dist turns it on.
        if damage > 0.0 && world.cfg.character.fake_death_damage_stand {
            crate::game_loop::skills::effects::break_fake_death_on_damage(world, target);
        }
        // A listener's `terminate` drops the hit before anything else:
        // no cap, no HP cut, no damage message.
        let damage = match fire_damage_events(world, attacker, target, damage, hit) {
            Some(DamageReturn::Terminate) => return,
            Some(DamageReturn::Override(d)) => d,
            None => damage,
        };
        let damage = damage_taken(world, attacker, target, damage, hit);
        // `CreatureStatus.reduceHp`'s invul gate — after the events, which
        // see a blocked hit too, and ahead of the message, which reports it.
        if hit.dot || !crate::game_loop::skills::abnormal::is_hp_blocked(world, target) {
            // `PlayerStatus.reduceHp`: `if (!isDOT) { calcStunBreak …
            // calcRealTargetBreak }` — a hit can shake a stun or a Real
            // Target mark off. DoT ticks are excluded, so a poison cannot
            // free you. Java reaches them only past its early returns: a
            // corpse, an offline shop and an unfaced Duelist Fury roll
            // nothing and lose nothing.
            let reaches_breaks = !helpers::is_dead(world, target)
                && !crate::game_loop::commerce::offline_trade::is_damage_immune(world, target)
                && !crate::game_loop::skills::abnormal::fury_unfaced(world, target, attacker);
            if !hit.dot && reaches_breaks {
                crate::game_loop::skills::effects::try_break_stun(world, target);
                crate::game_loop::skills::effects::try_break_real_target(world, target);
            }
            player_receive_damage_ex(world, target, attacker, damage, hit);
        }
        Some(damage)
    };
    if let Some(amount) = landed {
        super::send_damage_message(world, attacker, target, amount as i32, hit);
        crate::game_loop::olympiad::matches::add_damage(world, attacker, target, amount as i32);
    }
    if is_npc_oid(target) {
        crate::game_loop::siege::siege_flag_was_hit(world, target);
    }
    if hit.overload {
        super::damage_message::creature_received_damage(world, target, attacker, damage as i32);
    }
}

/// `Attackable.reduceCurrentHp` → `addDamage`/`addDamageHate` + the
/// `onEvtAttacked` AI reaction, then `super.reduceCurrentHp` — the damage
/// events, the HP cut and `doDie`. Returns the amount `sendDamageMessage`
/// reports, `None` where Java would not reach it.
pub(crate) fn npc_receive_damage(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    if helpers::is_dead(world, npc_oid) {
        return None;
    }
    // `UCTower.reduceCurrentHp` overrides the whole call (round 51): see
    // `uc_tower_reduce_current_hp`. No damage message follows.
    if crate::game_loop::events::underground_coliseum::is_tower(world, npc_oid) {
        uc_tower_reduce_current_hp(world, npc_oid, attacker_oid, damage);
        return None;
    }
    // `Artefact.reduceCurrentHp`: both overloads are empty — no events, no HP
    // cut, no damage message (round 51).
    if crate::game_loop::skills::cast::target::is_artefact(world, npc_oid) {
        return None;
    }
    // `skill == null` — the auto-attack discriminator `Attackable` uses to
    // decide whether `HATE_ATTACK` applies (G34 S4).
    let auto_attack = !hit.skill;
    // `Summon.isInvul()` (its owner's spawn protection) is part of the
    // `isHpBlocked` gate below, after the events, as in `reduceHp`.
    // A trap is `setInvul(true)`: the hit is blocked the same way.
    if crate::game_loop::skills::trap::is_trap(world, npc_oid) {
        return Some(damage);
    }
    // `ai/others/Servitors/SinEater`'s `ON_CREATURE_ATTACKED` bark (a no-op for
    // every other NPC).
    (world.script_hooks.on_npc_attacked)(world, npc_oid);
    crate::game_loop::fort::commander_was_hit(world, npc_oid, attacker_oid);
    let (level, folk) = world
        .objects
        .get_component::<Npc>(&npc_oid)?
        .template(&world.data)
        .map_or((1, false), |t| (t.level, t.has_folk_status()));
    // `NpcStatus.reduceHp` / `SummonStatus.reduceHp`: a duellist who hits
    // something outside the duel has interrupted it. `FolkStatus` overrides
    // the whole method and interrupts nothing.
    if !folk {
        crate::game_loop::combat::duel::interrupt_on_npc_hit(world, npc_oid, attacker_oid);
    }
    let now = world.tick;
    // Resolved before the component borrow below. `CHAMPION_HP == 0` disables
    // the division in Java (the `!= 0` guard), so it maps to a ×1 divisor.
    //
    // `SiegeFlagStatus.reduceHp` — an advanced HQ takes half, at the HP cut
    // only: the events, the cap and the damage message see the whole hit.
    // Java omits an `else` and applies `value/2` *and* `value` for 1.5x;
    // fixed (plan F16, see `AdvancedHeadquarter`).
    let hp_divisor = {
        let cfg = &world.cfg.champion;
        let is_champion = cfg.enable
            && world
                .objects
                .get_component::<Npc>(&npc_oid)
                .is_some_and(|n| n.champion);
        if is_champion && cfg.hp != 0 {
            cfg.hp as f64
        } else if world
            .objects
            .has_component::<crate::model::components::player::AdvancedHeadquarter>(&npc_oid)
        {
            2.0
        } else {
            1.0
        }
    };

    // `Attackable.reduceCurrentHp` opens with the loot-privilege block: a
    // big-enough command channel claims (or refreshes) raid looting rights
    // with this hit.
    crate::game_loop::party::command_channel::on_raid_attacked_loot_rights(
        world,
        npc_oid,
        attacker_oid,
    );

    let hate_attack_mul = if auto_attack {
        helpers::stat_mul(world, attacker_oid, crate::model::stats::Stat::HateAttack)
    } else {
        1.0
    };
    let mut became_running = false;
    let mut think_now = false;
    let mut attacked_reflex = false;
    let core_ai_disabled = world
        .objects
        .has_component::<crate::model::components::combat::CoreAiDisabled>(&npc_oid);
    let mut died = false;
    // `SummonAI.onActionAttacked` — an **owned summon** is not an `Attackable`
    // in Java: no hate, no fight-back reflex of its own. It reacts only
    // through `SummonAI`, once the hit has landed below: the `ServitorMode`
    // "defending" stance (`_isDefending`, action 1104) sends the owner's
    // defending servitors after the attacker (`allServitorsDefend`), the
    // passive stance sidesteps (`avoidAttack`).
    let summon_retaliates = !world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&npc_oid);
    // `FriendlyNpc.addDamage`: a playable's or another friendly's blow never
    // reaches the hate list, and `FriendlyNpcAI.onActionAttacked` is empty, so
    // even a monster's blow only adds damage and hate — no fight-back reflex.
    let friendly_victim = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.friendly_ai(&world.data));
    let attacker_ignored = friendly_victim
        && (helpers::is_playable(world, attacker_oid)
            || world
                .objects
                .get_component::<Npc>(&attacker_oid)
                .is_some_and(|n| n.friendly_ai(&world.data)));
    let trap_hit = crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid);
    // `addDamage` → `notifyAction(ATTACKED)` → `AttackableAI.onActionAttacked`'s
    // faction call, ahead of this blow's hate and of `NpcStatus` putting the
    // attacker on the attack-by list. An owned summon (`SummonAI`) and a
    // friendly (`FriendlyNpcAI`'s empty handler) call nobody.
    let summon_victim = world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&npc_oid);
    // A `Folk` is no `Attackable`: no `addDamage`, so no faction call, no
    // hate and no AI reaction.
    if !folk && !friendly_victim && !summon_victim && attacker_oid != npc_oid {
        npc::ai::faction::faction_call_on_attacked(world, npc_oid, attacker_oid, false);
    }
    // `addDamageHate`: an untargetable NPC a player summoned (a symbol
    // totem) hands the hate and the damage to that player.
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    // `addDamageHate`: `if (attacker == this) return;`. A monster whose own
    // poison ticked on it turned on itself.
    // `addDamage(attacker, (int) value, skill)`: hate is
    // `(long) damage * 100 / (getLevel() + 7)`, integer division.
    //
    // `Attackable.reduceCurrentHp` then scales it by the attacker's
    // `HATE_ATTACK` — but **only when `skill == null`**, i.e. for an
    // auto-attack. A skill's hate is deliberately not amplified, which is
    // why Sword/Blunt Weapon Mastery (217) helps a tank hold aggro through
    // ordinary swings and does nothing for their taunts. `hateValue *=`
    // on a `long` and the `(int)` cast truncate the product.
    let hate = ((damage as i64 * 100 / i64::from(level + 7)) as f64 * hate_attack_mul).trunc();
    // "traps does not cause aggro" — damage is tallied, hate is not.
    // Any other blow whose hate comes to 0 still adds 1 (`addDamageHate`'s
    // two `aggro == 0` arms).
    let hate = if trap_hit {
        0.0
    } else if hate == 0.0 {
        1.0
    } else {
        hate
    };
    // `Defender.addDamageHate` refuses the hate (and the damage tally) of
    // another `Defender`, and a field defender's zero-damage touch. Only the
    // two `addDamageHate` calls are refused: `addDamage` still notifies
    // ATTACKED, so the reflex (intention, run, stance) runs, and with no hate
    // the next think goes back to ACTIVE.
    // `Attackable.addDamageHate` also refuses a fake player's hate on a fake
    // player without `FakePlayerAggroFPC`.
    let spared = crate::game_loop::npc::fake_player::spares(world, npc_oid, attacker_oid);
    let refuse_fresh = spared
        || crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, 1.0);
    // `addDamage`: "If monster is on walk - stop it", before the AI hears of
    // the blow.
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        crate::game_loop::npc::walkers::stop_by_attack(world, npc_oid);
    }
    let refuse_blow = spared
        || crate::game_loop::siege::defender_refuses_hate(
            world,
            npc_oid,
            attacker_oid,
            damage.trunc(),
            hate,
        );
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        let (mut aggro, mut ai, speeds) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi, &Speeds)>(&npc_oid)?;
        // `onActionAttacked`, ahead of the blow's own hate: "Add the attacker
        // to the _aggroList of the actor if not present" —
        // `addDamageHate(attacker, 0, 1)`. Keyed on the attacker itself, as
        // `isInAggroList(attacker)` is (a totem never is: its hate goes on).
        let fresh = !aggro.0.contains_key(&attacker_oid);
        let reflex = !friendly_victim && summon_retaliates && !trap_hit;
        if reflex && fresh && !refuse_fresh {
            aggro.0.entry(holder).or_default().hate += 1.0;
        }
        // `me.getMostHated() != getTarget()`, read after that touch and
        // before the blow's own hate.
        let most_hated = aggro.most_hated();
        // The damage tally is kept either way — it is what `doDie` reads to
        // decide who gets the kill credit, and that is true of a summon that
        // never fought back. `AggroInfo` sums whole damage.
        if !refuse_blow {
            let entry = aggro.0.entry(holder).or_default();
            entry.damage += damage.trunc();
            if friendly_victim || reflex {
                entry.hate += hate;
            }
        }
        if reflex {
            // `onEvtAttacked`: reset the calm-after-spawn counter, arm the
            // attack timeout, run.
            if ai.global_aggro < 0 {
                ai.global_aggro = 0;
            }
            ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
            became_running = !speeds.running;
            // `if (!me.isCoreAIDisabled())`: `setIntention(ATTACK, attacker)`
            // when the intention was not ATTACK, or when the most-hated is not
            // the AI's target. `CreatureAI.onIntentionAttack` then thinks at
            // once (`notifyAction(THINK)`) rather than on the next 1 s tick —
            // on a change of intention, or of target (`getTarget() !=
            // attacker`).
            if !core_ai_disabled {
                think_now = attack_intention_on_attacked(&mut ai, attacker_oid, most_hated);
            }
            attacked_reflex = true;
        }
    }
    // `setRunning()` broadcasts its ChangeMoveType and NpcInfo at once, ahead
    // of the think's chase.
    if became_running {
        npc::ai::set_running(world, npc_oid);
    }
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }

    // `Guard.addDamage`: after `super.addDamage`, the struck guard follows the
    // attacker with `addDamageHate(attacker, 0, 10)`, and so does every other
    // guard within 500 — a town guard hit by anyone brings the post with it.
    if !folk
        && attacker_oid != npc_oid
        && world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.is_guard(&world.data))
    {
        let mut guards = vec![npc_oid];
        if let (Some(region), Some(pos)) = (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            guards.extend(npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_guard,
            ));
        }
        for guard in guards {
            npc::minions::add_hate(world, guard, attacker_oid, 10.0);
        }
    }

    // `Defender.addDamage`: after `super.addDamage`, every other `Defender`
    // (a siege guard or a fortress commander) within 500 takes
    // `addDamageHate(attacker, 0, 10)` — a struck siege guard brings the
    // guards around it. `Defender.addDamageHate` ignores a `Defender`
    // attacker. The port gave the struck guard its blow's hate only.
    let is_defender = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<Npc>(&oid)
            .is_some_and(|n| n.is_defender(&world.data))
    };
    if attacker_oid != npc_oid && is_defender(world, npc_oid) && !is_defender(world, attacker_oid) {
        let defenders = match (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            (Some(region), Some(pos)) => npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_defender,
            ),
            _ => Vec::new(),
        };
        for defender in defenders {
            npc::minions::add_hate(world, defender, attacker_oid, 10.0);
        }
    }

    // `onActionAttacked`'s minion call: an `Attackable` that fights back pulls
    // its pack in.
    let is_monster = npc::npc_template(world, npc_oid).is_some_and(|t| t.is_monster());
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }
    // `onActionAttacked` ends in `CreatureAI.onActionAttacked` →
    // `clientStartAutoAttack`: the struck attackable enters combat stance
    // (`isInCombat`) on the first blow, not only on its own first swing.
    if attacked_reflex {
        crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
    }
    // `Attackable.reduceCurrentHp`'s raid curse, after `addDamage` ("In retail
    // you deal damage to raid before curse"): the hit that earns the curse
    // still lands.
    crate::game_loop::npc::bosses::raid_curse::on_raid_attacked(world, npc_oid, attacker_oid);
    // Then its own minion call, ahead of `super.reduceCurrentHp`.
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }

    // `super.reduceCurrentHp`: the damage events fire after `addDamage`, so a
    // trigger already sees the hate this hit generated. What lands is what is
    // left after the cap and the damage-taken stats. A listener's `terminate`
    // ends the call here, ahead of the HP cut and the damage message.
    let damage = match fire_damage_events(world, attacker_oid, npc_oid, damage, hit) {
        Some(DamageReturn::Terminate) => {
            // `addDamage` already queued the async `OnAttackableAttack`.
            notify_quest_attack(world, npc_oid, attacker_oid, damage);
            return None;
        }
        Some(DamageReturn::Override(d)) => d,
        None => damage,
    };
    let hp_damage = damage_taken(world, attacker_oid, npc_oid, damage, hit);
    // `CreatureStatus.reduceHp`: a creature a trigger just killed takes
    // nothing more, and an HP-blocked one keeps its HP — though, unlike the
    // dead, it has still been *attacked* (hate, scripts, AI). Neither does a
    // GM whose access level gives no damage.
    if helpers::is_dead(world, npc_oid) {
        return Some(hp_damage);
    }
    // `status.reduceHp(amount / CHAMPION_HP, …)`.
    let reduce = hp_damage / hp_divisor;
    // `SummonStatus.reduceHp`: a summon under a `TransferDamageToPlayer` buff
    // (Shield of Faith) sends its share on, ahead of the HP-block test.
    let value = if summon_victim {
        transfer_damage_to_player(world, npc_oid, attacker_oid, reduce)
    } else {
        reduce
    };
    // `FolkStatus.reduceHp` is empty: a merchant or gatekeeper forced-attacked
    // under `AltAttackableNpcs` keeps its HP and shrugs nothing off.
    let blocked = folk
        || (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, npc_oid))
        || gm_cannot_give_damage(world, attacker_oid);
    // `if (!isDOT && !isHPConsumption) { if (awake) stopEffectsOnDamage(); …
    // calcStunBreak … calcRealTargetBreak }` — a slept mob wakes on the first
    // blow, but a DoT tick alone will not rouse it. Java's `awake` is
    // `(skill == null) || !skill.isToggle()`; no ported damage source is a
    // toggle (the toggles that cost HP drain `Vitals` directly as
    // `isHPConsumption`), so it is always true here.
    if !hit.dot && !blocked {
        crate::game_loop::skills::effects::stop_effects_on_damage(world, npc_oid);
        crate::game_loop::skills::effects::try_break_stun(world, npc_oid);
        crate::game_loop::skills::effects::try_break_real_target(world, npc_oid);
    }
    // `setCurrentHp(max(cur - value, isUndying() ? 1 : 0))`.
    let undying = super::damage_message::is_undying(world, npc_oid);
    let hp_before = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return Some(hp_damage);
        };
        let hp_before = vitals.cur_hp;
        // `Creature.reduceCurrentHp`'s champion arm: the hit is divided by
        // `ChampionHp` — Java models a champion's bulk as damage reduction,
        // **not** as a bigger HP pool, so the health bar still reads 100 % and
        // the mob simply takes ten times as many swings to fall. Hate above is
        // deliberately computed from the *undivided* damage, as in Java, where
        // `Attackable.reduceCurrentHp` calls `addDamageHate` before delegating
        // the HP cut to `super`.
        if !blocked {
            let floor = if undying { 1.0 } else { 0.0 };
            vitals.cur_hp = (vitals.cur_hp - value).max(floor);
            // `if (getCurrentHp() < 0.5) doDie()`.
            if vitals.cur_hp < 0.5 {
                vitals.cur_hp = 0.0;
                died = true;
            }
        }
        hp_before
    };
    settle_overhit(world, npc_oid, attacker_oid, value, hp_before, died);
    // `PetStatus.reduceHp`, after the cut: the owner hears of every blow but a
    // DoT tick, the amount as the pet's status was handed it.
    if !hit.dot {
        pet_damage_notice(world, npc_oid, attacker_oid, reduce);
    }
    // `SummonAI.avoidAttack`: a passive summon steps aside on the next
    // 100 ms avoid-task run, which skips a summon this hit killed.
    if !died
        && world
            .objects
            .get_component::<crate::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| !l.defending)
    {
        crate::game_loop::servitor::avoid_attack(world, npc_oid, attacker_oid);
    }
    // `SummonAI.allServitorsDefend`: a defending summon calls its owner's
    // defending servitors on the attacker. A servitor hears `ATTACKED` from
    // `Creature.doAttack`, which a DoT tick does not go through; a pet hears
    // it from `PetStatus.reduceHp` on every blow, ticks included.
    if !died
        && world
            .objects
            .get_component::<crate::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| l.defending)
        && (!hit.dot
            || world
                .objects
                .has_component::<crate::model::components::summons::PetOf>(&npc_oid))
    {
        crate::game_loop::servitor::all_servitors_defend(world, npc_oid, attacker_oid);
    }
    // Orfen's `onAttack`: the half-HP relocation and the mid-range drag. Both
    // react to a hit that has already landed, so they sit alongside the raid
    // curse below. No-op for every other NPC.
    if let Some(npc_id) = npc::npc_id_of(world, npc_oid) {
        if npc_id == crate::game_loop::npc::bosses::core_boss::CORE {
            crate::game_loop::npc::bosses::core_boss::on_core_attacked(world, npc_oid);
        }
        if npc_id == crate::game_loop::npc::bosses::baium::BAIUM {
            npc::bosses::combat::anti_strider(world, npc_oid, attacker_oid);
            // Only a hit with no skill is Java's `skill == null` branch, the
            // ×1000 melee weighting; a skill goes by the HP ladder.
            crate::game_loop::npc::bosses::baium::on_baium_damage(
                world,
                npc_oid,
                attacker_oid,
                damage as i32,
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::antharas::ANTHARAS {
            // Same table and same order as Baium's.
            crate::game_loop::npc::bosses::antharas::on_antharas_damage(
                world,
                npc_oid,
                attacker_oid,
                damage as i32,
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
            crate::game_loop::npc::bosses::valakas::on_valakas_attacked(
                world,
                npc_oid,
                attacker_oid,
            );
        }
        // Sailren's `onAttack`: a blow on one of the fight's mobs.
        if world
            .objects
            .has_component::<crate::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
            crate::game_loop::npc::bosses::sailren::on_wave_mob_attacked(world, player);
        }
        if npc_id == crate::game_loop::npc::bosses::orfen::ORFEN {
            crate::game_loop::npc::bosses::orfen::on_orfen_attacked(world, npc_oid, attacker_oid);
        } else if npc_id == crate::game_loop::npc::bosses::orfen::RIBA_IREN {
            crate::game_loop::npc::bosses::orfen::on_riba_iren_attacked(world, npc_oid);
        }
    }

    // `OnAttackableAttack` comes out of `Attackable.addDamage`, which a
    // `Folk` never reaches — so in Java a script's `addAttackId` on a
    // Folk-typed NPC never fires, and the Steam Corridor traps (19011/19012,
    // `type="Folk"`) can never arm. Fixed as the script means it: a Folk
    // still takes no HP or hate, but the scripts that asked to hear it
    // being struck do.
    notify_quest_attack(world, npc_oid, attacker_oid, damage);
    let Some(region) = position::region_cell_of(world, npc_oid) else {
        return Some(hp_damage);
    };

    if died {
        npc::npc_do_die(world, npc_oid, attacker_oid);
        return Some(hp_damage);
    }
    if blocked {
        return Some(hp_damage);
    }
    // `broadcastStatusUpdate` — the HP bar for everyone targeting it, and
    // the MP pair when it changed since the last one.
    let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        helpers::instance_of(world, npc_oid),
        &server_packets::status_update(npc_oid, helpers::is_playable(world, npc_oid), 0, &updates),
    );
    Some(hp_damage)
}

/// `UCTower.reduceCurrentHp`, which replaces all of `Creature.reduceCurrentHp`:
/// a hit from the tower's own team does nothing; otherwise a hit smaller than
/// the tower's HP takes it off (`setCurrentHp`, which broadcasts the HP bar
/// when it moved), and any other kills it (`doDie`). No damage events, no
/// cap or damage-taken stats, no hate or AI reaction, no HP-block, GM or
/// undying test, no wake-up or stun break, no damage message. The amount is
/// the raw one the call was handed. Round 51: the port ran the team gate and
/// then the generic NPC path.
fn uc_tower_reduce_current_hp(world: &mut World, npc_oid: i32, attacker_oid: i32, amount: f64) {
    if crate::game_loop::events::underground_coliseum::tower_refuses_hit(
        world,
        npc_oid,
        attacker_oid,
    ) {
        return;
    }
    let changed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return;
        };
        // `setCurrentHp` and `doDie` both refuse the dead.
        if vitals.dead {
            return;
        }
        if amount < vitals.cur_hp {
            // `final int oldHp = (int) _currentHp; … oldHp != _currentHp`, the
            // new HP clamped at the maximum (`newHp >= maxHp`).
            let old_hp = vitals.cur_hp.trunc();
            vitals.cur_hp = (vitals.cur_hp - amount).min(f64::from(vitals.max_hp));
            Some(old_hp != vitals.cur_hp)
        } else {
            // `Creature.doDie`: `setCurrentHp(0); setDead(true)`.
            vitals.cur_hp = 0.0;
            None
        }
    };
    match changed {
        None => npc::npc_do_die(world, npc_oid, attacker_oid),
        Some(true) => {
            let Some(region) = position::region_cell_of(world, npc_oid) else {
                return;
            };
            let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
            broadcast::broadcast_near_region_in(
                world,
                region,
                helpers::instance_of(world, npc_oid),
                &server_packets::status_update(npc_oid, false, 0, &updates),
            );
        }
        Some(false) => {}
    }
}

/// `AttackableStatus.reduceHp`: an over-hit armed on the mob (by an
/// `<overHit>` skill's handler, or left armed by a blow that never reached
/// here) takes this blow's attacker and its excess over the HP the blow found
/// (`setOverhitValues`). A blow with nothing to cut, no excess, or a mob still
/// standing afterwards disarms it. `value` is what the status was handed:
/// after the damage-taken stats and the champion division.
fn settle_overhit(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    value: f64,
    hp_before: f64,
    died: bool,
) {
    use crate::model::components::combat::Overhit;
    if !world.objects.has_component::<Overhit>(&npc_oid) {
        return;
    }
    let excess = value - hp_before;
    if died && value > 0.0 && excess >= 0.0 {
        world.objects.add_components(
            &npc_oid,
            Overhit {
                damage: excess,
                attacker: attacker_oid,
            },
        );
    } else {
        world.objects.remove_component::<Overhit>(&npc_oid);
    }
}

/// `PetStatus.reduceHp`'s notice to the owner: YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
/// with the attacker's name and `(int) value`. A no-op for anything but a pet.
fn pet_damage_notice(world: &World, npc_oid: i32, attacker_oid: i32, value: f64) {
    if !world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&npc_oid)
    {
        return;
    }
    let Some(client_id) = crate::game_loop::servitor::owner_of(world, npc_oid)
        .and_then(|owner| helpers::client_for_player(world, owner))
    else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1,
            &[
                attacker_display_name(world, attacker_oid),
                SmParam::Int(value as i32),
            ],
        ),
    );
}

/// Quest `onAttack` (Java `addAttackId` scripts: `addDamage` queues the async
/// `OnAttackableAttack`, so it runs once the hit is over, and it runs even
/// when a damage listener terminated the hit). The acting player is the
/// attacker itself, or — for a servitor/pet blow, Java's `isSummon` branch —
/// its owner.
fn notify_quest_attack(world: &mut World, npc_oid: i32, attacker_oid: i32, damage: f64) {
    let quest_attacker = if world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid)
    {
        Some((attacker_oid, false))
    } else {
        crate::game_loop::servitor::owner_of(world, attacker_oid).map(|owner| (owner, true))
    };
    if let Some((player_oid, is_summon)) = quest_attacker {
        let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        let skill_id = world.quest_attack_skill;
        crate::game_loop::quests::notify_attack(
            world, player_oid, npc_oid, npc_id, skill_id, is_summon, damage,
        );
    }
}

/// `AttackableAI.onActionAttacked`'s intention step with the core AI on:
/// `setIntention(ATTACK, attacker)` when the intention is not ATTACK, or when
/// the most-hated is not the AI's target. `CreatureAI.onIntentionAttack`
/// then sets the target and thinks on a change of intention, and on a change
/// of target only (`getTarget() != attacker`); the same target is a no-op
/// (`clientActionFailed`, which reaches no client from an NPC). Returns
/// whether the NPC thinks now.
fn attack_intention_on_attacked(
    ai: &mut NpcAi,
    attacker_oid: i32,
    most_hated: Option<i32>,
) -> bool {
    if ai.intention != NpcIntention::Attack {
        ai.intention = NpcIntention::Attack;
        ai.target = attacker_oid;
        return true;
    }
    if most_hated != Some(ai.target) && ai.target != attacker_oid {
        ai.target = attacker_oid;
        return true;
    }
    false
}

/// `AttackableAI.MAX_ATTACK_TIMEOUT`: 1200 game ticks (120 s) without combat
/// activity against the target ends the chase.
pub(crate) const ATTACK_TIMEOUT_TICKS: u64 = 1200;

/// `AI.notifyEvent(EVT_ATTACKED, attacker)` → `AttackableAI.onEvtAttacked`
/// with no HP change: the aggro/wake half of `npc_receive_damage`, used by
/// non-damaging offensive effects (Spoil). `addDamageHate(attacker, 0, 1)`
/// (hate += 1), reset the calm-after-spawn counter, arm the timeout, run, and
/// switch to the attack intention. No StatusUpdate — HP didn't move.
pub(crate) fn npc_wake_on_attacked(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    if helpers::is_dead(world, npc_oid) || npc_oid == attacker_oid {
        return;
    }
    let now = world.tick;
    // `addDamageHate`'s trap clause covers this `+1` too.
    let hate = if crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid) {
        0.0
    } else {
        1.0
    };
    // `Defender.addDamageHate` refuses this `(0, 1)` from another defender
    // and from a defender of the field.
    let refused =
        crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, hate);
    let core_ai_disabled = world
        .objects
        .has_component::<crate::model::components::combat::CoreAiDisabled>(&npc_oid);
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    let think_now = {
        let Some((mut aggro, mut ai)) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi)>(&npc_oid)
        else {
            return;
        };
        // "Add the attacker to the _aggroList of the actor if not present."
        if !refused && !aggro.0.contains_key(&attacker_oid) {
            aggro.0.entry(holder).or_default().hate += hate;
        }
        if ai.global_aggro < 0 {
            ai.global_aggro = 0;
        }
        ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
        // `if (!me.isCoreAIDisabled())`: the ATTACK intention, and with a
        // change of intention or of target the think at once.
        let most_hated = aggro.most_hated();
        !core_ai_disabled && attack_intention_on_attacked(&mut ai, attacker_oid, most_hated)
    };
    npc::ai::set_running(world, npc_oid);
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }
    // `MinionList.onAssist`: hitting one member of a pack pulls in the leader
    // and the rest of the escort; then `clientStartAutoAttack`.
    npc::minions::on_assist(world, npc_oid, attacker_oid);
    crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
}

/// `PlayerStatus.reduceHp` for a physical hit: CP absorbs first only against
/// playable attackers (mobs bite straight into HP), casts can break
/// (`Formulas.calcAtkBreak`), 0 HP → `doDie`.
/// `PlayerStatus.reduceHp`'s `TRANSFER_DAMAGE_SUMMON_PERCENT` block — returns
/// the damage left for the owner after the servitor's share, and the share.
///
/// Java's three guards all matter: there must *be* a first servitor, it must be
/// within 1000 units, and the transfer is clamped to `currentHp - 1` so Transfer
/// Pain can never kill the pet it is protecting you with.
fn transfer_damage_to_servitor(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> (f64, i32) {
    let percent = helpers::stat_add(
        world,
        player_oid,
        crate::model::stats::Stat::TransferDamageSummonPercent,
    );
    if percent <= 0.0 {
        return (damage, 0);
    }
    let Some(servitor) = crate::game_loop::servitor::first_servitor(world, player_oid) else {
        return (damage, 0);
    };
    if !crate::game_loop::space::distance::within_3d(world, player_oid, servitor, 1000.0) {
        return (damage, 0);
    }
    // `((int) amount * (int) percent) / 100`: integer maths throughout, the
    // division included, and the cap is `(int) summon.getCurrentHp() - 1`.
    let servitor_hp = world
        .objects
        .get_component::<Vitals>(&servitor)
        .map_or(0, |v| v.cur_hp as i32);
    let transferred = (((damage as i32) * (percent as i32)) / 100).min(servitor_hp - 1);
    if transferred <= 0 {
        return (damage, 0);
    }
    let moved = transferred;
    let transferred = f64::from(transferred);
    // `summon.reduceCurrentHp(transferDmg, attacker, null)`.
    apply_physical_damage(
        world,
        attacker_oid,
        servitor,
        transferred,
        DamageHit {
            overload: true,
            ..DamageHit::default()
        },
    );
    (damage - transferred, moved)
}

/// Arcane Shield 1556's skill id, the buff `PlayerStatus.reduceHp` stops
/// when the shield drains the last MP.
const ARCANE_SHIELD: i32 = 1556;

/// `PlayerStatus.reduceHp`'s `MANA_SHIELD_PERCENT` block. `None` means MP
/// paid for the whole hit and `reduceHp` returns; otherwise the damage
/// left for the CP/HP pools.
///
/// Parity note: Java computes the shield's share and then charges MP
/// `amount - share`, the *rest* of the hit, so a 60 % shield spends MP on
/// 40 % of the damage and the player's HP takes none of it.
fn mana_shield(world: &mut World, player_oid: i32, damage: f64) -> Option<f64> {
    let percent = helpers::stat_value(
        world,
        player_oid,
        crate::model::stats::Stat::ManaShieldPercent,
        0.0,
    );
    let share = (damage as i32).wrapping_mul(percent as i32) / 100;
    if share <= 0 {
        return Some(damage);
    }
    let mp_damage = (damage - f64::from(share)).trunc();
    let cur_mp = world
        .objects
        .get_component::<Vitals>(&player_oid)
        .map_or(0.0, |v| v.cur_mp);
    if mp_damage > cur_mp {
        helpers::send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING,
        );
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, ARCANE_SHIELD);
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
            v.cur_mp = 0.0;
        }
        crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
        return Some(mp_damage - cur_mp);
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
        v.cur_mp -= mp_damage;
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::ARCANE_SHIELD_DECREASED_YOUR_MP_BY_S1_INSTEAD_OF_HP,
        &[SmParam::Int(mp_damage as i32)],
    );
    None
}

/// `PlayerStatus.reduceHp`'s and `SummonStatus.reduceHp`'s
/// `getTransferingDamageTo()` block (Shelter 47310, Shield of Faith 528):
/// returns the damage left for `victim` after the share sent to the buff's
/// caster.
///
/// The caster must be alive within 1000 (3D). For a player victim it must be
/// a party mate; for a summon, a member of its owner's party — or, when the
/// owner has no party, the owner itself. The share is capped at the caster's
/// `currentHp - 1`, and CP pays first against a playable attacker. In a party
/// the HP rest is split by the caster's party mates within 1000 (2D), and
/// the victim's damage drops only when someone is in range; the owner of a
/// partyless summon takes the whole rest.
///
/// F26: Salvation takes CP and then the **whole** share again off HP, and
/// through `reduceCurrentHp`, whose damage-taken modifiers push the capped
/// share past the cap. The port charges HP only the part CP did not pay,
/// straight to the pool, as the Essence handler does.
fn transfer_damage_to_player(
    world: &mut World,
    victim: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    use crate::game_loop::space::distance::{distance_2d, within_3d_collision};
    let Some(caster) = world
        .objects
        .get_component::<crate::model::components::combat::TransferDamageTo>(&victim)
        .map(|t| t.0)
    else {
        return damage;
    };
    // The summon's owner stands in for it in the party tests.
    let owner = crate::game_loop::servitor::owner_of(world, victim);
    let anchor = owner.unwrap_or(victim);
    let in_party = crate::game_loop::party::party_members(world, anchor).is_some();
    let linked = if in_party {
        caster != victim && crate::game_loop::party::same_party(world, anchor, caster)
    } else {
        owner == Some(caster)
    };
    if !linked
        || helpers::is_dead(world, caster)
        || !within_3d_collision(world, victim, caster, 1000.0)
    {
        return damage;
    }
    // A summon keeps no `StatModifiers`: its Shield of Faith is read off its
    // buffs.
    let stat = crate::model::stats::Stat::TransferDamageToPlayer;
    let percent = if world
        .objects
        .has_component::<crate::model::components::stats::StatModifiers>(&victim)
    {
        helpers::stat_value(world, victim, stat, 0.0)
    } else {
        // `base * mul + add` on a 0 base.
        crate::game_loop::skills::effects::damage::npc_buff_stat(world, victim, stat).0
    };
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&caster)
        .map_or(0.0, |v| v.cur_hp);
    let transfer = ((damage as i32).wrapping_mul(percent as i32) / 100).min(caster_hp as i32 - 1);
    if transfer <= 0 {
        return damage;
    }
    let radius = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::space::Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    let members_in_range = crate::game_loop::party::party_members(world, caster)
        .unwrap_or_default()
        .into_iter()
        .filter(|&m| m != caster)
        .filter(|&m| {
            distance_2d(world, m, caster).is_some_and(|d| d <= 1000.0 + radius(m) + radius(caster))
        })
        .count() as i32;
    let mut hp_damage = transfer;
    // `(attacker.isPlayable() || attacker.isFakePlayer()) && caster.getCurrentCp() > 0`.
    if (helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid))
        && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&caster)
        && pv.cur_cp > 0.0
    {
        let cp = pv.cur_cp.min(f64::from(transfer));
        pv.cur_cp -= cp;
        hp_damage -= cp as i32;
        crate::game_loop::skills::effects::broadcast_vitals(world, caster);
    }
    let share = if !in_party {
        hp_damage
    } else if members_in_range > 0 {
        hp_damage / members_in_range
    } else {
        return damage;
    };
    player_receive_damage_ex(
        world,
        caster,
        attacker_oid,
        f64::from(share),
        DamageHit {
            direct_to_hp: true,
            ..DamageHit::default()
        },
    );
    damage - f64::from(transfer)
}

/// [`player_receive_damage_ex`] for a plain hit — the tests' shorthand
/// (`apply_physical_damage` passes the hit's own flags).
#[cfg(test)]
pub(crate) fn player_receive_damage(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) {
    player_receive_damage_ex(
        world,
        player_oid,
        attacker_oid,
        damage,
        DamageHit::default(),
    )
}

/// A player's `PlayerStatus.reduceHp`. `hit` carries Java's `isDOT` (a DoT
/// tick sends no damage line) and `directlyToHp` — `reduceCurrentHp`'s fifth
/// argument, which `PlayerStatus.reduceHp` reads as "skip the CP pool
/// entirely". Environmental damage (drowning, falling) and Backstab (through
/// [`DamageHit::direct_to_hp`]) set it.
pub(crate) fn player_receive_damage_ex(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) {
    let undying = super::damage_message::is_undying(world, player_oid);
    let can_cheat_death =
        !undying && crate::game_loop::skills::effects::can_cheat_death(world, player_oid);
    // `PlayerStatus.reduceHp`'s `OFFLINE_MODE_NO_DAMAGE` gate: an unattended
    // shop cannot be hurt at all. Java's condition also re-checks the store
    // type, which is what `is_damage_immune` folds in.
    if crate::game_loop::commerce::offline_trade::is_damage_immune(world, player_oid) {
        return;
    }
    // `if (player.isAffected(DUELIST_FURY) && !attacker.isAffected(FACEOFF))
    // return;` — DoTs and HP consumption included, as Java has it.
    if crate::game_loop::skills::abnormal::fury_unfaced(world, player_oid, attacker_oid) {
        return;
    }
    // `PlayerStatus.reduceHp`: `if (!isHPConsumption) { if (awake)
    // stopEffectsOnDamage(); … }` — being hit strips every `<removedOnDamage>`
    // buff, which is what wakes a slept player and un-hides a hidden one.
    //
    // Note this is *not* gated on `isDOT` the way the NPC twin in
    // `apply_physical_damage` is: Java puts the player's `stopEffectsOnDamage`
    // above the `if (!isDOT)` block that guards the stun/real-target breaks, so
    // a poison tick wakes a sleeping player even though it would not wake a
    // sleeping mob. Sits above the stand-up below because Java runs it first.
    crate::game_loop::skills::effects::stop_effects_on_damage(world, player_oid);
    // `PlayerStatus.reduceHp`: being hit stands a seated victim up — and a
    // crafter/shopkeeper loses their store with it. This is why you cannot
    // sit-tank.
    if world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.store_type != 0)
    {
        crate::game_loop::commerce::private_store::quit_store(world, player_oid);
    } else if crate::game_loop::character::sit_stand::is_sitting(world, player_oid) {
        crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    }
    // `PlayerStatus.reduceHp`: a GM whose access level gives no damage deals
    // none — checked after the effects and the stand-up, as Java does.
    if attacker_oid != player_oid && gm_cannot_give_damage(world, attacker_oid) {
        return;
    }
    // The duel block beside it, for a player attacker (`attacker.asPlayer()`):
    // a duellist knocked out or already the winner takes nothing, and a
    // stranger's hit interrupts the duel.
    if attacker_oid != player_oid
        && world
            .objects
            .has_component::<crate::model::Player>(&attacker_oid)
        && crate::game_loop::combat::duel::player_hit_blocked(world, player_oid, attacker_oid)
    {
        return;
    }
    // `attacker.isPlayable() || attacker.isFakePlayer()`: a summon's blow
    // meets CP like its owner's, and so does a fake player's.
    let attacker_is_playable = helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid);
    // `PlayerStatus.reduceHp` wraps its whole attacker-aware block — the CP
    // absorb *and* the `C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2` line — in
    // `if ((attacker != null) && (attacker != getActiveChar()))`. Damage you
    // deal to yourself is silent and bypasses CP.
    //
    // This is not a corner case: the environmental-damage paths all name the
    // victim as their own attacker (Java's `WaterTask` passes `_player`), so
    // without the guard drowning printed "Bob has received 4 damage from Bob"
    // next to its own "unable to breathe" line, and lava let CP soak the tick.
    let attacker_is_other = attacker_oid != player_oid;
    // Invulnerability is the caller's `isHpBlocked` gate, which a DoT tick
    // passes: Java's `PlayerStatus.reduceHp` has no other.
    // `PlayerStatus.reduceHp`'s transfer block (Transfer Pain 1262), ahead of
    // the CP pool exactly as Java has it: a share of the incoming damage is
    // redirected to the first servitor **within 1000 units**, capped so it can
    // never kill it (`min(summon.getCurrentHp() - 1, tDmg)`), and the
    // player's damage is reduced by whatever actually landed there.
    //
    // It sits inside the `attacker != null && attacker != player` block too:
    // a fall or a drowning tick moves nothing to the servitor.
    let (mut damage, to_servitor) = if attacker_is_other {
        transfer_damage_to_servitor(world, player_oid, attacker_oid, damage)
    } else {
        (damage, 0)
    };
    // Java's `fullValue`, the figure the damage message reports: the
    // transfers lower it, the mana shield does not.
    let mut full_value = damage;
    // The mana shield and the player transfer sit inside the same
    // `attacker != null && attacker != player` block as the CP absorb.
    if attacker_is_other {
        let Some(left) = mana_shield(world, player_oid, damage) else {
            return;
        };
        let after = transfer_damage_to_player(world, player_oid, attacker_oid, left);
        if after != left {
            full_value = after;
        }
        damage = after;
    }
    let mut died = false;
    let mut cheated_death = false;
    let (remaining, cur_hp) = {
        let Some((vitals, mut pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &mut PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        let mut remaining = damage;
        if attacker_is_other && attacker_is_playable && !hit.direct_to_hp {
            let cp_absorb = remaining.min(pvitals.cur_cp);
            pvitals.cur_cp -= cp_absorb;
            remaining -= cp_absorb;
        }
        (remaining, vitals.cur_hp)
    };
    // `newHp <= 0`: a listener's cheat death first, then a live duel's
    // defeat — HP stays at 1 and the duel learns who fell. Whatever landed
    // the blow, a player, a summon or a monster.
    let lethal = remaining > 0.0 && !undying && cur_hp - remaining <= 0.0;
    let duel_defeat = lethal
        && !can_cheat_death
        && crate::game_loop::combat::duel::duel_lethal_guard(world, player_oid, remaining);
    // The duel defeat's `attacker.getAI().setIntention(ACTIVE)` and the
    // attacker's `ActionFailed`.
    if duel_defeat && attacker_oid != player_oid {
        if world
            .objects
            .has_component::<crate::model::Player>(&attacker_oid)
        {
            // A player's ACTIVE is `setIntention(IDLE)`: the walk stops
            // whatever the intention was.
            crate::game_loop::combat::set_player_idle_intention(world, attacker_oid);
            if let Some(cid) = helpers::client_for_player(world, attacker_oid) {
                helpers::send_action_failed(world, cid);
            }
        } else if is_npc_oid(attacker_oid) {
            npc::ai::set_active_intention(world, attacker_oid);
        }
    }
    let (cp_after, hp_after) = {
        let Some((mut vitals, pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if duel_defeat {
            // Already at 1 HP.
        } else if lethal && can_cheat_death {
            // `ON_PLAYER_CHEAT_DEATH`: `reduceHp` returns with HP as it was.
            cheated_death = true;
        } else {
            let floor = if undying { 1.0 } else { 0.0 };
            vitals.cur_hp = (vitals.cur_hp - remaining).max(floor);
            if vitals.cur_hp < 0.5 {
                vitals.cur_hp = 0.0;
                died = true;
            }
        }
        (pvitals.cur_cp as i32, vitals.cur_hp as i32)
    };
    // Java notifies the listener async; it runs here, before the pools go
    // out below.
    let (cp_after, hp_after) = if cheated_death {
        crate::game_loop::skills::effects::cheat_death(world, player_oid);
        let cp = world
            .objects
            .get_component::<PlayerVitals>(&player_oid)
            .map_or(cp_after, |p| p.cur_cp as i32);
        let hp = world
            .objects
            .get_component::<Vitals>(&player_oid)
            .map_or(hp_after, |v| v.cur_hp as i32);
        (cp, hp)
    } else {
        (cp_after, hp_after)
    };

    // Dropping into an HP-conditioned passive's band turns it on — Java's
    // `ON_CREATURE_HP_CHANGE` listener forcing a stat recompute. This is the
    // *down* direction, and the one that has to be immediate: it is what makes
    // Final Frenzy pay off in the fight that triggered it.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, player_oid);

    // Victim-side damage message + stance. Self-inflicted damage says nothing
    // (see `attacker_is_other`) — the environmental sources send their own
    // line instead, e.g. drowning's "you were unable to breathe".
    //
    // `if ((fullValue > 0) && !isDOT)`: a poison tick or a fully transferred
    // hit says nothing. The line carries the damage pop-up over the victim.
    let full_value = full_value as i32;
    let announce = attacker_is_other && full_value > 0 && !hit.dot;
    if let Some(client_id) = helpers::client_for_player(world, player_oid).filter(|_| announce) {
        let attacker_name = attacker_display_name(world, attacker_oid);
        let victim_name = helpers::shown_name_or_empty(world, player_oid);
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2,
                &[
                    SmParam::PlayerName(victim_name),
                    attacker_name,
                    SmParam::Int(full_value),
                    SmParam::Popup {
                        target: player_oid,
                        attacker: attacker_oid,
                        damage: -full_value,
                    },
                ],
            ),
        );
    }
    // Transfer Pain's share is reported to a player attacker beside it.
    if announce
        && to_servitor > 0
        && world
            .objects
            .has_component::<crate::model::Player>(&attacker_oid)
    {
        helpers::send_sm_to_player(
            world,
            attacker_oid,
            sm_ids::YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR,
            &[SmParam::Int(full_value), SmParam::Int(to_servitor)],
        );
    }
    if !died {
        refresh_attack_stance(world, player_oid);
    }

    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            true,
            0,
            &[
                (server_packets::status_update_type::CUR_CP, cp_after),
                (server_packets::status_update_type::CUR_HP, hp_after),
            ],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, player_oid);

    if died {
        crate::game_loop::death::player_do_die(world, player_oid, attacker_oid);
    }
    // The cast break is `doAttack`'s, not `reduceHp`'s: see [`attack_break`].
}

/// `Creature.doAttack`'s last step: `if (!target.isRaid() &&
/// Formulas.calcAtkBreak(target, damage)) { breakAttack(); breakCast(); }`.
/// Round 23: it sat in the player's `reduceHp`, so falling and drowning could
/// break a cast and a casting NPC was never broken by damage; now every
/// `doAttack` (swing, skill hit, DoT tick, reflected damage) ends here and
/// nothing else does.
///
/// `calcAtkBreak`'s early outs: a channeler, a caster under Mana Burst's
/// `DC_MOD` ("cannot interrupt targets affected by Burst"), a raid (a boss or
/// a raid minion) and an HP-blocked target are never broken, and roll nothing.
/// `init` is 15 while casting abortably with `ALT_GAME_CANCEL_CAST`, or while
/// a bow swing is in flight with `ALT_GAME_CANCEL_BOW` (`bow`/`all`; off on
/// dist); otherwise nothing is rolled. A break runs `breakAttack` (a swing in
/// flight is aborted, a player told YOUR_ATTACK_HAS_FAILED) and `breakCast`.
fn attack_break(world: &mut World, target: i32, damage: f64) {
    let is_raid = crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_raid())
        || crate::game_loop::npc::minions::is_raid_minion(world, target);
    let attacking_now = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&target)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    let cast_branch = world.cfg.character.alt_game_cancel_cast
        && world
            .objects
            .get_component::<Casting>(&target)
            .is_some_and(|c| !c.0.launched);
    // `getActiveWeaponItem().getItemType() == BOW`: a crossbow does not count.
    let bow_branch = world.cfg.character.alt_game_cancel_bow
        && attacking_now
        && world
            .data
            .item_data
            .weapon_type(super::attack::active_weapon_id(world, target))
            == crate::data::item_data::kinds::WeaponType::Bow;
    let breakable = !is_raid
        && (cast_branch || bow_branch)
        && !crate::game_loop::skills::cast::trigger::is_channeling(world, target)
        && !crate::game_loop::skills::abnormal::has_abnormal_type(world, target, "DC_MOD")
        && !crate::game_loop::skills::abnormal::is_hp_blocked(world, target);
    if !breakable {
        return;
    }
    let men = match world
        .objects
        .get_component::<crate::model::components::stats::BaseStats>(&target)
    {
        Some(b) => b.men,
        None => crate::game_loop::npc::npc_template(world, target).map_or(0, |t| t.base_men),
    };
    let men_bonus = world.data.stat_bonus.bonus(BaseStat::Men, men);
    // `Stat.ATTACK_CANCEL` modifiers (Concentration etc.) lower the rate.
    let (cancel_add, cancel_mul) = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&target)
        .map(|m| {
            use crate::model::stats::Stat::AttackCancel;
            (
                m.add.get(&AttackCancel).copied().unwrap_or(0.0),
                m.mul.get(&AttackCancel).copied().unwrap_or(1.0),
            )
        })
        .unwrap_or((0.0, 1.0));
    let break_roll = world.roll(100);
    if formulas::progression::calc_atk_break(
        damage, men_bonus, break_roll, cancel_add, cancel_mul, true,
    ) {
        // `breakAttack`: only a swing in flight is aborted.
        if attacking_now {
            super::attack::abort_attack(world, target);
            if world.objects.has_component::<crate::model::Player>(&target) {
                helpers::send_sm_bare_to_player(world, target, sm_ids::YOUR_ATTACK_HAS_FAILED);
            }
        }
        // `breakCast` sends YOUR_CASTING_HAS_BEEN_INTERRUPTED to a player
        // and nothing else.
        break_cast(world, target);
    }
}
