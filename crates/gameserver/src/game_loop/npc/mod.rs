use crate::data::npc_data::NpcTemplate;
use crate::data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory};
use crate::game_loop::antharas::ANTHARAS;
use crate::game_loop::combat::death::calculate_rewards;
use crate::game_loop::combat::{pvp, target};
use crate::game_loop::core_boss::CORE;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::{maybe_position, region_cell_of, set_position_heading};
use crate::game_loop::space::visibility;
use crate::game_loop::valakas::VALAKAS;
use crate::game_loop::{
    abnormal, antharas, boss_respawn, core_boss, grand_boss, quests, sailren, servitor, siege,
    valakas,
};
use crate::model::Player;
use crate::model::components::space::{Movement, RegionCell};
use crate::model::components::stats::Vitals;
use crate::model::npc::{AggroList, Npc, NpcAi};
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::{World, region_of};

pub(crate) mod ai;
pub(crate) mod area;
pub(crate) mod bosses;
pub(crate) mod cast;
pub(crate) mod decoy;
pub(crate) mod doors;
pub(crate) mod doppelganger;
pub(crate) mod fake_player;
pub(crate) mod minions;
pub(crate) mod mp_reward;
pub(crate) mod object_info;
pub(crate) mod say;
pub(crate) mod shots;
pub(crate) mod spawn_scripts;
pub(crate) mod teleporter;
pub mod view;
pub(crate) mod walkers;

/// First object id handed to spawned NPCs. Java draws NPC ids from the same
/// `IdManager` pool as characters/items; NPCs are transient here, so they get
/// a dedicated base far above anything the DB thread's persistent-id counter
/// (`FirstObjectId` + row count) can realistically reach instead of a
/// cross-thread id round-trip.
pub const FIRST_NPC_OBJECT_ID: i32 = 0x4000_0000;
/// `Rnd.get(61794)` — Java's random-heading bound in `Spawn.initializeNpc`
/// (not 65536; kept as-is for parity).
const RANDOM_HEADING_BOUND: i32 = 61794;

/// Re-finalize a live NPC's stats from its buffs — the ECS side of
/// [`crate::model::npc_stats::recompute_npc_stats_from_buffs`], which needs
/// four components resolved together. A no-op when the NPC is gone or missing
/// one of them, which is what both callers want: nothing to recompute.
///
/// `template` and `mods` are the caller's, because the two differ on exactly
/// that: a buff landing re-reads the NPC's own champion/raid flags, while a
/// raid minion's promotion recomputes off the plain template with the raid
/// multipliers forced on. `objects` and `data` are taken apart rather than as
/// `&mut World` so a caller can hold a template borrowed out of `data`.
pub(crate) fn recompute_npc_stats(
    objects: &mut crate::store::EntityStore,
    data: &crate::data::GameData,
    npc_oid: i32,
    template: &crate::data::npc_data::NpcTemplate,
    mods: crate::model::npc_stats::NpcStatMods,
    // A summon's share of its owner's `ABILITY_CHANGE` buff, folded with
    // its own buffs.
    shared: Option<crate::model::skill::active_buff::ActiveBuff>,
) {
    let playable = objects.has_component::<crate::model::components::summons::ServitorOf>(&npc_oid);
    let mods = crate::model::npc_stats::NpcStatMods {
        playable,
        gm_speed: objects
            .get_component::<crate::model::components::stats::GmSpeedFixed>(&npc_oid)
            .map(|g| g.0),
        // `creature.isPlayable() && isInsideZone(SWAMP)`: the summon's swamp
        // multiplier, kept on its `Speeds` by `revalidate_npc_zone`.
        swamp: if playable {
            objects
                .get_component::<crate::model::components::stats::Speeds>(&npc_oid)
                .map_or(1.0, |s| s.swamp_multiplier)
        } else {
            1.0
        },
        ..mods
    };
    if let Some((buffs, mut combat, mut speeds, mut vitals)) = objects.get_many_mut::<(
        &crate::model::components::skills::Buffs,
        &mut crate::model::components::stats::CombatStats,
        &mut crate::model::components::stats::Speeds,
        &mut crate::model::components::stats::Vitals,
    )>(&npc_oid)
    {
        let with_shared;
        let buffs = match shared {
            Some(pump) => {
                with_shared = crate::model::components::skills::Buffs(
                    buffs.0.iter().cloned().chain([pump]).collect(),
                );
                &with_shared
            }
            None => buffs,
        };
        crate::model::npc_stats::recompute_npc_stats_from_buffs(
            data,
            template,
            buffs,
            mods,
            &mut combat,
            &mut speeds,
            &mut vitals,
        );
    }
}

/// `NpcStat`'s finalizer outputs for a template — the finalizer *bases* that
/// [`crate::model::npc_stats::npc_finalized_stats`] then folds passive template skills and
/// buffs into (via `Stat.defaultValue`'s mul/add). Ports each Java finalizer:
/// - `p_atk`: `PAttackFinalizer` — base × STR bonus × level mod (linear).
/// - `m_atk`: `MAttackFinalizer` — base × (INT bonus × level mod)^2.2072 (a
///   power, *not* linear — a mob's m.atk is well above its raw `<attack
///   magical>` base).
/// - `p_def`/`m_def`: `P/MDefenseFinalizer` — base × level mod (m_def also
///   × MEN bonus).
/// - `p_atk_spd`/`m_atk_spd`: `P/MAttackSpeedFinalizer` — base × DEX/WIT bonus.
/// - `crit_hit`: `PCriticalRateFinalizer` — base × DEX bonus × 10;
///   `m_crit_hit`: `MCritRateFinalizer` — the template's 5 × WIT bonus × 10.
/// - accuracy/evasion and their magic twins: see [`npc_base_accuracy`] and
///   its siblings.
///
/// The integer fields are Java's `(int) getValue(…)` getters of the unbuffed
/// value — truncated, never rounded.
pub fn npc_combat_stats(
    t: &NpcTemplate,
    sb: &crate::data::stat_bonus::StatBonus,
) -> crate::model::components::stats::CombatStats {
    use crate::model::stats::BaseStat;
    let level_mod = (t.level as f64 + 89.0) / 100.0;
    // `calcBonus` answers 1 for a stat below 1, which is what Java's
    // `getX() > 0 ? bonus : 1` guards also give.
    crate::model::components::stats::CombatStats {
        p_atk: t.base_p_atk * sb.bonus(BaseStat::Str, t.base_str) * level_mod,
        // `MAttackFinalizer`: `base × (INT bonus × levelMod)^2.2072` — a power,
        // not the linear `× INT × levelMod` p.atk uses. (This is why a mob's
        // m.atk is far above its raw `<attack magical>` base.)
        m_atk: t.base_m_atk * (sb.bonus(BaseStat::Int, t.base_int) * level_mod).powf(2.2072),
        p_def: t.base_p_def * level_mod,
        m_def: t.base_m_def * sb.bonus(BaseStat::Men, t.base_men) * level_mod,
        p_atk_spd: (t.base_p_atk_spd * sb.bonus(BaseStat::Dex, t.base_dex)) as i32,
        m_atk_spd: (t.base_m_atk_spd as f64 * sb.bonus(BaseStat::Wit, t.base_wit)) as i32,
        crit_hit: t.base_crit_rate * sb.bonus(BaseStat::Dex, t.base_dex) * 10.0,
        m_crit_hit: npc_base_m_crit_rate(t, sb),
        // `PSkillCritRateFinalizer`: `CreatureTemplate` defaults
        // `basePSkillCritRate` to 5 and `NpcData` never sets it, so every NPC
        // starts at 5 × STR bonus (`getSTR() > 0 ? bonus : 1`).
        p_skill_crit_rate: 5.0 * sb.bonus(BaseStat::Str, t.base_str),
        evasion: npc_base_evasion(t) as i32,
        accuracy: npc_base_accuracy(t) as i32,
        magic_evasion: npc_base_magic_evasion(t) as i32,
        magic_accuracy: npc_base_magic_accuracy(t) as i32,
        // `ShotsBonusFinalizer` bails on a null `getActingPlayer()`, which is
        // every plain NPC — a flat 1, i.e. no increment.
        shots_bonus_add: 0.0,
        atk_range: t.base_atk_range,
        random_dmg: t.base_rnd_dam,
    }
}

/// `PAccuracyFinalizer` for an NPC: `sqrt(DEX)·5 + level`, plus the full
/// high-level ladder (the same for players and NPCs). The NPC XML `accuracy`
/// attribute is unimplemented in Java too.
pub(crate) fn npc_base_accuracy(t: &NpcTemplate) -> f64 {
    let level = t.level;
    let mut accuracy = (t.base_dex as f64).sqrt() * 5.0 + f64::from(level);
    if level > 69 {
        accuracy += f64::from(level - 69);
    }
    if level > 77 {
        accuracy += 1.0;
    }
    if level > 80 {
        accuracy += 2.0;
    }
    if level > 87 {
        accuracy += 2.0;
    }
    if level > 92 {
        accuracy += 1.0;
    }
    if level > 97 {
        accuracy += 1.0;
    }
    accuracy
}

/// `PEvasionRateFinalizer`'s NPC (`else`) branch: `sqrt(DEX)·5 + level` with a
/// *single* `>69` tier of `(level-69)+2` — not the accuracy ladder.
pub(crate) fn npc_base_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = (t.base_dex as f64).sqrt() * 5.0 + f64::from(t.level);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

/// `MAccuracyFinalizer`: `sqrt(WIT)·3 + level·2`, no level ladder for anyone.
pub(crate) fn npc_base_magic_accuracy(t: &NpcTemplate) -> f64 {
    (t.base_wit as f64).sqrt() * 3.0 + f64::from(t.level) * 2.0
}

/// `MEvasionRateFinalizer`'s NPC (`else`) branch: `sqrt(WIT)·3 + level·2`, and
/// the same single `>69` tier of `(level-69)+2` as physical evasion.
pub(crate) fn npc_base_magic_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = npc_base_magic_accuracy(t);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

/// `MCritRateFinalizer` before the modifiers: `calcWeaponPlusBaseValue` is the
/// template's `baseMCritRate`, which `CreatureTemplate` defaults to 5 and
/// `NpcData` never sets, × WIT bonus × 10 (per mille).
pub(crate) fn npc_base_m_crit_rate(
    t: &NpcTemplate,
    sb: &crate::data::stat_bonus::StatBonus,
) -> f64 {
    5.0 * sb.bonus(crate::model::stats::BaseStat::Wit, t.base_wit) * 10.0
}

/// Instance-class (`type` attribute) names that exist under Java's
/// `model/actor/instance` as `Npc` subclasses — `Spawn`'s reflective
/// `Class.forName` fails for anything else (e.g. `FestivalMonster`,
/// `TerritoryWard` templates exist but have no class), and those spawn lines
/// error out on the Java server too.
const SPAWNABLE_TYPES: &[&str] = &[
    "Artefact",
    "BroadcastingTower",
    "Chest",
    "CommissionManager",
    "Doorman",
    "Doppelganger",
    "EffectPoint",
    "EventMonster",
    "FeedableBeast",
    "Fisherman",
    "FlyTerrainObject",
    "Folk",
    "FortCommander",
    "FortDoorman",
    "FortLogistics",
    "FortManager",
    "FriendlyMob",
    "FriendlyNpc",
    "GrandBoss",
    "Guard",
    "KrateisCubeManager",
    "KrateisMatchManager",
    "Merchant",
    "Monster",
    "PetManager",
    "RaceManager",
    "RaidBoss",
    "SchemeBuffer",
    "SiegeFlag",
    "TamedBeast",
    "Teleporter",
    "TerrainObject",
    "UCHelper",
    "UCManager",
    "UCTower",
    "VillageMaster",
    "Warehouse",
];

/// Java `SpawnData.init()` → `SpawnTemplate.spawnAll` at boot: place every
/// spawn line from `data/spawns/**`. Returns the number of NPCs placed.
pub fn spawn_all(world: &mut World) -> usize {
    // `Config.ALT_DEV_NO_SPAWNS` — a developer switch that empties the world of
    // NPCs entirely. Java guards `SpawnData.load` and `DBSpawnManager.load`
    // separately; here the second falls out of the first, because the `db_save`
    // lines `boss_respawn::resolve_boot` settles are collected by *this* pass
    // into `pending_boss_spawns`, which stays empty when it returns here.
    if world.cfg.general.no_spawns {
        tracing::info!("SpawnData: NoSpawns is set — no NPCs spawned.");
        return 0;
    }
    let mut placed = 0usize;
    let mut skipped = 0usize;
    // The data bundle can't be borrowed while `world.objects` is mutated, and the
    // spawn definitions are read-only — walk indices instead of iterators.
    for spawn_idx in 0..world.data.spawn_data.spawns.len() {
        for group_idx in 0..world.data.spawn_data.spawns[spawn_idx].groups.len() {
            // Java `SpawnTemplate.spawnAll` = `spawn(SpawnGroup::
            // isSpawningByDefault)`: a `spawnByDefault="false"` group waits for
            // the script that owns it. 95 groups on this dist — the day/night
            // halves, placed by [`super::spawn_scripts`]. Boot
            // used to place them all, so every day/night map stood with *both*
            // populations at once.
            if !world.data.spawn_data.spawns[spawn_idx].groups[group_idx].spawn_by_default {
                continue;
            }
            for npc_idx in 0..world.data.spawn_data.spawns[spawn_idx].groups[group_idx]
                .npcs
                .len()
            {
                let (count, ok) = {
                    let template = &world.data.spawn_data.spawns[spawn_idx];
                    let def = &template.groups[group_idx].npcs[npc_idx];
                    (def.count, spawnable(world, def))
                };
                if !ok {
                    skipped += 1;
                    continue;
                }
                // `dbSave` spawns belong to `DBSpawnManager`, not the static
                // pass — Java's `spawnNpc` hands them over and only places them
                // if the DB didn't already define them. Defer to
                // `boss_respawn::resolve_boot`, which settles them against the
                // `npc_respawns` rows once those arrive.
                if world.data.spawn_data.spawns[spawn_idx].groups[group_idx].npcs[npc_idx].db_save {
                    world
                        .pending_boss_spawns
                        .push((spawn_idx, group_idx, npc_idx));
                    continue;
                }
                for _ in 0..count {
                    if spawn_one(world, spawn_idx, group_idx, npc_idx).is_some() {
                        placed += 1;
                    }
                }
            }
        }
    }
    // Minions are placed underneath `spawn_one`, so fold them into the tally —
    // otherwise the reported count disagrees with the world's NPC population.
    let escorts = std::mem::take(&mut world.minions_placed);
    let placed = placed + escorts;
    tracing::info!(
        "SpawnData: spawned {placed} NPCs ({escorts} minions, {skipped} spawn lines skipped)."
    );
    placed
}

/// The parse/spawn-time skips Java spreads over `SpawnData.parseNpc`
/// (Servitor/Pet), `NpcSpawnTemplate.spawn` (missing template, Defender) and
/// `Spawn.doSpawn` (Pet/Decoy/Trap), plus the missing-instance-class failure.
fn spawnable(world: &World, def: &NpcSpawnDef) -> bool {
    let Some(t) = world.data.npc_data.get(def.npc_id) else {
        return false;
    };
    if matches!(
        t.type_name.as_str(),
        "Servitor" | "Pet" | "Defender" | "Decoy" | "Trap"
    ) {
        return false;
    }
    SPAWNABLE_TYPES.contains(&t.type_name.as_str())
}

/// `Spawn.doSpawn` → `initializeNpc` for one placement. Returns the placed
/// NPC's object id (respawns need it to broadcast `NpcInfo`).
pub(crate) fn spawn_one(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
) -> Option<i32> {
    spawn_line_npc(world, (spawn_idx, group_idx, npc_idx), None)
}

/// [`spawn_one`], or with `reuse` `Spawn.respawnNpc(oldNpc)` →
/// `initializeNpc(oldNpc)`: the decayed NPC comes back under its own object
/// id (`refreshID()` is commented out), so a player who kept it selected or
/// held at its last spot out of view finds it alive again. Its components are
/// built afresh (`onRespawn` resets the object). A non-raid leader's escort
/// outlives its body (`onMasterDie(false)` keeps `_spawnedMinions`), so the
/// survivors still led by the id rejoin it and `spawnMinions` only tops the
/// pack up.
fn spawn_line_npc(
    world: &mut World,
    (spawn_idx, group_idx, npc_idx): (usize, usize, usize),
    reuse: Option<i32>,
) -> Option<i32> {
    let (npc_id, loc, respawn_secs, respawn_random_secs, chase_range) = {
        let template = world.data.spawn_data.spawns.get(spawn_idx)?;
        let def = template.groups.get(group_idx)?.npcs.get(npc_idx)?;
        let loc = resolve_location(
            &mut world.rng.borrow_mut(),
            &world.geo,
            template,
            &template.groups[group_idx],
            def,
        );
        (
            def.npc_id,
            loc,
            def.respawn_secs,
            def.respawn_random_secs,
            def.chase_range,
        )
    };
    let (x, y, z, heading) = loc?;
    let group = &world.data.spawn_data.spawns[spawn_idx].groups[group_idx];
    let npc_id = crate::scripts::harnak_ruins::who_spawns(world, group.name.as_deref(), npc_id);
    // `Spawn.initializeNpc`'s `ENABLE_RANDOM_MONSTER_SPAWNS` jitter.
    let (x, y) = randomize_spawn_point(world, npc_id, x, y, z, heading);
    let oid = spawn_npc_entity(
        world,
        npc_id,
        x,
        y,
        z,
        heading,
        respawn_secs,
        respawn_random_secs,
        (spawn_idx, group_idx, npc_idx),
        chase_range,
        None,
        reuse,
    )?;
    // `NpcSpawnTemplate.spawnNpc`: a leader brings its escort. Hooked here
    // rather than in `spawn_npc_entity` so a minion that itself declares
    // minions can't recurse — minions are placed through `spawn_npc_at`,
    // which deliberately doesn't run this.
    // `SpawnTemplate.notifySpawnNpc` — the template's own `ai=` script
    // (`NoRandomActivity` pins its NPCs down).
    spawn_scripts::apply_spawn_ai(world, oid, spawn_idx);
    // `WalkingManager.onSpawn` — attach a walking route if this id has one.
    walkers::on_npc_spawn(world, oid, npc_id);
    if reuse == Some(oid) {
        minions::readopt_escort(world, oid);
    }
    // The escort lands in `world.minions_placed` inside `spawn_minion_group`
    // (the script-chosen named groups count themselves the same way).
    minions::spawn_minions(world, oid);
    // `NpcSpawnTemplate.spawnNpc`: a monster's spawn-line `<minions>` too.
    minions::attach_spawn_line_minions(world, oid, spawn_idx, group_idx, npc_idx);
    on_spawn_announce(world, oid);
    Some(oid)
}

/// `addSpawn(…, randomOffset = true, …)`'s shift: `Rnd.get(50, 100)` on x,
/// then on y, each with its own `Rnd.nextBoolean()` sign.
pub(crate) fn random_spawn_offset(world: &World) -> (i32, i32) {
    let axis = || {
        let offset = world.roll(51) + 50; // Rnd.get(50, 100)
        if world.roll(2) == 0 { -offset } else { offset }
    };
    let dx = axis();
    let dy = axis();
    (dx, dy)
}

/// Runtime spawn of a single NPC at an explicit location with no respawn and no
/// spawn-definition backing — the admin `//spawn` path (Java `AdminSpawn`'s
/// non-permanent spawn). The sentinel `spawn_ref` is never read because
/// `respawn_secs == 0` (see `handle_npc_decay`). Returns the object id, or
/// `None` if `npc_id` is unknown.
pub(crate) fn spawn_npc_at(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Option<i32> {
    place_npc_at(world, npc_id, (x, y, z), heading, None, None)
}

/// [`spawn_npc_at`] for an NPC a player summoned (`SummonNpc`): Java sets
/// `npc.setSummoner(player)` before `spawnMe`, so the summoner is already
/// there when the spawn scripts run (the Clan Flag and the Death Gates read
/// it in `onSpawn`).
pub(crate) fn spawn_summoned_npc_at(
    world: &mut World,
    npc_id: i32,
    loc: (i32, i32, i32),
    heading: i32,
    summoner: i32,
) -> Option<i32> {
    place_npc_at(world, npc_id, loc, heading, Some(summoner), None)
}

/// [`spawn_npc_at`] with an optional summoner (see
/// [`spawn_summoned_npc_at`]) and, for a GM spawn's respawn, the decayed
/// NPC's object id to reuse (`Spawn.respawnNpc(oldNpc)` brings it back under
/// its own id).
pub(crate) fn place_npc_at(
    world: &mut World,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
    summoner: Option<i32>,
    reuse: Option<i32>,
) -> Option<i32> {
    let oid = spawn_npc_entity(
        world,
        npc_id,
        x,
        y,
        z,
        heading,
        0,
        0,
        (0, 0, 0),
        0,
        summoner,
        reuse,
    );
    if let Some(oid) = oid {
        on_spawn_announce(world, oid);
    }
    oid
}

/// [`spawn_npc_at`] without the boss announcement or the raid music — for an
/// instance spawn, which calls [`on_spawn_announce`] once it is tagged into
/// its instance, and for a **minion**, which
/// Java excludes from the spawn lines (`!isMinion() && !isRaidMinion()`).
/// It needs its own entry point because `MinionOf` can only be attached once
/// the entity exists, so an announcement inside the spawn itself would fire
/// before anything could suppress it. Same reason `clear_champion_for_raid_
/// minion` runs at the call site. An instance line's respawn passes the
/// decayed NPC's id as `reuse` (`Spawn.respawnNpc(oldNpc)` brings it back
/// under its own id).
pub(crate) fn spawn_minion_npc_at(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
    reuse: Option<i32>,
) -> Option<i32> {
    spawn_npc_entity(
        world,
        npc_id,
        x,
        y,
        z,
        heading,
        0,
        0,
        (0, 0, 0),
        0,
        None,
        reuse,
    )
}

/// `Attackable.onRespawn`'s champion lottery — the whole of Java's guard chain
/// plus the `Rnd.get(100) < CHAMPION_FREQUENCY` roll.
///
/// Excluded, in Java's own order: the master gate, non-monsters, quest
/// monsters (title contains "Quest"), undying templates, raid bosses, raid
/// minions, a zero frequency, the level window, and instanced spawns unless
/// `ChampionEnableInInstances`.
///
/// **Raid minions are handled by the caller**, not here: Java sets
/// `_isRaidMinion` on the minion *before* it spawns, and the port has no such
/// template flag — `minions::clear_champion_for_raid_minion` unsets the roll
/// right after the spawn instead, which is observationally the same because
/// nothing has looked at the NPC in between.
///
/// Draws from the seeded world rng past the forced-roll queue
/// ([`World::draw`]), so it cannot shift the forced-roll sequences combat
/// tests depend on.
pub(crate) fn roll_champion(
    world: &World,
    cfg: &crate::config::ChampionConfig,
    t: &NpcTemplate,
) -> bool {
    if !cfg.enable
        || !t.is_monster()
        || t.is_quest_monster()
        || t.undying
        || t.is_raid()
        || cfg.frequency <= 0
        || t.level < cfg.min_level
        || t.level > cfg.max_level
    {
        return false;
    }
    // `Config.CHAMPION_ENABLE_IN_INSTANCES || getInstanceId() == 0`. Every
    // spawn path that exists today is world-instance 0, so the left arm never
    // decides anything yet — kept so instanced spawns inherit the right gate.
    world.draw(100) < cfg.frequency
}

/// Assemble one NPC entity (components, region index, `onSpawn` hook). Shared
/// by the data-driven [`spawn_one`] and the runtime [`spawn_npc_at`]. Does not
/// broadcast `NpcInfo` — the caller introduces it (boot relies on the
/// enter-world exchange; respawn/admin call [`introduce_npc`]).
fn spawn_npc_entity(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    mut z: i32,
    heading: i32,
    respawn_secs: i32,
    respawn_random_secs: i32,
    spawn_ref: (usize, usize, usize),
    chase_range: i32,
    summoner: Option<i32>,
    reuse: Option<i32>,
) -> Option<i32> {
    let t = world.data.npc_data.get(npc_id)?;
    // `initializeNpc`: monsters snap to the geodata surface unless it's more
    // than 300 units away (broken geodata / intended overhang) — not a flier,
    // and not one placed in water. Java compares the *squared* distance with
    // 300 (`calculateDistance(…, true, true)`), so it only corrects a gap
    // under ~17 units, against its own "greater than 300" comment; the port
    // keeps the linear 300 (J, fixed).
    if t.is_monster()
        && !t.flying
        && !world
            .data
            .zone_data
            .zones_at(x, y, z)
            .any(|zn| zn.kind == crate::data::zone_data::ZoneKind::Water)
    {
        let geo_z = world.geo.get_height(x, y, z);
        if (geo_z - z).abs() < 300 {
            z = geo_z;
        }
    }
    // `npc.spawnMe(newlocx, newlocy, newlocz)`: a point past a map edge is
    // pulled back inside, after the geodata snap.
    let (x, y) = crate::world::pull_inside_world(x, y);
    let heading = if heading < 0 {
        world.draw(RANDOM_HEADING_BOUND)
    } else {
        heading
    };

    // `Attackable.onRespawn`'s champion lottery. Rolled here, before the stats
    // are finalized, because it multiplies them.
    let champion = roll_champion(world, &world.cfg.champion, t);
    let object_id = build_npc_entity(
        world,
        npc_id,
        (x, y, z, heading),
        (respawn_secs, respawn_random_secs),
        spawn_ref,
        chase_range,
        champion,
        reuse,
    )?;
    world.npc_regions.insert(region_of(x, y, z), object_id);
    if let Some(summoner) = summoner {
        world.objects.add_components(
            &object_id,
            crate::model::components::summons::SummonerRef(summoner),
        );
    }
    // `onSpawn` hook (Java `Quest.notifySpawn` via `addSpawnId`) — fires for
    // the boot pass and every respawn alike.
    quests::notify_spawn(world, object_id, npc_id);
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    Some(object_id)
}

/// Java `new Monster(template)` with nothing after it: an NPC entity at
/// the world origin, never placed in a region, never announced, no champion
/// roll and no spawn scripts. `//fight_calculator_show <id> <id>` fights two
/// of these on paper; the caller removes them with `world.objects.despawn`.
pub(crate) fn detached_npc(world: &mut World, npc_id: i32) -> Option<i32> {
    build_npc_entity(
        world,
        npc_id,
        (0, 0, 0, 0),
        (0, 0),
        (0, 0, 0),
        0,
        false,
        None,
    )
}

/// The entity half of a spawn: finalized stats, the `Npc` row and its
/// components, under a fresh object id, or under `reuse` — the id of the
/// decayed NPC a respawn brings back (`Spawn.respawnNpc(oldNpc)` re-initialises
/// the same object, so its id stays) — when no entity holds it any more.
/// Registration (region index, id index, spawn scripts) is the caller's.
fn build_npc_entity(
    world: &mut World,
    npc_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
    (respawn_secs, respawn_random_secs): (i32, i32),
    spawn_ref: (usize, usize, usize),
    chase_range: i32,
    champion: bool,
    reuse: Option<i32>,
) -> Option<i32> {
    let t = world.data.npc_data.get(npc_id)?;
    let reuse = reuse.filter(|oid| !world.objects.contains_id(oid));
    // Finalize combat/speed/vitals from template base + passive template skills
    // (Java's `Creature` ctor copies `template.getSkills()` — HP Increase, Strong
    // P.Atk, …). Spawns at full HP/MP. No player buffs yet, so pass empty.
    let (combat, mut speeds, max_hp, max_mp) = crate::model::npc_stats::npc_finalized_stats(
        &world.data,
        t,
        &crate::model::components::skills::Buffs::default(),
        crate::model::npc_stats::NpcStatMods::of(&world.cfg, champion, t.is_raid()),
    );
    // `Attackable.onSpawn`: a fake player spawns running ("don't walk"),
    // every other attackable walking.
    if t.fake_player.is_some() && t.is_attackable_class() {
        speeds.running = true;
    }

    // `Npc.onSpawn`: an NPC standing in a castle's TAX zone wears the owner
    // clan's crest when `ShowCrestWithoutQuest` or the castle's own
    // `showNpcCrest` flag turns the display on (both off on this dist —
    // operator-only; see `siege::capture`'s note).
    let crest_clan_id = world
        .data
        .zone_data
        .tax_castle_at(x, y, z)
        .and_then(|castle_id| {
            let castle = world.castle(castle_id)?;
            if !(world.cfg.npc.show_crest_without_quest || castle.show_npc_crest) {
                return None;
            }
            world
                .clans
                .iter()
                .find(|(_, c)| c.castle_id == castle_id)
                .map(|(&id, _)| id)
        })
        .unwrap_or(0);

    let npc = Npc {
        object_id: reuse.unwrap_or(world.next_npc_object_id),
        npc_id,
        respawn_secs,
        respawn_random_secs,
        spawn_loc: (x, y, z),
        spawn_ref,
        chase_range,
        script_value: 0,
        vars: rustc_hash::FxHashMap::default(),
        title_override: None,
        name_string: 0,
        title_string: 0,
        rhand_override: None,
        lhand_override: None,
        show_summon_animation: false,
        special_drop: false,
        must_reward_exp_sp: true,
        spoiler_object_id: 0,
        decay_at_tick: 0,
        crest_clan_id,
        clone_object_id: 0,
        pvp_flag: 0,
        reputation: 0,
        sweep_items: None,
        plundered: false,
        seed_id: 0,
        seeder_object_id: 0,
        seeded: false,
        harvest_item: None,
        team: 0,
        display_effect: 0,
        // Java `Npc` ctor: the visual weapon glow, rolled once per instance.
        enchant_effect: if world.cfg.npc.enable_random_enchant_effect {
            world.draw_range(4, 21)
        } else {
            t.weapon_enchant
        },
        champion,
        attackable_ai: t.runs_attackable_ai(),
        friendly_ai: t.type_name == "FriendlyNpc",
        is_guard: t.is_guard(),
        is_defender: crate::model::npc::is_defender_type(&t.type_name),
        // `hasRandomAnimation()` is false for a chest, a siege guard, a
        // fortress commander and the fortress logistics officer.
        random_animation: t.random_animation && !crate::model::npc::never_animates(&t.type_name),
        attackable: t.attackable,
        // `Npc.onSpawn`: "Recharge shots".
        soulshot_amount: t.soul_shot,
        spiritshot_amount: t.spirit_shot,
        transform_id: 0,
        transform_display_id: 0,
        transform_flying: false,
    };
    let object_id = npc.object_id;
    // `Chest.isMovementDisabled()` is always true: a chest never chases.
    let chest = t.type_name == "Chest";
    let region = region_of(x, y, z);
    if reuse.is_none() {
        world.next_npc_object_id += 1;
    }
    world.objects.spawn(
        object_id,
        (
            npc,
            crate::model::components::space::Position { x, y, z, heading },
            RegionCell(region),
            Vitals {
                // Java fills them from the whole `getMaxHp()`: a fraction above it
                // would read as "over the maximum" and drop out of `NpcInfo`.
                max_hp: max_hp as i32,
                cur_hp: max_hp.trunc(),
                max_mp: max_mp as i32,
                cur_mp: max_mp.trunc(),
                dead: false,
            },
            // Speeds finalized off the template (NPCs spawn walking; AI flips
            // `running` on aggro).
            speeds,
            crate::model::components::space::Collision {
                radius: t.collision_radius,
                height: t.collision_height,
            },
            combat,
            crate::model::components::combat::AttackState::default(),
            NpcAi::default(),
            AggroList::default(),
            // NPCs can now carry buffs (e.g. a player casting Might on a mob);
            // their stats recompute from template + these via
            // `recompute_npc_stats_from_buffs`.
            crate::model::components::skills::Buffs::default(),
        ),
    );
    if chest {
        world
            .objects
            .add_components(&object_id, crate::model::components::combat::Immobilized);
    }
    Some(object_id)
}

/// `NpcSpawnTemplate.getSpawnLocation`, minus the unused `zone=` path: a fixed
/// location if declared, else one of the line's `<locations>` by cumulative
/// chance, else a random point in a group territory (avoiding the group's
/// banned territories), else in a spawn-template territory (avoiding the
/// template's). Returns `(x, y, z, heading)` with `heading == -1` meaning
/// "randomize".
fn resolve_location(
    rng: &mut rand::rngs::StdRng,
    geo: &crate::geo::GeoEngine,
    template: &SpawnTemplate,
    group: &SpawnGroup,
    def: &NpcSpawnDef,
) -> Option<(i32, i32, i32, i32)> {
    if let Some(loc) = def.loc {
        return Some((loc.x, loc.y, loc.z, loc.heading));
    }
    if !def.locations.is_empty() {
        // `100 * Rnd.nextDouble()` against the running chance total; Java
        // logs "Couldn't match location by chance" and spawns nothing when
        // the chances fall short of the roll.
        use rand::RngExt;
        let roll = 100.0 * rng.random::<f64>();
        let mut cumulative = 0.0;
        for c in &def.locations {
            cumulative += c.chance;
            if roll <= cumulative {
                return Some((c.loc.x, c.loc.y, c.loc.z, c.loc.heading));
            }
        }
        return None;
    }
    let (territories, banned) = if !group.territories.is_empty() {
        (&group.territories, &group.banned_territories)
    } else if !template.territories.is_empty() {
        (&template.territories, &template.banned_territories)
    } else {
        return None;
    };
    let (x, y, z) = random_territory_point(rng, geo, territories, banned)?;
    Some((x, y, z, -1))
}

/// `NpcSpawnTemplate.getSpawnLocation`'s territory branch: a `getRandomPoint`
/// of one of the `territories`, in Java's three passes. With `banned`
/// territories: up to 100 points that are outside all of them, whose ground
/// is not above the territory's `maxZ` and which see the territory's centre;
/// then up to 100 that are only outside the banned ones. Then (or at once,
/// with none banned) up to 100 that pass the two geodata checks, and last
/// whatever the next roll gives.
pub(crate) fn random_territory_point(
    rng: &mut rand::rngs::StdRng,
    geo: &crate::geo::GeoEngine,
    territories: &[Territory],
    banned: &[Territory],
) -> Option<(i32, i32, i32)> {
    if territories.is_empty() {
        return None;
    }
    let territory = {
        use rand::RngExt;
        &territories[rng.random_range(0..territories.len())]
    };
    let (cx, cy, cz) = territory.center_point();
    let inside_banned = |x: i32, y: i32, z: i32| {
        banned
            .iter()
            .any(|b| z >= b.min_z && z <= b.max_z && b.contains_2d(x, y))
    };
    // `getHeight(random) > getHighZ()` or `!canSeeTarget(random, centre)`.
    let geo_ok = |x: i32, y: i32, z: i32| {
        geo.get_height(x, y, z) <= territory.max_z && geo.can_see_target(x, y, z, cx, cy, cz)
    };
    let mut point = || -> Option<(i32, i32, i32)> {
        let (x, y) = random_point_2d(rng, territory)?;
        Some((x, y, geo.get_height(x, y, territory.mid_z())))
    };
    if !banned.is_empty() {
        for _ in 0..100 {
            let (x, y, z) = point()?;
            if !inside_banned(x, y, z) && geo_ok(x, y, z) {
                return Some((x, y, z));
            }
        }
        for _ in 0..100 {
            let (x, y, z) = point()?;
            if !inside_banned(x, y, z) {
                return Some((x, y, z));
            }
        }
    }
    for _ in 0..100 {
        let (x, y, z) = point()?;
        if geo_ok(x, y, z) {
            return Some((x, y, z));
        }
    }
    point()
}

/// `util/PolygonTerritory.getRandomPoint` for a territory whose points all
/// weigh 0 (Tiat's spawn zones, its only user): up to 100 points uniform in
/// the bounding box, the first inside the polygon by `isInside`'s own
/// crossing test, at a height rolled between the nearest point's `zmin`
/// (every point carries the zone's) and the territory's `zmax`. `None` when
/// all 100 miss — Java logs "Can't make point" and nothing spawns.
pub(crate) fn polygon_territory_point(
    rng: &mut rand::rngs::StdRng,
    xs: &[i32],
    ys: &[i32],
    min_z: i32,
    max_z: i32,
) -> Option<(i32, i32, i32)> {
    use rand::RngExt;
    let (min_x, max_x) = (*xs.iter().min()?, *xs.iter().max()?);
    let (min_y, max_y) = (*ys.iter().min()?, *ys.iter().max()?);
    for _ in 0..100 {
        let x = rng.random_range(min_x..=max_x);
        let y = rng.random_range(min_y..=max_y);
        if polygon_territory_contains(xs, ys, x, y) {
            let z = rng.random_range(min_z.min(max_z)..=max_z.max(min_z));
            return Some((x, y, z));
        }
    }
    None
}

/// `PolygonTerritory.isInside`: an odd number of `isIntersect` edges.
fn polygon_territory_contains(xs: &[i32], ys: &[i32], x: i32, y: i32) -> bool {
    let n = xs.len().min(ys.len());
    let mut crossings = 0;
    for i in 0..n {
        let j = if i > 0 { i - 1 } else { n - 1 };
        let (p1x, p1y, p2x, p2y) = (xs[j], ys[j], xs[i], ys[i]);
        let dy1 = f64::from(p1y - y);
        let dy2 = f64::from(p2y - y);
        // `Math.signum` is 0 for 0, where Rust's `f64::signum` gives 1.
        let signum = |v: f64| if v == 0.0 { 0.0 } else { v.signum() };
        if (signum(dy1) - signum(dy2)).abs() <= 1e-6 {
            continue;
        }
        let dx1 = f64::from(p1x - x);
        let dx2 = f64::from(p2x - x);
        let hit = if dx1 >= 0.0 && dx2 >= 0.0 {
            true
        } else if dx1 < 0.0 && dx2 < 0.0 {
            false
        } else {
            dy1 * f64::from(p1x - p2x) / f64::from(p1y - p2y) <= dx1
        };
        if hit {
            crossings += 1;
        }
    }
    crossings % 2 == 1
}

/// `ZoneForm.getRandomPoint`: uniform in the bounding box, rejection-sampled
/// into the shape (Java caps the NPoly retry at 1000 and returns the last
/// candidate regardless; same here).
fn random_point_2d(rng: &mut rand::rngs::StdRng, territory: &Territory) -> Option<(i32, i32)> {
    use rand::RngExt;
    let (min_x, max_x, min_y, max_y) = territory.bounds();
    if min_x > max_x || min_y > max_y {
        return None;
    }
    let mut x = rng.random_range(min_x..=max_x);
    let mut y = rng.random_range(min_y..=max_y);
    let mut tries = 0;
    while !territory.contains_2d(x, y) && tries < 1000 {
        x = rng.random_range(min_x..=max_x);
        y = rng.random_range(min_y..=max_y);
        tries += 1;
    }
    Some((x, y))
}

/// `Spawn.initializeNpc`'s `Custom/RandomSpawns.ini` offset: a monster's spawn
/// point is nudged by up to ±`MaxSpawnMobRange` on each axis, so a camp is not
/// pinned to identical coordinates every respawn.
///
/// Java's guard chain, in its own order: a heading of `-1` (already jittered
/// once — the flag it sets to avoid re-rolling), non-monsters, quest monsters,
/// NPCs a walking route targets, instanced spawns, undying templates, raids,
/// raid minions, fliers, a spawn point in water, and the `MobsSpawnNotRandom`
/// id list. The new point must also be **walkable and visible** from the old
/// one, or the offset is discarded — otherwise a mob could land inside a wall.
///
/// The port has no `setHeading(-1)` latch (headings live on the spawned entity,
/// not the definition), so the roll happens once per spawn rather than once per
/// definition; observationally the same, since Java re-rolls on every respawn
/// too — its latch only stops a *second* roll within one spawn.
///
/// **Only the datapack spawn path calls this.** A script or admin spawn goes
/// through [`spawn_npc_at`], which does not jitter: Java's `AbstractScript.
/// addSpawn` explicitly *undoes* the offset for a scripted monster ("retain
/// monster original position if ENABLE_RANDOM_MONSTER_SPAWNS is enabled"),
/// because a script that places a mob at a computed spot means that spot.
pub(crate) fn randomize_spawn_point(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> (i32, i32) {
    let cfg = &world.cfg.random_spawns;
    if !cfg.enabled || cfg.max_range <= 0 || heading == -1 || cfg.never_random.contains(&npc_id) {
        return (x, y);
    }
    let Some(t) = world.data.npc_data.get(npc_id) else {
        return (x, y);
    };
    if !t.is_monster()
        || t.is_quest_monster()
        || t.undying
        || t.is_raid()
        || t.flying
        || world.data.routes.is_targeted(npc_id)
    {
        return (x, y);
    }
    // Java skips a spawn point standing in water (the offset could beach it).
    if world
        .data
        .zone_data
        .zones_at(x, y, z)
        .any(|zn| zn.kind == crate::data::zone_data::ZoneKind::Water)
    {
        return (x, y);
    }
    let range = cfg.max_range;
    let (rx, ry) = (
        x + world.draw_range(-range, range),
        y + world.draw_range(-range, range),
    );
    // `canMoveToTarget && canSeeTarget` — keep the mob out of geometry.
    if world.geo.can_move_to_target(x, y, z, rx, ry, z)
        && world.geo.can_see_target(x, y, z, rx, ry, z)
    {
        (rx, ry)
    } else {
        (x, y)
    }
}

/// What a spawn tells the players, once the NPC stands in its instance: the
/// custom boss announcement ([`announce_boss`]) and `RaidBoss.onSpawn`'s
/// spawn music — `PlaySound(1, RaidSpawnMusic, …)` (its parameter, `Rm01_A`
/// by default; 239 raids name their own) to everyone around. A minion is a
/// plain `Monster` in Java whatever its template, and spawns without either.
pub(crate) fn on_spawn_announce(world: &World, object_id: i32) {
    announce_boss(world, object_id, false);
    let Some(track) = npc_template(world, object_id)
        .filter(|t| t.type_name == "RaidBoss")
        .map(|t| {
            t.ai_params
                .get("RaidSpawnMusic")
                .map_or("Rm01_A", String::as_str)
                .to_string()
        })
    else {
        return;
    };
    let Some(region) = region_cell_of(world, object_id) else {
        return;
    };
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance_of(world, object_id),
        &server_packets::play_music(&track),
    );
}

/// The custom boss announcements (`Custom/BossAnnouncements.ini`): a
/// server-wide chat line **and** an on-screen one (`toAllOnlinePlayersOnScreen`,
/// 10 s) when a raid or grand boss appears (`Npc.onSpawn`) or falls
/// (`Creature.doDie`). Minions and raid minions are excluded, and an instanced
/// boss only counts under the matching `…InstanceAnnouncements` flag.
///
/// Every flag ships `false` here. Java looks the name up through `NpcData`
/// rather than using the instance's title, so a champion prefix or a script's
/// `setTitle` never leaks into the line.
fn announce_boss(world: &World, object_id: i32, defeat: bool) {
    let cfg = &world.cfg.boss_announcements;
    let (raid_on, grand_on, excluded, verb) = if defeat {
        (
            cfg.raidboss_defeat,
            cfg.grandboss_defeat,
            &cfg.excluded_from_defeat,
            "has been defeated!",
        )
    } else {
        (
            cfg.raidboss_spawn,
            cfg.grandboss_spawn,
            &cfg.excluded_from_spawn,
            "has spawned!",
        )
    };
    if !raid_on && !grand_on {
        return;
    }
    let Some(t) = world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
    else {
        return;
    };
    let grand = t.type_name == "GrandBoss";
    let (enabled, in_instance_ok) = if grand {
        (grand_on, cfg.grandboss_instance)
    } else if t.is_raid() {
        (raid_on, cfg.raidboss_instance)
    } else {
        return;
    };
    if !enabled {
        return;
    }
    // `!isInInstance() || …InstanceAnnouncements`.
    let in_instance = world
        .objects
        .get_component::<crate::model::components::space::InstanceId>(&object_id)
        .is_some_and(|i| i.0 != 0);
    if in_instance && !in_instance_ok {
        return;
    }
    // Java's `!isMinion() && !isRaidMinion()`. At spawn the minion tag is not
    // attached yet, but minions spawn through [`spawn_minion_npc_at`], which
    // does not announce; at death the tag is there.
    if world.objects.has_component::<minions::MinionOf>(&object_id) {
        return;
    }
    // `(name != null) && !RAIDBOSSES_EXCLUDED_FROM_…_ANNOUNCEMENTS
    // .contains(getId())`.
    if t.name.is_empty() || excluded.contains(&t.id) {
        return;
    }
    let text = format!("{} {verb}", t.name);
    let say =
        server_packets::creature_say(0, crate::enums::ChatType::Announcement, "", &text, None);
    let screen = server_packets::ex_show_screen_message(&text, 2, 10000);
    world.broadcast_to_all_online(&say);
    crate::game_loop::social::chat::mirror_say_to_all_online(world, &say);
    world.broadcast_to_all_online(&screen);
}

/// `Npc/Attackable.doDie`: mark dead, hand out rewards, broadcast `Die`,
/// schedule the decay task.
pub(crate) fn npc_do_die(world: &mut World, npc_oid: i32, killer_oid: i32) {
    // `Block.doDie`: a Block Checker block never dies.
    if crate::game_loop::events::block_checker::is_block(world, npc_oid) {
        return;
    }
    crate::game_loop::events::underground_coliseum::on_npc_death(world, npc_oid);
    // `Summon.doDie`: what a dying summon is remembered with is settled before
    // anything else touches its effects. No-op for every other NPC.
    servitor::store_effects_on_death(world, npc_oid);
    let corpse_secs = {
        let Some((npc, mut vitals)) = world
            .objects
            .get_many_mut::<(&mut Npc, &mut Vitals)>(&npc_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.dead = true;
        vitals.cur_hp = 0.0;
        let npc_id = npc.npc_id;
        // `DecayTaskManager.add`: a corpse someone spoiled or seeded lingers
        // `SpoiledCorpseExtendTime` seconds longer, so the sweeper/harvester
        // has time to walk to it. Read here, before the borrows drop.
        let extended = npc.spoiler_object_id != 0 || npc.seeded;
        world.objects.remove_component::<Movement>(&npc_oid);
        let mut corpse_secs = world
            .data
            .npc_data
            .get(npc_id)
            .and_then(|t| t.corpse_time)
            .unwrap_or(world.cfg.npc.default_corpse_time);
        if extended {
            corpse_secs += world.cfg.npc.spoiled_corpse_extend_time;
        }
        corpse_secs
    };
    crate::game_loop::events::block_checker::on_girl_death(world, npc_oid);
    // `Creature.doDie`: the `ON_CREATURE_DEATH` listeners run right after the
    // dead flag is set, ahead of the rewards and the kill notifications.
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        crate::game_loop::quests::dispatch::notify_creature_death(
            world, npc_oid, npc_id, killer_oid,
        );
    }
    // Then the killer's `ON_CREATURE_KILLED` listeners.
    crate::game_loop::skills::effects::fire_kill_triggers(world, killer_oid, npc_oid);
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // Scope the death packets to the corpse's instance (G27).
    let instance = instance_of(world, npc_oid);

    // A grand boss dying: mark it dead, roll and persist its respawn window,
    // arm the timer. No-op for every other NPC.
    if let Some(npc) = world.objects.get_component::<Npc>(&npc_oid) {
        let npc_id = npc.npc_id;
        grand_boss::on_grand_boss_killed(world, npc_id);
        // Core's script-spawned minions: respawn one, or clear them all when
        // Core itself falls.
        if npc_id == CORE {
            core_boss::say_death_lines(world, npc_oid);
            core_boss::on_core_killed(world);
        } else if core_boss::is_core_minion(npc_id) {
            core_boss::on_minion_killed(world, npc_oid, npc_id);
        }
        if npc_id == crate::game_loop::orfen::ORFEN {
            crate::game_loop::orfen::on_orfen_killed(world);
        } else if npc_id == crate::game_loop::orfen::RAIKEL_LEOS {
            crate::game_loop::orfen::on_guard_killed(world, npc_oid);
        }
        // Sailren's wave ladder — only *tagged* mobs advance it (the same
        // dinosaurs also roam the open world).
        if world
            .objects
            .has_component::<crate::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let killer = pvp::acting_player(world, killer_oid);
            sailren::on_wave_kill(world, killer, npc_id);
        }
        // Antharas's `onKill` tail: despawn the adds, drop the exit cube, and
        // arm the 15-minute lair clear (the respawn window is already set
        // above). Without it players are stranded in the lair after the kill.
        if npc_id == ANTHARAS {
            antharas::on_antharas_killed(world, npc_oid);
        }
        if npc_id == antharas::BEHEMOTH {
            antharas::on_behemoth_killed(world, killer_oid);
        }
        // Valakas's `onKill` tail: the death cinematic, the exit cubes, and the
        // 15-minute lair clear — the symmetric counterpart to Antharas's.
        if npc_id == VALAKAS {
            valakas::on_valakas_killed(world, npc_oid);
        }
    }

    // `Pet.doDie`: the exp penalty, the owner's warning and the state capture.
    // No-op for every NPC that is not a pet.
    servitor::pet_do_die(world, npc_oid);
    // `Summon.doDie`: the monsters it was fighting turn on its owner.
    servitor::hand_hate_to_owner(world, npc_oid);
    // `Playable.doDie` → `onPlayerKill`: a slain servitor or pet costs its
    // killer what a kill costs. Returns by itself for every other NPC.
    crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, npc_oid);
    // `Npc.doDie`'s fake-player arm: karma and a PK, or a PvP kill.
    fake_player::on_killed(world, npc_oid, killer_oid);

    // `ControlTower.onDeath` → `Siege.killedCT`: a felled control tower weakens
    // the defenders (no-op for every other NPC).
    siege::killed_control_tower(world, npc_oid);
    // `FlameTower.doDie` → `enableZones(false)`.
    siege::flame_tower_gone(world, npc_oid);
    // `SiegeFlag.doDie` → `Siege.killedFlag`: a destroyed HQ flag stops being an
    // attacker respawn point.
    siege::killed_siege_flag(world, npc_oid);
    crate::game_loop::fort::killed_commander(world, npc_oid);

    calculate_rewards(world, npc_oid, killer_oid);
    mp_reward::on_npc_death(world, npc_oid, killer_oid);
    // `Npc.doDie`'s last line: `DatabaseSpawnManager.updateStatus(this, true)`.
    boss_respawn::on_boss_death(world, npc_oid);

    // `Creature.doDie`'s effect stop: an `Attackable` drops every active
    // effect (`stopAllEffects` with a respawn, `stopAllEffectsWithoutExclusions`
    // without; the port has no irreplaceable buffs, so the two agree), any
    // other NPC all but those that last through death. A pet or servitor is
    // `Playable.doDie`'s (`store_effects_on_death` above).
    if !crate::game_loop::helpers::is_playable(world, npc_oid) {
        if npc_template(world, npc_oid).is_some_and(|t| t.is_attackable_class()) {
            crate::game_loop::skills::effects::expire_active_buffs(world, npc_oid);
        } else {
            crate::game_loop::skills::effects::stop_effects_on_death(world, npc_oid, 0);
        }
    }

    // `Creature.doDie`'s "Clan help range aggro on kill": the dying monster
    // calls its faction onto the killer. Java's *other* faction call runs from
    // the AI think tick, so this is the only one that fires when a mob is
    // one-shot — without it `[G]` packs never retaliate for a mob that dropped
    // before it could think.
    ai::faction_call_on_kill(world, npc_oid, killer_oid);

    // `CaptchaManager`'s `ON_CREATURE_KILLED` listener.
    crate::game_loop::moderation::captcha::on_monster_killed(world, killer_oid, npc_oid);

    // `Attackable.doDie`'s minion notifications, in Java's order: tell this
    // NPC's leader it lost a minion, then (if it led a pack itself) clear its
    // own escort.
    // `Creature.doDie`'s closing boss announcement, read while a minion still
    // carries its `MinionOf` tag (the minion notifications below drop it).
    announce_boss(world, npc_oid, true);
    minions::on_minion_die(world, npc_oid);
    minions::on_master_die(world, npc_oid);

    // `OnAttackableKill` listeners (Java fires them async off the death
    // path; here it's an ordinary call after rewards — same tick, no
    // component borrow held). Killer-only: party quest sharing is deferred.
    {
        let npc_id = npc_id_of(world, npc_oid);
        if let Some(npc_id) = npc_id {
            // Quest kill credit also follows the acting player: a pet's kill
            // has to advance its owner's quest.
            let quest_killer = pvp::acting_player(world, killer_oid);
            // Java's `isSummon`: the blow came from a pet/servitor, not the
            // player themselves.
            let is_summon = quest_killer != killer_oid;
            quests::notify_kill(world, quest_killer, npc_oid, npc_id, is_summon);
            quests::notify_monster_kill(world, quest_killer, npc_oid);
            crate::game_loop::character::monster_book::on_kill(world, quest_killer, npc_id);
            world
                .objects
                .remove_component::<crate::model::components::combat::Overhit>(&npc_oid);
            // `BossDailyMissionHandler`, on `Containers.Monsters()`.
            crate::game_loop::clans::mission::on_attackable_kill(world, quest_killer, npc_oid);
        }
    }

    // `Creature.doDie` → `stopMove(null)`: freeze the corpse at the death
    // spot on every client (Java broadcasts `StopMove` unconditionally, before
    // the StatusUpdate/Die below). A mob killed mid-chase otherwise keeps
    // sliding toward its last `MoveToPawn` destination client-side, since the
    // client never learns the movement ended.
    if let Some(pos) = maybe_position(world, npc_oid) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }

    // `setCurrentHp(0)` broadcasts the final StatusUpdate before `Die` —
    // without it the target window keeps the last non-zero HP.
    let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::status_update(
            npc_oid,
            crate::game_loop::helpers::is_playable(world, npc_oid),
            0,
            &updates,
        ),
    );
    // `_isSweepable = isAttackable() && isSweepActive()` — a corpse with
    // spoil loot rolled (`_sweepItems != null`) tells the client it can be
    // swept. A spoil that rolled nothing, or a plundered mob, cannot.
    let sweepable = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.sweep_items.is_some());
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::die(
            npc_oid,
            server_packets::DieOptions {
                sweepable,
                ..Default::default()
            },
        ),
    );
    // `CreatureAI.onActionDeath`, after `clientNotifyDead`'s `Die`: `if
    // (!isPlayable() && !isFakePlayer()) setWalking()` — a corpse that was
    // running walks (`ChangeMoveType` and its info again to each viewer).
    if !crate::game_loop::helpers::is_playable(world, npc_oid)
        && !fake_player::is_fake(world, npc_oid)
    {
        ai::set_walking(world, npc_oid);
    }

    // The mob stays *selected* while its corpse lasts — a player keeps it in
    // target so corpse actions (sweep/spoil, looting) can act on it. The
    // selection is dropped only when the corpse decays; see `handle_npc_decay`.
    let decay_at = world.tick + corpse_secs.max(0) as u64 * 10;
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) {
        npc.decay_at_tick = decay_at;
    }
    world.scheduler.schedule(
        decay_at,
        ScheduledTask::NpcDecay {
            npc_object_id: npc_oid,
        },
    );
}

/// `Npc::decay_at_tick` of a corpse whose decay a script called off.
pub(crate) const NO_DECAY: u64 = u64::MAX;

/// `DecayTaskManager` firing → `Npc.onDecay` + `Spawn.decreaseCount`: remove
/// the corpse from the world and schedule the respawn.
pub(crate) fn handle_npc_decay(world: &mut World, npc_oid: i32) {
    // A corpse revived in the meantime (admin `//res_monster`) is alive again;
    // its pending decay task is a no-op, mirroring Java `DecayTaskManager.cancel`
    // on revive.
    if world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead)
        || world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.decay_at_tick == NO_DECAY)
    {
        return;
    }
    on_decay(world, npc_oid);
}

/// `Npc.onDecay`: remove the NPC from the world and, through
/// `Spawn.decreaseCount`, schedule its spawn line's respawn. Reached by a
/// corpse decaying, and through [`delete_me`] by `npc.deleteMe()`.
pub(crate) fn on_decay(world: &mut World, npc_oid: i32) {
    // `Summon.onDecay` → `unSummon` + `Pet.deleteMe`: a pet's corpse decaying
    // **destroys the pet permanently**. Handled before the generic despawn
    // because it needs the pet's components, which drop with the entity.
    if world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&npc_oid)
    {
        servitor::pet_decay(world, npc_oid);
    }

    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // Gather the respawn bookkeeping before despawn (components drop with
    // the entity).
    let Some(npc) = world.objects.get_component::<Npc>(&npc_oid).cloned() else {
        return;
    };
    // `Npc.onDecay` calls `decreaseCount` only for an NPC `DatabaseSpawnManager`
    // does not define: a `dbSave` boss's respawn was set at its death
    // (`boss_respawn::on_boss_death`), and one deleted alive does not return.
    let db_saved = boss_respawn::is_db_saved(world, npc.spawn_ref);
    let runtime_spawn = world
        .objects
        .get_component::<crate::model::npc::RuntimeSpawn>(&npc_oid)
        .copied();
    // A minion whose `MinionRespawnTask` is pending decays out of the world
    // and keeps its object for the revival.
    if minions::respawn_pending(world, npc_oid) {
        withdraw_npc(world, npc_oid, region);
        return;
    }
    crate::game_loop::space::instances::schedule_respawn(world, npc_oid);
    crate::game_loop::fort::schedule_respawn(world, npc_oid);
    siege::schedule_guard_respawn(world, npc_oid);
    despawn_npc(world, npc_oid, region);

    // `Spawn.decreaseCount`: respawn only when the spawn line asked for it
    // (`_doRespawn = respawnMinDelay > 0`), with the ± random spread.
    if npc.respawn_secs > 0 && !db_saved {
        let window = respawn_window_secs(npc.respawn_secs, npc.respawn_random_secs);
        schedule_line_respawn(world, npc.spawn_ref, window, Some(npc_oid));
    }
    // A GM runtime spawn: `setRespawnDelay(delay)`, no random spread.
    if let Some(spawn) = runtime_spawn.filter(|s| s.respawn_secs > 0) {
        let (delay, _) = respawn_window_secs(spawn.respawn_secs, 0);
        world.scheduler.schedule(
            world.tick + crate::scheduler::ms_to_ticks(delay as u64 * 1000),
            ScheduledTask::RuntimeSpawnRespawn {
                spawn,
                object_id: npc_oid,
            },
        );
    }
}

/// `Npc.deleteMe()`: `Monster.deleteMe` first — a leader takes its live
/// escort with it (`onMasterDie(true)`, raid or not, each minion unlinked and
/// deleted in turn), and a minion leaves its leader's roster with no respawn
/// (`onMinionDie(this, 0)`; the roster drops a despawned entry on read and no
/// respawn is scheduled from here) — then `onDecay`. A corpse decaying is
/// [`on_decay`] alone: an ordinary leader's escort outlives its body.
pub(crate) fn delete_me(world: &mut World, npc_oid: i32) {
    for minion in minions::live_pack(world, npc_oid) {
        world.objects.remove_component::<minions::MinionOf>(&minion);
        delete_me(world, minion);
    }
    // `onMinionDie(this, 0)` → `setLeader(null)`: a deleted minion is not
    // revived by a respawn task from an earlier death.
    minions::cancel_respawn(world, npc_oid);
    on_decay(world, npc_oid);
}

/// `Spawn.setRespawnDelay(delay, randomInterval)`: the window
/// `[delay − random, delay + random]`, each end at least 1 s.
pub(crate) fn respawn_window_secs(delay: i32, random: i32) -> (i32, i32) {
    ((delay - random).max(1), (delay + random).max(1))
}

/// Roll a delay in `(min, max)` seconds (`Rnd.get(min, max)`, or `min` when
/// they agree) and schedule the spawn line's respawn after it. Returns the
/// delay.
pub(crate) fn schedule_line_respawn(
    world: &mut World,
    (spawn_idx, group_idx, npc_idx): (usize, usize, usize),
    (min, max): (i32, i32),
    object_id: Option<i32>,
) -> i32 {
    let delay_secs = if max > min {
        min + world.roll(max - min + 1)
    } else {
        min
    };
    let epoch = world
        .respawn_epochs
        .get(&(spawn_idx, group_idx))
        .copied()
        .unwrap_or(0);
    world.scheduler.schedule(
        world.tick + delay_secs as u64 * 10,
        ScheduledTask::NpcRespawn {
            spawn_idx,
            group_idx,
            npc_idx,
            epoch,
            object_id,
        },
    );
    delay_secs
}

/// Remove an NPC from the world: despawn the entity, drop it from the region
/// index, broadcast `DeleteObject`, and clear it as a target for every player
/// around its region still holding it (each gets its own `TargetUnselected`
/// so the selection ring clears — our client keeps a deleted target locked
/// otherwise; one out of view keeps it, as in Java). Shared by corpse decay
/// and the admin `//delete` path.
pub(crate) fn despawn_npc(world: &mut World, npc_oid: i32, region: crate::world::RegionKey) {
    withdraw_npc(world, npc_oid, region);
    world.objects.despawn(&npc_oid);
}

/// [`despawn_npc`] without dropping the entity: Java `Npc.onDecay` →
/// `decayMe`, which takes the object out of the world (region index, id
/// index, onlookers' screens and selections) and leaves the object itself.
/// The caller either despawns the entity next, or keeps it outside the
/// world as Java keeps a decayed minion for its `MinionRespawnTask`; such an
/// entity has no `RegionCell`, which is the port's `!isSpawned()`.
pub(crate) fn withdraw_npc(world: &mut World, npc_oid: i32, region: crate::world::RegionKey) {
    // Read the instance while the `InstanceId` component is there, or the
    // DeleteObject would fall back to the overworld and never reach the
    // instanced players who can see the NPC (G27).
    let instance = instance_of(world, npc_oid);
    let npc_id = npc_id_of(world, npc_oid);
    // `Npc.onDecay` → `stopQuestTimers`, `stopTimerHolders`.
    crate::game_loop::quests::timers::stop_quest_timers(world, npc_oid);
    crate::game_loop::quests::timers::stop_timer_holders(world, npc_oid);
    world.objects.remove_component::<RegionCell>(&npc_oid);
    world.objects.remove_component::<Movement>(&npc_oid);
    if let Some(npc_id) = npc_id
        && let Some(ids) = world.npcs_by_id.get_mut(&npc_id)
    {
        ids.retain(|&id| id != npc_oid);
    }
    world.npc_regions.remove(&region, npc_oid);
    // `removeVisibleObject`: `notifyAction(FORGET_OBJECT)` at every onlooker's
    // AI, then `setTarget(null)`. A holder out of view keeps its last spot
    // instead.
    crate::game_loop::combat::players_forget_object(world, npc_oid, region);
    ai::hate::npcs_forget_object(world, npc_oid, region, None);
    target::release_target_holders_around(world, npc_oid, region);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::delete_object(npc_oid),
    );
}

/// [`despawn_npc`] for callers that hold only the object id: look the region
/// cell up first, and do nothing if the NPC is already out of the world.
pub(crate) fn despawn_npc_by_oid(world: &mut World, npc_oid: i32) {
    if let Some(region) = region_cell_of(world, npc_oid) {
        despawn_npc(world, npc_oid, region);
    }
}

/// `RespawnTaskManager` firing → `Spawn.respawnNpc(oldNpc)`: re-run the spawn
/// line under the decayed NPC's `object_id` (see [`spawn_line_npc`]) and
/// introduce it to nearby players.
pub(crate) fn handle_npc_respawn(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
    object_id: Option<i32>,
) {
    // A `dayTime`/`nightTime` mob killed near the end of its phase must not
    // climb back out during the other half of the day (Java's `despawnAll`
    // stops the spawn outright; here the scheduled task outlives the despawn).
    if !spawn_scripts::respawn_is_in_phase(world, spawn_idx, group_idx) {
        return;
    }
    let Some(object_id) = spawn_line_npc(world, (spawn_idx, group_idx, npc_idx), object_id) else {
        return;
    };
    introduce_npc(world, object_id);
}

/// `npc.setInvul(value)`.
pub(crate) fn set_invul(world: &mut World, npc_oid: i32, value: bool) {
    use crate::model::components::player::AdminFlags;
    match world.objects.get_component_mut::<AdminFlags>(&npc_oid) {
        Some(f) => f.invul = value,
        None => world.objects.add_components(
            &npc_oid,
            AdminFlags {
                invul: value,
                ..Default::default()
            },
        ),
    }
}

/// Broadcast a freshly spawned NPC's `NpcInfo` to nearby players (Java
/// `Spawn.respawnNpc` → `npc.spawnMe()` visibility). Shared by respawn and the
/// admin `//spawn` path.
/// Move a live NPC to a new point, possibly across regions — Java
/// `Npc.teleToLocation`. Orfen's in-place `Position` mutation is safe only
/// within one region; this also re-indexes `npc_regions` and re-announces
/// (`DeleteObject` near the old region, `NpcInfo` near the new one), so a
/// cross-region teleport (Antharas entering his lair) neither ghosts nor
/// duplicates the NPC.
///
/// Java's `teleToLocation` runs `decayMe()` **before** the move, and
/// `World.removeVisibleObject` there clears the target of every creature in
/// the old 3×3×3 block that was holding this object (`setTarget(null)` →
/// `TargetUnselected` for players) and sends them all a `DeleteObject` —
/// unconditionally, not only when the region index changes. Both halves are
/// load-bearing on this client: without the `TargetUnselected` the ground
/// selection ring is left behind at the old spot (a leashed mob snapping home
/// used to strand one there, same failure family as [`despawn_npc`] and
/// `visibility.rs`), and without the delete/re-add pair the client can keep a
/// ghost of a same-region teleport.
pub(crate) fn relocate_npc(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32, heading: i32) {
    let Some(old_region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // `teleToLocation`: the z is grounded on the geodata unless the creature
    // flies (`getHeight`), then lifted "a bit" (`z += 5`), and a heading of 0
    // keeps the current one.
    let flying = npc_is_flying(world, npc_oid);
    let z = if flying {
        z
    } else {
        world.geo.get_height(x, y, z)
    } + 5;
    let heading = if heading != 0 {
        heading
    } else {
        crate::game_loop::space::position::maybe_position(world, npc_oid).map_or(0, |p| p.heading)
    };
    // `onTeleported` → `spawnMe(getX(), getY(), getZ())`: a point past a map
    // edge is pulled back inside (the geodata z was read at the asked point).
    let (x, y) = crate::world::pull_inside_world(x, y);
    let new_region = region_of(x, y, z);
    // `stopMove(null)`, or it would walk on from where it was.
    crate::game_loop::space::position::stop_movement(world, npc_oid);
    // `Creature.decayMe` for an `Attackable`: the attack-by and aggro lists
    // are cleared (one structure here) and the AI drops to rest — a monster
    // sent home by its attack timeout arrives with nobody to run back to.
    // Summons and folk keep theirs.
    let template = npc_template(world, npc_oid);
    let attackable = template.is_some_and(|t| t.is_attackable_class());
    let monster = template.is_some_and(|t| t.is_monster());
    // `teleToLocation`'s own `setTarget(null)`, ahead of `decayMe`: for an
    // `Attackable` the target's aggro entry goes and a list left empty
    // drops it into the −25 calm window (walking).
    ai::hate::clear_target(world, npc_oid);
    if attackable {
        ai::clear_aggro(world, npc_oid);
        ai::set_active_intention(world, npc_oid);
    }
    // `decayMe()`: release every holder's selection, then un-spawn the NPC for
    // the players around its old position. Only players need the packet.
    // A player AI holding it forgets it first (`FORGET_OBJECT`), and so does
    // an NPC AI.
    crate::game_loop::combat::players_forget_object(world, npc_oid, old_region);
    ai::hate::npcs_forget_object(world, npc_oid, old_region, None);
    target::release_target_holders_around(world, npc_oid, old_region);
    broadcast::broadcast_near_region_in(
        world,
        old_region,
        instance_of(world, npc_oid),
        &server_packets::delete_object(npc_oid),
    );
    set_position_heading(world, npc_oid, (x, y, z), heading);
    if old_region != new_region {
        world.npc_regions.remove(&old_region, npc_oid);
        world.npc_regions.insert(new_region, npc_oid);
        if let Some(r) = world.objects.get_component_mut::<RegionCell>(&npc_oid) {
            r.0 = new_region;
        }
    }
    introduce_npc(world, npc_oid);
    // `onTeleported` → `revalidateZone(true)`, for the zones whose scripts
    // hear NPCs.
    crate::game_loop::space::zones::revalidate_npc_script_zones(world, npc_oid);
    // `Monster.onTeleported` → `MinionList.onMasterTeleported`: every live
    // minion that can move is teleported to a spot around its leader.
    if monster {
        for minion in minions::live_pack(world, npc_oid) {
            if crate::game_loop::abnormal::is_movement_disabled(world, minion) {
                continue;
            }
            if let Some((mx, my, mz)) = minions::minion_spot(world, npc_oid) {
                relocate_npc(world, minion, mx, my, mz, heading);
            }
        }
    }
    // `Doppelganger.onTeleported`: `deleteMe()`.
    if doppelganger::is_doppelganger(world, npc_oid) {
        doppelganger::remove(world, npc_oid);
    }
}

pub(crate) fn introduce_npc(world: &mut World, object_id: i32) {
    // A summon is never shown with `NpcInfo`: `Summon.sendInfo` gives its
    // owner `PetSummonInfo` and everyone else `SummonInfo`.
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id) {
        crate::game_loop::servitor::send_pet_info(
            world,
            owner,
            object_id,
            crate::game_loop::servitor::PetInfoKind::Default,
        );
        crate::game_loop::servitor::broadcast_summon_info(world, object_id, false);
        return;
    }
    // `Decoy.onSpawn`/`updateAbnormalVisualEffects`: the owner's `CharInfo`.
    if decoy::owner_of(world, object_id).is_some() {
        if let (Some(pkt), Some(region)) = (
            decoy::char_info_bytes(world, object_id),
            region_cell_of(world, object_id),
        ) {
            broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        }
        return;
    }
    // `_isFakePlayer`: `FakePlayerInfo` to each viewer.
    if let (Some(pkt), Some(region)) = (
        fake_player::info_bytes(world, object_id),
        region_cell_of(world, object_id),
    ) {
        broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        return;
    }
    // `getRunSpeed() == 0`: each viewer gets its own `ServerObjectInfo`.
    if object_info::shown_as_server_object(world, object_id) {
        object_info::broadcast_server_object_info(world, object_id);
        return;
    }
    let Some(mut v) = crate::model::npc::NpcView::of(&world.objects, object_id) else {
        return;
    };
    v.in_water = visibility::in_water_zone(world, object_id);
    let Some(region) = region_cell_of(world, object_id) else {
        return;
    };
    let Some(t) = v.npc.template(world) else {
        return;
    };
    let visuals = abnormal::visual_effects(world, object_id);
    let clan = visibility::npc_clan_block(world, object_id);
    let pkt = server_packets::npc_info(&v, t, &world.cfg.npc, &world.cfg.champion, &visuals, clan);
    let hidden = world
        .objects
        .has_component::<crate::model::components::space::HiddenNpc>(&object_id);
    if hidden || crate::game_loop::skills::trap::is_trap(world, object_id) {
        // `Trap.broadcastPacket`: only to those it is shown to.
        crate::game_loop::skills::trap::send_to_viewers(world, object_id, &pkt.into());
        return;
    }
    broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
}

pub(crate) fn set_npc_title(world: &mut World, npc_oid: i32, name: String) {
    // `npc.setTitle(npcTemplate.getName())` — a plain summon wears its own
    // name as its title (the name itself already defaults to the template's).
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) {
        npc.title_override = Some(name);
    }
}

/// The datapack template behind an NPC object — Java `Npc.getTemplate()`.
///
/// `None` covers both "the object has left the world" and "it is not an NPC at
/// all" (a player, a door, a dropped item), which every caller treats the same:
/// there is nothing to read a template fact off, so bail.
///
/// The template is borrowed out of `world.data`, which is immutable after boot,
/// so the returned reference lives as long as the `&World` rather than as long
/// as the component lookup.
pub(crate) fn npc_template(world: &World, object_id: i32) -> Option<&NpcTemplate> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| n.template(world))
}

/// Java `Creature.isFlying()` for an NPC: the template's flag (`setFlying`
/// in the constructor), or a flying transform's (`Transform.onTransform`'s
/// `setFlying(true)`). J, fixed: Java's `onUntransform` then sets it false
/// outright, grounding an NPC whose own template flies; here the template's
/// flag stays.
pub(crate) fn npc_is_flying(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .is_some_and(|n| n.transform_flying || n.template(world).is_some_and(|t| t.flying))
}

/// Java `Creature.isRaid()` — true only for a `RaidBoss`/`GrandBoss` NPC. A
/// player, a door, or a plain monster is false, and so is a raid *minion*: Java
/// tracks that separately as `isRaidMinion()`, which the port answers with
/// [`minions::is_raid_minion`]. Callers that gate on either
/// (most of the boss-immunity checks) have to ask both.
pub(crate) fn is_raid_npc(world: &World, object_id: i32) -> bool {
    npc_template(world, object_id).is_some_and(|t| t.is_raid())
}

/// Java `WorldObject.isCreature()` — a player or an NPC, the only two creature
/// kinds this server models. Doors, static objects and ground items are not
/// creatures, and several handlers (`AdminEffects.performSocial`,
/// `TacticalSignUse`) refuse outright on anything that is not one.
pub(crate) fn is_creature(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Player>(&object_id)
        || world.objects.has_component::<Npc>(&object_id)
}

/// An NPC's template name, empty when the object is gone or has no template.
///
/// The NPC counterpart of [`clans::player_name_or_empty`] — the pet/servitor persist
/// paths and the summon UI all want a `String` and treat "no template" as no
/// name.
pub(crate) fn npc_name_or_empty(world: &World, object_id: i32) -> String {
    npc_template(world, object_id)
        .map(|t| t.name.clone())
        .unwrap_or_default()
}

/// A **datapack** NPC's display name by template id — Java
/// `NpcData.getTemplate(npcId).getName()`, empty when no such template exists.
///
/// Distinct from [`npc_name_or_empty`], which takes a spawned object's id; this
/// answers for an NPC that need not be in the world at all (the admin spawn and
/// recall commands name a template before placing it).
pub(crate) fn npc_template_name(world: &World, npc_id: i32) -> String {
    world
        .data
        .npc_data
        .get(npc_id)
        .map(|t| t.name.clone())
        .unwrap_or_default()
}

pub(crate) fn lvl_of_npc(world: &World, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
        .map(|t| t.level)
}

/// The template id behind an object id, or `None` when there is no [`Npc`]
/// there at all — a player, a dropped item, or an id whose npc has already
/// despawned. Callers that want a sentinel spell it themselves (`.unwrap_or(0)`,
/// `map_or`), since 0 is a legitimate template id in some tables.
pub(crate) fn npc_id_of(world: &World, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .map(|npc| npc.npc_id)
}

/// Whether an object id is a treasure chest — Java's `instanceof Chest`, which
/// the port reads off the template's `type_name`. `false` for anything that
/// isn't an NPC at all.
pub(crate) fn is_chest(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
        .is_some_and(|tpl| tpl.type_name == "Chest")
}
