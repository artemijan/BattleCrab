//! Round 14 parity (core-ai B4): auto play / auto use, the flood gates'
//! refusal replies and double charges, and the bypass registry's lower-cased
//! lookup.

use super::flood_tests::set_flood_config;
use super::*;
use crate::game_loop::automation::{play, use_items};
use crate::game_loop::client::flood;
use data::config::flood_protector::FloodAction;
use data::model::components::combat::{Casting, TargetRef};
use data::model::components::player::{AutoPlaySettings, AutoUseSettings};
use data::model::components::skills::{Buffs, SkillBook};
use network::client_packets::ex_opcodes as exop;

const PLAYER: i32 = 3141;

/// Whether any packet carries `text` as a UTF-16LE string.
fn says(pkts: &[Vec<u8>], text: &str) -> bool {
    let needle: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    pkts.iter()
        .any(|p| p.windows(needle.len()).any(|w| w == needle.as_slice()))
}

// ---------------------------------------------------------------------------
// Flood protectors
// ---------------------------------------------------------------------------

/// `RequestBuySeed` charges `Transaction` in its own handler, once: the first
/// purchase of a window goes through to the handler, the next is refused in
/// words. The dispatch table used to charge it too, so the handler's check
/// landed inside the window the table had just opened and every purchase was
/// refused.
#[test]
fn a_seed_purchase_is_charged_once() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    world.cfg.general.allow_manor = true;
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);

    // A malformed list, which the handler answers with ActionFailed.
    let purchase = vec![cop::REQUEST_BUY_SEED, 0, 0, 0, 0];
    on_packet(&mut world, 1, purchase.clone());
    let first = drain(&mut rx);
    assert!(
        !says(&first, "You are buying seeds too fast!"),
        "the first purchase in a window is not refused"
    );
    assert!(
        has_opcode(&first, server_packets::opcodes::ACTION_FAIL),
        "it reached the handler"
    );

    on_packet(&mut world, 1, purchase);
    assert!(
        says(&drain(&mut rx), "You are buying seeds too fast!"),
        "the second one in the window is"
    );
}

/// Java comments out `RequestCrystallizeItem`'s flood check: with the
/// `Transaction` window shut, every packet still reaches the handler, which
/// here answers that no estimate is open.
#[test]
fn crystallizing_is_not_flood_protected() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    assert!(flood::gate(&mut world, 1, FloodAction::Transaction));
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_CRYSTALLIZE_ITEM);
    w.write_i32(12345);
    w.write_i64(1);
    let packet = w.into_bytes();
    on_packet(&mut world, 1, packet.clone());
    on_packet(&mut world, 1, packet);
    let answer = server_packets::sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM;
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
        [answer, answer]
    );
}

/// `RequestPackageSend` words its refusal.
#[test]
fn a_flooded_freight_send_is_worded() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    // The recipient is one of the account's characters: a stranger returns
    // ahead of the flood check, as in Java.
    let bundle = Player::from_char(&world.data, &dummy_char(PLAYER, "Sender"));
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(PLAYER, "Sender"), dummy_char(PLAYER + 1, "Alt")],
        bundle,
    );
    assert!(flood::gate(&mut world, 1, FloodAction::Transaction));
    drain(&mut rx);

    let mut w = commons::network::PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(PLAYER + 1);
    w.write_i32(1);
    w.write_i32(1);
    w.write_i64(1);
    on_packet(&mut world, 1, w.into_bytes());
    assert!(says(
        &drain(&mut rx),
        "You are sending freight packages too fast."
    ));
}

/// `RequestTargetActionMenu` answers a refusal with ActionFailed.
#[test]
fn a_flooded_target_action_menu_is_released() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorPlayerActionInterval = 6000\n");
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    assert!(flood::gate(&mut world, 1, FloodAction::PlayerAction));
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_TARGET_ACTION_MENU, &12345i32.to_le_bytes()),
    );
    let pkts = drain(&mut rx);
    assert_eq!(pkts.len(), 1, "only the refusal");
    assert_eq!(pkts[0][0], server_packets::opcodes::ACTION_FAIL);
}

// ---------------------------------------------------------------------------
// Bypass registry
// ---------------------------------------------------------------------------

/// `BypassHandler.getHandler` lower-cases the first word, so a lower-case
/// `link` is the `Link` handler with the same dialog anchor (the last NPC).
#[test]
fn a_lower_case_link_keeps_its_dialog_anchor() {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 10, 20, 0, 0);
    world.objects.add_components(
        &PLAYER,
        data::model::components::player::LastFolkNpc(NPC_OID),
    );
    drain(&mut rx);

    for command in ["link common/crafting_01.htm", "LINK common/crafting_01.htm"] {
        offer_html_action(&world, 1, command);
        on_packet(
            &mut world,
            1,
            [vec![cop::REQUEST_BYPASS_TO_SERVER], bypass_body(command)].concat(),
        );
        let html = drain(&mut rx)
            .into_iter()
            .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
            .expect("a page");
        assert_eq!(
            i32::from_le_bytes([html[1], html[2], html[3], html[4]]),
            NPC_OID,
            "{command}"
        );
    }
}

// ---------------------------------------------------------------------------
// Auto play / auto use
// ---------------------------------------------------------------------------

fn play_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4E00_0000..0x4E00_0100;
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

fn set_play(world: &mut World, f: impl FnOnce(&mut AutoPlaySettings)) {
    let mut s = play::settings(world, PLAYER).unwrap();
    f(&mut s);
    world.objects.add_components(&PLAYER, s);
}

fn target_of(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<TargetRef>(&PLAYER)
        .and_then(|t| t.0)
}

/// Java's pools: the game loop runs auto play every 700 ms and auto use every
/// 300 ms.
#[test]
fn the_two_loops_keep_their_own_cadence() {
    let (mut world, ..) = test_world();
    let heartbeat = crate::game_loop::watchdog::Heartbeat::default();
    let (mut plays, mut uses) = (Vec::new(), Vec::new());
    for tick in 1..=21 {
        world.tick = tick;
        let mut steps = Vec::new();
        crate::game_loop::run_tick_steps(&mut world, &heartbeat, &mut steps);
        if steps.iter().any(|(name, _)| *name == "auto_play") {
            plays.push(tick);
        }
        if steps.iter().any(|(name, _)| *name == "auto_use") {
            uses.push(tick);
        }
    }
    assert_eq!(plays, [7, 14, 21]);
    assert_eq!(uses, [3, 6, 9, 12, 15, 18, 21]);
}

/// `isTargetModeValid`: a plain `Npc` (invulnerable in Java) is never picked,
/// while mode 0 takes any other NPC outside a peace zone.
#[test]
fn an_invulnerable_npc_is_never_a_target() {
    let (mut world, _rx) = play_world();
    add_test_npc(&mut world, 4101, 30101, "Npc", 10, 100, 0, 0);
    add_test_npc(&mut world, 4102, 20101, "Monster", 10, 300, 0, 0);
    set_play(&mut world, |s| {
        s.active = true;
        s.next_target_mode = 0;
    });

    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4102), "the nearer Npc is skipped");

    // A Folk is not invulnerable: mode 0 takes it when it is the nearest.
    world.objects.add_components(&PLAYER, TargetRef(None));
    add_test_npc(&mut world, 4103, 30102, "Folk", 10, 50, 0, 0);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4103));
}

/// Java skips only creatures 800 or more units above or below.
#[test]
fn a_target_800_units_above_or_below_is_skipped() {
    for side in [-1, 1] {
        let (mut world, _rx) = play_world();
        set_play(&mut world, |s| s.active = true);
        add_test_npc(&mut world, 4111, 20111, "Monster", 10, 100, 0, side * 800);
        play::tick(&mut world);
        assert_eq!(target_of(&world), None, "at {}", side * 800);

        add_test_npc(&mut world, 4112, 20111, "Monster", 10, 200, 0, side * 799);
        play::tick(&mut world);
        assert_eq!(
            target_of(&world),
            Some(4112),
            "the one at {} is taken over the nearer one",
            side * 799
        );
    }
}

/// A configured auto-play loop stops itself once the feature is off.
#[test]
fn turning_the_feature_off_stops_the_loop() {
    let (mut world, _rx) = play_world();
    set_play(&mut world, |s| s.active = true);
    world.cfg.auto_play.enabled = false;
    play::tick(&mut world);
    assert!(!play::is_auto_playing(&world, PLAYER));
}

const ATTACK_A: i32 = 3;
const ATTACK_B: i32 = 16;
const BUFF: i32 = 1204;

fn learn(world: &mut World, id: i32, effect_point: i32, abnormal_type: &str) {
    world.data.skill_data.insert_for_test(Skill {
        id,
        level: 1,
        name: format!("Skill {id}"),
        effect_point,
        abnormal_type: abnormal_type.to_string(),
        cast_range: 600,
        ..Default::default()
    });
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(id, 1);
}

/// Attack skills take turns (Java's `_skillIndex`) instead of the first one
/// being tried every pass.
#[test]
fn attack_skills_take_turns() {
    let (mut world, _rx) = play_world();
    learn(&mut world, ATTACK_A, -100, "NONE");
    learn(&mut world, ATTACK_B, -100, "NONE");
    add_test_npc(&mut world, 4121, 20121, "Monster", 10, 100, 0, 0);
    world.objects.add_components(&PLAYER, TargetRef(Some(4121)));
    set_play(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            skills: vec![ATTACK_A, ATTACK_B],
            ..Default::default()
        },
    );

    use_items::tick(&mut world);
    assert_eq!(use_items::settings(&world, PLAYER).skill_index, 1);
    world.objects.remove_component::<Casting>(&PLAYER);
    use_items::tick(&mut world);
    assert_eq!(use_items::settings(&world, PLAYER).skill_index, 2);

    // `.play stop` resets the order.
    play::stop(&mut world, PLAYER);
    assert_eq!(use_items::settings(&world, PLAYER).skill_index, 0);
}

/// `canCastBuff`: the same buff is recast only within `REUSE_MARGIN_TIME`
/// (3 s) of running out.
#[test]
fn a_running_buff_is_recast_only_near_its_end() {
    let (mut world, _rx) = play_world();
    // `checkUseConditions` refuses a cast with HP at or under the skill's HP
    // cost; the fixture player starts at 0.
    if let Some(v) = world
        .objects
        .get_component_mut::<data::model::components::stats::Vitals>(&PLAYER)
    {
        v.cur_hp = 1000.0;
        v.cur_mp = 1000.0;
    }
    learn(&mut world, BUFF, 100, "SPEED_UP");
    set_play(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            buffs: vec![BUFF],
            ..Default::default()
        },
    );
    let tick = world.tick;
    world.objects.add_components(
        &PLAYER,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: BUFF,
            abnormal_type: "SPEED_UP".to_string(),
            expires_at_tick: tick + 1000,
            ..test_buff()
        }]),
    );

    use_items::tick(&mut world);
    assert!(
        !world.objects.has_component::<Casting>(&PLAYER),
        "100 s left: not recast"
    );

    world.objects.get_component_mut::<Buffs>(&PLAYER).unwrap().0[0].expires_at_tick = tick + 20;
    let before = world.objects.get_component::<Buffs>(&PLAYER).unwrap().0[0].expires_at_tick;
    use_items::tick(&mut world);
    let refreshed = world.objects.has_component::<Casting>(&PLAYER)
        || world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| {
                b.0.iter()
                    .any(|a| a.skill_id == BUFF && a.expires_at_tick != before)
            });
    assert!(refreshed, "2 s left: recast");
}
