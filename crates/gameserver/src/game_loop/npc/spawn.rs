//! Spawning NPCs: the spawn table, champion rolls, building the NPC entity,
//! territory points and the boss spawn announcements.

use super::{RANDOM_HEADING_BOUND, minions, npc_template, spawn_scripts, walkers};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::quests;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::RegionCell;
use data::model::components::stats::Vitals;
use data::model::npc::{AggroList, Npc, NpcAi};
use data::model::region::region_of;
use data::npc_data::NpcTemplate;
use data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory};
use network::server_packets;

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
pub(super) fn spawn_line_npc(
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
    let npc_id = (world.script_hooks.who_spawns)(world, group.name.as_deref(), npc_id);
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

/// [`spawn_npc_at`] for each `(npc_id, (x, y, z), heading)`: the object ids of
/// those that came.
pub(crate) fn spawn_npcs_at(world: &mut World, spots: &[(i32, (i32, i32, i32), i32)]) -> Vec<i32> {
    let mut spawned = Vec::with_capacity(spots.len());
    for &(npc_id, (x, y, z), heading) in spots {
        spawned.extend(spawn_npc_at(world, npc_id, x, y, z, heading));
    }
    spawned
}

/// [`spawn_npc_at`], then shown to the players around.
pub(crate) fn spawn_and_show(
    world: &mut World,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) -> Option<i32> {
    let oid = spawn_npc_at(world, npc_id, x, y, z, heading)?;
    crate::game_loop::npc::introduce_npc(world, oid);
    Some(oid)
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
    cfg: &data::config::ChampionConfig,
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
            .any(|zn| zn.kind == data::zone_data::ZoneKind::Water)
    {
        let geo_z = world.geo.get_height(x, y, z);
        if (geo_z - z).abs() < 300 {
            z = geo_z;
        }
    }
    // `npc.spawnMe(newlocx, newlocy, newlocz)`: a point past a map edge is
    // pulled back inside, after the geodata snap.
    let (x, y) = data::model::region::pull_inside_world(x, y);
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
            data::model::components::summons::SummonerRef(summoner),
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
    let (combat, mut speeds, max_hp, max_mana) = data::model::npc_stats::npc_finalized_stats(
        &world.data,
        t,
        &data::model::components::skills::Buffs::default(),
        data::model::npc_stats::NpcStatMods::of(&world.cfg, champion, t.is_raid()),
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
        is_defender: data::model::npc::is_defender_type(&t.type_name),
        // `hasRandomAnimation()` is false for a chest, a siege guard, a
        // fortress commander and the fortress logistics officer.
        random_animation: t.random_animation && !data::model::npc::never_animates(&t.type_name),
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
            data::model::components::space::Position { x, y, z, heading },
            RegionCell(region),
            Vitals {
                // Java fills them from the whole `getMaxHp()`: a fraction above it
                // would read as "over the maximum" and drop out of `NpcInfo`.
                max_hp: max_hp.to_i32(),
                cur_hp: max_hp.trunc(),
                max_mp: max_mana.to_i32(),
                cur_mp: max_mana.trunc(),
                dead: false,
            },
            // Speeds finalized off the template (NPCs spawn walking; AI flips
            // `running` on aggro).
            speeds,
            data::model::components::space::Collision {
                radius: t.collision_radius,
                height: t.collision_height,
            },
            combat,
            data::model::components::combat::AttackState::default(),
            NpcAi::default(),
            AggroList::default(),
            // NPCs can now carry buffs (e.g. a player casting Might on a mob);
            // their stats recompute from template + these via
            // `recompute_npc_stats_from_buffs`.
            data::model::components::skills::Buffs::default(),
        ),
    );
    if chest {
        world
            .objects
            .add_components(&object_id, data::model::components::combat::Immobilized);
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
    geo: &geo::GeoEngine,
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
    geo: &geo::GeoEngine,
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
/// into the shape (Java caps the `NPoly` retry at 1000 and returns the last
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
/// monster original position if `ENABLE_RANDOM_MONSTER_SPAWNS` is enabled"),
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
        .any(|zn| zn.kind == data::zone_data::ZoneKind::Water)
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
pub(super) fn announce_boss(world: &World, object_id: i32, defeat: bool) {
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
        .get_component::<data::model::components::space::InstanceId>(&object_id)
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
    let say = server_packets::creature_say(0, data::enums::ChatType::Announcement, "", &text, None);
    let screen = server_packets::ex_show_screen_message(&text, 2, 10000);
    world.broadcast_to_all_online(&say);
    crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &say);
    world.broadcast_to_all_online(&screen);
}
