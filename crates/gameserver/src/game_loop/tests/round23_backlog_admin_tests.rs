//! Round 23 backlog: the admin slice.

use super::round18_admin_characters_tests::gm_cmd_confirmed;
use super::*;

use crate::game_loop::npc::bosses::antharas;
use data::model::components::combat::TargetRef;
use data::model::components::skills::SkillBook;
use data::model::components::stats::{Speeds, StatModifiers};
use data::model::stats::Stat;

const GM: i32 = 8601;
const PL: i32 = 8602;

/// A level-100 GM (client 1) and a plain player (client 2), drained.
fn gm_and_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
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

/// `World.MAX_CONNECTED_COUNT` is a sampled peak, not the current count.
#[test]
fn online_reports_the_sampled_peak() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    crate::game_loop::admin::gm_util::sample_max_connected(&mut world);
    assert_eq!(world.max_connected, 2);
    world.max_connected = 7;
    crate::game_loop::admin::gm_util::sample_max_connected(&mut world);
    assert_eq!(
        world.max_connected, 7,
        "a lower count never lowers the peak"
    );
    gm_cmd(&mut world, "online");
    let out = texts(&drain(&mut gm));
    assert!(out.iter().any(|t| t == "Max connected: 7"), "{out:?}");
}

/// `//setskill` is `addSkill(skill)` without a store: the save writes no row
/// for a new skill, and the earlier level for a raised one.
#[test]
fn setskill_is_session_only() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    stub_skill(&mut world, 90_001, 1);
    stub_skill(&mut world, 90_002, 3);
    world
        .objects
        .get_component_mut::<SkillBook>(&GM)
        .unwrap()
        .0
        .insert(90_002, 1);
    gm_cmd(&mut world, "setskill 90001 1");
    gm_cmd(&mut world, "setskill 90002 3");
    let book = &world.objects.get_component::<SkillBook>(&GM).unwrap().0;
    assert_eq!(book.get(&90_001), Some(&1));
    assert_eq!(book.get(&90_002), Some(&3));
    let saved = crate::game_loop::net::build_save_data(&world, GM)
        .unwrap()
        .skills;
    assert!(!saved.iter().any(|&(id, ..)| id == 90_001), "no row");
    assert!(
        saved.iter().any(|&(id, lvl, _)| id == 90_002 && lvl == 1),
        "the stored level stays: {saved:?}"
    );
}

/// A fixed value skips the finalizer's `validateValue`: a player's run speed
/// fixed above `MaxRunSpeed` stays there.
#[test]
fn a_fixed_speed_is_not_clamped() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let cap = world.cfg.character.max_run_speed;
    aim(&mut world, PL);
    gm_cmd(&mut world, &format!("setparam runSpd {}", cap + 200.0));
    assert_eq!(
        world.objects.get_component::<Speeds>(&PL).unwrap().run_spd,
        cap + 200.0
    );
}

/// `//gmspeed N` fixes every speed stat at the template base × N.
#[test]
fn gmspeed_fixes_the_template_speed() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    let base = world
        .objects
        .get_component::<Speeds>(&PL)
        .unwrap()
        .base_walk_spd;
    gm_cmd(&mut world, "gmspeed 2");
    let mods = world.objects.get_component::<StatModifiers>(&PL).unwrap();
    assert_eq!(mods.fixed.get(&Stat::WalkSpeed), Some(&(base * 2.0)));
    assert_eq!(
        world.objects.get_component::<Speeds>(&PL).unwrap().walk_spd,
        base * 2.0
    );
    gm_cmd(&mut world, "gmspeed 0");
    assert!(
        world
            .objects
            .get_component::<StatModifiers>(&PL)
            .unwrap()
            .fixed
            .is_empty()
    );
}

/// An id `World.findObject` cannot find is Java's NPE, nothing said. J,
/// fixed: it is answered as an ownerless item.
#[test]
fn delete_item_of_an_unknown_id_has_no_owner() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "delete_item 987654");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Item doesn't have owner.".to_string()]
    );
}

/// `CreatureSay.runImpl` mirrors an announcement to whoever snoops a
/// receiver.
#[test]
fn an_announcement_reaches_the_snooper() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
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
    gm_cmd(&mut world, "announce hello");
    let out = drain(&mut gm);
    let snoops: Vec<&Vec<u8>> = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SNOOP)
        .collect();
    assert_eq!(snoops.len(), 1, "one Snoop, for the snooped player");
    let mut r = commons::network::PacketReader::new(&snoops[0][1..]);
    assert_eq!(r.read_i32(), Some(PL));
    let says = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .count();
    assert_eq!(says, 2, "the GM's own line and the mirrored copy");
}

/// `PunishmentTask.startPunishment`: an already expired task is neither
/// stored nor kept.
#[test]
fn an_expired_punishment_is_not_started() {
    use data::model::punishment::{PunishmentAffect, PunishmentType};
    let (mut world, mut db_rx, _gm, _pl) = gm_and_player();
    drain_rx(&mut db_rx);
    let past = commons::util::now_millis() - 60_000;
    crate::game_loop::moderation::punishment::start_punishment(
        &mut world,
        PL.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        past,
        "r".into(),
        "gm".into(),
    );
    assert!(!world.punishments.has_punishment(
        &PL.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan
    ));
    assert!(
        !drain_rx(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StorePunishment { .. }))
    );
}

/// `submitPetition` makes no pending test: a second forced petition opens.
#[test]
fn force_peti_twice_files_two_petitions() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    gm_cmd(&mut world, "force_peti one");
    gm_cmd(&mut world, "force_peti two");
    let mine = world
        .petitions
        .pending
        .values()
        .filter(|p| p.petitioner == PL)
        .count();
    assert_eq!(mine, 2);
}

/// A gameserver host may not be banned by IP.
#[test]
fn punishment_add_refuses_the_gameservers_address() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.cfg.game_server_hosts = vec!["10.1.2.3".into()];
    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        "admin_punishment_add 10.1.2.3 IP BAN 0 because",
        false,
    );
    let out = texts(&drain(&mut gm));
    assert!(
        out.iter()
            .any(|t| t == "You cannot ban your gameserver's address!"),
        "{out:?}"
    );
}

/// A beat from an earlier wave chain does nothing once a new chain is armed;
/// the new chain's own beat calls its pair.
#[test]
fn a_stale_antharas_wave_beat_spawns_nothing() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let boss = NPC_OID + 120;
    register_npc_hp(&mut world, antharas::BEHEMOTH, "Monster", 85, 10_000.0);
    add_test_npc(
        &mut world,
        boss,
        antharas::ANTHARAS,
        "GrandBoss",
        85,
        0,
        0,
        0,
    );
    antharas::begin_waves(&mut world, boss);
    advance_ticks(&mut world, 100);
    antharas::begin_waves(&mut world, boss);

    // Five minutes from the first chain's start, and from the second's.
    advance_ticks(&mut world, 2900);
    assert!(
        world.npcs_with_id(antharas::BEHEMOTH).is_empty(),
        "the old chain's beat is inert"
    );
    advance_ticks(&mut world, 100);
    assert_eq!(world.npcs_with_id(antharas::BEHEMOTH).len(), 1);
}

/// `//setclass` removes every skill and re-runs `rewardSkills`: a skill the
/// new class does not grant is gone.
#[test]
fn setclass_clears_the_learned_skills() {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let mut chr = dummy_char(GM, "Setter");
    chr.access_level = 100;
    let bundle = Player::from_char(&world.data, &chr);
    let _rx = ingame_bundle(&mut world, 1, vec![], bundle);
    set_level_race_class(&mut world, GM, 20, 0, 0);
    world
        .objects
        .get_component_mut::<SkillBook>(&GM)
        .unwrap()
        .0
        .insert(90_003, 1);
    aim(&mut world, GM);
    gm_cmd_confirmed(&mut world, "setclass 1");
    assert_eq!(player(&world, GM).class_id, 1);
    assert!(
        !world
            .objects
            .get_component::<SkillBook>(&GM)
            .unwrap()
            .0
            .contains_key(&90_003)
    );
}
