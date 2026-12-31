//! Damage application: the `reduceCurrentHp` context ([`DamageHit`]), the damage
//! events, `doAttack`'s multipliers, absorb and reflect, and the attack break.
//! The NPC and player receiving sides live in the child modules.

use super::is_npc_oid;
use crate::game_loop::quests::DamageReturn;
use crate::game_loop::skills::cast::break_cast;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::combat::Casting;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::stats::{BaseStat, Stat};
use network::server_packets::sm_ids;

pub(crate) mod npc_receive;
pub(crate) mod player_receive;
use npc_receive::npc_receive_damage;
use player_receive::player_receive_damage_ex;

/// What Java's `reduceCurrentHp(amount, attacker, skill, isDOT, directlyToHp,
/// critical, reflect)` carries besides the amount — the context its
/// `OnCreatureDamageDealt`/`OnCreatureDamageReceived` events publish, which is
/// all the damage triggers read.
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the independent flags of Java's `reduceCurrentHp` overloads"
)]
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

/// `setCurrentHp(max(cur - amount, isUndying() ? 1 : 0))`, then `if
/// (getCurrentHp() < 0.5) doDie()`: whether the cut killed.
fn cut_hp(vitals: &mut Vitals, amount: f64, undying: bool) -> bool {
    let floor = if undying { 1.0 } else { 0.0 };
    vitals.cur_hp = (vitals.cur_hp - amount).max(floor);
    let died = vitals.cur_hp < 0.5;
    if died {
        vitals.cur_hp = 0.0;
    }
    died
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
    if attacker_npc.is_some_and(data::npc_data::NpcTemplate::is_raid)
        || npc::minions::is_raid_minion(world, attacker)
    {
        amount *= taken(Stat::PveDamageTakenRaid);
    } else if attacker_npc.is_some_and(data::npc_data::NpcTemplate::is_monster) {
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
        .has_component::<data::model::Player>(&attacker)
    {
        Some(attacker)
    } else {
        crate::game_loop::servitor::owner_of(world, attacker)
    };
    player
        .and_then(|p| world.objects.get_component::<data::model::Player>(&p))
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
/// reflect and the absorbs: on a hit that is neither a `DoT` nor a reflect, the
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
    let mut damage = damage;
    if !is_dot {
        let pos = |oid| {
            world
                .objects
                .get_component::<data::model::components::space::Position>(&oid)
                .copied()
        };
        if let (Some(a), Some(t)) = (pos(attacker), pos(target))
            && data::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading)
                == data::model::movement::Position::Back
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
    if attacker != target && world.objects.has_component::<data::model::Player>(&target) {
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
/// Java's gates, in order: not in `PvP` unless `VampiricAttackAffectsPvP`, and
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
    use data::model::components::stats::StatModifiers;
    // Java has no DoT gate here: a DoT tick is a `doAttack` too (round 23).
    if skill_magic.is_some() && !world.cfg.character.vampiric_attack_works_with_skills {
        return;
    }
    // Earth Skin, not Java's.
    if skill_magic == Some(true)
        && crate::game_loop::skills::effects::blocks_life_drain(world, target)
    {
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

    let Some(absorb_percent) = roll_absorb(
        world,
        attacker,
        Stat::AbsorbDamagePercent,
        Stat::VampiricSum,
    ) else {
        return;
    };

    let Some(healer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    // Java's first `min` uses **`getMaxRecoverableHp()`**, not `getMaxHp()`:
    // `Math.min(absorbHpPercent * damage, _stat.getMaxRecoverableHp() - _status.getCurrentHp())`.
    // `LimitHp`'s learnable carriers (Noblesse Harmony 1326, Noblesse Symphony
    // 1327) therefore cap what a vampiric swing can drain back, the same way
    // they cap a heal. (`HpDrain.instant` is the exception that proves it — that
    // handler reads plain `getMaxHp()`, and the asymmetry is Java's.)
    let recoverable =
        crate::game_loop::skills::effects::max_recoverable_hp(world, attacker, healer.max_hp);
    let missing = recoverable - healer.cur_hp;
    let victim_hp = world
        .objects
        .get_component::<Vitals>(&target)
        .map_or(0.0, |v| v.cur_hp);
    // Java truncates to `int` at each step, so the two `min`s are integer ones.
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_hp.trunc());
    // `absorbDamage *= target.getStat().getValue(ABSORB_DAMAGE_DEFENCE, 1)` —
    // read off the **victim**, after both `min`s. It is live: *Blood Siphon
    // Resistance* (14765) grants it and sits on 891 templates, four of them
    // spawned (Queen Shyeed, Plague Golem, Flamestone Giant, Uruka). See
    // [`Stat::AbsorbDamageDefence`] for why a "resistance" makes the target
    // *better* to drain — that direction is Java's, not a porting slip.
    absorbed *= data::model::stat_finalize::finalize(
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

/// The roll both absorb blocks open with: the share of the damage the attacker
/// takes back (`percent`), when it has one and its chance comes up.
/// `VampiricChanceFinalizer` / `MpVampiricChanceFinalizer`: `min(1, sum /
/// (percent·100) / 100)`.
fn roll_absorb(world: &World, attacker: i32, percent: Stat, sum: Stat) -> Option<f64> {
    let absorb_percent = helpers::stat_value(world, attacker, percent, 0.0);
    if absorb_percent <= 0.0 {
        return None;
    }
    let vampiric_sum = helpers::stat_value(world, attacker, sum, 0.0);
    let chance = (vampiric_sum / (absorb_percent * 100.0) / 100.0).min(1.0);
    (world.roll_f64() < chance).then_some(absorb_percent)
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
    let Some(absorb_percent) = roll_absorb(
        world,
        attacker,
        Stat::AbsorbManaDamagePercent,
        Stat::MpVampiricSum,
    ) else {
        return;
    };
    let Some(drainer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    // Java caps at `getMaxRecoverableMp() - getCurrentMp()`.
    let (max_mp, cur_mp) = (f64::from(drainer.max_mp), drainer.cur_mp);
    let missing =
        crate::game_loop::helpers::stat_value(world, attacker, Stat::MaxRecoverableMp, max_mp)
            - cur_mp;
    let victim_mp = world
        .objects
        .get_component::<Vitals>(&target)
        .map_or(0.0, |v| v.cur_mp);
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_mp.trunc());
    if absorbed <= 0.0 {
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&attacker) {
        v.cur_mp = (v.cur_mp + absorbed).min(f64::from(v.max_mp));
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, attacker);
}

/// `Creature.doAttack`'s reflect block: the target bounces
/// `REFLECT_DAMAGE_PERCENT`% of what it just took back at the attacker.
///
/// **"When killing blow is made, the target doesn't reflect"** — Java skips the
/// whole block when the target died or is HP-blocked (a Celestial Shield
/// bearer bounces nothing), and skips `DoT` ticks and reflected damage itself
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
    use data::model::components::stats::{CombatStats, StatModifiers};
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
    let percent = data::model::stat_finalize::finalize(mods, Stat::ReflectDamagePercent, 0.0)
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
            v.map_or(0.0, |v| f64::from(v.max_hp)),
            cs.map_or(0.0, |c| c.p_def),
            cs.map_or(0.0, |c| c.m_def),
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
        super::send_damage_message(world, attacker, target, amount.to_i32(), hit);
        crate::game_loop::olympiad::matches::add_damage(world, attacker, target, amount.to_i32());
    }
    if is_npc_oid(target) {
        crate::game_loop::siege::siege_flag_was_hit(world, target);
    }
    if hit.overload {
        super::damage_message::creature_received_damage(world, target, attacker, damage.to_i32());
    }
}

/// `Creature.doAttack`'s last step: `if (!target.isRaid() &&
/// Formulas.calcAtkBreak(target, damage)) { breakAttack(); breakCast(); }`.
/// Round 23: it sat in the player's `reduceHp`, so falling and drowning could
/// break a cast and a casting NPC was never broken by damage; now every
/// `doAttack` (swing, skill hit, `DoT` tick, reflected damage) ends here and
/// nothing else does.
///
/// `calcAtkBreak`'s early outs: a channeler, a caster under Mana Burst's
/// `DC_MOD` ("cannot interrupt targets affected by Burst"), a raid (a boss or
/// a raid minion) and an HP-blocked target are never broken, and roll nothing.
/// `init` is 15 while casting abortably with `ALT_GAME_CANCEL_CAST`, or while
/// a bow swing is in flight with `ALT_GAME_CANCEL_BOW` (`bow`/`all`; off on
/// dist); otherwise nothing is rolled. A break runs `breakAttack` (a swing in
/// flight is aborted, a player told `YOUR_ATTACK_HAS_FAILED`) and `breakCast`.
fn attack_break(world: &mut World, target: i32, damage: f64) {
    let is_raid = crate::game_loop::npc::npc_template(world, target)
        .is_some_and(data::npc_data::NpcTemplate::is_raid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target);
    let attacking_now = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&target)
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
            == data::item_data::kinds::WeaponType::Bow;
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
        .get_component::<data::model::components::stats::BaseStats>(&target)
    {
        Some(b) => b.men,
        None => crate::game_loop::npc::npc_template(world, target).map_or(0, |t| t.base_men),
    };
    let men_bonus = world.data.stat_bonus.bonus(BaseStat::Men, men);
    // `Stat.ATTACK_CANCEL` modifiers (Concentration etc.) lower the rate.
    let (cancel_add, cancel_mul) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&target)
        .map_or((0.0, 1.0), |m| {
            use data::model::stats::Stat::AttackCancel;
            (
                m.add.get(&AttackCancel).copied().unwrap_or(0.0),
                m.mul.get(&AttackCancel).copied().unwrap_or(1.0),
            )
        });
    let break_roll = world.roll(100);
    if formulas::progression::calc_atk_break(
        damage, men_bonus, break_roll, cancel_add, cancel_mul, true,
    ) {
        // `breakAttack`: only a swing in flight is aborted.
        if attacking_now {
            super::attack::abort_attack(world, target);
            if world.objects.has_component::<data::model::Player>(&target) {
                helpers::send_sm_bare_to_player(world, target, sm_ids::YOUR_ATTACK_HAS_FAILED);
            }
        }
        // `breakCast` sends YOUR_CASTING_HAS_BEEN_INTERRUPTED to a player
        // and nothing else.
        break_cast(world, target);
    }
}
