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
use data::zone_data::ZoneKind;
use network::server_packets;

pub(crate) const REGEN_TICK_PERIOD: u64 = 30;

/// Iterates connected clients so each player's `StatusUpdate` reaches its own
/// connection.
pub(crate) fn run_regen_tick(world: &mut World) {
    let targets: Vec<(u32, i32)> = world.in_game_clients().collect();
    let cfg_mult = (
        world.cfg.npc.hp_regen_multiplier,
        world.cfg.npc.mp_regen_multiplier,
        world.cfg.npc.cp_regen_multiplier,
    );
    for (client_id, object_id) in targets {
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
        if skip || crate::game_loop::combat::duel::knocked_out(world, object_id) {
            continue;
        }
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
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, object_id);
        crate::game_loop::party::notify_party_vitals(world, object_id);
    }
}

fn player_regen_inputs(world: &World, object_id: i32) -> (MoveType, (f64, f64), (f64, f64)) {
    let move_type = move_type_of(world, object_id);
    let (hall_hp_mult, hall_mana_mult) = clan_hall_regen_mult(world, object_id);
    let (castle_hp_mult, castle_mana_mult) = residence_regen_mult(world, object_id);
    let siege_hp_mult = siege_regen_modifier(world, object_id);
    (
        move_type,
        (
            siege_hp_mult * hall_hp_mult * castle_hp_mult,
            hall_mana_mult * castle_mana_mult,
        ),
        mother_tree_regen_bonus(world, object_id),
    )
}

/// x1.5 HP regen for an attacking clan's member within 200 of their own HQ flag
/// during a castle siege.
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

fn finalize_regen(mods: &StatModifiers, stat: Stat, move_type: MoveType, base_value: f64) -> f64 {
    let mul = mods.mul.get(&stat).copied().unwrap_or(1.0);
    let add = mods.add.get(&stat).copied().unwrap_or(0.0);
    (mul * base_value) + add + mods.move_type_value(stat, move_type)
}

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
    // The mother tree bonus is added before the movement factor, level and
    // CON/MEN bonus, so they scale it.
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

static DEFAULT_TEMPLATE: std::sync::LazyLock<PlayerTemplate> =
    std::sync::LazyLock::new(Default::default);

pub(crate) fn mother_tree_regen_bonus(world: &World, object_id: i32) -> (f64, f64) {
    crate::game_loop::space::zones::mother_tree_of(world, object_id).map_or((0.0, 0.0), |z| {
        (f64::from(z.hp_regen_bonus), f64::from(z.mp_regen_bonus))
    })
}

/// The hall function values are percents of base (200 means x2), not raw
/// multipliers.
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
    let hall = world
        .data
        .zone_data
        .zone_at(ZoneKind::ClanHall, pos.x, pos.y, pos.z);
    let Some(hall_id) = hall.map(|zn| zn.clan_hall_id) else {
        return (1.0, 1.0);
    };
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

/// The function value is level over 100 as a float: integer division would give
/// the MP levels x0.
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
        .zone_at(ZoneKind::Fort, p.x, p.y, p.z)
        .and_then(|zn| world.forts.get(&zn.castle_id))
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

pub(crate) const STANDING_STILL_REGEN_MULTIPLIER: f64 = 1.1;

/// Sitting 1.5, standing 1.1, running 0.7; walking gets no multiplier, so it
/// regenerates less than standing.
pub(crate) fn movement_regen_multiplier(move_type: MoveType) -> f64 {
    match move_type {
        MoveType::Sitting => 1.5,
        MoveType::Standing => STANDING_STILL_REGEN_MULTIPLIER,
        MoveType::Running => 0.7,
        MoveType::Walking => 1.0,
    }
}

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

#[allow(clippy::too_many_arguments)]
pub(crate) fn regen_player(
    p: &Player,
    vitals: &mut Vitals,
    pvitals: &mut PlayerVitals,
    base: &BaseStats,
    mods: &StatModifiers,
    move_type: MoveType,
    data: &GameData,
    hall_hp_mult: f64,
    hall_mana_mult: f64,
    mother_tree: (f64, f64),
    cfg_mult: (f64, f64, f64),
) -> Option<Vec<(u8, i32)>> {
    if vitals.dead {
        return None;
    }
    // A pool regenerates only while under its recoverable cap, but the last
    // step may pass that cap up to the plain max.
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

/// NPC regen is the template rate times config, with no level, stat-bonus or
/// movement terms, and runs in combat too. Each NPC has its own phase, starting
/// when first seen wounded.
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
    for oid in started {
        world.objects.add_components(
            &oid,
            NpcRegenTask {
                next_tick: now + REGEN_TICK_PERIOD,
            },
        );
    }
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

fn npc_regen_beat(world: &mut World, oid: i32, npc_id: i32) {
    let Some((hp_regen, mp_regen)) = npc_regen(world, oid, npc_id) else {
        return;
    };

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
        // HP compares the doubles, MP the truncated old value against the new
        // one.
        #[expect(clippy::float_cmp, reason = "any change at all is broadcast")]
        let moved = v.cur_hp != before_hp || f64::from(before_mana) != v.cur_mp;
        moved
    };

    if changed {
        broadcast_npc_status(world, oid);
    }
}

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

/// `MAX_HP` and `CUR_HP` always; the MP pair only when changed since the last
/// send (`MpStatusSent`, updated here).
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
    // The champion multiplier applies to HP regen only.
    if world.cfg.champion.enable
        && world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .is_some_and(|n| n.champion)
    {
        hp_mul *= world.cfg.champion.hp_regen;
    }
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
