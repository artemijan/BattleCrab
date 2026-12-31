use super::*;
use crate::game_loop::npc::fake_player;
use data::NpcData;

const ME: i32 = 3001;
const SIEGFIELD: i32 = 81_001;
const TYRRION: i32 = 81_002;
const EVI: i32 = 80_000;
const FPC: i32 = NPC_OID + 4_300;
const FPC2: i32 = NPC_OID + 4_301;
const EVI_OID: i32 = NPC_OID + 4_302;
const MOB_ID: i32 = 990_431;
const MOB: i32 = NPC_OID + 4_310;
const MOB2: i32 = NPC_OID + 4_311;

fn fake_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.cfg.custom_misc.fake_players_enabled = true;
    for id in [SIEGFIELD, TYRRION, EVI] {
        world
            .data
            .npc_data
            .insert_fake_player_for_test(NpcData::shipped_fake_template_for_test(id));
    }
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FPC, SIEGFIELD, "Monster", 94, 100, 0, 0);
    add_test_npc(&mut world, FPC2, TYRRION, "Monster", 94, -300, 0, 0);
    add_test_npc(&mut world, EVI_OID, EVI, "Folk", 94, 0, 150, 0);
    drain(&mut rx);
    (world, rx)
}

#[test]
fn who_may_attack_a_fake_player() {
    use crate::game_loop::combat::target::attackable::is_auto_attackable;
    let (mut world, _rx) = fake_world();
    assert!(fake_player::is_fake(&world, FPC));
    assert!(
        !is_auto_attackable(&world, ME, FPC),
        "unflagged, not fighting"
    );
    world.comp_mut::<model::npc::Npc>(FPC).script_value = 1;
    assert!(is_auto_attackable(&world, ME, FPC), "flagged");
    world.comp_mut::<model::npc::Npc>(FPC).script_value = 0;
    world.cfg.custom_misc.fake_player_auto_attackable = true;
    assert!(
        is_auto_attackable(&world, ME, FPC),
        "FakePlayerAutoAttackable"
    );
    world.cfg.custom_misc.fake_player_auto_attackable = false;

    register_npc(&mut world, MOB_ID, "Monster", 80);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 80, 200, 0, 0);
    assert!(is_auto_attackable(&world, MOB, FPC), "a monster may");
    assert!(is_auto_attackable(&world, FPC, MOB), "the fake player may");
    assert!(
        !is_auto_attackable(&world, ME, EVI_OID),
        "a fake Folk is no monster"
    );
}

#[test]
fn fake_players_spare_each_other() {
    let (mut world, _rx) = fake_world();
    assert!(fake_player::spares(&world, FPC, FPC2));
    assert!(!fake_player::spares(&world, FPC, ME));
    world.cfg.custom_misc.fake_player_aggro_fpc = true;
    assert!(!fake_player::spares(&world, FPC, FPC2));
}

#[test]
fn striking_a_fake_player_flags_the_striker() {
    let (mut world, _rx) = fake_world();
    world.cfg.custom_misc.fake_player_auto_attackable = true;
    fake_player::flag_striker(&mut world, ME, FPC);
    assert_eq!(crate::game_loop::combat::pvp::flag_of(&world, ME), 0);
    world.cfg.custom_misc.fake_player_auto_attackable = false;
    fake_player::flag_striker(&mut world, ME, EVI_OID - 1_000);
    assert_eq!(
        crate::game_loop::combat::pvp::flag_of(&world, ME),
        0,
        "no fake player"
    );
    fake_player::flag_striker(&mut world, ME, FPC);
    assert_eq!(crate::game_loop::combat::pvp::flag_of(&world, ME), 1);
}

/// Script value 1 is in combat, 2 blinking (`PvPVsNormalTime` - 20 s after it
/// lets go), 0 clean 20 s later.
#[test]
fn a_fake_player_striking_a_player_is_flagged_for_a_while() {
    let (mut world, _rx) = fake_world();
    world.cfg.pvp.pvp_normal_time_ms = 120_000;
    world.objects.add_components(
        &EVI_OID,
        data::model::components::combat::TargetRef(Some(ME)),
    );
    fake_player::flag_on_strike(&mut world, EVI_OID, ME);
    assert_eq!(script_value(&world, EVI_OID), 1);
    world
        .objects
        .get_component_mut::<data::model::components::combat::TargetRef>(&EVI_OID)
        .unwrap()
        .0 = None;
    advance_ticks(&mut world, 60);
    assert_eq!(script_value(&world, EVI_OID), 1, "still flagged");
    advance_ticks(&mut world, 941);
    assert_eq!(script_value(&world, EVI_OID), 2, "blinking at 100 s");
    advance_ticks(&mut world, 201);
    assert_eq!(script_value(&world, EVI_OID), 0, "clean 20 s later");
}

#[test]
fn a_fake_player_striking_a_monster_is_not_flagged() {
    let (mut world, _rx) = fake_world();
    register_npc(&mut world, MOB_ID, "Monster", 80);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 80, 200, 0, 0);
    fake_player::flag_on_strike(&mut world, FPC, MOB);
    assert_eq!(script_value(&world, FPC), 0);
    world.cfg.custom_misc.fake_player_auto_attackable = true;
    fake_player::flag_on_strike(&mut world, FPC, ME);
    assert_eq!(script_value(&world, FPC), 0);
}

/// At 0 PKs the karma cost of killing an unflagged fake player is 720.
#[test]
fn killing_a_fake_player_is_a_pk_or_a_pvp_kill_by_its_flag() {
    // (flagged, karma key, PvP key) -> (reputation, PKs, PvP kills)
    for (label, flagged, karma, pvp, want) in [
        ("clean, both keys", false, true, true, (-720, 1, 0)),
        ("flagged, PvP key", true, false, true, (0, 0, 1)),
        ("flagged, no key", true, false, false, (0, 0, 0)),
    ] {
        let (mut world, _rx) = fake_world();
        world.comp_mut::<model::npc::Npc>(FPC).script_value = i32::from(flagged);
        world.cfg.custom_misc.fake_player_kill_karma = karma;
        world.cfg.custom_misc.fake_player_kill_pvp = pvp;
        fake_player::on_killed(&mut world, FPC, ME);
        let p = world.player(ME);
        assert_eq!((p.reputation, p.pk_kills, p.pvp_kills), want, "{label}");
    }
}

#[test]
fn a_fake_player_killing_a_clean_player_turns_red() {
    let (mut world, _rx) = fake_world();
    world.cfg.custom_misc.fake_player_kill_karma = true;
    world.cfg.custom_misc.fake_player_kill_pvp = true;
    fake_player::on_player_killed(&mut world, ME, FPC);
    assert_eq!(world.comp::<model::npc::Npc>(FPC).reputation, -150);
    fake_player::on_killed(&mut world, FPC, ME);
    assert_eq!(
        world.player(ME).pvp_kills,
        1,
        "a red fake player is a PvP kill"
    );
    assert_eq!(world.player(ME).reputation, 0);
}

#[test]
fn a_fake_player_charges_its_shots() {
    let (mut world, _rx) = fake_world();
    let charged = |world: &World| {
        world
            .objects
            .get_component::<data::model::components::combat::ChargedShots>(&FPC)
            .map_or((false, false), |c| (c.soulshot, c.spiritshot))
    };
    crate::game_loop::npc::shots::recharge_shots(&mut world, FPC, true, true);
    assert_eq!(charged(&world), (false, false));
    world.cfg.custom_misc.fake_player_use_shots = true;
    crate::game_loop::npc::shots::recharge_shots(&mut world, FPC, true, true);
    assert_eq!(charged(&world), (true, true));
}

#[test]
fn an_aggressive_fake_player_picks_the_nearest_monster() {
    let (mut world, _rx) = fake_world();
    register_npc(&mut world, MOB_ID, "Monster", 80);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 80, 500, 0, 0);
    add_test_npc(&mut world, MOB2, MOB_ID, "Monster", 80, 300, 0, 0);
    fake_player::pick_target(&mut world, FPC, 1000);
    assert_eq!(
        (hate_on(&world, FPC, MOB), hate_on(&world, FPC, MOB2)),
        (0.0, 0.0)
    );
    world.cfg.custom_misc.fake_player_aggro_monsters = true;
    fake_player::pick_target(&mut world, FPC, 1000);
    assert_eq!(hate_on(&world, FPC, MOB2), 1.0, "200 away");
    assert_eq!(hate_on(&world, FPC, MOB), 0.0);
    assert_eq!(
        hate_on(&world, FPC, FPC2),
        0.0,
        "fake players only with AggroFPC"
    );
    assert_eq!(
        hate_on(&world, FPC, ME),
        0.0,
        "players only with AggroPlayers"
    );
    fake_player::pick_target(&mut world, FPC, 1000);
    assert_eq!(hate_on(&world, FPC, MOB), 1.0);
}

#[test]
fn a_monster_notices_a_fake_player() {
    let (mut world, _rx) = fake_world();
    register_npc(&mut world, MOB_ID, "Monster", 80);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 80, 200, 100, 0);
    fake_player::notice_fake_players(&mut world, MOB, 500.0);
    assert_eq!(hate_on(&world, MOB, FPC), 1.0);
    assert_eq!(hate_on(&world, MOB, EVI_OID), 0.0, "Evi is never open");
    assert_eq!(hate_on(&world, MOB, FPC2), 0.0, "510 away, out of range");
}

#[test]
fn a_talkable_fake_player_can_be_reported() {
    let (mut world, mut rx) = fake_world();
    world.objects.add_components(
        &ME,
        data::model::components::combat::TargetRef(Some(EVI_OID)),
    );
    assert!(crate::game_loop::moderation::bot_report::report_bot(
        &mut world, 1, ME
    ));
    assert!(world.bot_reports.reports.contains_key(&EVI_OID));
    let out = drain(&mut rx);
    assert!(out.contains(&server_packets::system_message_with(
        network::server_packets::sm_ids::C1_WAS_REPORTED_AS_A_BOT,
        &[network::server_packets::SmParam::Text("Evi".into())],
    )));
}

#[test]
fn everything_is_inert_with_fake_players_off() {
    let (mut world, ..) = admin_world();
    // Every AI key is on, so only `EnableFakePlayers` guards.
    let cfg = &mut world.cfg.custom_misc;
    cfg.fake_player_kill_karma = true;
    cfg.fake_player_kill_pvp = true;
    cfg.fake_player_use_shots = true;
    cfg.fake_player_aggro_monsters = true;
    cfg.fake_player_aggro_fpc = true;
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    register_npc(&mut world, SIEGFIELD, "Monster", 94);
    add_test_npc(&mut world, FPC, SIEGFIELD, "Monster", 94, 100, 0, 0);
    add_test_npc(&mut world, FPC2, SIEGFIELD, "Monster", 94, 0, 100, 0);
    assert!(!fake_player::is_fake(&world, FPC));
    assert!(crate::game_loop::combat::target::attackable::is_auto_attackable(&world, ME, FPC));
    assert!(!fake_player::spares(&world, FPC, FPC2));
    fake_player::flag_striker(&mut world, ME, FPC);
    fake_player::flag_on_strike(&mut world, FPC, ME);
    assert_eq!(crate::game_loop::combat::pvp::flag_of(&world, ME), 0);
    assert_eq!(script_value(&world, FPC), 0);
    fake_player::on_killed(&mut world, FPC, ME);
    fake_player::on_player_killed(&mut world, ME, FPC);
    assert_eq!(
        (
            world.player(ME).reputation,
            world.player(ME).pk_kills,
            world.player(ME).pvp_kills
        ),
        (0, 0, 0)
    );
    fake_player::notice_fake_players(&mut world, FPC2, 500.0);
    assert_eq!(hate_on(&world, FPC2, FPC), 0.0);
}
