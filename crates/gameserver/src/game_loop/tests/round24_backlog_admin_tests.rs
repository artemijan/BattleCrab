//! Round 24 backlog: the admin slice
//! (`docs/salvation/parity-audit-2026-12-24-round24-backlog-admin.md`).

use super::*;

use crate::enums::ChatType;
use crate::game_loop::space::position;
use crate::model::components::combat::TargetRef;
use crate::model::components::skills::{AdminSessionSkills, SkillBook};
use crate::model::components::stats::{Speeds, Vitals};
use crate::model::components::summons::PetOf;
use crate::model::npc::RuntimeSpawn;

const GM: i32 = 8701;
const PL: i32 = 8702;
const NPC: i32 = 870_100;
const MOB_ID: i32 = 90_601;

/// A level-100 GM (client 1) at (1000, 1000, 0) and a plain player (client
/// 2) beside them, drained.
fn gm_and_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    set_position(&mut world, GM, (1000, 1000, 0));
    set_position(&mut world, PL, (1100, 1000, 0));
    drain(&mut gm);
    drain(&mut pl);
    (world, db_rx, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, &format!("admin_{line}"), false);
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

fn aim(world: &mut World, at: i32) {
    world.objects.add_components(&GM, TargetRef(Some(at)));
}

/// A fresh scratch datapack root with `data/spawns/` in it.
fn scratch_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("l2r_r24_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/spawns")).unwrap();
    dir
}

/// `ItemData.reload` leaves `EnchantItemOptionsData` alone: the tables
/// survive `//reload item`.
#[test]
fn reload_item_keeps_the_enchant_options() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    world.data = dist::game_data_owned();
    let (item_id, table) = world
        .data
        .item_data
        .all()
        .find(|t| !t.enchant_options.is_empty())
        .map(|t| (t.item_id, t.enchant_options.clone()))
        .expect("the dist has enchant options");
    gm_cmd(&mut world, "reload item");
    assert_eq!(
        world.data.item_data.get(item_id).unwrap().enchant_options,
        table
    );
}

/// `//setskill`'s grant is never stored, so a class switch drops it: the
/// outgoing book is put back and the session entry forgotten.
#[test]
fn a_class_switch_drops_the_setskill_grants() {
    use crate::game_loop::character::subclass::{add_subclass, set_active_class};
    let (mut world, _db, _l) = combat_test_world();
    let base = world.data.player_templates.get(0).unwrap().clone();
    let mut all = vec![base.clone()];
    let mut sub = base.clone();
    sub.class_id = 3;
    all.push(sub);
    world.data.player_templates = crate::data::PlayerTemplateData::from_vec(all).into();
    let _rx = ingame_caster(&mut world, 1, PL, 0, 0);
    add_subclass(&mut world, PL, 3).unwrap();
    // As `//setskill 7777 2` and `//setskill 7778 5` over a known level 1.
    let book = &mut world.objects.get_component_mut::<SkillBook>(&PL).unwrap().0;
    book.insert(7777, 2);
    book.insert(7778, 5);
    let mut session = AdminSessionSkills::default();
    session.0.insert(7777, (2, None));
    session.0.insert(7778, (5, Some(1)));
    world.objects.add_components(&PL, session);

    assert!(set_active_class(&mut world, PL, 1));
    assert!(!world.objects.has_component::<AdminSessionSkills>(&PL));
    set_active_class(&mut world, PL, 0);
    let book = &world.objects.get_component::<SkillBook>(&PL).unwrap().0;
    assert_eq!(book.get(&7777), None, "a skill the GM added is gone");
    assert_eq!(
        book.get(&7778),
        Some(&1),
        "a raised one is back to its level"
    );
}

/// J, fixed: an offline name says so, not the NPE's message.
#[test]
fn instancezone_clear_names_an_offline_player() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "instancezone_clear Nobody 1");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Failed clearing instance time: The player Nobody is not online".to_string(),
            "Usage: //instancezone_clear <playername> [instanceId]".to_string(),
        ]
    );
}

/// An NPC's `CreatureSay` line (Kratei's Cube, PolymorphingOnAttack, …) is
/// a `SAY2` with the NPC's name, the NpcString and its parameters, and a
/// snooped receiver mirrors it.
#[test]
fn an_npc_creature_say_reaches_the_snooper() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    add_test_npc(&mut world, NPC, MOB_ID, "Folk", 1, 1200, 1000, 0);
    world
        .objects
        .get_component_mut::<Player>(&PL)
        .unwrap()
        .snoop_listeners = vec![GM];
    world
        .objects
        .get_component_mut::<Player>(&GM)
        .unwrap()
        .snooped = vec![PL];
    crate::game_loop::npc::say::npc_creature_say(
        &world,
        NPC,
        ChatType::NpcShout,
        1_800_208,
        &["57"],
    );
    let said: Vec<Vec<u8>> = drain(&mut pl)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .collect();
    assert_eq!(said.len(), 1);
    let mut r = commons::network::PacketReader::new(&said[0][1..]);
    assert_eq!(r.read_i32(), Some(NPC));
    assert_eq!(r.read_i32(), Some(23), "NPC_SHOUT");
    let name = crate::game_loop::npc::npc_name_or_empty(&world, NPC);
    assert_eq!(r.read_string().as_deref(), Some(name.as_str()));
    assert_eq!(r.read_i32(), Some(1_800_208));
    assert_eq!(r.read_string().as_deref(), Some("57"));

    let out = drain(&mut gm);
    let snoops = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SNOOP)
        .count();
    assert_eq!(snoops, 1, "mirrored for the snooped player");
}

/// `//gmspeed` on an NPC fixes its speeds at the template base × N, and a
/// later recompute (a buff landing) keeps them; 0 lifts it.
#[test]
fn gmspeed_on_an_npc_survives_a_recompute() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    let npc = crate::game_loop::npc::spawn_npc_at(&mut world, MOB_ID, 1200, 1000, 0, 0).unwrap();
    let base = world.data.npc_data.get(MOB_ID).unwrap().base_run_spd;
    let run = |world: &World| world.objects.get_component::<Speeds>(&npc).unwrap().run_spd;
    aim(&mut world, npc);
    gm_cmd(&mut world, "gmspeed 3");
    assert_eq!(run(&world), base * 3.0);
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(&mut world, npc);
    assert_eq!(run(&world), base * 3.0, "the recompute keeps it");
    gm_cmd(&mut world, "gmspeed 0");
    assert_eq!(run(&world), base);
}

/// `//spawn <id> 1 <delay>` comes back `delay` seconds after its corpse
/// decays; `//spawn_once` does not.
#[test]
fn a_permanent_admin_spawn_respawns() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    gm_cmd(&mut world, &format!("spawn {MOB_ID} 1 5"));
    let first = world.npcs_with_id(MOB_ID).to_vec();
    assert_eq!(first.len(), 1);
    assert_eq!(
        world
            .objects
            .get_component::<RuntimeSpawn>(&first[0])
            .unwrap()
            .respawn_secs,
        5
    );
    crate::game_loop::npc::on_decay(&mut world, first[0]);
    assert!(world.npcs_with_id(MOB_ID).is_empty());
    advance_ticks(&mut world, 49);
    assert!(world.npcs_with_id(MOB_ID).is_empty(), "not before 5 s");
    advance_ticks(&mut world, 1);
    let again = world.npcs_with_id(MOB_ID).to_vec();
    assert_eq!(again.len(), 1, "back after 5 s");
    let pos = position::pos_of(&world, again[0]).unwrap();
    assert_eq!((pos.0, pos.1), (1000, 1000), "on the spawn's point");

    crate::game_loop::npc::on_decay(&mut world, again[0]);
    gm_cmd(&mut world, &format!("spawn_once {MOB_ID}"));
    let once = world.npcs_with_id(MOB_ID).to_vec();
    // The first spawn's next respawn is still pending; take the one-off.
    let once = *once.iter().find(|o| !again.contains(o)).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<RuntimeSpawn>(&once)
            .unwrap()
            .respawn_secs,
        0
    );
}

/// `SpawnData.addNewSpawn` writes the `Others` tile file; `//delete` takes
/// the line out again and drops the emptied file.
#[test]
fn a_permanent_admin_spawn_is_written_and_deleted() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let root = scratch_root("spawn_file");
    world.spawn_xml_root = Some(format!("{}/", root.display()));
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    gm_cmd(&mut world, &format!("spawn {MOB_ID} 2 30"));
    let file = root.join("data/spawns/Others/20_18.xml");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains(&format!(
            "\t\t\t<npc id=\"{MOB_ID}\" count=\"2\" x=\"1000\" y=\"1000\" z=\"0\" respawnTime=\"30sec\" />"
        )),
        "{content}"
    );
    assert!(content.contains("<spawn name=\"20_18\">"));

    let npc = world.npcs_with_id(MOB_ID)[0];
    aim(&mut world, npc);
    drain(&mut gm);
    gm_cmd(&mut world, "delete");
    assert!(!file.exists(), "the emptied file is gone");
    let _ = std::fs::remove_dir_all(&root);
}

/// `//spawn_misc`: each template in a 200-unit grid of the misc room, rooted
/// and without its core AI; the GM goes to the next cell.
#[test]
fn spawn_misc_fills_the_misc_room() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    world.data.npc_data = crate::data::NpcData::empty().into();
    register_npc_vitals(&mut world, 3, "Folk", 1, 100.0, 50.0);
    register_npc_vitals(&mut world, 5, "Monster", 1, 100.0, 50.0);
    register_npc_vitals(&mut world, 7, "GrandBoss", 1, 100.0, 50.0);
    gm_cmd(&mut world, "spawn_misc");
    let a = world.npcs_with_id(3)[0];
    let b = world.npcs_with_id(5)[0];
    assert!(world.npcs_with_id(7).is_empty(), "no grand boss");
    assert_eq!(
        position::pos_of(&world, a),
        Some((-128_670, -230_115, -15_536))
    );
    assert_eq!(
        position::pos_of(&world, b),
        Some((-128_470, -230_115, -15_536))
    );
    assert!(
        world
            .objects
            .has_component::<crate::model::components::combat::Immobilized>(&a)
    );
    assert!(
        world
            .objects
            .has_component::<crate::model::components::combat::CoreAiDisabled>(&a)
    );
    let (x, y, _) = position::pos_of(&world, GM).unwrap();
    assert_eq!((x, y), (-128_270, -230_115));
}

/// A pet's owner, made a GM, with the pet targeted.
fn gm_with_pet() -> (World, i32, UnboundedReceiver<bytes::Bytes>) {
    use super::servitor_tests::{OWNER, servitor_world, summoned_pet};
    let (mut world, _db, _l) = servitor_world();
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME).into();
    let rx = ingame_caster(&mut world, 1, OWNER, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .access_level = 100;
    let pet = summoned_pet(&mut world);
    world.objects.add_components(&OWNER, TargetRef(Some(pet)));
    (world, pet, rx)
}

/// `//res` on a dead pet: `Pet.doRevive()`.
#[test]
fn res_revives_a_dead_pet() {
    let (mut world, pet, _rx) = gm_with_pet();
    crate::game_loop::npc::npc_do_die(&mut world, pet, super::servitor_tests::OWNER);
    assert!(world.objects.get_component::<Vitals>(&pet).unwrap().dead);
    gm_cmd(&mut world, "res");
    let v = world.objects.get_component::<Vitals>(&pet).unwrap();
    assert!(!v.dead, "up again");
    assert!(v.cur_hp > 0.0);
}

/// `//add_level` on a pet: `PetStat.addLevel`.
#[test]
fn add_level_raises_a_pet() {
    let (mut world, pet, _rx) = gm_with_pet();
    let level = |world: &World| world.objects.get_component::<PetOf>(&pet).unwrap().level;
    assert_eq!(level(&world), 1);
    gm_cmd(&mut world, "add_level 1");
    assert_eq!(level(&world), 2);
    gm_cmd(&mut world, "add_level 5");
    assert_eq!(level(&world), 2, "past the pet cap: refused");
}
