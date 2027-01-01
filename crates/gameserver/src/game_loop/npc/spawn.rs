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

pub fn spawn_all(world: &mut World) -> usize {
    // `no_spawns` also skips the DB bosses, since this pass is what collects
    // them.
    if world.cfg.general.no_spawns {
        tracing::info!("SpawnData: NoSpawns is set — no NPCs spawned.");
        return 0;
    }
    let mut placed = 0usize;
    let mut skipped = 0usize;
    for spawn_idx in 0..world.data.spawn_data.spawns.len() {
        for group_idx in 0..world.data.spawn_data.spawns[spawn_idx].groups.len() {
            // A group not spawned by default waits for the script that owns it
            // (e.g. day/night halves).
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
                // `dbSave` spawns are settled by `boss_respawn::resolve_boot`
                // once their rows arrive.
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
    let escorts = std::mem::take(&mut world.minions_placed);
    let placed = placed + escorts;
    tracing::info!(
        "SpawnData: spawned {placed} NPCs ({escorts} minions, {skipped} spawn lines skipped)."
    );
    placed
}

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

pub(crate) fn spawn_one(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
) -> Option<i32> {
    spawn_line_npc(world, (spawn_idx, group_idx, npc_idx), None)
}

/// With `reuse` the NPC comes back under its own object id, and a non-raid
/// leader's surviving escort rejoins it.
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
    // The escort is hooked here, not in `spawn_npc_entity`, so a minion that
    // declares minions cannot recurse.
    spawn_scripts::apply_spawn_ai(world, oid, spawn_idx);
    walkers::on_npc_spawn(world, oid, npc_id);
    if reuse == Some(oid) {
        minions::readopt_escort(world, oid);
    }
    minions::spawn_minions(world, oid);
    minions::attach_spawn_line_minions(world, oid, spawn_idx, group_idx, npc_idx);
    on_spawn_announce(world, oid);
    Some(oid)
}

pub(crate) fn random_spawn_offset(world: &World) -> (i32, i32) {
    let axis = || {
        let offset = world.roll(51) + 50;
        if world.roll(2) == 0 { -offset } else { offset }
    };
    let dx = axis();
    let dy = axis();
    (dx, dy)
}

/// The sentinel `spawn_ref` is never read because `respawn_secs == 0`.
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

pub(crate) fn spawn_npcs_at(world: &mut World, spots: &[(i32, (i32, i32, i32), i32)]) -> Vec<i32> {
    let mut spawned = Vec::with_capacity(spots.len());
    for &(npc_id, (x, y, z), heading) in spots {
        spawned.extend(spawn_npc_at(world, npc_id, x, y, z, heading));
    }
    spawned
}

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

/// The summoner is set before the spawn scripts run, which read it.
pub(crate) fn spawn_summoned_npc_at(
    world: &mut World,
    npc_id: i32,
    loc: (i32, i32, i32),
    heading: i32,
    summoner: i32,
) -> Option<i32> {
    place_npc_at(world, npc_id, loc, heading, Some(summoner), None)
}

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

/// Used for instance spawns and minions: `MinionOf` and the instance can only
/// be attached after the entity exists, so announcing inside the spawn would be
/// too early.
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

/// Raid minions are not excluded here; the caller undoes their roll. Draws past
/// the forced-roll queue so combat tests are not shifted.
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
    world.draw(100) < cfg.frequency
}

/// Does not broadcast `NpcInfo`; the caller introduces the NPC.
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
    // Snaps a monster to the geodata unless it is over 300 away (broken geodata
    // or an intended overhang), not for fliers or water.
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
    let (x, y) = data::model::region::pull_inside_world(x, y);
    let heading = if heading < 0 {
        world.draw(RANDOM_HEADING_BOUND)
    } else {
        heading
    };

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
    quests::notify_spawn(world, object_id, npc_id);
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    Some(object_id)
}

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

/// `reuse` is taken only when no entity holds that id; the caller registers the
/// NPC.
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
    let (combat, mut speeds, max_hp, max_mana) = data::model::npc_stats::npc_finalized_stats(
        &world.data,
        t,
        &data::model::components::skills::Buffs::default(),
        data::model::npc_stats::NpcStatMods::of(&world.cfg, champion, t.is_raid()),
    );
    if t.fake_player.is_some() && t.is_attackable_class() {
        speeds.running = true;
    }

    let crest_clan_id = world
        .data
        .zone_data
        .zone_at(data::zone_data::ZoneKind::Tax, x, y, z)
        .and_then(|zn| {
            let castle = world.castle(zn.castle_id)?;
            if !(world.cfg.npc.show_crest_without_quest || castle.show_npc_crest) {
                return None;
            }
            world
                .clans
                .iter()
                .find(|(_, c)| c.castle_id == zn.castle_id)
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
        random_animation: t.random_animation && !data::model::npc::never_animates(&t.type_name),
        attackable: t.attackable,
        soulshot_amount: t.soul_shot,
        spiritshot_amount: t.spirit_shot,
        transform_id: 0,
        transform_display_id: 0,
        transform_flying: false,
    };
    let object_id = npc.object_id;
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
                // Filled from the whole max HP, or a fraction above it reads as
                // over the maximum and drops out of `NpcInfo`.
                max_hp: max_hp.to_i32(),
                cur_hp: max_hp.trunc(),
                max_mp: max_mana.to_i32(),
                cur_mp: max_mana.trunc(),
                dead: false,
            },
            speeds,
            data::model::components::space::Collision {
                radius: t.collision_radius,
                height: t.collision_height,
            },
            combat,
            data::model::components::combat::AttackState::default(),
            NpcAi::default(),
            AggroList::default(),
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

/// `heading == -1` means randomize.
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

/// `None` when all 100 attempts miss.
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

fn polygon_territory_contains(xs: &[i32], ys: &[i32], x: i32, y: i32) -> bool {
    let n = xs.len().min(ys.len());
    let mut crossings = 0;
    for i in 0..n {
        let j = if i > 0 { i - 1 } else { n - 1 };
        let (p1x, p1y, p2x, p2y) = (xs[j], ys[j], xs[i], ys[i]);
        let dy1 = f64::from(p1y - y);
        let dy2 = f64::from(p2y - y);
        // The sign of 0 must be 0 here, while `f64::signum` gives 1.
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

/// Datapack spawns only: a script or admin spawn means its exact spot. The new
/// point must be walkable and visible from the old one.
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
    if world.geo.can_move_to_target(x, y, z, rx, ry, z)
        && world.geo.can_see_target(x, y, z, rx, ry, z)
    {
        (rx, ry)
    } else {
        (x, y)
    }
}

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

/// The name comes from `NpcData`, not the instance title, so champion prefixes
/// never leak into the line.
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
    let in_instance = world
        .objects
        .get_component::<data::model::components::space::InstanceId>(&object_id)
        .is_some_and(|i| i.0 != 0);
    if in_instance && !in_instance_ok {
        return;
    }
    // At spawn the minion tag is not attached yet, but minions spawn without
    // announcing.
    if world.objects.has_component::<minions::MinionOf>(&object_id) {
        return;
    }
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
