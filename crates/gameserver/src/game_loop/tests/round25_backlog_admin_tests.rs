//! Round 25 backlog: the admin slice
//! (`docs/salvation/parity-audit-2026-12-24-round25-backlog-admin.md`).

use super::*;

use crate::model::components::combat::{Casting, TargetRef};
use crate::model::components::player::{AdminFlags, AdminVisuals};
use crate::model::components::space::HiddenNpc;
use crate::model::components::stats::Vitals;
use crate::model::components::summons::ServitorStat;

const GM: i32 = 8801;
const PL: i32 = 8802;
const MOB_ID: i32 = 90_701;
const BOSS_ID: i32 = 90_702;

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

/// A spawn template of one `<npc>` line, with or without territories.
fn template(
    file: &str,
    name: &str,
    npc_id: i32,
    db_save: bool,
    territories: Vec<crate::data::spawn_data::Territory>,
) -> crate::data::spawn_data::SpawnTemplate {
    use crate::data::spawn_data::{FixedLoc, NpcSpawnDef, SpawnGroup, SpawnTemplate};
    SpawnTemplate {
        name: Some(name.to_string()),
        file: file.to_string(),
        ai: None,
        parameters: Default::default(),
        territories: territories.clone(),
        banned_territories: Vec::new(),
        groups: vec![SpawnGroup {
            name: None,
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![NpcSpawnDef {
                npc_id,
                count: 1,
                loc: territories.is_empty().then_some(FixedLoc {
                    x: 1200,
                    y: 1000,
                    z: 0,
                    heading: 0,
                }),
                respawn_secs: 60,
                respawn_random_secs: 0,
                chase_range: 0,
                db_save,
                locations: Vec::new(),
                minions: Vec::new(),
                parameters: Default::default(),
            }],
        }],
    }
}

/// `//delete` of a boss `DatabaseSpawnManager` holds: its record goes
/// (`deleteSpawn(spawn, true)`) — the row deleted, nothing left to save or
/// respawn.
#[test]
fn delete_of_a_db_boss_drops_its_record() {
    let (mut world, mut db, _gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, BOSS_ID, "RaidBoss", 60, 1000.0, 100.0);
    world
        .data
        .spawn_data
        .spawns
        .push(template("test/boss.xml", "boss", BOSS_ID, true, Vec::new()));
    crate::game_loop::npc::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let boss = world.npcs_with_id(BOSS_ID)[0];
    assert!(world.boss_spawn_refs.contains_key(&BOSS_ID));
    drain_db(&mut db);
    aim(&mut world, boss);
    gm_cmd(&mut world, "delete");
    assert!(world.npcs_with_id(BOSS_ID).is_empty());
    assert!(!world.boss_spawn_refs.contains_key(&BOSS_ID), "forgotten");
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteNpcRespawn { npc_id: BOSS_ID })),
        "the row is deleted"
    );
}

/// `//delete` of a template-territory NPC takes its whole `<spawn>` out of
/// the file (J, fixed: Java's line skip leaves broken XML), and the other
/// spawns stay.
#[test]
fn delete_of_a_territory_npc_takes_its_spawn_out_of_the_file() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let root = std::env::temp_dir().join(format!("l2r_r25_territory_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data/spawns")).unwrap();
    world.spawn_xml_root = Some(format!("{}/", root.display()));
    let file = root.join("data/spawns/t.xml");
    let spawn = |name: &str| {
        format!(
            "\t<spawn name=\"{name}\">\n\t\t<territories>\n\t\t\t<territory name=\"{name}_t\" minZ=\"-100\" maxZ=\"100\">\n\
             \t\t\t\t<node x=\"-500\" y=\"-500\" />\n\t\t\t\t<node x=\"500\" y=\"500\" />\n\t\t\t</territory>\n\
             \t\t</territories>\n\t\t<npc id=\"{MOB_ID}\" count=\"1\" respawnTime=\"60sec\" />\n\t</spawn>\n"
        )
    };
    std::fs::write(
        &file,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<list>\n{}{}</list>\n",
            spawn("first"),
            spawn("second")
        ),
    )
    .unwrap();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    for name in ["first", "second"] {
        world.data.spawn_data.spawns.push(template(
            "t.xml",
            name,
            MOB_ID,
            false,
            vec![test_territory()],
        ));
    }
    let second = world.data.spawn_data.spawns.len() - 1;
    let npc = crate::game_loop::npc::spawn_one(&mut world, second, 0, 0).unwrap();
    aim(&mut world, npc);
    gm_cmd(&mut world, "delete");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(content.contains("<spawn name=\"first\">"), "{content}");
    assert!(!content.contains("second"), "{content}");
    assert_eq!(content.matches("</spawn>").count(), 1, "{content}");
    let _ = std::fs::remove_dir_all(&root);
}

/// `//add_level` on a servitor moves its `SummonStat`: the stat level, the
/// exp pulled into the new band, and HP/MP refilled.
#[test]
fn add_level_on_a_servitor_moves_its_stat() {
    use super::servitor_tests::{OWNER, PANTHER, servitor_world};
    let (mut world, _db, _l) = servitor_world();
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME).into();
    world.data.experience = crate::data::ExperienceData::load_from(crate::data::DIST_GAME).into();
    let _rx = ingame_caster(&mut world, 1, OWNER, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .access_level = 100;
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0)
            .unwrap();
    world
        .objects
        .add_components(&OWNER, TargetRef(Some(servitor)));
    let exp_for = |world: &World, l: i32| world.data.experience.exp_for_level(l);
    assert_eq!(
        crate::game_loop::servitor::servitor_exp(&world, servitor, 20),
        exp_for(&world, 20),
        "the summon effect's exp"
    );
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 1.0;
    gm_cmd(&mut world, "add_level 3");
    let stat = *world
        .objects
        .get_component::<ServitorStat>(&servitor)
        .unwrap();
    assert_eq!(stat.level, 4);
    assert_eq!(stat.exp, exp_for(&world, 4));
    let v = world.objects.get_component::<Vitals>(&servitor).unwrap();
    assert_eq!(v.cur_hp, f64::from(v.max_hp), "refilled");
}

/// `//quest_info` lists the script's live `startQuestTimer` timers.
#[test]
fn quest_info_lists_the_timers() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let quest = world
        .quests
        .clone()
        .by_name("Q00903_TheCallOfAntharas")
        .expect("the quest")
        .name();
    crate::game_loop::quests::timers::start_quest_timer(
        &mut world, quest, "CHECK", 60_000, 0, GM, false,
    );
    gm_cmd(&mut world, &format!("quest_info {quest}"));
    let page = drain(&mut gm)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the page");
    assert!(
        page.contains("Timers:</font> <font color=00FF00></font>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "CHECK:</font> <font color=00FF00>Active: true Repeatable: false Player: Player:P{GM}[{GM}] Npc: null"
        )),
        "{page}"
    );
}

/// `//setundying` and `//setinvis` take an NPC, and `//ave_abnormal`'s
/// radius form reaches NPCs.
#[test]
fn undying_invis_and_ave_reach_npcs() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    let npc = crate::game_loop::npc::spawn_npc_at(&mut world, MOB_ID, 1200, 1000, 0, 0).unwrap();
    aim(&mut world, npc);
    drain(&mut gm);

    gm_cmd(&mut world, "setundying");
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&npc)
            .unwrap()
            .undying
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.starts_with("You made ") && t.ends_with(" undying."))
    );

    gm_cmd(&mut world, "setinvis");
    assert!(world.objects.has_component::<HiddenNpc>(&npc));
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.ends_with(" invisible."))
    );
    gm_cmd(&mut world, "setinvis");
    assert!(!world.objects.has_component::<HiddenNpc>(&npc));

    world.objects.add_components(&GM, TargetRef(None));
    gm_cmd(&mut world, "ave_abnormal STEALTH 500");
    assert!(
        world
            .objects
            .get_component::<AdminVisuals>(&npc)
            .is_some_and(|v| !v.0.is_empty()),
        "the NPC in range takes the effect"
    );
}

/// A one-target Heal for the `//cast` tests, with a cast time.
fn heal_skill(world: &mut World) -> i32 {
    use crate::model::skill::target::TargetType;
    const HEAL: i32 = 90_771;
    world
        .data
        .skill_data
        .insert_for_test(crate::model::skill::Skill {
            id: HEAL,
            level: 1,
            name: "Test Heal".into(),
            target_type: TargetType::Target,
            hit_time: 2000,
            effects: vec![crate::model::skill::effects::SkillEffect::Heal { power: 100.0 }],
            ..Default::default()
        });
    HEAL
}

/// `//castnow` applies the skill to what its target type picks, at once;
/// `//cast` goes through `doCast`, a cast bar first.
#[test]
fn cast_goes_through_do_cast_and_castnow_lands_at_once() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let heal = heal_skill(&mut world);
    let hp = |world: &World| world.objects.get_component::<Vitals>(&PL).unwrap().cur_hp;
    {
        // The fixture's player has no HP pool; a heal is capped at max HP.
        let v = world.objects.get_component_mut::<Vitals>(&PL).unwrap();
        v.max_hp = 1000;
        v.cur_hp = 10.0;
    }
    // `checkUseConditions`: `getCurrentHp() <= hpConsume` refuses even a
    // skill that costs no HP, so the caster needs some.
    world
        .objects
        .get_component_mut::<Vitals>(&GM)
        .unwrap()
        .cur_hp = 100.0;
    aim(&mut world, PL);

    gm_cmd(&mut world, &format!("cast {heal} 1"));
    assert!(world.objects.has_component::<Casting>(&GM), "a cast bar");
    assert_eq!(hp(&world), 10.0, "nothing yet");
    crate::game_loop::skills::cast::stop_casting(&mut world, GM);

    gm_cmd(&mut world, &format!("castnow {heal} 1"));
    assert!(hp(&world) > 10.0, "healed at once");
    assert!(!world.objects.has_component::<Casting>(&GM));
}

/// `//zone_check`'s castle line is the GM's clan's castle residence point.
#[test]
fn zone_check_names_the_castle_point() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.cfg.character.random_respawn_in_town = false;
    world.data.residence_restart_points =
        crate::data::castle_zone_data::load_residence_restart_points(crate::data::DIST_GAME).into();
    let mut clan = test_clan(700, GM);
    clan.castle_id = 1;
    world.clans.insert(700, clan);
    world
        .objects
        .get_component_mut::<Player>(&GM)
        .unwrap()
        .clan_id = 700;
    drain(&mut gm);
    gm_cmd(&mut world, "zone_check");
    let (x, y, z) = world.data.residence_restart_points[&1]
        .pick(false, 0)
        .unwrap();
    assert!(
        texts(&drain(&mut gm)).contains(&format!("TeleToLocation (Castle): x:{x} y:{y} z:{z}")),
        "the castle's point"
    );
}

/// The end of a restart countdown asks for Java's restart status, 2; a
/// shutdown countdown and a signal leave 0.
#[test]
fn a_restart_countdown_exits_with_status_2() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let signal = crate::game_loop::Shutdown::new();
    world.shutdown_signal = Some(signal.clone());
    crate::game_loop::admin::begin_shutdown(&mut world, 1, true);
    advance_ticks(&mut world, 20);
    assert!(signal.is_requested());
    assert_eq!(signal.exit_code(), 2);

    let plain = crate::game_loop::Shutdown::new();
    plain.request();
    assert_eq!(plain.exit_code(), 0);
}
