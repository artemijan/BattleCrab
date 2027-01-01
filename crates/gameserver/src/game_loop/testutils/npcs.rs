use super::*;
use std::collections::HashMap;

pub(crate) fn insert_positions_for(world: &mut World, npc_id: i32) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Position)>(|(n, p)| {
            if n.npc_id == npc_id {
                out.push((p.x, p.y, p.z));
            }
        });
    out
}

pub(crate) fn npc_oids_where(
    world: &mut World,
    mut keep: impl FnMut(&model::npc::Npc) -> bool,
) -> Vec<i32> {
    let mut out = Vec::new();
    world.objects.for_each_mut::<&model::npc::Npc>(|n| {
        if keep(n) {
            out.push(n.object_id);
        }
    });
    out
}

pub(crate) fn npcs_of(world: &mut World, npc_id: i32) -> Vec<i32> {
    npc_oids_where(world, |n| n.npc_id == npc_id)
}

pub(crate) fn find_npc_object_id(world: &mut World, npc_id: i32) -> Option<i32> {
    npcs_of(world, npc_id).last().copied()
}

pub(crate) fn npc_count(world: &mut World, npc_id: i32) -> usize {
    npcs_of(world, npc_id).len()
}

pub(crate) fn test_territory() -> Territory {
    Territory {
        form: data::spawn_data::ZoneForm::Cuboid {
            x1: -500,
            x2: 500,
            y1: -500,
            y2: 500,
        },
        min_z: -1000,
        max_z: 1000,
    }
}

pub(crate) fn aggro_on(world: &World, npc: i32, target: i32) -> model::npc::AggroInfo {
    let list = world.comp_opt::<AggroList>(npc);
    list.and_then(|a| a.0.get(&target).copied())
        .unwrap_or_default()
}

pub(crate) fn hate_on(world: &World, npc: i32, target: i32) -> f64 {
    aggro_on(world, npc, target).hate
}

pub(crate) fn hate_entry(world: &World, npc: i32, target: i32) -> Option<f64> {
    let list = world.comp_opt::<AggroList>(npc)?;
    list.0.get(&target).map(|i| i.hate)
}

pub(crate) fn hate_count(world: &World, npc: i32) -> usize {
    world.comp_opt::<AggroList>(npc).map_or(0, |a| a.0.len())
}

pub(crate) fn add_hate(world: &mut World, npc: i32, attacker: i32, hate: f64, damage: f64) {
    world
        .comp_mut::<AggroList>(npc)
        .0
        .insert(attacker, model::npc::AggroInfo { hate, damage });
}

pub(crate) fn ai_intention_test(world: &mut World, oid: i32, intention: NpcIntention) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&oid) {
        ai.intention = intention;
        ai.global_aggro = 0;
        ai.attack_timeout_tick = u64::MAX;
    }
}

pub(crate) fn register_npc_kind(world: &mut World, npc_id: i32, type_name: &str) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    world.data.npc_data.insert_for_test(t);
}

pub(crate) fn register_npc(world: &mut World, npc_id: i32, type_name: &str, level: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    t.level = level;
    world.data.npc_data.insert_for_test(t);
}

/// [`register_npc`] with an HP pool: `default_template` leaves HP at 0.
pub(crate) fn register_npc_hp(
    world: &mut World,
    npc_id: i32,
    type_name: &str,
    level: i32,
    hp: f64,
) {
    register_npc(world, npc_id, type_name, level);
    edit_npc(world, npc_id, |t| t.base_hp_max = hp);
}

pub(crate) fn register_npc_vitals(
    world: &mut World,
    npc_id: i32,
    type_name: &str,
    level: i32,
    hp: f64,
    mp: f64,
) {
    register_npc_hp(world, npc_id, type_name, level, hp);
    edit_npc(world, npc_id, |t| t.base_mp_max = mp);
}

/// Arms `roll` as the next forced random, which the kill consumes. `mob_oid`
/// must be fresh: a corpse stays in the world, so a reused id would kill the
/// old one.
pub(crate) fn kill_mob_at(
    world: &mut World,
    mob_oid: i32,
    npc_id: i32,
    level: i32,
    x: i32,
    y: i32,
    roll: i32,
) {
    add_test_npc(world, mob_oid, npc_id, "Monster", level, x, y, 0);
    world.force_roll(roll);
    game_loop::npc::death::npc_do_die(world, mob_oid, 3001);
}

pub(crate) fn kill_mob(world: &mut World, mob_oid: i32, npc_id: i32, level: i32, roll: i32) {
    kill_mob_at(world, mob_oid, npc_id, level, 30, 0, roll);
}

/// Also makes the keeper the player's last folk NPC: warehouse packets refuse
/// anyone not at a keeper.
pub(crate) fn stand_at_warehouse_keeper(world: &mut World, player: i32, oid: i32) {
    let p = *world.position(player);
    add_test_npc(world, oid, 99_301, "Warehouse", 1, p.x + 30, p.y, p.z);
    world
        .objects
        .add_components(&player, model::components::player::LastFolkNpc(oid));
}

pub(crate) fn add_test_npc(
    world: &mut World,
    object_id: i32,
    npc_id: i32,
    type_name: &str,
    level: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    if world.data.npc_data.get(npc_id).is_none() {
        register_npc_vitals(world, npc_id, type_name, level, 100.0, 50.0);
    }
    let (npc, extra) = model::npc::Npc::for_test(object_id, npc_id, x, y, z, 100, 50);
    world.npc_regions.insert(extra.1.0, object_id);
    world.objects.spawn(object_id, (npc, extra));
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(npc_id).expect("registered above"),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&object_id, cs);
    // Reserve the id: fixture ids and runtime spawns start at the same number,
    // so a later spawn would silently replace this NPC.
    world.next_npc_object_id = world.next_npc_object_id.max(object_id + 1);
}

pub(crate) fn npc_near(world: &mut World, (x, y, z): (i32, i32, i32), npc_id: i32) -> i32 {
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + 50, y, z, 0).expect("spawned")
}

pub(crate) const NPC_OID: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID;

pub(crate) fn spawn_targeted_monster(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
    x: i32,
) {
    spawn_monster(world, npc_oid, x, 0, 5000);
    handle_action(world, 1, &action_body(npc_oid, 0));
    drain(a_rx);
}

pub(crate) fn day_night_test_template(day_npc: i32, night_npc: i32) -> SpawnTemplate {
    let line = |npc_id: i32| NpcSpawnDef {
        npc_id,
        count: 1,
        loc: Some(data::spawn_data::FixedLoc {
            x: 100,
            y: 100,
            z: 0,
            heading: 0,
        }),
        respawn_secs: 60,
        respawn_random_secs: 0,
        chase_range: 0,
        db_save: false,
        locations: Vec::new(),
        minions: Vec::new(),
        parameters: HashMap::default(),
    };
    SpawnTemplate {
        file: "test/day-night.xml".to_string(),
        name: Some("test-day-night".to_string()),
        ai: Some("DayNightSpawns".to_string()),
        parameters: HashMap::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: vec![
            SpawnGroup {
                name: Some("dayTime".to_string()),
                spawn_by_default: false,
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: vec![line(day_npc)],
            },
            SpawnGroup {
                name: Some("nightTime".to_string()),
                spawn_by_default: false,
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: vec![line(night_npc)],
            },
        ],
    }
}

pub(crate) fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !crate::game_loop::helpers::is_dead(world, o));
    all
}

pub(crate) fn mark_dead(world: &mut World, oid: i32) {
    world.vitals_mut(oid).dead = true;
}

pub(crate) fn alive(world: &World, id: i32, npc_id: i32) -> Vec<i32> {
    let mut npcs = in_world(world, id, npc_id);
    npcs.retain(|&oid| !game_loop::helpers::is_dead(world, oid));
    npcs
}

pub(crate) fn status(world: &World, id: i32) -> i32 {
    world.instances.status(id)
}

pub(crate) fn in_world(world: &World, id: i32, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(id)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|oid| game_loop::npc::npc_id_of(world, *oid) == Some(npc_id))
        .collect()
}

pub(crate) fn slay(world: &mut World, player: i32, npc: i32) {
    game_loop::npc::death::npc_do_die(world, npc, player);
}

pub(crate) fn slay_every(world: &mut World, player: i32, id: i32, npc_id: i32) {
    for npc in alive(world, id, npc_id) {
        slay(world, player, npc);
    }
}

pub(crate) fn hit(world: &mut World, player: i32, npc: i32) {
    combat::npc_receive_damage(world, npc, player, 1.0, combat::DamageHit::default());
}

pub(crate) fn spawn_line(npc_id: i32) -> data::spawn_data::NpcSpawnDef {
    data::spawn_data::NpcSpawnDef {
        npc_id,
        count: 1,
        loc: None,
        respawn_secs: 60,
        respawn_random_secs: 0,
        chase_range: 0,
        db_save: false,
        locations: Vec::new(),
        minions: Vec::new(),
        parameters: HashMap::default(),
    }
}

pub(crate) fn spawn_line_template(
    def: data::spawn_data::NpcSpawnDef,
) -> data::spawn_data::SpawnTemplate {
    data::spawn_data::SpawnTemplate {
        file: "test/lines.xml".to_string(),
        name: None,
        ai: None,
        parameters: HashMap::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: vec![data::spawn_data::SpawnGroup {
            name: None,
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![def],
        }],
    }
}

pub(crate) fn living_any(world: &World, ids: &[i32]) -> Vec<i32> {
    ids.iter().flat_map(|&id| living(world, id)).collect()
}

pub(crate) fn has_script_timer(world: &World, script: &str, event: &str, npc: i32) -> bool {
    world.script_timers.has_on_npc(script, event, npc)
}

#[track_caller]
pub(crate) fn script_value(world: &World, npc: i32) -> i32 {
    world.comp::<model::npc::Npc>(npc).script_value
}

#[track_caller]
pub(crate) fn npc_var(world: &World, npc: i32, name: &str) -> i32 {
    let vars = &world.comp::<model::npc::Npc>(npc).vars;
    vars.get(name).copied().unwrap_or(0)
}

pub(crate) fn summoned_npcs(world: &World, owner: i32) -> Vec<i32> {
    let summoned = world.comp_opt::<model::components::summons::SummonedNpcs>(owner);
    summoned.map_or(Vec::new(), |s| s.0.clone())
}

pub(crate) fn edit_npc(
    world: &mut World,
    npc_id: i32,
    change: impl FnOnce(&mut data::npc_data::NpcTemplate),
) {
    let mut t = world.data.npc_data.get(npc_id).unwrap().clone();
    change(&mut t);
    world.data.npc_data.insert_for_test(t);
}

pub(crate) fn spawn_monster(world: &mut World, oid: i32, x: i32, y: i32, hp: i32) {
    spawn_monster_at(world, oid, (x, y, 0), hp);
}

pub(crate) fn register_npc_with(
    world: &mut World,
    npc_id: i32,
    type_name: &str,
    level: i32,
    hp: f64,
    change: impl FnOnce(&mut data::npc_data::NpcTemplate),
) {
    register_npc_hp(world, npc_id, type_name, level, hp);
    edit_npc(world, npc_id, change);
}

pub(crate) fn spawn_monster_at(world: &mut World, oid: i32, (x, y, z): (i32, i32, i32), hp: i32) {
    add_test_npc(world, oid, 40001, "Monster", 5, x, y, z);
    let v = world.vitals_mut(oid);
    v.max_hp = hp;
    v.cur_hp = f64::from(hp);
}

pub(crate) fn set_npc_attacking(world: &mut World, npc: i32, target: i32, pawn_offset: i32) {
    let ai = world.comp_mut::<NpcAi>(npc);
    ai.intention = NpcIntention::Attack;
    ai.target = target;
    ai.pawn_offset = pawn_offset;
}

pub(crate) fn player_at_clicked_npc(
    world: &mut World,
    npc_id: i32,
    kind: &str,
    level: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    add_test_npc(world, NPC_OID, npc_id, kind, level, 100, 0, 0);
    let rx = ingame_player(world, 1, 3001, 0, 0, 0);
    handle_action(world, 1, &action_body(NPC_OID, 0));
    rx
}

pub(crate) fn add_spawn_point(
    world: &mut World,
    npc_id: i32,
    (x, y): (i32, i32),
    respawn_secs: i32,
) {
    let mut line = spawn_line(npc_id);
    line.loc = Some(data::spawn_data::FixedLoc {
        x,
        y,
        z: 0,
        heading: 0,
    });
    line.respawn_secs = respawn_secs;
    let spawns = &mut world.data.spawn_data.spawns;
    spawns.push(spawn_line_template(line));
}
