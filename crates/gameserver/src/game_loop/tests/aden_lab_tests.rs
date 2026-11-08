//! The Aden laboratory: the login restore, the normal, special and
//! transcendent games, the window's reads, and the store.

use super::*;
use crate::db::AdenLabRow;
use crate::game_loop::character::{aden_lab, inventory};
use crate::model::components::player::AdenLab;
use crate::model::components::skills::OptionSkills;
use crate::model::components::stats::CombatPower;
use crate::network::server_packets::{opcodes, sm_ids};
use commons::network::PacketReader;

const PLAYER: i32 = 4201;
const BOSS: i32 = 1;

fn lab_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn lab(world: &World) -> &AdenLab {
    world.objects.get_component::<AdenLab>(&PLAYER).unwrap()
}

fn lab_mut(world: &mut World) -> &mut AdenLab {
    world.objects.get_component_mut::<AdenLab>(&PLAYER).unwrap()
}

fn option_skill(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .and_then(|o| o.0.get(&skill_id).copied())
}

fn lab_cp(world: &World) -> i32 {
    world
        .objects
        .get_component::<CombatPower>(&PLAYER)
        .map_or(0, |c| c.aden_lab)
}

fn body(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn ex_body(out: &[Vec<u8>], sub: i16) -> Option<Vec<u8>> {
    out.iter().find(|p| is_ex(p, sub)).map(|p| p[3..].to_vec())
}

fn ints(bytes: &[u8]) -> Vec<i32> {
    let mut r = PacketReader::new(bytes);
    std::iter::from_fn(|| r.read_i32()).collect()
}

fn row(unlocked_page: i32, confirmed: &str, transcend_level: i32) -> AdenLabRow {
    AdenLabRow {
        boss_id: BOSS,
        unlocked_page,
        opened_cards: 2,
        drawn_options: Some(String::new()),
        confirmed_options: Some(confirmed.to_string()),
        transcend_level,
    }
}

#[test]
fn the_login_restores_the_progress_skills_and_combat_power() {
    let (mut world, _rx) = lab_world();
    lab_mut(&mut world).loaded = vec![row(6, "1,5,1,7", 0)];
    aden_lab::on_enter_world(&mut world, PLAYER);
    // Normal pages 1 to 4 and 6; page 5's confirmed stage 7.
    for skill_id in 85701..=85705 {
        assert_eq!(option_skill(&world, skill_id), Some(1), "{skill_id}");
    }
    assert_eq!(option_skill(&world, 85706), None);
    assert_eq!(option_skill(&world, 85721), Some(7));
    assert_eq!(lab_cp(&world), 1);
    assert_eq!(lab(&world).opened_cards[&BOSS], 2);
    // The passive started at once.
    assert!(
        crate::game_loop::skills::effects::buffs_snapshot(&world, PLAYER, |b| Some(b.skill_id))
            .contains(&85721)
    );
    assert_eq!(
        aden_lab::rows(&world, PLAYER),
        [AdenLabRow {
            drawn_options: Some(String::new()),
            ..row(6, "1,5,1,7", 0)
        }]
    );

    // A new character holds the first page's skill, unplayed.
    let (mut world, _rx) = lab_world();
    aden_lab::on_enter_world(&mut world, PLAYER);
    assert_eq!(option_skill(&world, 85701), Some(1));
    assert_eq!(option_skill(&world, 85702), None);

    // Transcend level 2 at page 25: its skill and 40 power.
    let (mut world, _rx) = lab_world();
    lab_mut(&mut world).loaded = vec![row(25, "", 2)];
    aden_lab::on_enter_world(&mut world, PLAYER);
    assert_eq!(option_skill(&world, 85726), Some(2));
    assert_eq!(lab_cp(&world), 40);
}

#[test]
fn the_normal_game_counts_cards_until_one_succeeds() {
    let (mut world, mut rx) = lab_world();
    aden_lab::on_enter_world(&mut world, PLAYER);
    let play = body(&[BOSS, 1, 0]);
    drain(&mut rx);
    aden_lab::handle_normal_play(&mut world, 1, &play);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));

    give_item(&mut world, PLAYER, 9001, 57, 30_000_000);
    give_item(&mut world, PLAYER, 9002, 101588, 1);
    // Page 1: 30% plus the 1 bonus; 40 misses.
    world.force_roll(400_000);
    aden_lab::handle_normal_play(&mut world, 1, &play);
    let out = drain(&mut rx);
    assert_eq!(
        ints(&ex_body(&out, opcodes::EX_ADENLAB_NORMAL_PLAY).unwrap()),
        [BOSS, 1, 0]
    );
    assert_eq!(inventory::count_of(&world, PLAYER, 101588), 0);
    assert_eq!(inventory::adena(&world, PLAYER), 20_000_000);
    assert_eq!(lab(&world).opened_cards[&BOSS], 1);
    aden_lab::handle_normal_slot(&mut world, 1, &body(&[BOSS, 1]));
    assert_eq!(
        ints(&ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_NORMAL_SLOT).unwrap()),
        [BOSS, 1, 2]
    );

    // The fee item gone, the play goes on for adena alone. One card opened
    // of three: 30 + 1 + (1/3) × (25 - 30); 20 succeeds.
    world.force_roll(200_000);
    aden_lab::handle_normal_play(&mut world, 1, &play);
    let out = drain(&mut rx);
    assert_eq!(
        ints(&ex_body(&out, opcodes::EX_ADENLAB_NORMAL_PLAY).unwrap()),
        [BOSS, 1, 1]
    );
    assert_eq!(lab(&world).unlocked_page[&BOSS], 2);
    assert_eq!(lab(&world).opened_cards[&BOSS], 0);

    // Page 2's last card always succeeds, unrolled.
    lab_mut(&mut world).opened_cards.insert(BOSS, 7);
    aden_lab::handle_normal_play(&mut world, 1, &body(&[BOSS, 2, 0]));
    assert_eq!(lab(&world).unlocked_page[&BOSS], 3);
    assert_eq!(option_skill(&world, 85702), Some(1));
    assert_eq!(world.forced_rolls_len(), 0);
}

#[test]
fn a_special_page_draws_then_confirms() {
    let (mut world, mut rx) = lab_world();
    lab_mut(&mut world).unlocked_page.insert(BOSS, 5);
    give_item(&mut world, PLAYER, 9001, 57, 10_000_000);
    // The success roll, then the weight: 0 is the first stage.
    world.force_rolls([0, 0]);
    drain(&mut rx);
    aden_lab::handle_special_play(&mut world, 1, &body(&[BOSS, 5, 0]));
    let out = drain(&mut rx);
    let play = ex_body(&out, opcodes::EX_ADENLAB_SPECIAL_PLAY).unwrap();
    assert_eq!(ints(&play[..8]), [BOSS, 5]);
    assert_eq!(play[8], 1);
    assert_eq!(ints(&play[9..]), [1, 1]);
    aden_lab::handle_special_slot(&mut world, 1, &body(&[BOSS, 5]));
    assert_eq!(
        ints(&ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_SPECIAL_SLOT).unwrap()),
        [BOSS, 5, 1, 1, 0]
    );

    // The confirm costs 200,000,000.
    aden_lab::handle_special_fix(&mut world, 1, &body(&[BOSS, 5, 0]));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));
    assert_eq!(
        ex_body(&out, opcodes::EX_ADENLAB_SPECIAL_FIX).unwrap(),
        [&body(&[BOSS, 5])[..], &[0]].concat()
    );
    give_item(&mut world, PLAYER, 9002, 57, 200_000_000);
    aden_lab::handle_special_fix(&mut world, 1, &body(&[BOSS, 5, 0]));
    let out = drain(&mut rx);
    assert_eq!(
        ex_body(&out, opcodes::EX_ADENLAB_SPECIAL_FIX).unwrap(),
        [&body(&[BOSS, 5])[..], &[1]].concat()
    );
    assert_eq!(lab(&world).unlocked_page[&BOSS], 6);
    assert_eq!(lab(&world).confirmed[&BOSS][&5][&1], 1);
    assert!(lab(&world).drawn[&BOSS][&5].is_empty());
    assert_eq!(option_skill(&world, 85721), Some(1));
    assert_eq!(lab_cp(&world), 1);
    assert_eq!(inventory::adena(&world, PLAYER), 0);

    // The chances, in 0.01% points.
    aden_lab::handle_special_prob(&mut world, 1, &body(&[BOSS, 5]));
    let prob = ints(&ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_SPECIAL_PROB).unwrap());
    assert_eq!(&prob[..5], [BOSS, 5, 1, 20, 1000]);
    assert_eq!(*prob.last().unwrap(), 5);
}

#[test]
fn the_transcendent_enchant_needs_the_page_and_the_fee() {
    let (mut world, mut rx) = lab_world();
    lab_mut(&mut world).unlocked_page.insert(BOSS, 24);
    give_item(&mut world, PLAYER, 9001, 98039, 2);
    let enchant = body(&[BOSS, 0]);
    drain(&mut rx);
    aden_lab::handle_transcendent_enchant(&mut world, 1, &enchant);
    assert!(drain(&mut rx).is_empty(), "page 25 locked");
    aden_lab::handle_transcendent_enchant(&mut world, 1, &body(&[BOSS, 3]));
    assert!(has_sm(&drain(&mut rx), sm_ids::THE_FUNCTION_IS_UNAVAILABLE));
    lab_mut(&mut world).unlocked_page.insert(BOSS, 25);
    // Index 1's item is not held.
    aden_lab::handle_transcendent_enchant(&mut world, 1, &body(&[BOSS, 1]));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER
    ));

    // 4% for level 1: 3.9 succeeds.
    world.force_roll(39_000);
    aden_lab::handle_transcendent_enchant(&mut world, 1, &enchant);
    let out = drain(&mut rx);
    assert_eq!(
        ex_body(&out, opcodes::EX_ADENLAB_TRANSCEND_ENCHANT).unwrap(),
        [&BOSS.to_le_bytes()[..], &[1]].concat()
    );
    let announce = ex_body(&out, opcodes::EX_ADENLAB_TRANSCEND_ANNOUNCE).unwrap();
    let mut r = PacketReader::new(&announce);
    assert_eq!(r.read_sized_string().as_deref(), Some("P4201"));
    assert_eq!((r.read_i32(), r.read_u8()), (Some(BOSS), Some(1)));
    assert_eq!(lab(&world).transcend_level[&BOSS], 1);
    assert_eq!(option_skill(&world, 85726), Some(1));
    assert_eq!(lab_cp(&world), 30);
    assert_eq!(inventory::count_of(&world, PLAYER, 98039), 1);

    // 2% for level 2: 2.1 misses.
    world.force_roll(21_000);
    aden_lab::handle_transcendent_enchant(&mut world, 1, &enchant);
    assert_eq!(
        ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_TRANSCEND_ENCHANT).unwrap(),
        [&BOSS.to_le_bytes()[..], &[0]].concat()
    );
    assert_eq!(lab(&world).transcend_level[&BOSS], 1);
}

#[test]
fn the_window_reads() {
    let (mut world, mut rx) = lab_world();
    drain(&mut rx);
    aden_lab::handle_boss_list(&mut world, 1, &body(&[BOSS]));
    assert_eq!(
        ints(&ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_BOSS_LIST).unwrap()),
        [1, BOSS]
    );
    aden_lab::handle_boss_list(&mut world, 1, &body(&[BOSS, 2]));
    assert!(drain(&mut rx).is_empty());
    aden_lab::handle_boss_unlock(&mut world, 1, &body(&[BOSS]));
    assert_eq!(
        ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_UNLOCK_BOSS).unwrap(),
        [&BOSS.to_le_bytes()[..], &[0]].concat()
    );

    lab_mut(&mut world)
        .confirmed
        .entry(BOSS)
        .or_default()
        .entry(5)
        .or_default()
        .insert(1, 7);
    aden_lab::handle_boss_info(&mut world, 1, &body(&[BOSS]));
    let out = drain(&mut rx);
    let subs: Vec<i16> = out
        .iter()
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect();
    assert_eq!(
        subs,
        [
            opcodes::EX_ADENLAB_TRANSCEND_PROB,
            opcodes::EX_ADENLAB_BOSS_INFO
        ]
    );
    assert_eq!(
        ints(&ex_body(&out, opcodes::EX_ADENLAB_TRANSCEND_PROB).unwrap()),
        [BOSS, 3, 400, 200, 100]
    );
    assert_eq!(
        ints(&ex_body(&out, opcodes::EX_ADENLAB_BOSS_INFO).unwrap()),
        [BOSS, 1, 0, 0, 0, 1, 5, 1, 7]
    );

    // Off: refused.
    world.cfg.aden_laboratory.enabled = false;
    aden_lab::handle_boss_info(&mut world, 1, &body(&[BOSS]));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::THE_FUNCTION_IS_UNAVAILABLE));
    assert!(aden_lab::rows(&world, PLAYER).is_empty());
}

/// `AdminAdenLab`: whole-line `equalsIgnoreCase` for the plain commands,
/// `setmax`'s two-part split and `Byte.parseByte`, the maxed-out refusal, and
/// `reset` wiping the progress and its skills before the illegal-action kick.
#[test]
fn the_admin_commands_follow_java() {
    let (mut world, mut rx) = lab_world();
    aden_lab::on_enter_world(&mut world, PLAYER);
    let mut gm_rx = ingame_player_access(&mut world, 2, 4202, 100);
    drain(&mut rx);
    let gm = |world: &mut World, cmd: &str| {
        crate::game_loop::admin::use_admin_command(world, 2, cmd, false);
    };
    let texts = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<String> {
        drain(rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect()
    };

    gm(&mut world, "admin_adenlab_setmax 1");
    assert_eq!(
        texts(&mut gm_rx),
        vec!["You need to have selected a player."]
    );
    world.objects.add_components(
        &4202,
        crate::model::components::combat::TargetRef(Some(PLAYER)),
    );
    drain(&mut gm_rx);

    gm(&mut world, "admin_adenlab_setmax");
    assert_eq!(
        texts(&mut gm_rx),
        vec![
            "Aden Lab `setMax` admin command usage: //adenlab_setmax [BOSS_ID]",
            " Example: //adenlab_setmax 1"
        ]
    );
    gm(&mut world, "admin_adenlab_setmax x");
    assert_eq!(
        texts(&mut gm_rx),
        vec![
            "Exception during execution of  'admin_adenlab_setmax x': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );
    gm(&mut world, "admin_adenlab_setmax 200");
    assert_eq!(
        texts(&mut gm_rx),
        vec![
            "Exception during execution of  'admin_adenlab_setmax 200': java.lang.NumberFormatException: Value out of range. Value:\"200\" Radix:10"
        ]
    );

    gm(&mut world, "admin_adenlab_setmax 1");
    assert!(texts(&mut gm_rx).is_empty());
    assert_eq!(lab(&world).unlocked_page[&BOSS], 25);
    assert_eq!(lab(&world).transcend_level[&BOSS], 3);
    assert_eq!(lab(&world).confirmed[&BOSS][&16][&1], 50);
    assert_eq!(option_skill(&world, 85726), Some(3));
    assert!(ex_body(&drain(&mut rx), opcodes::EX_ADENLAB_BOSS_INFO).is_some());
    gm(&mut world, "admin_adenlab_setmax 1");
    assert_eq!(
        texts(&mut gm_rx),
        vec!["Your target's Aden Lab progression is already maxed out."]
    );

    // Anything after a plain command's name: not `equalsIgnoreCase`.
    gm(&mut world, "admin_adenlab_reset 5");
    assert_eq!(lab(&world).unlocked_page[&BOSS], 25);

    gm(&mut world, "admin_adenlab_reset");
    assert_eq!(lab(&world).unlocked_page[&BOSS], 1);
    assert_eq!(lab(&world).transcend_level[&BOSS], 0);
    assert!(lab(&world).confirmed.is_empty());
    assert_eq!(option_skill(&world, 85726), None);
    assert_eq!(
        option_skill(&world, 85701),
        None,
        "the page-1 skill goes too"
    );
    assert_eq!(lab_cp(&world), 0);
    let out = drain(&mut rx);
    assert!(ex_body(&out, opcodes::EX_ADENLAB_BOSS_INFO).is_some());
    assert!(
        out.iter()
            .filter_map(|p| system_message_text(p))
            .any(|t| t == "You will be kicked for illegal action, GM informed.")
    );

    gm(&mut world, "admin_adenlab_reload");
    assert!(texts(&mut gm_rx).contains(&"Reloading Aden Laboratory data...".to_string()));
}
