//! Round 43 backlog, "fake" slice: the fake players' combat — who may attack
//! them, the PvP flags both ways, the kill rewards, their shots, the aggro
//! picks of `AttackableAI.thinkActive`, the bot report — and that all of it
//! stays inert with `EnableFakePlayers` off
//! (`docs/salvation/parity-audit-2026-12-24-round43-backlog-fake.md`).
//! Deterministic: nothing here rolls.

use super::*;
use crate::data::NpcData;
use crate::game_loop::npc::fake_player;

const ME: i32 = 3001;
/// `custom/fpc_combat.xml`'s Siegfield (type Monster, aggressive, range 1000).
const SIEGFIELD: i32 = 81_001;
const TYRRION: i32 = 81_002;
/// `custom/fpc_passive.xml`'s Evi (type Folk, talkable).
const EVI: i32 = 80_000;
const FPC: i32 = NPC_OID + 4_300;
const FPC2: i32 = NPC_OID + 4_301;
const EVI_OID: i32 = NPC_OID + 4_302;
const MOB_ID: i32 = 990_431;
const MOB: i32 = NPC_OID + 4_310;
const MOB2: i32 = NPC_OID + 4_311;

/// The system on, Siegfield standing 100 from the player, Tyrrion and Evi
/// further off; every `FakePlayers.ini` AI key off unless a test turns it on.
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

fn script_value(world: &World, npc: i32) -> i32 {
    world
        .objects
        .get_component::<model::npc::Npc>(&npc)
        .map_or(-1, |n| n.script_value)
}

fn player(world: &World) -> &Player {
    world.objects.get_component::<Player>(&ME).unwrap()
}

/// `Monster.isAutoAttackable`'s fake arm: open to a player only while flagged
/// (script value) or fighting, or with `FakePlayerAutoAttackable`; always open
/// to a monster. A fake attacker sees a plain monster as open
/// (`attacker.isFakePlayer()`); a fake Folk is never open.
#[test]
fn who_may_attack_a_fake_player() {
    let (mut world, _rx) = fake_world();
    use crate::game_loop::combat::target::is_auto_attackable;
    assert!(fake_player::is_fake(&world, FPC));
    assert!(
        !is_auto_attackable(&world, ME, FPC),
        "unflagged, not fighting"
    );
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&FPC)
        .unwrap()
        .script_value = 1;
    assert!(is_auto_attackable(&world, ME, FPC), "flagged");
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&FPC)
        .unwrap()
        .script_value = 0;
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

/// "Check if fake players should aggro each other": two fake players spare
/// each other unless `FakePlayerAggroFPC`; a fake player and anything else
/// do not.
#[test]
fn fake_players_spare_each_other() {
    let (mut world, _rx) = fake_world();
    assert!(fake_player::spares(&world, FPC, FPC2));
    assert!(!fake_player::spares(&world, FPC, ME));
    world.cfg.custom_misc.fake_player_aggro_fpc = true;
    assert!(!fake_player::spares(&world, FPC, FPC2));
}

/// `Player.doAutoAttack`: striking a fake player flags the striker, unless
/// `FakePlayerAutoAttackable`.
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

/// `Creature.doAutoAttack`'s fake arm and `PvpFlaggingStopTask`: striking a
/// player puts the fake player in combat (script value 1); while its target
/// stays a playable the 5 s check keeps it so; once it lets go it blinks
/// (2) at `PvPVsNormalTime` − 20 s and is clean (0) 20 s later.
#[test]
fn a_fake_player_striking_a_player_is_flagged_for_a_while() {
    let (mut world, _rx) = fake_world();
    world.cfg.pvp.pvp_normal_time_ms = 120_000;
    world.objects.add_components(
        &EVI_OID,
        crate::model::components::combat::TargetRef(Some(ME)),
    );
    fake_player::flag_on_strike(&mut world, EVI_OID, ME);
    assert_eq!(script_value(&world, EVI_OID), 1);
    // The fake player lets go of its target.
    world
        .objects
        .get_component_mut::<crate::model::components::combat::TargetRef>(&EVI_OID)
        .unwrap()
        .0 = None;
    advance_ticks(&mut world, 60);
    assert_eq!(script_value(&world, EVI_OID), 1, "still flagged");
    advance_ticks(&mut world, 941);
    assert_eq!(script_value(&world, EVI_OID), 2, "blinking at 100 s");
    advance_ticks(&mut world, 201);
    assert_eq!(script_value(&world, EVI_OID), 0, "clean 20 s later");
}

/// With `FakePlayerAutoAttackable` a fake player striking a player stays
/// unflagged; striking a monster never flags it.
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

/// `Npc.doDie`: killing an unflagged fake player with no karma costs the
/// killer `calculateKarmaGain(pkKills)` (720 at 0 PKs) and counts a PK.
#[test]
fn killing_a_clean_fake_player_is_a_pk() {
    let (mut world, _rx) = fake_world();
    world.cfg.custom_misc.fake_player_kill_karma = true;
    world.cfg.custom_misc.fake_player_kill_pvp = true;
    fake_player::on_killed(&mut world, FPC, ME);
    assert_eq!(player(&world).reputation, -720);
    assert_eq!(player(&world).pk_kills, 1);
    assert_eq!(player(&world).pvp_kills, 0);
}

/// `Npc.doDie`: a flagged fake player is a PvP kill
/// (`FakePlayerKillsRewardPvP`), and nothing at all with both keys off.
#[test]
fn killing_a_flagged_fake_player_is_a_pvp_kill() {
    let (mut world, _rx) = fake_world();
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&FPC)
        .unwrap()
        .script_value = 1;
    fake_player::on_killed(&mut world, FPC, ME);
    assert_eq!((player(&world).pvp_kills, player(&world).pk_kills), (0, 0));
    world.cfg.custom_misc.fake_player_kill_pvp = true;
    fake_player::on_killed(&mut world, FPC, ME);
    assert_eq!(player(&world).pvp_kills, 1);
    assert_eq!(player(&world).reputation, 0);
}

/// `Player.doDie`'s `fpcKill`: a fake player that kills a clean player loses
/// 150 reputation (`FakePlayerInfo` draws it), and is then a free kill.
#[test]
fn a_fake_player_killing_a_clean_player_turns_red() {
    let (mut world, _rx) = fake_world();
    world.cfg.custom_misc.fake_player_kill_karma = true;
    world.cfg.custom_misc.fake_player_kill_pvp = true;
    fake_player::on_player_killed(&mut world, ME, FPC);
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&FPC)
            .unwrap()
            .reputation,
        -150
    );
    fake_player::on_killed(&mut world, FPC, ME);
    assert_eq!(
        player(&world).pvp_kills,
        1,
        "a red fake player is a PvP kill"
    );
    assert_eq!(player(&world).reputation, 0);
}

/// `Npc.rechargeShots`' fake arm (`FakePlayerUseShots`): both shots charge
/// with no count; off, a fake player with no `<shots>` charges nothing.
#[test]
fn a_fake_player_charges_its_shots() {
    let (mut world, _rx) = fake_world();
    let charged = |world: &World| {
        world
            .objects
            .get_component::<crate::model::components::combat::ChargedShots>(&FPC)
            .map_or((false, false), |c| (c.soulshot, c.spiritshot))
    };
    crate::game_loop::npc::shots::recharge_shots(&mut world, FPC, true, true);
    assert_eq!(charged(&world), (false, false));
    world.cfg.custom_misc.fake_player_use_shots = true;
    crate::game_loop::npc::shots::recharge_shots(&mut world, FPC, true, true);
    assert_eq!(charged(&world), (true, true));
}

/// `AttackableAI.thinkActive`'s fake branch: with `FakePlayerAggroMonsters`
/// the nearest monster in 2D that it does not hate yet takes 1 hate; with the
/// key off nothing does.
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
    // The next pick skips the one it already hates.
    fake_player::pick_target(&mut world, FPC, 1000);
    assert_eq!(hate_on(&world, FPC, MOB), 1.0);
}

/// The monster scan's fake leg: a monster notices a fake monster in range
/// (open to it as `attacker.isMonster()`), not a fake Folk.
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

/// `BotReportTable.reportBot`: a talkable fake player may be reported — the
/// report counts under its name — but is not punished.
#[test]
fn a_talkable_fake_player_can_be_reported() {
    let (mut world, mut rx) = fake_world();
    world.objects.add_components(
        &ME,
        crate::model::components::combat::TargetRef(Some(EVI_OID)),
    );
    assert!(crate::game_loop::moderation::bot_report::report_bot(
        &mut world, 1, ME
    ));
    assert!(world.bot_reports.reports.contains_key(&EVI_OID));
    let out = drain(&mut rx);
    assert!(out.contains(&server_packets::system_message_with(
        crate::network::server_packets::sm_ids::C1_WAS_REPORTED_AS_A_BOT,
        &[crate::network::server_packets::SmParam::Text("Evi".into())],
    )));
}

/// Fake players off (the dist): the same NPC ids are plain templates, so
/// nothing above applies — the monster is open as any monster, a strike
/// flags no one, a scan notices nothing, a kill moves nothing.
#[test]
fn everything_is_inert_with_fake_players_off() {
    let (mut world, ..) = admin_world();
    // Every AI key on: only `EnableFakePlayers` (no kept templates) guards.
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
    assert!(crate::game_loop::combat::target::is_auto_attackable(
        &world, ME, FPC
    ));
    assert!(!fake_player::spares(&world, FPC, FPC2));
    fake_player::flag_striker(&mut world, ME, FPC);
    fake_player::flag_on_strike(&mut world, FPC, ME);
    assert_eq!(crate::game_loop::combat::pvp::flag_of(&world, ME), 0);
    assert_eq!(script_value(&world, FPC), 0);
    fake_player::on_killed(&mut world, FPC, ME);
    fake_player::on_player_killed(&mut world, ME, FPC);
    assert_eq!(
        (
            player(&world).reputation,
            player(&world).pk_kills,
            player(&world).pvp_kills
        ),
        (0, 0, 0)
    );
    fake_player::notice_fake_players(&mut world, FPC2, 500.0);
    assert_eq!(hate_on(&world, FPC2, FPC), 0.0);
}
