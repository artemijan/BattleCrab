use crate::data::npc_data::NpcTemplate;
use crate::data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory};
use crate::game_loop::combat::death::calculate_rewards;
use crate::game_loop::combat::{pvp, target};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::items::cursed_weapon;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::{maybe_position, region_cell_of, set_position_heading};
use crate::game_loop::space::visibility;
use crate::game_loop::{boss_respawn, quests, servitor, siege};
use crate::model::Player;
use crate::model::components::space::{Movement, RegionCell};
use crate::model::components::stats::Vitals;
use crate::model::npc::{AggroList, Npc, NpcAi};
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::{World, region_of};
use commons::util::rnd;

pub(crate) mod ai;
pub(crate) mod area;
pub(crate) mod bosses;
pub(crate) mod cast;
pub(crate) mod doors;
pub(crate) mod fake_player;
pub(crate) mod minions;
pub(crate) mod say;
pub(crate) mod scheme_buffer;
pub(crate) mod spawn_scripts;
pub(crate) mod spawn_table;
pub(crate) mod support_magic;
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
    // A summon's share of its owner's `ABILITY_CHANGE` buff and the
    // passives it took from them, folded with its own buffs.
    extra: Vec<crate::model::skill::active_buff::ActiveBuff>,
) {
    if let Some((buffs, mut combat, mut speeds, mut vitals)) = objects.get_many_mut::<(
        &crate::model::components::skills::Buffs,
        &mut crate::model::components::stats::CombatStats,
        &mut crate::model::components::stats::Speeds,
        &mut crate::model::components::stats::Vitals,
    )>(&npc_oid)
    {
        let with_extra;
        let buffs = if extra.is_empty() {
            buffs
        } else {
            with_extra = crate::model::components::skills::Buffs(
                buffs.0.iter().cloned().chain(extra).collect(),
            );
            &with_extra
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
/// - `crit_hit`: `PCriticalRateFinalizer` — base × DEX bonus × 10.
/// - accuracy/evasion: `PAccuracyFinalizer` / `PEvasionRateFinalizer` read
///   `calcWeaponPlusBaseValue`, and no NPC template loads a base for either
///   (the XML `accuracy`/`evasion` attributes are a Java TODO), so both start
///   at 0 — Essence dropped the DEX and level terms.
pub fn npc_combat_stats(
    t: &NpcTemplate,
    sb: &crate::data::stat_bonus::StatBonus,
) -> crate::model::components::stats::CombatStats {
    use crate::model::stats::BaseStat;
    let level_mod = (t.level as f64 + 89.0) / 100.0;
    // `P/MAttackSpeedFinalizer`: base × {DEX,WIT} bonus (`getX() > 0 ? bonus : 1`).
    let dex_bonus = if t.base_dex > 0 {
        sb.bonus(BaseStat::Dex, t.base_dex)
    } else {
        1.0
    };
    let wit_bonus = if t.base_wit > 0 {
        sb.bonus(BaseStat::Wit, t.base_wit)
    } else {
        1.0
    };
    crate::model::components::stats::CombatStats {
        p_atk: t.base_p_atk * sb.bonus(BaseStat::Str, t.base_str) * level_mod,
        // `MAttackFinalizer`: `base × (INT bonus × levelMod)^2.2072` — a power,
        // not the linear `× INT × levelMod` p.atk uses. (This is why a mob's
        // m.atk is far above its raw `<attack magical>` base.)
        m_atk: t.base_m_atk * (sb.bonus(BaseStat::Int, t.base_int) * level_mod).powf(2.2072),
        p_def: t.base_p_def * level_mod,
        m_def: t.base_m_def * sb.bonus(BaseStat::Men, t.base_men) * level_mod,
        p_atk_spd: (t.base_p_atk_spd as f64 * dex_bonus).round() as i32,
        atk_speed_mult: 0.0,
        atk_speed_mult_calc: 0.0,
        m_atk_spd: (t.base_m_atk_spd as f64 * wit_bonus).round() as i32,
        crit_hit: t.base_crit_rate * sb.bonus(BaseStat::Dex, t.base_dex) * 10.0,
        // `MCritRateFinalizer`: `CreatureTemplate`'s default `baseMCritRate` 5 ×
        // WIT bonus × 10.
        m_crit_hit: 50.0 * wit_bonus,
        // `PSkillCritRateFinalizer`: `CreatureTemplate` defaults
        // `basePSkillCritRate` to 5 and `NpcData` never sets it, so every NPC
        // starts at 5 × STR bonus (`getSTR() > 0 ? bonus : 1`) × 10.
        p_skill_crit_rate: 50.0
            * if t.base_str > 0 {
                sb.bonus(BaseStat::Str, t.base_str)
            } else {
                1.0
            },
        evasion: 0,
        accuracy: 0,
        magic_evasion: 0,
        magic_accuracy: 0,
        // `ShotsBonusFinalizer` bails on a null `getActingPlayer()`, which is
        // every plain NPC — a flat 1, i.e. no increment.
        shots_bonus_add: 0.0,
        atk_range: t.base_atk_range,
        random_dmg: t.base_rnd_dam,
    }
}

/// Java `VillageMaster` and its six race subclasses, which only narrow the
/// subclass race and teach-type checks.
pub(crate) fn is_village_master_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "VillageMaster"
            | "VillageMasterDElf"
            | "VillageMasterDwarf"
            | "VillageMasterFighter"
            | "VillageMasterMystic"
            | "VillageMasterOrc"
            | "VillageMasterPriest"
    )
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
    "VillageMaster",
    "VillageMasterDElf",
    "VillageMasterDwarf",
    "VillageMasterFighter",
    "VillageMasterMystic",
    "VillageMasterOrc",
    "VillageMasterPriest",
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
        // Java `SpawnData.init`: only `template.isSpawningByDefault()`
        // templates are placed. The 29 others (Dragon Valley's two halves,
        // the Seal of Shillien and catacomb monsters, …) wait for their
        // scripts, which place them by name.
        if !world.data.spawn_data.spawns[spawn_idx].spawn_by_default {
            continue;
        }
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
    // `SpawnData.parseNpc`: `!FAKE_PLAYERS_ENABLED && template.isFakePlayer()`.
    if t.fake_player.is_some() && !world.cfg.fake_players.enabled {
        return false;
    }
    SPAWNABLE_TYPES.contains(&t.type_name.as_str())
}

/// `Spawn.doSpawn` → `initializeNpc` for one placement. Returns the placed
/// NPC's object id (respawns need it to broadcast `NpcInfo`).
///
/// Deviation from Java: `Spawn.respawnNpc` reuses the dead `Npc` object (and
/// its object id); here a respawn runs this same function and gets a fresh
/// transient id — clients saw the corpse `DeleteObject`d at decay, so the new
/// id is indistinguishable from the old one on the wire.
pub(crate) fn spawn_one(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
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
    let (respawn_secs, respawn_random_secs) = world
        .spawn_respawn_overrides
        .get(&(spawn_idx, group_idx))
        .copied()
        .unwrap_or((respawn_secs, respawn_random_secs));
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
        0,
    )?;
    world
        .objects
        .add_components(&oid, crate::model::spawn_table::SpawnLineNpc);
    // `NpcSpawnTemplate.spawnNpc`: a leader brings its escort. Hooked here
    // rather than in `spawn_npc_entity` so a minion that itself declares
    // minions can't recurse — minions are placed through `spawn_npc_at`,
    // which deliberately doesn't run this.
    // `SpawnTemplate.notifySpawnNpc` — the template's own `ai=` script
    // (`NoRandomActivity` pins its NPCs down).
    spawn_scripts::apply_spawn_ai(world, oid, spawn_idx);
    // `WalkingManager.onSpawn` — attach a walking route if this id has one.
    walkers::on_npc_spawn(world, oid, npc_id);
    // The escort lands in `world.minions_placed` inside `spawn_minion_group`
    // (the script-chosen named groups count themselves the same way).
    minions::spawn_minions(world, oid);
    // `NpcSpawnTemplate.spawnNpc`: a monster's spawn-line `<minions>` too.
    minions::attach_spawn_line_minions(world, oid, spawn_idx, group_idx, npc_idx);
    announce_boss_spawn(world, oid);
    Some(oid)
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
    spawn_npc_at_in(world, npc_id, x, y, z, heading, 0)
}

/// [`spawn_npc_at`] into instance `instance_id` (0 for the open world). The
/// NPC is tagged and recorded in the instance before its `onSpawn` runs, as
/// Java sets the instance before `spawnMe`.
pub(crate) fn spawn_npc_at_in(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
    instance_id: i32,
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
        instance_id,
    );
    if let Some(oid) = oid {
        announce_boss_spawn(world, oid);
    }
    oid
}

/// [`spawn_npc_at`] without the boss announcement — for a **minion**, which
/// Java excludes from the spawn lines (`!isMinion() && !isRaidMinion()`).
/// It needs its own entry point because `MinionOf` can only be attached once
/// the entity exists, so an announcement inside the spawn itself would fire
/// before anything could suppress it. Same reason `clear_champion_for_raid_
/// minion` runs at the call site.
pub(crate) fn spawn_minion_npc_at(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Option<i32> {
    spawn_npc_entity(world, npc_id, x, y, z, heading, 0, 0, (0, 0, 0), 0, 0)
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
/// Rolls on the global `rnd` stream (like the enchant glow beside it), not
/// `World::roll`, so it cannot shift the forced-roll sequences combat tests
/// depend on.
pub(crate) fn roll_champion(cfg: &crate::config::ChampionConfig, t: &NpcTemplate) -> bool {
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
    rnd::get(100) < cfg.frequency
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
    instance_id: i32,
) -> Option<i32> {
    let t = world.data.npc_data.get(npc_id)?;
    // `initializeNpc`: monsters snap to the geodata surface unless it's more
    // than 300 units away (broken geodata / intended overhang).
    if t.is_monster() {
        let geo_z = world.geo.get_height(x, y, z);
        if (geo_z - z).abs() < 300 {
            z = geo_z;
        }
    }
    let heading = if heading < 0 {
        rnd::get(RANDOM_HEADING_BOUND)
    } else {
        heading
    };

    // `Attackable.onRespawn`'s champion lottery. Rolled here, before the stats
    // are finalized, because it multiplies them.
    let champion = roll_champion(&world.cfg.champion, t);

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

    let object_id = build_npc_entity(
        world,
        npc_id,
        (x, y, z, heading),
        (respawn_secs, respawn_random_secs),
        spawn_ref,
        chase_range,
        champion,
        crest_clan_id,
    )?;
    world
        .npc_regions
        .entry(region_of(x, y, z))
        .or_default()
        .push(object_id);
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    if instance_id != 0 {
        world.objects.add_components(
            &object_id,
            crate::model::components::space::InstanceId(instance_id),
        );
        world.instances.record_npc(instance_id, object_id);
    }
    // `onSpawn` hook (Java `Quest.notifySpawn` via `addSpawnId`) — fires for
    // the boot pass and every respawn alike. Last, with the NPC fully
    // indexed, so a hook may delete it (Java's listener runs after the
    // spawn completes).
    quests::notify_spawn(world, object_id, npc_id);
    Some(object_id)
}

/// The `new Npc(template)` half of a spawn: finalized stats, full HP/MP, the
/// entity in the store at `(x, y, z, heading)` — but not in a region, the
/// per-id index or an instance, and no `onSpawn` hook. [`spawn_npc_entity`]
/// does that registration; [`new_detached_monster`] stops here.
#[allow(clippy::too_many_arguments)]
fn build_npc_entity(
    world: &mut World,
    npc_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
    (respawn_secs, respawn_random_secs): (i32, i32),
    spawn_ref: (usize, usize, usize),
    chase_range: i32,
    champion: bool,
    crest_clan_id: i32,
) -> Option<i32> {
    let t = world.data.npc_data.get(npc_id)?;
    // Finalize combat/speed/vitals from template base + passive template skills
    // (Java's `Creature` ctor copies `template.getSkills()` — HP Increase, Strong
    // P.Atk, …). Spawns at full HP/MP. No player buffs yet, so pass empty.
    let (combat, mut speeds, max_hp, max_mp) = crate::model::npc_stats::npc_finalized_stats(
        &world.data,
        t,
        &crate::model::components::skills::Buffs::default(),
        crate::model::npc_stats::NpcStatMods::of(&world.cfg, champion, t.is_raid()),
    );
    // `Attackable.onSpawn`: a fake attackable runs ("don't walk"); its drops
    // list, reputation and flag start fresh with the new instance. A fake
    // `Folk` is not an `Attackable` and spawns walking.
    speeds.running = t.fake_player.is_some() && t.is_attackable_class();

    let npc = Npc {
        object_id: world.next_npc_object_id,
        npc_id,
        respawn_secs,
        respawn_random_secs,
        spawn_loc: (x, y, z),
        spawn_ref,
        chase_range,
        script_value: 0,
        reputation: 0,
        fake_player_drops: Vec::new(),
        vars: std::collections::HashMap::new(),
        title_override: None,
        clone_obj_id: 0,
        title_string: None,
        rhand_override: None,
        lhand_override: None,
        special_drop: false,
        must_reward_exp_sp: true,
        spoiler_object_id: 0,
        decay_at_tick: 0,
        crest_clan_id,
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
            rnd::get_range(4, 21)
        } else {
            t.weapon_enchant
        },
        champion,
        attackable_ai: t.is_monster() || t.is_guard(),
        friendly_ai: t.type_name == "FriendlyNpc",
        is_guard: t.is_guard(),
        is_defender: t.type_name == "Defender",
        random_animation: t.random_animation,
        attackable: t.attackable,
    };
    let object_id = npc.object_id;
    world.next_npc_object_id += 1;
    world.objects.spawn(
        object_id,
        (
            npc,
            crate::model::components::space::Position { x, y, z, heading },
            RegionCell(region_of(x, y, z)),
            Vitals {
                max_hp: max_hp as i32,
                cur_hp: max_hp,
                max_mp: max_mp as i32,
                cur_mp: max_mp,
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
            NpcAi {
                global_aggro: roll_global_aggro(t),
                ..NpcAi::default()
            },
            AggroList::default(),
            // NPCs can now carry buffs (e.g. a player casting Might on a mob);
            // their stats recompute from template + these via
            // `recompute_npc_stats_from_buffs`.
            crate::model::components::skills::Buffs::default(),
        ),
    );
    Some(object_id)
}

/// `AttackableAI.rollGlobalAggro`: the calm after a spawn is `-(Rnd(5) + 4)`
/// ticks, or the template's `SetAggressiveTime` override — 0 acquires on sight,
/// a positive value gates for that many seconds (one past it, as the counter is
/// tested on the tick that raises it).
fn roll_global_aggro(t: &crate::data::npc_data::NpcTemplate) -> i32 {
    match t
        .ai_params
        .get("SetAggressiveTime")
        .and_then(|v| v.trim().parse::<i32>().ok())
        .unwrap_or(-1)
    {
        0 => 0,
        secs if secs > 0 => -(secs + 1),
        _ => -(commons::util::rnd::get(5) + 4),
    }
}

/// Java `new Monster(template)` outside any spawn — the admin fight
/// calculator's sparring pair. At (0, 0, 0), heading 0, never placed in the
/// world: no champion lottery (that is `onRespawn`), no `onSpawn`. `None` for
/// an unknown id, where Java's constructor throws.
pub(crate) fn new_detached_monster(world: &mut World, npc_id: i32) -> Option<i32> {
    build_npc_entity(world, npc_id, (0, 0, 0, 0), (0, 0), (0, 0, 0), 0, false, 0)
}

/// `Npc.deleteMe()` on an NPC [`new_detached_monster`] made: `onDecay` still
/// fires the despawn listeners and stops the timers, though nothing was ever
/// shown, so there is no region to leave and no `DeleteObject` to send.
pub(crate) fn delete_detached_npc(world: &mut World, npc_oid: i32) {
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        crate::game_loop::quests::dispatch::notify_npc_despawn(world, npc_oid, npc_id);
    }
    crate::game_loop::quests::timers::stop_timer_holders(world, npc_oid);
    world.objects.despawn(&npc_oid);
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
    let territory = &territories[rnd::get(territories.len() as i32) as usize];
    // Java tries 100 points for one outside every banned territory, then
    // takes whatever the next roll gives.
    let inside_banned = |x: i32, y: i32, z: i32| {
        banned
            .iter()
            .any(|b| z >= b.min_z && z <= b.max_z && b.contains_2d(x, y))
    };
    let mut tries = if banned.is_empty() { 0 } else { 100 };
    loop {
        let (x, y) = random_point_2d(rng, territory)?;
        let z = geo.get_height(x, y, territory.mid_z());
        if tries == 0 || !inside_banned(x, y, z) {
            return Some((x, y, z, -1));
        }
        tries -= 1;
    }
}

/// `ZoneForm.getRandomPoint`: uniform in the bounding box, rejection-sampled
/// into the shape (Java caps the NPoly retry at 1000 and returns the last
/// candidate regardless; same here).
pub(crate) fn random_point_2d(
    rng: &mut rand::rngs::StdRng,
    territory: &Territory,
) -> Option<(i32, i32)> {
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
        x + rnd::get_range(-range, range),
        y + rnd::get_range(-range, range),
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

/// `Npc.onSpawn`'s custom boss announcement (`Custom/BossAnnouncements.ini`):
/// a server-wide chat line **and** an on-screen one when a raid or grand boss
/// appears. Minions and raid minions are excluded, and an instanced spawn only
/// counts under the matching `…InstanceAnnouncements` flag.
///
/// Every flag ships `false` here; only the spawn arm is ported. Java
/// looks the name up through `NpcData` rather than using the instance's title,
/// so a champion prefix or a script's `setTitle` never leaks into the line.
fn announce_boss_spawn(world: &World, object_id: i32) {
    let cfg = &world.cfg.boss_announcements;
    if !cfg.raidboss_spawn && !cfg.grandboss_spawn {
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
        (cfg.grandboss_spawn, cfg.grandboss_instance)
    } else if t.is_raid() {
        (cfg.raidboss_spawn, cfg.raidboss_instance)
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
    // Java's `!isMinion() && !isRaidMinion()` is handled at the call site
    // instead: minions spawn through [`spawn_minion_npc_at`], which does not
    // announce. Checking `MinionOf` here would be dead code — the tag is
    // attached after the entity exists.
    // `(name != null) && !RAIDBOSSES_EXCLUDED_FROM_SPAWN_ANNOUNCEMENTS
    // .contains(getId())`.
    if t.name.is_empty() || cfg.excluded_from_spawn.contains(&t.id) {
        return;
    }
    let text = format!("{} has spawned!", t.name);
    let say = server_packets::creature_say(
        0,
        crate::enums::ChatType::Announcement,
        "",
        &text,
        None,
        None,
    );
    // `broadcastToAllOnlinePlayersOnScreen`: `ExShowScreenMessage(text,
    // 10000)`, top centre.
    let screen = server_packets::ex_show_screen_message(&text, 2, 10_000);
    world.broadcast_to_all_online(&say);
    world.broadcast_to_all_online(&screen);
}

/// `Npc/Attackable.doDie`: mark dead, hand out rewards, broadcast `Die`,
/// schedule the decay task.
pub(crate) fn npc_do_die(world: &mut World, npc_oid: i32, killer_oid: i32) {
    let (corpse_secs, max_hp) = {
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
        let max_hp = vitals.max_hp;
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
        (corpse_secs, max_hp)
    };
    // `Creature.doDie`: the `ON_CREATURE_DEATH` listeners run right after the
    // dead flag is set, ahead of the rewards and the kill notifications.
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        crate::game_loop::quests::dispatch::notify_creature_death(
            world, npc_oid, npc_id, killer_oid,
        );
    }
    // Then the killer's `ON_CREATURE_KILLED` listeners.
    crate::game_loop::skills::effects::fire_kill_triggers(world, killer_oid, npc_oid);
    crate::game_loop::character::captcha::on_kill(world, killer_oid, npc_oid);
    // `Creature.doDie`'s player-killer block: the kill effect style, then
    // Brutality.
    crate::game_loop::character::character_style::on_kill(world, killer_oid, npc_oid);
    crate::game_loop::character::class_points::on_kill(world, killer_oid);
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // Scope the death packets to the corpse's instance (G27).
    let instance = instance_of(world, npc_oid);

    // `Pet.doDie`: the exp penalty, the owner's warning and the state capture.
    // No-op for every NPC that is not a pet.
    servitor::pet_do_die(world, npc_oid);

    // `ControlTower.onDeath` → `Siege.killedCT`: a felled control tower weakens
    // the defenders (no-op for every other NPC).
    siege::killed_control_tower(world, npc_oid);
    // `SiegeFlag.doDie` → `Siege.killedFlag`: a destroyed HQ flag stops being an
    // attacker respawn point.
    siege::killed_siege_flag(world, npc_oid);

    calculate_rewards(world, npc_oid, killer_oid);
    // `Npc.doDie`'s fake-player karma/PvP block.
    fake_player::on_killed(world, npc_oid, killer_oid);

    // `Creature.doDie`'s "Clan help range aggro on kill": the dying monster
    // calls its faction onto the killer. Java's *other* faction call runs from
    // the AI think tick, so this is the only one that fires when a mob is
    // one-shot — without it `[G]` packs never retaliate for a mob that dropped
    // before it could think.
    ai::faction_call_on_kill(world, npc_oid, killer_oid);

    // `CursedWeaponsManager.checkDrop`: an ordinary monster slain by an
    // un-cursed player has a tiny chance to drop a cursed weapon.
    cursed_weapon::on_monster_killed(world, npc_oid, killer_oid);

    // `Attackable.doDie`'s minion notifications, in Java's order: tell this
    // NPC's leader it lost a minion, then (if it led a pack itself) clear its
    // own escort.
    minions::on_minion_die(world, npc_oid);
    minions::on_master_die(world, npc_oid);

    // `Attackable.doDie`: a player's kill gives their clan 1 exp, 2 times in
    // 100. A servitor's kill does not (`asPlayer`).
    if world
        .objects
        .has_component::<crate::model::Player>(&killer_oid)
        && npc_id_of(world, npc_oid)
            .and_then(|id| world.data.npc_data.get(id))
            .is_some_and(|t| t.is_attackable_class())
        && let Some(clan_id) = crate::game_loop::clans::clan_of(world, killer_oid)
        && commons::util::rnd::get(100) < 2
    {
        crate::game_loop::clans::pledge_v3::add_exp(world, clan_id, killer_oid, 1);
    }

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
            // The `*Purge` scripts' `onKill`, beside the other kill listeners.
            crate::game_loop::character::subjugation::on_kill(world, quest_killer, npc_id);
            // The Balok script's `onKill`, for a player's kill.
            if world
                .objects
                .has_component::<crate::model::Player>(&quest_killer)
            {
                crate::game_loop::npc::bosses::balok::on_kill(world, quest_killer, npc_id);
            }
            // The daily missions listen on `Containers.Monsters()`, to the
            // event `doDie` raises only for a player's own kill.
            if world
                .data
                .npc_data
                .get(npc_id)
                .is_some_and(|t| t.is_monster())
            {
                crate::game_loop::character::daily_missions::on_kill(
                    world, killer_oid, npc_oid, npc_id,
                );
            }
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
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::status_update(
            npc_oid,
            &[
                (server_packets::status_update_type::MAX_HP, max_hp),
                (server_packets::status_update_type::CUR_HP, 0),
            ],
        ),
    );
    // `_isSweepable = isAttackable() && isSweepActive()` — a spoiled corpse
    // tells the client its loot can still be swept.
    let sweepable = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.spoiler_object_id != 0);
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
    {
        return;
    }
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
    // A `dbSave` boss's row is written from its *spawn* position, which the
    // despawn below drops along with the entity — so read it first.
    let db_saved = boss_respawn::is_db_saved(world, npc.spawn_ref);
    let corpse_pos = maybe_position(world, npc_oid);
    crate::game_loop::space::instances::schedule_respawn(world, npc_oid);
    despawn_npc(world, npc_oid, region);

    // `DatabaseSpawnManager.updateStatus`: a `dbSave` boss with a
    // `respawnPattern` returns at the pattern's next match, whatever its
    // `respawnTime` says, and the multipliers do not apply.
    if let Some(delay_ms) = boss_respawn::pattern_respawn_delay_ms(world, npc.spawn_ref) {
        let (spawn_idx, group_idx, npc_idx) = npc.spawn_ref;
        world.scheduler.schedule(
            world.tick + crate::scheduler::ms_to_ticks(delay_ms),
            ScheduledTask::NpcRespawn {
                spawn_idx,
                group_idx,
                npc_idx,
            },
        );
        if let Some(pos) = corpse_pos {
            boss_respawn::persist_death_at(world, npc.npc_id, pos, delay_ms);
        }
        return;
    }
    // `Spawn.decreaseCount`: respawn only when the spawn line asked for it
    // (`_doRespawn = respawnMinDelay > 0`), with the ± random spread.
    if npc.respawn_secs > 0 {
        let mut min = (npc.respawn_secs - npc.respawn_random_secs).max(0);
        let mut max = npc.respawn_secs + npc.respawn_random_secs;
        // `DBSpawnManager.updateStatus` scales the window before rolling it:
        // `respawnMinDelay = getRespawnMinDelay() * RAID_MIN_RESPAWN_MULTIPLIER`
        // and the same for max. Only the DB-backed bosses go through that
        // manager — an ordinary spawn line's respawn is `Spawn.decreaseCount`,
        // which never sees the multipliers. Both are 1.0 on this dist.
        if db_saved {
            min = (f64::from(min) * world.cfg.npc.raid_min_respawn_multiplier) as i32;
            max = (f64::from(max) * world.cfg.npc.raid_max_respawn_multiplier) as i32;
            max = max.max(min);
        }
        let delay_secs = if max > min {
            min + world.roll(max - min + 1)
        } else {
            min
        };
        let (spawn_idx, group_idx, npc_idx) = npc.spawn_ref;
        world.scheduler.schedule(
            world.tick + delay_secs as u64 * 10,
            ScheduledTask::NpcRespawn {
                spawn_idx,
                group_idx,
                npc_idx,
            },
        );
        // `DBSpawnManager.updateStatus(npc, true)`: bank the absolute due time
        // so a restart inside the (up to 24 h + 12 h random) window resumes the
        // wait instead of handing the boss back immediately.
        if db_saved && let Some(pos) = corpse_pos {
            boss_respawn::persist_death_at(world, npc.npc_id, pos, i64::from(delay_secs) * 1000);
        }
    }
}

/// Remove an NPC from the world: despawn the entity, drop it from the region
/// index, broadcast `DeleteObject`, and clear it as a target for every player
/// still holding it (each gets its own `TargetUnselected` so the selection ring
/// clears — our client keeps a deleted target locked otherwise). Shared by
/// corpse decay and the admin `//delete` path.
pub(crate) fn despawn_npc(world: &mut World, npc_oid: i32, region: crate::world::Region) {
    // Read the instance before despawn drops the `InstanceId` component, or the
    // DeleteObject would fall back to the overworld and never reach the
    // instanced players who can see the NPC (G27).
    let instance = instance_of(world, npc_oid);
    let npc_id = npc_id_of(world, npc_oid);
    crate::game_loop::servitor::on_summon_despawn(world, npc_oid);
    // `Npc.onDecay` → `OnNpcDespawn`, then `stopTimerHolders`.
    if let Some(npc_id) = npc_id {
        crate::game_loop::quests::dispatch::notify_npc_despawn(world, npc_oid, npc_id);
    }
    crate::game_loop::quests::timers::stop_timer_holders(world, npc_oid);
    // `Npc.onDecay` → `Spawn.decreaseCount`, on decay and `deleteMe` alike.
    spawn_table::decrease_count(world, npc_oid);
    world.objects.despawn(&npc_oid);
    if let Some(npc_id) = npc_id
        && let Some(ids) = world.npcs_by_id.get_mut(&npc_id)
    {
        ids.retain(|&id| id != npc_oid);
    }
    if let Some(ids) = world.npc_regions.get_mut(&region) {
        ids.retain(|&id| id != npc_oid);
    }
    target::release_target_holders(world, npc_oid);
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

/// `RespawnTaskManager` firing → `Spawn.respawnNpc`: re-run the spawn line
/// and introduce the fresh NPC to nearby players.
pub(crate) fn handle_npc_respawn(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
) {
    // A `dayTime`/`nightTime` mob killed near the end of its phase must not
    // climb back out during the other half of the day (Java's `despawnAll`
    // stops the spawn outright; here the scheduled task outlives the despawn).
    if !spawn_scripts::respawn_is_in_phase(world, spawn_idx, group_idx) {
        return;
    }
    // A group whose respawn was stopped after this one was scheduled.
    if world
        .spawn_respawn_overrides
        .get(&(spawn_idx, group_idx))
        .is_some_and(|&(secs, _)| secs == 0)
    {
        return;
    }
    let Some(object_id) = spawn_one(world, spawn_idx, group_idx, npc_idx) else {
        return;
    };
    introduce_npc(world, object_id);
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
    let new_region = region_of(x, y, z);
    // `decayMe()`: release every holder's selection, then un-spawn the NPC for
    // the players around its old position. NPCs hold no `TargetRef` here (an
    // NPC's "target" is its aggro list), so only players need the packet.
    target::release_target_holders(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        old_region,
        instance_of(world, npc_oid),
        &server_packets::delete_object(npc_oid),
    );
    set_position_heading(world, npc_oid, (x, y, z), heading);
    if old_region != new_region {
        if let Some(ids) = world.npc_regions.get_mut(&old_region) {
            ids.retain(|&id| id != npc_oid);
        }
        world
            .npc_regions
            .entry(new_region)
            .or_default()
            .push(npc_oid);
        if let Some(r) = world.objects.get_component_mut::<RegionCell>(&npc_oid) {
            r.0 = new_region;
        }
    }
    introduce_npc(world, npc_oid);
}

pub(crate) fn introduce_npc(world: &mut World, object_id: i32) {
    let Some(region) = region_cell_of(world, object_id) else {
        return;
    };
    let instance = instance_of(world, object_id);
    // Java builds an `NpcInfo` per player, so a localised npc is written in
    // each viewer's language.
    if npc_template(world, object_id).is_some_and(|t| world.localisations.has_npc_name(t.id)) {
        broadcast::for_each_near_region_in(world, region, instance, |cs| {
            let lang = cs.recipient().map(|r| r.lang.as_str());
            if let Some(pkt) = visibility::npc_info_bytes(world, object_id, lang) {
                cs.send(pkt);
            }
        });
        return;
    }
    let Some(pkt) = visibility::npc_info_bytes(world, object_id, None) else {
        return;
    };
    broadcast::broadcast_near_region_in(world, region, instance, &pkt);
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
/// Java `Attackable.getHateRatio`: the `SetHateGroup`, `SetHateOccupation`
/// and `SetHateRace` parameters raise the hate a matching player draws, each
/// by its `…Ratio` percent. Anyone but a player draws ×1.
///
/// `None` is Java's throw: `StatSet.getEnum`/`getInt` refuse a value that is
/// not an enum constant or a number, and every present key is read whoever
/// the attacker is. 23 templates carry such a value (`attacker_group`,
/// `race_dark_elf`, `elven_wizard`, …); the callers port what the exception
/// skips.
pub(crate) fn hate_ratio(world: &World, npc_oid: i32, attacker_oid: i32) -> Option<f64> {
    let Some(player) = world.objects.get_component::<Player>(&attacker_oid) else {
        return Some(1.0);
    };
    let Some(template) = npc_template(world, npc_oid) else {
        return Some(1.0);
    };
    let params = &template.ai_params;
    let int = |key: &str, default: i32| params.get(key).map_or(Some(default), |v| v.parse().ok());
    let mut ratio = 0;
    if let Some(group) = params.get("SetHateGroup") {
        if !world.data.categories.knows(group) {
            return None;
        }
        if world.data.categories.contains(group, player.class_id) {
            ratio += int("SetHateGroupRatio", 0)?;
        }
    }
    if player.class_id == int("SetHateOccupation", -1)? {
        ratio += int("SetHateOccupationRatio", 0)?;
    }
    let race = match params.get("SetHateRace") {
        Some(name) => Some(crate::enums::Race::from_name(name)?),
        None => None,
    };
    if race.is_some_and(|r| r.ordinal() == player.race) {
        ratio += int("SetHateRaceRatio", 0)?;
    }
    Some(1.0 + f64::from(ratio) / 100.0)
}

pub(crate) fn npc_template(world: &World, object_id: i32) -> Option<&NpcTemplate> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| n.template(world))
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

/// `npc.broadcastInfo()` — a fresh `NpcInfo` to everyone who sees it.
pub(crate) fn broadcast_npc_info(world: &World, npc_oid: i32) {
    // `isVisibleFor`: a hidden NPC is not re-described. GM observers, whom
    // Java would still refresh, wait for their next visibility exchange.
    if visibility::is_hidden(world, npc_oid) {
        return;
    }
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let instance = instance_of(world, npc_oid);
    // Java builds an `NpcInfo` per player, so a localised npc is written in
    // each viewer's language.
    if npc_template(world, npc_oid).is_some_and(|t| world.localisations.has_npc_name(t.id)) {
        broadcast::for_each_near_region_in(world, region, instance, |cs| {
            let lang = cs.recipient().map(|r| r.lang.as_str());
            if let Some(pkt) = visibility::npc_info_bytes(world, npc_oid, lang) {
                cs.send(pkt);
            }
        });
    } else if let Some(pkt) = visibility::npc_info_bytes(world, npc_oid, None) {
        broadcast::broadcast_near_region_in(world, region, instance, &pkt);
    } else {
        return;
    }
    // A fake player's store sign rides along.
    if let Some(sign) = fake_player::store_message_packet(world, npc_oid) {
        broadcast::broadcast_near_region_in(world, region, instance, &sign);
    }
}

/// Java `Npc.updateAbnormalVisualEffects`: to everyone who sees it, a fake
/// player's `FakePlayerInfo` (with its store sign), else an
/// `NpcInfoAbnormalVisualEffect`.
///
/// Java sends a `ServerObjectInfo` instead when `getRunSpeed() == 0`, which
/// never holds: `SpeedFinalizer` floors every NPC speed at 1. An NPC has no
/// transformation here, so the display id is Java's 0 for that case.
pub(crate) fn update_abnormal_visual_effects(world: &World, npc_oid: i32) {
    if fake_player::is_fake_player(world, npc_oid) {
        broadcast_npc_info(world, npc_oid);
        return;
    }
    if visibility::is_hidden(world, npc_oid) {
        return;
    }
    let Some(npc) = world.objects.get_component::<Npc>(&npc_oid) else {
        return;
    };
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // `GeneralConfig.BLUE/RED_TEAM_ABNORMAL_EFFECT != null ? getTeam() : NONE`.
    let team_aves = world.cfg.general.team_abnormal_effects();
    let team = server_packets::team_of(npc, &world.cfg.champion);
    let pkt = server_packets::npc_info_abnormal_visual_effect(
        npc_oid,
        0,
        &crate::game_loop::abnormal::visual_effects(world, npc_oid),
        server_packets::team_ave(team, team_aves),
    );
    broadcast::broadcast_near_region_in(world, region, instance_of(world, npc_oid), &pkt);
}

/// The NPC half of `EffectList.updateEffectList(true)`'s visual sends, after
/// a buff landed or left: one `updateAbnormalVisualEffects` per remaining
/// buff that carries visual effects, and one more when the set moved from
/// `before`. Java's quirk of re-sending per buff is kept. A summon is left
/// out: its full info packet already goes out on every buff change.
pub(crate) fn on_effect_list_update(world: &World, npc_oid: i32, before: &[i16]) {
    if world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&npc_oid)
    {
        return;
    }
    let per_buff = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&npc_oid)
        .map_or(0, |b| {
            b.0.iter()
                .filter(|b| b.displayed && !b.abnormal_visuals.is_empty())
                .count()
        });
    let mut after = crate::game_loop::abnormal::visual_effects(world, npc_oid);
    let mut before = before.to_vec();
    after.sort_unstable();
    before.sort_unstable();
    for _ in 0..per_buff + usize::from(after != before) {
        update_abnormal_visual_effects(world, npc_oid);
    }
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
