//! HP/MP/CP regeneration (`CreatureStatus.doRegeneration`): players every
//! `REGEN_TICK_PERIOD` ticks from the game loop, NPCs on each one's own task
//! phase from a per-tick sweep.

use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::GameData;
use data::model::Player;
use data::model::components::stats::{BaseStats, PlayerVitals, StatModifiers, Vitals};
use data::model::stats::{BaseStat, MoveType, Stat};
use data::player_template::PlayerTemplate;
use network::server_packets;

/// `Formulas.getRegeneratePeriod`: 3000 ms for player characters (30 × the
/// 100 ms base tick), matching Java's `CreatureStatus.startHpMpRegeneration`.
pub(crate) const REGEN_TICK_PERIOD: u64 = 30;

/// `CreatureStatus.doRegeneration`, run every `REGEN_TICK_PERIOD` ticks for
/// every in-game player. Iterates connected clients (not `world.objects`
/// directly) so each player's `StatusUpdate` reaches its own connection.
pub(crate) fn run_regen_tick(world: &mut World) {
    let targets: Vec<(u32, i32)> = world.in_game_clients().collect();
    // Latched once per tick: the three `Player.ini` regen multipliers Java
    // applies to every creature (`RegenHPFinalizer` line 61 and its siblings).
    let cfg_mult = (
        world.cfg.npc.hp_regen_multiplier,
        world.cfg.npc.mp_regen_multiplier,
        world.cfg.npc.cp_regen_multiplier,
    );
    for (client_id, object_id) in targets {
        // Dead-or-full players skip the whole tick up front: the move-type
        // and clan-hall probes below (the latter a zone polygon query) are
        // the expensive part, and an idle town of topped-up players would
        // otherwise pay them every 3 s for nothing. `regen_player` re-checks
        // the same condition — this is purely the cheap pre-filter.
        let skip = world
            .objects
            .get_component::<Vitals>(&object_id)
            .zip(world.objects.get_component::<PlayerVitals>(&object_id))
            .is_none_or(|(v, pv)| {
                v.dead
                    || (v.cur_hp >= f64::from(v.max_hp)
                        && v.cur_mp >= f64::from(v.max_mp)
                        && pv.cur_cp >= f64::from(pv.max_cp))
            });
        // A duellist knocked out has `stopHpMpRegeneration()` until the duel
        // lets them go.
        if skip || crate::game_loop::combat::duel::knocked_out(world, object_id) {
            continue;
        }
        // Java reads the move type live inside the finalizer
        // (`creature.getMoveType()`), so it is resolved per regen tick here
        // rather than cached anywhere — a player who starts running between
        // ticks regenerates at the running rate on the very next one.
        let (move_type, (hall_hp_mult, hall_mana_mult), mother_tree) =
            player_regen_inputs(world, object_id);
        let Some((player, mut vitals, mut pvitals, base, mods)) =
            world.objects.get_many_mut::<(
                &Player,
                &mut Vitals,
                &mut PlayerVitals,
                &BaseStats,
                &StatModifiers,
            )>(&object_id)
        else {
            continue;
        };
        let Some(updates) = regen_player(
            player,
            &mut vitals,
            &mut pvitals,
            base,
            mods,
            move_type,
            &world.data,
            hall_hp_mult,
            hall_mana_mult,
            mother_tree,
            cfg_mult,
        ) else {
            continue;
        };
        send_to_client(
            world,
            client_id,
            server_packets::status_update(object_id, true, 0, &updates),
        );
        // Regen is the other way a player leaves an HP-conditioned passive's
        // band — slower than a heal, but the one that catches a character who
        // simply walks away from a fight.
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, object_id);
        crate::game_loop::party::notify_party_vitals(world, object_id);
    }
}

/// What a player's regen reads off the world rather than its own components:
/// the move type, the residence `(HP, MP)` multipliers and the mother tree's
/// flat `(HP, MP)` bonus.
fn player_regen_inputs(world: &World, object_id: i32) -> (MoveType, (f64, f64), (f64, f64)) {
    let move_type = move_type_of(world, object_id);
    // The clan-hall regen boost composed with the castle-function boost — a
    // player is in at most one residence zone, so at most one term differs
    // from 1.
    let (hall_hp_mult, hall_mana_mult) = clan_hall_regen_mult(world, object_id);
    let (castle_hp_mult, castle_mana_mult) = residence_regen_mult(world, object_id);
    // The siege-flag boost is HP only, and one more factor ahead of the
    // residence ones — every term before the mother tree is a product.
    let siege_hp_mult = siege_regen_modifier(world, object_id);
    // The mother tree's flat bonus — an *addition*, not a multiplier, and the
    // last thing Java adds before the movement term.
    (
        move_type,
        (
            siege_hp_mult * hall_hp_mult * castle_hp_mult,
            hall_mana_mult * castle_mana_mult,
        ),
        mother_tree_regen_bonus(world, object_id),
    )
}

/// `RegenHPFinalizer.calcSiegeRegenModifier`: ×1.5 HP regen for a member of
/// an **attacking** clan standing within 200 of one of their own HQ flags,
/// inside the zone of a castle siege in progress (`SiegeManager.getSiege(x,
/// y, z)`, castles only). Java measures `checkIfInRange(200, player, flag,
/// true)`: 3D, centre to centre, padded by both collision radii.
pub(crate) fn siege_regen_modifier(world: &World, object_id: i32) -> f64 {
    use crate::game_loop::space::position::maybe_position;
    let clan_id = clan_of_or_zero(world, object_id);
    let Some(pos) = maybe_position(world, object_id).filter(|_| clan_id != 0) else {
        return 1.0;
    };
    let Some(siege) = world
        .data
        .zone_data
        .siege_castle_at(pos.x, pos.y, pos.z)
        .and_then(|castle_id| world.sieges.get(&castle_id))
        .filter(|s| s.in_progress && s.is_attacker(clan_id))
    else {
        return 1.0;
    };
    // `getTemplate().getCollisionRadius()` is an int.
    let radius = |oid: i32| collision_radius(world, oid).trunc();
    let in_range = siege
        .flags
        .iter()
        .filter(|&&(owner, _)| owner == clan_id)
        .any(|&(_, flag)| {
            maybe_position(world, flag)
                .is_some_and(|f| f.distance_3d(&pos) <= 200.0 + radius(object_id) + radius(flag))
        });
    if in_range { 1.5 } else { 1.0 }
}

/// `getStat().getValue(REGENERATE_HP_RATE)`: what a creature regenerates per
/// regen period, for the readers that only report it (`//fight_calculator`).
pub(crate) fn hp_regen_rate(world: &World, object_id: i32) -> f64 {
    if let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)
    {
        return npc_regen(world, object_id, npc.npc_id).map_or(0.0, |r| r.0);
    }
    let (move_type, (hall_hp_mult, _), mother_tree) = player_regen_inputs(world, object_id);
    let (Some(p), Some(base), Some(mods)) = (
        world.objects.get_component::<Player>(&object_id),
        world.objects.get_component::<BaseStats>(&object_id),
        world.objects.get_component::<StatModifiers>(&object_id),
    ) else {
        return 0.0;
    };
    player_pool_regen(
        p,
        base,
        mods,
        move_type,
        &world.data,
        false,
        hall_hp_mult,
        mother_tree.0,
        world.cfg.npc.hp_regen_multiplier,
    )
}

/// `getStat().getMpRegen()` / `getCpRegen()` for a player (`//character_info`'s
/// readout); 0 for anything else. `(mp, cp)`.
pub(crate) fn mp_cp_regen_rates(world: &World, object_id: i32) -> (f64, f64) {
    let (move_type, (_, hall_mp_mult), mother_tree) = player_regen_inputs(world, object_id);
    let (Some(p), Some(base), Some(mods)) = (
        world.objects.get_component::<Player>(&object_id),
        world.objects.get_component::<BaseStats>(&object_id),
        world.objects.get_component::<StatModifiers>(&object_id),
    ) else {
        return (0.0, 0.0);
    };
    let cfg = &world.cfg.npc;
    (
        player_pool_regen(
            p,
            base,
            mods,
            move_type,
            &world.data,
            true,
            hall_mp_mult,
            mother_tree.1,
            cfg.mp_regen_multiplier,
        ),
        player_cp_regen(
            p,
            base,
            mods,
            move_type,
            &world.data,
            cfg.cp_regen_multiplier,
        ),
    )
}

/// `Stat.defaultValue(creature, stat, baseValue)`: the buff `mul`/`add` and
/// the move-type term wrap the finalizer's own base computation.
fn finalize_regen(mods: &StatModifiers, stat: Stat, move_type: MoveType, base_value: f64) -> f64 {
    let mul = mods.mul.get(&stat).copied().unwrap_or(1.0);
    let add = mods.add.get(&stat).copied().unwrap_or(0.0);
    (mul * base_value) + add + mods.move_type_value(stat, move_type)
}

/// `RegenHPFinalizer` (`mp == false`) or `RegenMPFinalizer` (`mp == true`)
/// for a player: the same order, with the MP pool's base table, MEN bonus and
/// stat.
#[allow(clippy::too_many_arguments)]
fn player_pool_regen(
    p: &Player,
    base: &BaseStats,
    mods: &StatModifiers,
    move_type: MoveType,
    data: &GameData,
    mp: bool,
    residence_mult: f64,
    mother_tree: f64,
    cfg_mult: f64,
) -> f64 {
    let (t, level_mod) = template_and_level_mod(p, data);
    let (stat, base_regen, bonus) = if mp {
        (
            Stat::RegenerateMpRate,
            t.base_mp_regen(p.level),
            data.stat_bonus.bonus(BaseStat::Men, base.men),
        )
    } else {
        (
            Stat::RegenerateHpRate,
            t.base_hp_regen(p.level),
            data.stat_bonus.bonus(BaseStat::Con, base.con),
        )
    };
    // Java's order: the residence factors, then `+= motherTreeBonus`, then the
    // movement factor, and only then `*= levelMod × CON/MEN bonus` — so the
    // mother tree's flat bonus is scaled by level and the bonus like the rest.
    finalize_regen(
        mods,
        stat,
        move_type,
        (base_regen * cfg_mult * residence_mult + mother_tree)
            * movement_regen_multiplier(move_type)
            * level_mod
            * bonus,
    )
}

/// What a player's regeneration of any pool starts from: the class template,
/// and the level modifier of the player or of the form they are in.
fn template_and_level_mod<'a>(p: &Player, data: &'a GameData) -> (&'a PlayerTemplate, f64) {
    let template = data
        .player_templates
        .get_or_base(p.class_id, p.base_class_id)
        .unwrap_or(&DEFAULT_TEMPLATE);
    let level_mod = data
        .transforms
        .level_mod(p.transform_id, p.is_female, p.level);
    (template, level_mod)
}

/// `RegenCPFinalizer` for a player.
fn player_cp_regen(
    p: &Player,
    base: &BaseStats,
    mods: &StatModifiers,
    move_type: MoveType,
    data: &GameData,
    cfg_cp_mult: f64,
) -> f64 {
    let (t, level_mod) = template_and_level_mod(p, data);
    let con_bonus = data.stat_bonus.bonus(BaseStat::Con, base.con);
    finalize_regen(
        mods,
        Stat::RegenerateCpRate,
        move_type,
        t.base_cp_regen(p.level)
            * cfg_cp_mult
            * level_mod
            * con_bonus
            * movement_regen_multiplier(move_type),
    )
}

/// The static default template both regen paths fall back to — kept so the
/// miss arm stays allocation-free.
static DEFAULT_TEMPLATE: std::sync::LazyLock<PlayerTemplate> =
    std::sync::LazyLock::new(Default::default);

/// The clan-hall HP/MP regen multipliers for a player: `(1.0, 1.0)` unless the
/// player is a clan member standing in **their own** hall that has bought the
/// Java's `ZoneManager.getZone(player, MotherTreeZone.class)` lookup inside the
/// two regen finalizers: the Elven Village nursery and the Devil's Isle healing
/// pool each add a flat `(HpRegenBonus, MpRegenBonus)` to a player standing in
/// them. `(0, 0)` everywhere else, and for whom the tree does not affect (the
/// Elven Village trees list elves only, `affectedRace`).
pub(crate) fn mother_tree_regen_bonus(world: &World, object_id: i32) -> (f64, f64) {
    crate::game_loop::space::zones::mother_tree_of(world, object_id).map_or((0.0, 0.0), |z| {
        (f64::from(z.hp_regen_bonus), f64::from(z.mp_regen_bonus))
    })
}

/// `HP_REGEN` / `MP_REGEN` function (Java `RegenHPFinalizer`/`RegenMPFinalizer`,
/// whose `clanHallIndex == posChIndex` check is "you are in the hall your clan
/// owns" — derived here from the hall's `owner_id`).
///
/// F18: Java multiplies by the raw value, and Salvation's values are percents
/// (HP 200–1000, MP 500–…), so a level-1 hall gave 200× HP regen. The port
/// reads them as percent of base, as Java's castle branch does: 200 → ×2.
pub(crate) fn clan_hall_regen_mult(world: &World, object_id: i32) -> (f64, f64) {
    let Some(pos) = world
        .objects
        .get_component::<data::model::components::space::Position>(&object_id)
    else {
        return (1.0, 1.0);
    };
    let clan_id = clan_of_or_zero(world, object_id);
    if clan_id == 0 {
        return (1.0, 1.0);
    }
    let Some(hall_id) = world.data.zone_data.clan_hall_at(pos.x, pos.y, pos.z) else {
        return (1.0, 1.0);
    };
    // Only your *own* hall boosts your regen.
    if world.clan_halls.get(&hall_id).map(|h| h.owner_id) != Some(clan_id) {
        return (1.0, 1.0);
    }
    let hp =
        crate::game_loop::clans::hall_function::active_function_value(world, hall_id, "HP_REGEN")
            .map_or(1.0, |v| v / 100.0);
    let mp =
        crate::game_loop::clans::hall_function::active_function_value(world, hall_id, "MP_REGEN")
            .map_or(1.0, |v| v / 100.0);
    (hp, mp)
}

/// The regen boost of a castle or fortress (`RegenHPFinalizer`/
/// `RegenMPFinalizer`): a clan member standing in their own clan's residence
/// with an active HP/MP-regen function.
///
/// F260: Java multiplies by the level over 100 as an integer, so the HP levels
/// (300, 400) give ×3 and ×4 but the MP levels (40, 55) give ×0 and stopped
/// the recovery they were paid for; below 100 the level is a bonus now, ×1.4.
/// A fortress' function was looked up by the clan's castle and never found.
pub(crate) fn residence_regen_mult(world: &World, object_id: i32) -> (f64, f64) {
    let clan_id = clan_of_or_zero(world, object_id);
    let Some(p) = crate::game_loop::space::position::maybe_position(world, object_id)
        .filter(|_| clan_id != 0)
    else {
        return (1.0, 1.0);
    };
    let zones = &world.data.zone_data;
    let castle_id = world.clans.get(&clan_id).map_or(0, |c| c.castle_id);
    let mult = |level: i32| match level {
        100.. => f64::from(level / 100),
        _ => 1.0 + f64::from(level) / 100.0,
    };
    if castle_id != 0 && zones.castle_zone_at(p.x, p.y, p.z) == Some(castle_id) {
        use data::model::castle::{FUNC_RESTORE_HP, FUNC_RESTORE_MP};
        let of = |func_type: i32| {
            crate::game_loop::siege::treasury::castle_function(world, castle_id, func_type)
                .map_or(1.0, |f| mult(f.level))
        };
        return (of(FUNC_RESTORE_HP), of(FUNC_RESTORE_MP));
    }
    let fort = zones
        .fort_zone_at(p.x, p.y, p.z)
        .and_then(|id| world.forts.get(&id))
        .filter(|f| f.owner_id == clan_id);
    if let Some(fort) = fort {
        use crate::game_loop::fort::console::{FUNC_RESTORE_HP, FUNC_RESTORE_MP};
        let of = |func_type: i32| {
            fort.functions
                .get(&func_type)
                .map_or(1.0, |f| mult(f.level))
        };
        return (of(FUNC_RESTORE_HP), of(FUNC_RESTORE_MP));
    }
    (1.0, 1.0)
}

/// `Formulas.getRegeneratePeriod`'s standing-still multiplier (1.1×).
/// Superseded as a blanket constant by [`movement_regen_multiplier`]; kept as
/// the name for the standing case it still is.
pub(crate) const STANDING_STILL_REGEN_MULTIPLIER: f64 = 1.1;

/// The "Calculate Movement bonus" block shared verbatim by all three regen
/// finalizers (`RegenHPFinalizer`/`RegenMPFinalizer`/`RegenCPFinalizer`):
///
/// ```java
/// if (player.isSitting())        baseValue *= 1.5; // Sitting
/// else if (!player.isMoving())   baseValue *= 1.1; // Staying
/// else if (player.isRunning())   baseValue *= 0.7; // Running
/// ```
///
/// Note the **walking case falls through all three branches** and so gets no
/// multiplier at all — walking regen (×1.0) is *worse* than standing still
/// (×1.1). That is Java as written, not an omission here.
///
/// Before this slice the port hard-coded the standing 1.1 for every state, so
/// running players regenerated ~57% faster than they should have.
pub(crate) fn movement_regen_multiplier(move_type: MoveType) -> f64 {
    match move_type {
        MoveType::Sitting => 1.5,
        MoveType::Standing => STANDING_STILL_REGEN_MULTIPLIER,
        MoveType::Running => 0.7,
        MoveType::Walking => 1.0,
    }
}

/// Java `Creature.getMoveType`, with `Player`'s sitting override folded in.
///
/// The sitting branch wins over everything: Java's `Player.getMoveType`
/// short-circuits on `_waitTypeSitting` before it looks at movement at all,
/// which is what makes the seated regen bonus the largest one.
pub(crate) fn move_type_of(world: &World, object_id: i32) -> MoveType {
    if crate::game_loop::character::sit_stand::is_sitting(world, object_id) {
        return MoveType::Sitting;
    }
    let moving = world
        .objects
        .has_component::<data::model::components::space::Movement>(&object_id);
    if !moving {
        return MoveType::Standing;
    }
    let running = world
        .objects
        .get_component::<data::model::components::stats::Speeds>(&object_id)
        .is_some_and(|s| s.running);
    if running {
        MoveType::Running
    } else {
        MoveType::Walking
    }
}

/// `RegenHPFinalizer`/`RegenMPFinalizer`/`RegenCPFinalizer`, **including the
/// `Hp`/`Mp`/`CpRegenMultiplier` config terms**. Java applies those to every
/// creature — `baseValue *= isRaid ? RAID_… : HP_REGEN_MULTIPLIER` sits above
/// the `isPlayer()` branch — and this path used to skip them for players while
/// the NPC and pet paths beside it applied them. All three are 100 (×1.0) on
/// this dist, so the omission was inert, which is exactly how it survived.
/// Returns the `StatusUpdate` entries for
/// whichever of HP/MP/CP actually changed, or `None` if all are already full.
///
/// Each rate ends in Java's `Stat.defaultValue(creature, stat, baseValue)` —
/// `mul * baseValue + add + getMoveTypeValue(stat, getMoveType())` — which is
/// what makes the regen *stats* mean anything. Until this slice `regen_player`
/// never looked at `StatModifiers` at all: every `HpRegen`/`MpRegen`/`CpRegen`
/// effect in the datapack (21 learnable skills — Regeneration 1044, Song of
/// Life 265, Focus Mind 191, Mana Regeneration 1045, …) parsed to a modifier
/// that was pumped and then read by nobody.
#[allow(clippy::too_many_arguments)]
pub(crate) fn regen_player(
    p: &Player,
    vitals: &mut Vitals,
    pvitals: &mut PlayerVitals,
    base: &BaseStats,
    mods: &StatModifiers,
    move_type: MoveType,
    data: &GameData,
    // Clan-hall HP/MP-regen function multipliers (1.0 = no boost) — Java's
    // `baseValue *= func.getValue()` inside the regen finalizer, applied while a
    // clan member stands in their own hall (`RegenHPFinalizer`/`RegenMPFinalizer`).
    hall_hp_mult: f64,
    hall_mana_mult: f64,
    // `MotherTreeZone`'s flat `(HpRegenBonus, MpRegenBonus)` — Java adds these
    // to the finalizer's base *after* every residence multiplier and *before*
    // the sitting term ("Mother Tree effect is calculated at last"), which is
    // why they arrive as a summand rather than another factor.
    mother_tree: (f64, f64),
    // `Hp`/`Mp`/`CpRegenMultiplier` from `Player.ini`, as fractions. Passed
    // in rather than read from `World` because this function takes only the
    // components it touches; all three are ×1.0 on this dist.
    cfg_mult: (f64, f64, f64),
) -> Option<Vec<(u8, i32)>> {
    // The dead don't regenerate (`CreatureStatus.stopHpMpRegeneration` on death).
    if vitals.dead {
        return None;
    }
    // `PlayerStatus.doRegeneration` regenerates each pool only while it is
    // under `getMaxRecoverable*()` — `MAX_RECOVERABLE_*` over the max (Noblesse
    // Harmony's `LimitHp`, `LimitMp`) — and `setCurrent*` then clamps to the
    // plain max, so the last step may pass the recoverable cap.
    let cap =
        |stat: Stat, max: i32| data::model::stat_finalize::finalize(mods, stat, f64::from(max));
    let hp_cap = cap(Stat::MaxRecoverableHp, vitals.max_hp);
    let mp_cap = cap(Stat::MaxRecoverableMp, vitals.max_mp);
    let cp_cap = cap(Stat::MaxRecoverableCp, pvitals.max_cp);
    if vitals.cur_hp >= hp_cap && vitals.cur_mp >= mp_cap && pvitals.cur_cp >= cp_cap {
        return None;
    }
    let mut updates = Vec::new();
    if vitals.cur_hp < hp_cap {
        let regen = player_pool_regen(
            p,
            base,
            mods,
            move_type,
            data,
            false,
            hall_hp_mult,
            mother_tree.0,
            cfg_mult.0,
        );
        vitals.cur_hp = (vitals.cur_hp + regen).min(f64::from(vitals.max_hp));
        updates.push((
            server_packets::status_update_type::CUR_HP,
            vitals.cur_hp.to_i32(),
        ));
    }
    if vitals.cur_mp < mp_cap {
        let regen = player_pool_regen(
            p,
            base,
            mods,
            move_type,
            data,
            true,
            hall_mana_mult,
            mother_tree.1,
            cfg_mult.1,
        );
        vitals.cur_mp = (vitals.cur_mp + regen).min(f64::from(vitals.max_mp));
        updates.push((
            server_packets::status_update_type::CUR_MP,
            vitals.cur_mp.to_i32(),
        ));
    }
    if pvitals.cur_cp < cp_cap {
        let regen = player_cp_regen(p, base, mods, move_type, data, cfg_mult.2);
        pvitals.cur_cp = (pvitals.cur_cp + regen).min(f64::from(pvitals.max_cp));
        updates.push((
            server_packets::status_update_type::CUR_CP,
            pvitals.cur_cp.to_i32(),
        ));
    }
    if updates.is_empty() {
        None
    } else {
        Some(updates)
    }
}

/// `CreatureStatus.doRegeneration` for NPCs — the half that was never ported.
/// 14855 templates on this dist declare an `hpRegen` (only 58 are zero), and
/// none of it did anything: a wounded mob stayed wounded until it despawned,
/// and a raid boss whittled down over several attempts never recovered.
///
/// **The NPC formula is much shorter than the player one, and that's Java, not
/// a narrowing.** In `RegenHPFinalizer` the level-mod, CON/MEN bonus and the
/// sitting/standing/running multipliers all sit *inside* `if (isPlayer())`.
/// An NPC's rate is simply its template value times the config multiplier.
///
/// Java also regenerates **during combat** — the task only checks "not dead"
/// and "not already full", never an in-combat flag. That is deliberate here
/// too: it's what makes a long fight against a high-regen boss a DPS race.
///
/// Each NPC runs on its own phase, as Java's per-creature task does: the task
/// starts when the NPC is first seen below full (the HP/MP write that started
/// it in Java was this tick or the one before) and fires every
/// [`REGEN_TICK_PERIOD`] from then until the NPC is full or dead. This sweep
/// runs every tick: one pass over the NPCs to find who is wounded.
pub(crate) fn run_npc_regen_tick(world: &mut World) {
    use data::model::components::stats::NpcRegenTask;
    use data::model::npc::Npc;

    let now = world.tick;
    let mut started: Vec<i32> = Vec::new();
    let mut stopped: Vec<i32> = Vec::new();
    let mut due: Vec<(i32, i32)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Npc, &Vitals, Option<&NpcRegenTask>)>(|(npc, v, task)| {
            let wounded =
                !v.dead && (v.cur_hp < f64::from(v.max_hp) || v.cur_mp < f64::from(v.max_mp));
            match (wounded, task) {
                (true, None) => started.push(npc.object_id),
                (true, Some(t)) if t.next_tick <= now => due.push((npc.object_id, npc.npc_id)),
                (false, Some(_)) => stopped.push(npc.object_id),
                _ => {}
            }
        });
    // `startHpMpRegeneration`: the first run one period after the loss.
    for oid in started {
        world.objects.add_components(
            &oid,
            NpcRegenTask {
                next_tick: now + REGEN_TICK_PERIOD,
            },
        );
    }
    // `stopHpMpRegeneration`: full again (`setCurrentHp` at the cap) or dead.
    for oid in stopped {
        world.objects.remove_component::<NpcRegenTask>(&oid);
    }
    for (oid, npc_id) in due {
        if let Some(t) = world.objects.get_component_mut::<NpcRegenTask>(&oid) {
            t.next_tick += REGEN_TICK_PERIOD;
        }
        npc_regen_beat(world, oid, npc_id);
    }
}

/// One beat for every wounded NPC at once, whatever its task's phase — the
/// regen formula without the scheduling.
#[cfg(test)]
pub(crate) fn regen_all_npcs_now(world: &mut World) {
    use data::model::npc::Npc;
    let mut wounded: Vec<(i32, i32)> = Vec::new();
    world.objects.for_each_mut::<(&Npc, &Vitals)>(|(npc, v)| {
        if !v.dead && (v.cur_hp < f64::from(v.max_hp) || v.cur_mp < f64::from(v.max_mp)) {
            wounded.push((npc.object_id, npc.npc_id));
        }
    });
    for (oid, npc_id) in wounded {
        npc_regen_beat(world, oid, npc_id);
    }
}

/// `CreatureStatus.doRegeneration` for one NPC: its template rate onto HP and
/// MP, capped, and the `StatusUpdate` when either moved.
fn npc_regen_beat(world: &mut World, oid: i32, npc_id: i32) {
    let Some((hp_regen, mp_regen)) = npc_regen(world, oid, npc_id) else {
        return;
    };

    // Scoped so the mutable borrow ends before the broadcast reads the
    // store again.
    let changed = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) else {
            return;
        };
        if v.dead {
            return;
        }
        let before_hp = v.cur_hp;
        let before_mana = v.cur_mp.to_i32();
        v.cur_hp = (v.cur_hp + hp_regen).min(f64::from(v.max_hp));
        v.cur_mp = (v.cur_mp + mp_regen).min(f64::from(v.max_mp));
        // `setCurrentHpMp`: HP compares the doubles, MP the old `(int)`
        // against the new double — either change broadcasts.
        #[expect(clippy::float_cmp, reason = "any change at all is broadcast")]
        let moved = v.cur_hp != before_hp || f64::from(before_mana) != v.cur_mp;
        moved
    };

    // `broadcastStatusUpdate`. An MP-only regen broadcasts too.
    if changed {
        broadcast_npc_status(world, oid);
    }
}

/// `Creature.broadcastStatusUpdate()` for an NPC: the [`npc_status_updates`]
/// rows to everyone near it.
pub(crate) fn broadcast_npc_status(world: &mut World, oid: i32) {
    let updates = npc_status_updates(world, oid);
    broadcast::broadcast_from(
        world,
        oid,
        &server_packets::status_update(
            oid,
            crate::game_loop::helpers::is_playable(world, oid),
            0,
            &updates,
        ),
    );
}

/// `Creature.broadcastStatusUpdate` for a non-player creature: `MAX_HP` and
/// `CUR_HP` always, then the MP pair through `computeStatusUpdate`, each only when
/// it differs from what was last broadcast (`MpStatusSent`, which this
/// updates). An NPC starts with its spawn values cached (`Npc`'s
/// `initStatusUpdateCache` and the spawn's `fullRestore`): full MP.
pub(crate) fn npc_status_updates(world: &mut World, oid: i32) -> Vec<(u8, i32)> {
    let Some(v) = world.objects.get_component::<Vitals>(&oid).copied() else {
        return Vec::new();
    };
    let (max_mp, cur_mp) = (v.max_mp, v.cur_mp.to_i32());
    let sent = world
        .objects
        .get_component::<data::model::components::stats::MpStatusSent>(&oid)
        .copied()
        .unwrap_or(data::model::components::stats::MpStatusSent {
            max_mp,
            cur_mp: max_mp,
        });
    let mut updates = vec![
        (server_packets::status_update_type::MAX_HP, v.max_hp),
        (
            server_packets::status_update_type::CUR_HP,
            v.cur_hp.to_i32(),
        ),
    ];
    if sent.max_mp != max_mp {
        updates.push((server_packets::status_update_type::MAX_MP, max_mp));
    }
    if sent.cur_mp != cur_mp {
        updates.push((server_packets::status_update_type::CUR_MP, cur_mp));
    }
    world.objects.add_components(
        &oid,
        data::model::components::stats::MpStatusSent { max_mp, cur_mp },
    );
    updates
}

/// An NPC's `(HP, MP)` regenerated per regen period: the template rate under
/// the raid or normal multiplier (and the champion HP one), or a pet's
/// per-level row under the pet multipliers. `None` without a template.
pub(crate) fn npc_regen(world: &World, oid: i32, npc_id: i32) -> Option<(f64, f64)> {
    let t = world.data.npc_data.get(npc_id)?;
    let is_raid = matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss");
    let (mut hp_mul, mp_mul) = if is_raid {
        (
            world.cfg.npc.raid_hp_regen_multiplier,
            world.cfg.npc.raid_mp_regen_multiplier,
        )
    } else {
        (
            world.cfg.npc.hp_regen_multiplier,
            world.cfg.npc.mp_regen_multiplier,
        )
    };
    // `RegenHPFinalizer`: `baseValue *= CHAMPION_HP_REGEN` right after the
    // raid/normal multiplier and before everything else. There is no
    // champion **MP** regen key — Java's `RegenMPFinalizer` has no champion
    // arm at all, so `mp_mul` is deliberately left alone.
    if world.cfg.champion.enable
        && world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .is_some_and(|n| n.champion)
    {
        hp_mul *= world.cfg.champion.hp_regen;
    }
    // Java `RegenHPFinalizer`/`RegenMPFinalizer` pet branch: a pet regens
    // from its **per-level pet row**, under its own multipliers — the same
    // "substitute the base, keep the pipeline" shape as every other pet
    // stat (slice 13). Read live here because regen re-reads the template
    // each tick rather than caching onto a component.
    let pet_row = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&oid)
        .and_then(|p| {
            world
                .data
                .pet_data
                .get(npc_id)
                .and_then(|pt| pt.levels.get(&p.level))
        });
    let (hp, mp) = match pet_row {
        Some(row) => (
            row.regen_hp * world.cfg.npc.pet_hp_regen_multiplier,
            row.regen_mp * world.cfg.npc.pet_mp_regen_multiplier,
        ),
        None => (t.base_hp_reg * hp_mul, t.base_mp_reg * mp_mul),
    };
    // Both finalizers end in `Stat.defaultValue(creature, stat, baseValue)`
    // for an NPC too: its passive template skills and its buffs move the rate.
    let mods = data::model::npc_stats::npc_modifiers(
        &world.data,
        t,
        world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&oid)
            .unwrap_or(&data::model::components::skills::Buffs::default()),
    );
    Some((
        data::model::stat_finalize::finalize(&mods, Stat::RegenerateHpRate, hp),
        data::model::stat_finalize::finalize(&mods, Stat::RegenerateMpRate, mp),
    ))
}
