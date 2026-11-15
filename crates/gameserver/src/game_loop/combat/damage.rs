use super::is_npc_oid;
use super::refresh_attack_stance;
use crate::game_loop::character::elemental_spirits::{self, SpiritHit};
use crate::game_loop::common::maybe_distance_too_far;
use crate::game_loop::net::broadcast;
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
    /// `skill.isPhysical()` — with `magic`, picks the crit popup's type.
    pub physical: bool,
    pub critical: bool,
    pub reflect: bool,
    /// The skill's `getCastRange()` (0 with no skill): a player hit by a skill
    /// with a cast range takes nothing from an attacker who cannot see them.
    pub cast_range: i32,
    /// The skill's id (0 with no skill), for the `ExDamagePopUp` icon.
    pub skill_id: i32,
    /// The skill's level and enchant sub-level (0 with no skill): the Damage
    /// Meter keys its rows by `(displayId, displayLevel, subLevel)`. No skill
    /// in this datapack sets `displayLevel`, so it is the level.
    pub skill_level: i32,
    pub skill_sub_level: i32,
    /// `ignoreCP` / `directlyToHp`: the hit skips a player's CP pool.
    pub ignore_cp: bool,
}

impl DamageHit {
    /// The three-argument `reduceCurrentHp(amount, attacker, skill)` with a
    /// skill: every flag false.
    pub(crate) const SKILL: Self = Self {
        dot: false,
        skill: true,
        magic: false,
        physical: false,
        critical: false,
        reflect: false,
        cast_range: 0,
        skill_id: 0,
        skill_level: 0,
        skill_sub_level: 0,
        ignore_cp: false,
    };
}

/// `Creature.reduceCurrentHp`'s amount after the damage events: the PvP/PvE
/// damage-taken stats, each floored at -80 %, then (on all but a reflected
/// hit) the spirit damage, then the `DAMAGE_LIMIT` cap (a GM attacker is
/// exempt). Essence caps last; Salvation capped first. Returns the amount
/// and the spirit part of it.
pub(crate) fn damage_taken(
    world: &World,
    attacker: i32,
    target: i32,
    amount: f64,
    hit: DamageHit,
) -> (f64, SpiritHit) {
    use crate::model::stats::Stat;
    let mut amount = amount;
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
    let spirit = if hit.reflect {
        SpiritHit::default()
    } else {
        elemental_spirits::spirit_hit(world, attacker, target, amount)
    };
    amount += spirit.damage;
    if !helpers::is_gm(world, attacker) {
        let cap = helpers::stat_add(world, target, Stat::DamageLimit);
        if cap > 0.0 {
            amount = amount.min(cap);
        }
    }
    (amount, spirit)
}

/// `Creature.reduceCurrentHp`'s player branch, after `addDamageTaken`: a hit
/// by a skill with a cast range lands nothing when the attacker cannot see
/// the player.
fn out_of_sight(world: &World, attacker: i32, target: i32, hit: DamageHit) -> bool {
    if hit.dot || !hit.skill || hit.cast_range <= 0 {
        return false;
    }
    let (Some(from), Some(to)) = (
        position::maybe_position(world, attacker),
        position::maybe_position(world, target),
    ) else {
        return false;
    };
    !world
        .geo
        .can_see_target(from.x, from.y, from.z, to.x, to.y, to.z)
}

/// `Player.addDamageTaken`: the last 20 hits a player took, for `ExDieInfo`.
/// Self-inflicted damage is not logged. The attacker is captured as the
/// packet writes it — an NPC by template id, anything else by name and
/// clan name (a summon's clan is its owner's).
fn add_damage_taken(world: &mut World, attacker: i32, target: i32, damage: f64, hit: DamageHit) {
    use crate::model::components::combat::{DamageTaken, DamageTakenBy, LastDamageTaken};
    if attacker == target {
        return;
    }
    let by = match world.objects.get_component::<Npc>(&attacker) {
        Some(npc) if crate::game_loop::servitor::owner_of(world, attacker).is_none() => {
            DamageTakenBy::Npc(npc.npc_id)
        }
        _ => {
            let owner = crate::game_loop::servitor::owner_of(world, attacker).unwrap_or(attacker);
            DamageTakenBy::Player {
                name: crate::game_loop::skills::effects::creature_name(world, attacker),
                clan: crate::game_loop::clans::clan_of(world, owner)
                    .map(|c| crate::game_loop::clans::clan_name_or_empty(world, c))
                    .unwrap_or_default(),
            }
        }
    };
    // `DamageTakenType`: POISON_FIELD 8, REFLECTED_DAMAGE 14, OTHER_DAMAGE 4,
    // NORMAL_DAMAGE 1.
    let kind = if hit.dot {
        8
    } else if hit.reflect {
        14
    } else if hit.skill_id > 0 {
        4
    } else {
        1
    };
    if !world.objects.has_component::<LastDamageTaken>(&target) {
        world
            .objects
            .add_components(&target, LastDamageTaken::default());
    }
    if let Some(log) = world.objects.get_component_mut::<LastDamageTaken>(&target) {
        log.0.push_back(DamageTaken {
            by,
            skill_id: hit.skill_id,
            damage,
            kind,
        });
        if log.0.len() > 20 {
            log.0.pop_front();
        }
    }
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
/// `OnCreatureDamageReceived` on the victim. Returns the damage a
/// `DamageReturn` overrode it with (`AbsorbDamage`), if any.
pub(crate) fn fire_damage_events(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    crate::game_loop::skills::effects::fire_damage_dealt_triggers(
        world, attacker, target, damage, hit,
    );
    crate::game_loop::skills::effects::fire_damage_received_triggers(
        world, target, attacker, damage, hit,
    );
    crate::game_loop::skills::effects::absorb_damage(world, target, attacker, damage, hit)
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
/// `skill.isMagic()` for the reflect's defence cap). `skill_physical` is
/// `skill.isPhysical()` (false with no skill).
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_attack_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
    critical: bool,
    skill_magic: Option<bool>,
    skill_physical: bool,
    cast_range: i32,
) {
    // `Creature.doAttack`: fake players spare each other without
    // `FakePlayerAggroFPC`.
    if !world.cfg.fake_players.aggro_fpc
        && crate::game_loop::npc::fake_player::is_fake_player(world, attacker)
        && crate::game_loop::npc::fake_player::is_fake_player(world, target)
    {
        return;
    }
    let hit = DamageHit {
        dot: is_dot,
        skill: skill_magic.is_some(),
        magic: skill_magic == Some(true),
        physical: skill_physical,
        critical,
        reflect: false,
        cast_range,
        // `apply_skill_damage` sets the hit's skill around this call.
        skill_id: world.quest_attack_skill.unwrap_or(0),
        skill_level: world.attack_skill_level.0,
        skill_sub_level: world.attack_skill_level.1,
        ignore_cp: world.attack_ignore_cp,
    };
    absorb_damage_to_hp(world, attacker, target, damage, is_dot, skill_magic);
    absorb_damage_to_mp(world, attacker, target, damage, is_dot, skill_magic);
    apply_physical_damage(world, attacker, target, damage, hit);
    reflect_damage(world, attacker, target, damage, hit, skill_magic);
}

/// `Creature.doAttack`'s opening multipliers, ahead of the counter, the
/// magic reflect and the absorbs:
///
/// - against a target under `setImmobilized(true)` (the `Immobilized`
///   component — a script's freeze, not a root), the attacker's
///   `IMMOBILE_DAMAGE_BONUS` and the target's `IMMOBILE_DAMAGE_RESIST`, the
///   latter floored at 0.22;
/// - on a hit that is neither a DoT nor a reflect, the attacker's
///   `REAR_DAMAGE_RATE` when it stands behind the target (`Position.BACK`).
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
    if world
        .objects
        .has_component::<crate::model::components::combat::Immobilized>(&target)
    {
        damage *= helpers::stat_mul(world, attacker, Stat::ImmobileDamageBonus);
        damage *= helpers::stat_mul(world, target, Stat::ImmobileDamageResist).max(0.22);
    }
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

/// `Creature.doAttack`'s "Absorb HP from the damage inflicted" block.
///
/// Java's gates, in order: not in PvP unless `VampiricAttackAffectsPvP`, and
/// not on a skill unless `VampiricAttackWorkWithSkills` — **False** on this
/// dist, so Vampiric Rage feeds off auto-attacks only. Essence 10.1 has no
/// ranged-weapon exclusion, so a bow drains too.
///
/// The absorbed amount is clamped three times: by the healer's missing HP, by
/// the victim's *current* HP (you cannot drain more than is there), and by the
/// victim's `ABSORB_DAMAGE_DEFENCE` multiplier.
fn absorb_damage_to_hp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
    skill_magic: Option<bool>,
) {
    use crate::model::components::stats::{StatModifiers, Vitals};
    use crate::model::stats::Stat;
    if is_dot || damage <= 0.0 {
        return;
    }
    if skill_magic.is_some() && !world.cfg.character.vampiric_attack_works_with_skills {
        return;
    }
    // `isPvP` here is Java's narrow one: a *playable* hitting a *playable*.
    let is_pvp = !is_npc_oid(attacker)
        && (!is_npc_oid(target)
            || crate::game_loop::npc::fake_player::is_fake_player(world, target));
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
    // `absorbDamage` is an `int`, so the compound assignment truncates.
    absorbed = (absorbed
        * crate::model::stat_finalize::finalize(
            world
                .objects
                .get_component::<StatModifiers>(&target)
                .unwrap_or(&StatModifiers::default()),
            Stat::AbsorbDamageDefence,
            1.0,
        ))
    .trunc();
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
///
/// Like the HP twin, there is **no ranged-weapon exclusion**.
fn absorb_damage_to_mp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
    skill_magic: Option<bool>,
) {
    use crate::model::components::stats::{StatModifiers, Vitals};
    use crate::model::stats::Stat;
    if is_dot || damage <= 0.0 {
        return;
    }
    if skill_magic.is_none() && !world.cfg.character.mp_vampiric_attack_work_with_melee {
        return;
    }
    let is_pvp = !is_npc_oid(attacker)
        && (!is_npc_oid(target)
            || crate::game_loop::npc::fake_player::is_fake_player(world, target));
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
    let (drainer_max_mp, drainer_cur_mp) = (drainer.max_mp, drainer.cur_mp);
    let missing = crate::game_loop::skills::effects::max_recoverable(
        world,
        attacker,
        Stat::MaxRecoverableMp,
        f64::from(drainer_max_mp),
    ) - drainer_cur_mp;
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
/// whole block when the target died, and skips DoT ticks and reflected damage
/// itself (no infinite ping-pong). The bounced amount is capped by the target's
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
    if hit.dot || damage <= 0.0 {
        return;
    }
    // `!reflect && !isDOT && !target.isDead() && !target.isHpBlocked()`.
    if helpers::is_dead(world, target) || crate::game_loop::abnormal::is_hp_blocked(world, target) {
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
    let percent = crate::model::stat_finalize::finalize(mods, Stat::ReflectDamagePercent, 0.0);
    // Java subtracts the *attacker's* `REFLECT_DAMAGE_PERCENT_DEFENSE`
    // (`DamageShieldResist`) before the clamp.
    let percent = (percent
        - helpers::stat_value(world, attacker, Stat::ReflectDamagePercentDefense, 0.0))
    .min(limit);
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
    // the `reflect` flag is what stops this from bouncing back again.
    apply_physical_damage(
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
        let damage = fire_damage_events(world, attacker, target, damage, hit).unwrap_or(damage);
        let (mut damage, spirit) = damage_taken(world, attacker, target, damage, hit);
        if world.objects.has_component::<crate::model::Player>(&target) {
            add_damage_taken(world, attacker, target, damage, hit);
        }
        if out_of_sight(world, attacker, target, hit) {
            damage = 0.0;
        }
        // `CreatureStatus.reduceHp`'s invul gate — after the events, which
        // see a blocked hit too, and ahead of the message, which reports it.
        if hit.dot || !crate::game_loop::abnormal::is_hp_blocked(world, target) {
            // `PlayerStatus.reduceHp`: `if (!isDOT) { calcStunBreak …
            // calcRealTargetBreak }` — a hit can shake a stun or a Real
            // Target mark off. DoT ticks are excluded, so a poison cannot
            // free you.
            if !hit.dot {
                crate::game_loop::skills::effects::try_break_stun(world, target);
                crate::game_loop::skills::effects::try_break_real_target(world, target);
            }
            player_receive_damage_ex(world, target, attacker, damage, hit.ignore_cp);
        }
        Some((damage, spirit))
    };
    if let Some((amount, spirit)) = landed {
        super::send_damage_message(world, attacker, target, amount as i32, hit, spirit);
        if helpers::is_playable(world, attacker) {
            crate::game_loop::upkeep::damage_meter::on_damage(world, attacker, target, amount, hit);
        }
        elemental_spirits::on_monster_hit(world, target, attacker);
    }
}

/// `Attackable.reduceCurrentHp` → `addDamage`/`addDamageHate` + the
/// `onEvtAttacked` AI reaction, then `super.reduceCurrentHp` — the damage
/// events, the HP cut and `doDie`. Returns the amount `sendDamageMessage`
/// reports and the spirit part of it, `None` where Java would not reach it.
pub(crate) fn npc_receive_damage(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<(f64, SpiritHit)> {
    if helpers::is_dead(world, npc_oid) {
        return None;
    }
    // `NpcStatus.reduceHp` / `SummonStatus.reduceHp`: a duellist's blow on an
    // NPC, or on a summon outside their duel, interrupts the duel.
    crate::game_loop::combat::duel::on_npc_attacked(world, npc_oid, attacker_oid);
    // `skill == null` — the auto-attack discriminator `Attackable` uses to
    // decide whether `HATE_ATTACK` applies (G34 S4).
    let auto_attack = !hit.skill;
    // What the events publish: Java's `value`, before the siege-flag halving
    // below, which lives in `SiegeFlagStatus.reduceHp`.
    let event_damage = damage;
    // `Summon.isInvul() = super.isInvul() || _owner.isSpawnProtected()`: while
    // a character is inside their entry grace period their *servitor* is
    // genuinely invulnerable — an asymmetry with the owner, who is only
    // ignored by monsters. Nothing else in the port makes an NPC invulnerable
    // through its owner, so the check lives here rather than in a shared
    // predicate.
    // The attacker is still told the attack was blocked.
    if crate::game_loop::servitor::owner_of(world, npc_oid)
        .is_some_and(|owner| super::spawn_protection::is_protected(world, owner))
    {
        return Some((damage, SpiritHit::default()));
    }
    // `ai/others/Servitors/SinEater`'s `ON_CREATURE_ATTACKED` bark (a no-op for
    // every other NPC).
    crate::scripts::sin_eater::on_attacked(world, npc_oid);
    // `SiegeFlagStatus.reduceHp` — an advanced HQ has no `else`, so it applies
    // `value / 2` and then `value`: 1.5x, as written.
    let damage = if world
        .objects
        .has_component::<crate::model::components::player::AdvancedHeadquarter>(&npc_oid)
    {
        damage + damage / 2.0
    } else {
        damage
    };
    // `SiegeFlag.reduceCurrentHp`'s warning to the flag's clan.
    crate::game_loop::siege::on_siege_flag_damaged(world, npc_oid);
    let level = world
        .objects
        .get_component::<Npc>(&npc_oid)?
        .template(world)
        .map(|t| t.level)
        .unwrap_or(1);
    let now = world.tick;
    // Resolved before the component borrow below. `CHAMPION_HP == 0` disables
    // the division in Java (the `!= 0` guard), so it maps to a ×1 divisor.
    let champion_divisor = {
        let cfg = &world.cfg.champion;
        let is_champion = cfg.enable
            && world
                .objects
                .get_component::<Npc>(&npc_oid)
                .is_some_and(|n| n.champion);
        if is_champion && cfg.hp != 0 {
            cfg.hp as f64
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

    // Read before the borrow below; `None` is `getHateRatio` throwing.
    let hate_ratio = npc::hate_ratio(world, npc_oid, attacker_oid);
    let hate_attack_mul = if auto_attack {
        helpers::stat_mul(world, attacker_oid, crate::model::stats::Stat::HateAttack)
    } else {
        1.0
    };
    let mut became_running = false;
    let mut died = false;
    // `SummonAI.onEvtAttacked` — an **owned summon** is not an `Attackable` in
    // Java and does not retaliate on its own. It reacts only in the
    // `ServitorMode` "defending" stance (`_isDefending`, action 1104); the
    // passive stance runs `avoidAttack` instead, which merely sidesteps.
    //
    // The passive stance's `avoidAttack` arms the sidestep
    // (`servitor::ai::avoid_attack`).
    if world
        .objects
        .get_component::<crate::model::components::summons::ServitorOf>(&npc_oid)
        .is_some_and(|l| !l.defending)
    {
        crate::game_loop::servitor::avoid_attack(world, npc_oid, attacker_oid);
    }
    //
    // Java's `defendAttack` also declines when the attacker *is* the owner, so
    // a stray AoE from its own master cannot turn a summon on them.
    let summon_retaliates = match world
        .objects
        .get_component::<crate::model::components::summons::ServitorOf>(&npc_oid)
    {
        Some(link) => link.defending && link.owner_object_id != attacker_oid,
        None => true,
    };
    // `FriendlyNpc.addDamage`: a playable's or another friendly's blow never
    // reaches the hate list, and `FriendlyNpcAI.onActionAttacked` is empty, so
    // even a monster's blow only adds damage and hate — no fight-back reflex.
    let friendly_victim = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.friendly_ai(world));
    let attacker_ignored = friendly_victim
        && (helpers::is_playable(world, attacker_oid)
            || world
                .objects
                .get_component::<Npc>(&attacker_oid)
                .is_some_and(|n| n.friendly_ai(world)));
    if !attacker_ignored {
        let (mut aggro, mut ai, mut speeds) =
            world
                .objects
                .get_many_mut::<(&mut AggroList, &mut NpcAi, &mut Speeds)>(&npc_oid)?;
        // `addDamage`: hate = damage·100 / (level + 7); `onEvtAttacked`:
        // reset the calm-after-spawn counter, arm the attack timeout, run.
        //
        // `Attackable.reduceCurrentHp` then scales it by the attacker's
        // `HATE_ATTACK` — but **only when `skill == null`**, i.e. for an
        // auto-attack. A skill's hate is deliberately not amplified, which is
        // why Sword/Blunt Weapon Mastery (217) helps a tank hold aggro through
        // ordinary swings and does nothing for their taunts.
        //
        // When `getHateRatio` throws, `addDamage` has already woken the AI —
        // which seeds a newcomer with 1 hate — and skips `addDamageHate`: no
        // damage tally, no hit hate.
        let (tally, hate) = match hate_ratio {
            Some(ratio) => {
                // `addDamage(attacker, int damage, skill)`: the damage is an
                // `int`, the hate `(long) (((long) damage * 100) / (level + 7)
                // * ratio)` with an integer division, then `*= HATE_ATTACK`
                // (a `long` compound, so truncated) and cast to `int`.
                let damage_int = damage.trunc() as i64;
                let step = (damage_int * 100) / i64::from(level + 7);
                let hate = (step as f64 * ratio) as i64;
                let hate = (hate as f64 * hate_attack_mul) as i64;
                (damage_int as f64, f64::from(hate as i32))
            }
            None => (
                0.0,
                if aggro.0.contains_key(&attacker_oid) {
                    0.0
                } else {
                    1.0
                },
            ),
        };
        // The damage tally is kept either way — it is what `doDie` reads to
        // decide who gets the kill credit, and that is true of a summon that
        // never fought back.
        let entry = aggro.0.entry(attacker_oid).or_default();
        entry.damage += tally;
        if friendly_victim {
            entry.hate += hate;
        } else if summon_retaliates {
            entry.hate += hate;
            if ai.global_aggro < 0 {
                ai.global_aggro = 0;
            }
            ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
            if !speeds.running {
                speeds.running = true;
                became_running = true;
            }
            ai.intention = NpcIntention::Attack;
        }
    }

    // `onActionAttacked`'s minion call: an `Attackable` that fights back pulls
    // its pack in.
    let is_monster = npc::npc_template(world, npc_oid).is_some_and(|t| t.is_monster());
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }
    // `Attackable.reduceCurrentHp`'s raid curse, after `addDamage` ("In retail
    // you deal damage to raid before curse"): the hit that earns the curse
    // still lands.
    crate::game_loop::raid_curse::on_raid_attacked(world, npc_oid, attacker_oid);
    // Then its own minion call, ahead of `super.reduceCurrentHp`.
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }

    // `super.reduceCurrentHp`: the damage events fire after `addDamage`, so a
    // trigger already sees the hate this hit generated. What lands is what is
    // left after the cap and the damage-taken stats.
    // An override replaces the amount ahead of the siege-flag halving,
    // which no shield bearer ever reaches.
    let damage =
        fire_damage_events(world, attacker_oid, npc_oid, event_damage, hit).unwrap_or(damage);
    let (hp_damage, spirit) = damage_taken(world, attacker_oid, npc_oid, damage, hit);
    // `SummonStatus.reduceHp` runs between the damage-taken stats and
    // `CreatureStatus.reduceHp`'s dead and HP-block checks.
    let hp_damage = if helpers::is_dead(world, npc_oid) {
        hp_damage
    } else {
        transfer_damage_from_summon(world, npc_oid, attacker_oid, hp_damage)
    };
    // `CreatureStatus.reduceHp`: a creature a trigger just killed takes
    // nothing more, and an HP-blocked one keeps its HP — though, unlike the
    // dead, it has still been *attacked* (hate, scripts, AI). Neither does a
    // GM whose access level gives no damage.
    if helpers::is_dead(world, npc_oid) {
        return Some((hp_damage, spirit));
    }
    // `isHpBlocked()` is `isInvul() || HP_BLOCK`; a script's `setInvul` is
    // `AdminFlags.invul` here.
    let invul = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&npc_oid)
        .is_some_and(|f| f.invul);
    let blocked = (!hit.dot
        && (invul || crate::game_loop::abnormal::is_hp_blocked(world, npc_oid)))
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
    // `CreatureStatus.reduceHp`: `max(hp - value, isUndying() ? 1 : 0)`,
    // `setUndying` being a script's (`AdminFlags.undying` here).
    let undying = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&npc_oid)
        .is_some_and(|f| f.undying);
    let (cur_hp, max_hp) = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return Some((hp_damage, spirit));
        };
        // `Creature.reduceCurrentHp`'s champion arm: the hit is divided by
        // `ChampionHp` — Java models a champion's bulk as damage reduction,
        // **not** as a bigger HP pool, so the health bar still reads 100 % and
        // the mob simply takes ten times as many swings to fall. Hate above is
        // deliberately computed from the *undivided* damage, as in Java, where
        // `Attackable.reduceCurrentHp` calls `addDamageHate` before delegating
        // the HP cut to `super`.
        if !blocked {
            vitals.cur_hp -= hp_damage / champion_divisor;
            if undying && vitals.cur_hp < 1.0 {
                vitals.cur_hp = 1.0;
            }
            if vitals.cur_hp <= 0.0 {
                vitals.cur_hp = 0.0;
                died = true;
            }
        }
        (vitals.cur_hp as i32, vitals.max_hp)
    };
    // Quest `onAttack` (Java `addAttackId` scripts, notified from
    // `Attackable.reduceCurrentHp` before any death processing). The acting
    // player is the attacker itself, or — for a servitor/pet blow, Java's
    // `isSummon` branch — its owner.
    let quest_attacker = if world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid)
    {
        Some((attacker_oid, false))
    } else {
        crate::game_loop::servitor::owner_of(world, attacker_oid).map(|owner| (owner, true))
    };
    // `OnAttackableAttack` sits after the hate add, so a throwing
    // `getHateRatio` skips it too.
    if let Some((player_oid, is_summon)) = quest_attacker
        && hate_ratio.is_some()
    {
        let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        let skill_id = world.quest_attack_skill;
        world.quest_attack_damage = event_damage as i32;
        crate::game_loop::quests::notify_attack(
            world, player_oid, npc_oid, npc_id, skill_id, is_summon,
        );
        world.quest_attack_damage = 0;
    }
    let Some(region) = position::region_cell_of(world, npc_oid) else {
        return Some((hp_damage, spirit));
    };

    if became_running {
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::change_move_type(npc_oid, true),
        );
    }
    if died {
        npc::npc_do_die(world, npc_oid, attacker_oid);
        return Some((hp_damage, spirit));
    }
    if blocked {
        return Some((hp_damage, spirit));
    }
    // `broadcastStatusUpdate` — the HP bar for everyone targeting it.
    broadcast::broadcast_near_region_in(
        world,
        region,
        helpers::instance_of(world, npc_oid),
        &server_packets::status_update(
            npc_oid,
            &[
                (server_packets::status_update_type::MAX_HP, max_hp),
                (server_packets::status_update_type::CUR_HP, cur_hp),
            ],
        ),
    );
    crate::game_loop::servitor::on_status_update(world, npc_oid);
    Some((hp_damage, spirit))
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
    if helpers::is_dead(world, npc_oid) {
        return;
    }
    // `Attackable.addDamageHate` → `MinionList.onAssist`: hitting one member of
    // a pack pulls in the leader and the rest of the escort.
    npc::minions::on_assist(world, npc_oid, attacker_oid);
    let now = world.tick;
    let became_running = {
        let Some((mut aggro, mut ai, mut speeds)) =
            world
                .objects
                .get_many_mut::<(&mut AggroList, &mut NpcAi, &mut Speeds)>(&npc_oid)
        else {
            return;
        };
        aggro.0.entry(attacker_oid).or_default().hate += 1.0;
        if ai.global_aggro < 0 {
            ai.global_aggro = 0;
        }
        ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
        ai.intention = NpcIntention::Attack;
        let was_running = speeds.running;
        speeds.running = true;
        !was_running
    };
    if became_running && let Some(region) = position::region_cell_of(world, npc_oid) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::change_move_type(npc_oid, true),
        );
    }
}

/// `PlayerStatus.reduceHp` for a physical hit: CP absorbs first only against
/// playable attackers (mobs bite straight into HP), casts can break
/// (`Formulas.calcAtkBreak`), 0 HP → `doDie`.
/// `PlayerStatus.reduceHp`'s `TRANSFER_DAMAGE_SUMMON_PERCENT` block — returns
/// the damage left for the owner after the servitor's share.
///
/// Java's three guards all matter: there must *be* a first servitor, it must be
/// within 1000 units, and the transfer is clamped to `currentHp - 1` so Transfer
/// Pain can never kill the pet it is protecting you with.
fn transfer_damage_to_servitor(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    let percent = helpers::stat_add(
        world,
        player_oid,
        crate::model::stats::Stat::TransferDamageSummonPercent,
    );
    if percent <= 0.0 {
        return damage;
    }
    let Some(servitor) = crate::game_loop::servitor::servitor_of(world, player_oid) else {
        return damage;
    };
    if !crate::geo::distance::within_3d(world, player_oid, servitor, 1000.0) {
        return damage;
    }
    // Java truncates to int on both sides before dividing.
    let mut transferred = ((damage as i32) * (percent as i32)) as f64 / 100.0;
    let servitor_hp = world
        .objects
        .get_component::<Vitals>(&servitor)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0);
    transferred = transferred.min(servitor_hp - 1.0);
    if transferred <= 0.0 {
        return damage;
    }
    // `summon.reduceCurrentHp(transferDmg, attacker, null)`.
    apply_physical_damage(
        world,
        attacker_oid,
        servitor,
        transferred,
        DamageHit::default(),
    );
    damage - transferred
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
        sm_ids::ARCANE_SHIELD_S1_DECREASED_YOUR_MP_INSTEAD_OF_HP,
        &[SmParam::Int(mp_damage as i32)],
    );
    None
}

/// `PlayerStatus.reduceHp`'s `getTransferingDamageTo()` block (Shelter
/// 47310): returns the damage left for the player after the share sent to
/// the buff's caster.
///
/// The caster must be a living party mate within 1000 (3D). The share is
/// capped at its `currentHp - 1`, CP pays first against a playable
/// attacker, and the HP rest is split by the caster's party mates within
/// 1000 (2D), dealt through `reduceHp` with `ignoreCP`. The player's damage
/// drops only when someone is in range.
fn transfer_damage_to_player(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    use crate::geo::distance::within_3d_collision;
    let Some(caster) = world
        .objects
        .get_component::<crate::model::components::combat::TransferDamageTo>(&player_oid)
        .map(|t| t.0)
    else {
        return damage;
    };
    if caster == player_oid
        || helpers::is_dead(world, caster)
        || !crate::game_loop::party::same_party(world, player_oid, caster)
        || !within_3d_collision(world, player_oid, caster, 1000.0)
    {
        return damage;
    }
    let percent = helpers::stat_value(
        world,
        player_oid,
        crate::model::stats::Stat::TransferDamageToPlayer,
        0.0,
    );
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&caster)
        .map_or(0.0, |v| v.cur_hp);
    let transfer = ((damage as i32).wrapping_mul(percent as i32) / 100).min(caster_hp as i32 - 1);
    if transfer <= 0 {
        return damage;
    }
    let members_in_range = mates_in_range(world, caster);
    if send_transfer_share(world, caster, attacker_oid, transfer, members_in_range) {
        damage - f64::from(transfer)
    } else {
        damage
    }
}

/// The caster's party mates within 1000 (2D, collision radii included),
/// itself left out.
fn mates_in_range(world: &World, caster: i32) -> i32 {
    use crate::geo::distance::distance_2d;
    let radius = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::space::Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    crate::game_loop::party::party_members(world, caster)
        .unwrap_or_default()
        .into_iter()
        .filter(|&m| m != caster)
        .filter(|&m| {
            distance_2d(world, m, caster).is_some_and(|d| d <= 1000.0 + radius(m) + radius(caster))
        })
        .count() as i32
}

/// The tail both `TransferDamageToPlayer` hooks share: CP pays first against
/// a playable attacker, then the HP rest divided by `split` goes to the caster
/// through `reduceHp` with `ignoreCP`. With `split` 0 only the CP is taken and
/// `false` comes back, so the damaged side keeps its whole hit.
fn send_transfer_share(
    world: &mut World,
    caster: i32,
    attacker_oid: i32,
    transfer: i32,
    split: i32,
) -> bool {
    let mut hp_damage = transfer;
    if (!is_npc_oid(attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake_player(world, attacker_oid))
        && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&caster)
        && pv.cur_cp > 0.0
    {
        let cp = pv.cur_cp.min(f64::from(transfer));
        pv.cur_cp -= cp;
        hp_damage -= cp as i32;
        crate::game_loop::skills::effects::broadcast_vitals(world, caster);
    }
    if split == 0 {
        return false;
    }
    player_receive_damage_ex(
        world,
        caster,
        attacker_oid,
        f64::from(hp_damage / split),
        true,
    );
    true
}

/// `SummonStatus.reduceHp`'s transfer block: a servitor or pet under
/// Shelter sends its share to the buff's caster. With the owner in a party
/// the caster must be a living mate of the summon's party within 1000 (3D),
/// and the HP rest is split as on the player side. Without one, only the
/// owner can be the caster, and they take the whole rest.
fn transfer_damage_from_summon(
    world: &mut World,
    summon_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    use crate::geo::distance::within_3d_collision;
    let Some(owner) = crate::game_loop::servitor::owner_of(world, summon_oid) else {
        return damage;
    };
    let Some(caster) = world
        .objects
        .get_component::<crate::model::components::combat::TransferDamageTo>(&summon_oid)
        .map(|t| t.0)
    else {
        return damage;
    };
    let in_party = crate::game_loop::party::party_members(world, owner).is_some();
    let eligible = !helpers::is_dead(world, caster)
        && within_3d_collision(world, summon_oid, caster, 1000.0)
        && if in_party {
            crate::game_loop::party::same_party(world, owner, caster)
        } else {
            caster == owner
        };
    if !eligible {
        return damage;
    }
    let percent = npc::npc_template(world, summon_oid).map_or(0.0, |t| {
        crate::model::npc_stats::npc_stat_value(
            &world.data,
            t,
            world
                .objects
                .get_component::<crate::model::components::skills::Buffs>(&summon_oid),
            crate::model::stats::Stat::TransferDamageToPlayer,
            0.0,
        )
    });
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&caster)
        .map_or(0.0, |v| v.cur_hp);
    let transfer = ((damage as i32).wrapping_mul(percent as i32) / 100).min(caster_hp as i32 - 1);
    if transfer <= 0 {
        return damage;
    }
    let split = if in_party {
        mates_in_range(world, caster)
    } else {
        1
    };
    if send_transfer_share(world, caster, attacker_oid, transfer, split) {
        damage - f64::from(transfer)
    } else {
        damage
    }
}

#[cfg(test)]
pub(crate) fn player_receive_damage(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) {
    player_receive_damage_ex(world, player_oid, attacker_oid, damage, false)
}

/// [`player_receive_damage`] with Java's `directlyToHp` flag exposed —
/// `reduceCurrentHp`'s fifth argument, which `PlayerStatus.reduceHp` reads as
/// "skip the CP pool entirely". Drowning and Backstab set it.
pub(crate) fn player_receive_damage_ex(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
    directly_to_hp: bool,
) {
    let can_cheat_death = !world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&player_oid)
        .is_some_and(|f| f.undying)
        && crate::game_loop::skills::effects::can_cheat_death(world, player_oid);
    // `PlayerStatus.reduceHp`'s `OFFLINE_MODE_NO_DAMAGE` gate: an unattended
    // shop cannot be hurt at all. Java's condition also re-checks the store
    // type, which is what `is_damage_immune` folds in.
    if crate::game_loop::commerce::offline_trade::is_damage_immune(world, player_oid) {
        return;
    }
    // `PlayerStatus.reduceHp`: a Blazing Beast with no beast points left
    // loses it and Paagrio's Grace.
    if crate::game_loop::character::class_points::points(world, player_oid).beast == 0 {
        crate::game_loop::character::class_points::stop_blazing_beast(world, player_oid);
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
    if crate::game_loop::character::sit_stand::is_sitting(world, player_oid) {
        if world
            .objects
            .get_component::<crate::model::Player>(&player_oid)
            .is_some_and(|p| p.store_type != 0)
        {
            crate::game_loop::commerce::private_store::close_any_store(world, player_oid);
        }
        crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    }
    // `PlayerStatus.reduceHp`: a GM whose access level gives no damage deals
    // none — checked after the effects and the stand-up, as Java does.
    if attacker_oid != player_oid && gm_cannot_give_damage(world, attacker_oid) {
        return;
    }
    // Then the duel block: a duellist already `DEAD` or `WINNER` takes
    // nothing, and a blow from outside their duel interrupts it.
    if attacker_oid != player_oid
        && crate::game_loop::combat::duel::blocks_player_damage(world, player_oid, attacker_oid)
    {
        return;
    }
    let in_duel = crate::game_loop::combat::duel::is_in_duel(world, player_oid);
    // A fake player's hits soak CP like a playable's.
    let attacker_is_playable = !is_npc_oid(attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake_player(world, attacker_oid);
    let attacker_is_guardian = world
        .objects
        .has_component::<crate::model::components::summons::Guardian>(&attacker_oid);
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
    // GM `//invul`/`//undying` (Java `isInvul`/`isUndying`): invul ignores the
    // hit entirely; undying lets damage apply but floors HP at 1.
    let flags = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&player_oid)
        .copied()
        .unwrap_or_default();
    if flags.invul {
        return;
    }
    // `PlayerStatus.reduceHp`'s transfer block (Transfer Pain 1262), ahead of
    // the CP pool exactly as Java has it: a share of the incoming damage is
    // redirected to the first servitor **within 1000 units**, capped so it can
    // never kill it (`min(summon.getCurrentHp() - 1, tDmg)`), and the
    // player's damage is reduced by whatever actually landed there.
    let mut damage = transfer_damage_to_servitor(world, player_oid, attacker_oid, damage);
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
    let mut duel_defeat = false;
    let (cp_after, hp_after) = {
        let Some((mut vitals, mut pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &mut PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        let mut remaining = damage;
        // A guardian's blow goes to CP even when the hit would skip it.
        if attacker_is_other && ((attacker_is_playable && !directly_to_hp) || attacker_is_guardian)
        {
            let cp_absorb = remaining.min(pvitals.cur_cp);
            pvitals.cur_cp -= cp_absorb;
            remaining -= cp_absorb;
        }
        if remaining > 0.0 && vitals.cur_hp - remaining <= 0.0 && !flags.undying && can_cheat_death
        {
            // `ON_PLAYER_CHEAT_DEATH`: `reduceHp` returns with HP as it was.
            cheated_death = true;
        } else {
            vitals.cur_hp -= remaining;
            if vitals.cur_hp <= 0.0 {
                if flags.undying {
                    vitals.cur_hp = 1.0;
                } else if in_duel {
                    // A duellist is left at 1 HP and loses the duel instead.
                    vitals.cur_hp = 1.0;
                    duel_defeat = true;
                } else {
                    vitals.cur_hp = 0.0;
                    died = true;
                }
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
    if duel_defeat {
        crate::game_loop::combat::duel::on_lethal_blow(world, player_oid, attacker_oid);
    }

    // Dropping into an HP-conditioned passive's band turns it on — Java's
    // `ON_CREATURE_HP_CHANGE` listener forcing a stat recompute. This is the
    // *down* direction, and the one that has to be immediate: it is what makes
    // Final Frenzy pay off in the fight that triggered it.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, player_oid);

    // Victim-side damage message + stance. Self-inflicted damage says nothing
    // (see `attacker_is_other`) — the environmental sources send their own
    // line instead, e.g. drowning's "you were unable to breathe".
    if let Some(client_id) =
        helpers::client_for_player(world, player_oid).filter(|_| attacker_is_other)
    {
        // Java adds both names as plain strings, the attacker's localised,
        // and the popup.
        let attacker_name =
            crate::game_loop::social::lang::creature_name_for(world, player_oid, attacker_oid);
        let victim_name = world
            .objects
            .get_component::<crate::model::Player>(&player_oid)
            .expect("player")
            .name
            .clone();
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2,
                &[
                    SmParam::Text(victim_name),
                    SmParam::Text(attacker_name),
                    SmParam::Int(full_value as i32),
                    SmParam::Popup {
                        target: player_oid,
                        attacker: attacker_oid,
                        damage: -(full_value as i32),
                    },
                ],
            ),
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
            &[
                (server_packets::status_update_type::CUR_CP, cp_after),
                (server_packets::status_update_type::CUR_HP, hp_after),
            ],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, player_oid);

    if died {
        if !crate::game_loop::olympiad::matches::olympiad_death(world, player_oid) {
            crate::game_loop::death::player_do_die(world, player_oid, attacker_oid);
        }
        return;
    }

    // Cast break on hit (`Formulas.calcAtkBreak`, same roll as the magic
    // damage path).
    // `init = 15` from either branch: `ALT_GAME_CANCEL_CAST` while casting
    // abortably, `ALT_GAME_CANCEL_BOW` while mid-swing with a bow.
    let cast_applies = world.cfg.character.alt_game_cancel_cast
        && world
            .objects
            .get_component::<Casting>(&player_oid)
            .is_some_and(|c| !c.0.launched);
    let bow_applies = world.cfg.character.alt_game_cancel_bow
        && world
            .objects
            .get_component::<crate::model::components::combat::AttackState>(&player_oid)
            .is_some_and(|st| st.attack_end_tick > world.tick)
        && super::ranged::equipped_weapon_type(world, player_oid)
            == Some(crate::data::item_data::kinds::WeaponType::Bow);
    let breakable = (cast_applies || bow_applies)
        // `calcAtkBreak`: a channeler, a Burst / Superior Burst Casting
        // (`DC_MOD`) holder and an HP-blocked target are never interrupted.
        && !crate::game_loop::skills::cast::trigger::is_channeling(world, player_oid)
        && !crate::game_loop::skills::abnormal::has_abnormal_type(world, player_oid, "DC_MOD")
        && !crate::game_loop::skills::abnormal::is_hp_blocked(world, player_oid);
    if breakable {
        let men_bonus = {
            let men = world
                .objects
                .get_component::<crate::model::components::stats::BaseStats>(&player_oid)
                .map(|b| b.men)
                .unwrap_or(0);
            world.data.stat_bonus.bonus(BaseStat::Men, men)
        };
        // `Stat.ATTACK_CANCEL` modifiers (Concentration etc.) lower the rate.
        let (cancel_add, cancel_mul) = world
            .objects
            .get_component::<crate::model::components::stats::StatModifiers>(&player_oid)
            .map(|m| {
                use crate::model::stats::Stat::AttackCancel;
                (
                    m.add.get(&AttackCancel).copied().unwrap_or(0.0),
                    m.mul.get(&AttackCancel).copied().unwrap_or(1.0),
                )
            })
            .unwrap_or((0.0, 1.0));
        let break_roll = world.roll(100);
        let applies = true;
        if formulas::progression::calc_atk_break(
            damage, men_bonus, break_roll, cancel_add, cancel_mul, applies,
        ) {
            // `breakAttack()` then `breakCast()`.
            super::attack::break_attack(world, player_oid);
            break_cast(world, player_oid);
            maybe_distance_too_far(world, player_oid);
        }
    }
}
