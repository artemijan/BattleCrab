use super::ertheia_tests::npc_log_counts;
use super::*;
use crate::game_loop::quests;
use crate::game_loop::testutils::story::{
    MATE, PLAYER, SPOT, give_quest, kill, mate_on, npc_here, ti_world,
};
use network::server_packets::quest_sounds;

const Q462: &str = "Q00462_StuffedAncientHeroes";
const Q466: &str = "Q00466_PlacingMySmallPower";
const Q665: &str = "Q00665_BasicTrainingForHunterGuildMember";
const Q181: &str = "Q00181_DevilsStrikeBackAdventOfBalok";
const Q10355: &str = "Q10355_BlacksmithsSoul1";
const Q10568: &str = "Q10568_KamaelsTechnologicalAdvancement";
const Q10594: &str = "Q10594_FergasonsScheme";
const Q10814: &str = "Q10814_BefittingOfTheStatus";
const Q10874: &str = "Q10874_AgainstTheNewEnemy";

/// Isadora is a boss of 665 alone, so no other script draws a roll before its
/// one.
fn isadora_falls(world: &mut World, roll: i32) {
    const ISADORA: i32 = 25877;
    let boss = npc_here(world, ISADORA);
    world.force_rolls([roll]);
    quests::dispatch::notify_kill(world, PLAYER, boss, ISADORA, false);
    world.clear_forced_rolls();
}

fn sounds(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<String> {
    sound_names(&drain(rx))
}

fn heard(sounds: &[String], sound: &str) -> bool {
    sounds.iter().any(|s| s == sound)
}

fn log_lists(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain_ex(rx, server_packets::opcodes::EX_QUEST_NPC_LOG_LIST).len()
}

#[test]
fn q665_one_draw_over_both_missions_in_range() {
    // (the mate's distance, the roll, the mate's count, the player's cond)
    for (off, roll, count, cond) in [(100, 3, 1, 2), (100, 0, 0, 4), (5000, 2, 0, 4)] {
        let label = format!("{off} off, roll {roll}");
        let (mut world, _rx) = ti_world(85);
        give_quest(&mut world, PLAYER, Q665, "2");
        mate_on(&mut world, Q665, 3, off);
        isadora_falls(&mut world, roll);
        let ghosts = quest_var_int(&world, MATE, Q665, "AncientGhosts");
        assert_eq!(ghosts, count, "{label}");
        assert_eq!(quest_cond(&world, PLAYER, Q665), Some(cond), "{label}");
        assert_eq!(
            quest_cond(&world, MATE, Q665),
            Some(3),
            "{label}: one of two"
        );
    }
}

#[test]
fn a_boss_counts_for_the_party_in_range() {
    const APHERUS: i32 = 25775;
    const DARK_RIDER: i32 = 26102;
    for (quest, level, boss) in [
        ("Q10312_AbandonedGodsCreature", 90, APHERUS),
        ("Q00760_BlockTheExit", 99, DARK_RIDER),
    ] {
        for (off, mates) in [(100, 2), (5000, 1), (20_000, 1)] {
            let (mut world, _rx) = ti_world(level);
            give_quest(&mut world, PLAYER, quest, "1");
            mate_on(&mut world, quest, 1, off);
            kill(&mut world, boss);
            assert_eq!(quest_cond(&world, PLAYER, quest), Some(2), "{quest}");
            assert_eq!(
                quest_cond(&world, MATE, quest),
                Some(mates),
                "{quest}: a mate {off} away"
            );
        }
    }
}

#[test]
fn the_party_range_leaves_the_height_out() {
    // (quest, level, cond, boss, its item, cond after the kill)
    for (quest, level, cond, boss, item, after) in [
        (
            "Q10501_ZakenEmbroideredSoulCloak",
            80,
            "1",
            29181,
            Some(21722),
            1,
        ),
        ("Q00455_WingsOfSand", 85, "1", 25718, Some(17250), 2),
        ("Q00902_ReclaimOurEra", 80, "2", 25309, Some(21997), 5),
        (
            "Q00459_TheVillainOfTheUndergroundMineTeredor",
            85,
            "1",
            25785,
            None,
            2,
        ),
    ] {
        for (label, spot, counted) in [
            ("beside", (SPOT.0 - 5_000, SPOT.1, SPOT.2), false),
            ("above", (SPOT.0, SPOT.1, SPOT.2 + 5_000), true),
        ] {
            let (mut world, _rx) = ti_world(level);
            world.cfg.character.alt_party_range = 1500;
            give_quest(&mut world, PLAYER, quest, cond);
            let boss_here = npc_here(&mut world, boss);
            set_position(&mut world, PLAYER, spot);
            world.force_rolls([0; 1000]);
            quests::notify_kill(&mut world, PLAYER, boss_here, boss, false);
            world.clear_forced_rolls();
            if let Some(item) = item {
                let got = item_count(&world, PLAYER, item);
                assert_eq!(got > 0, counted, "{quest} {label}: {got} of {item}");
            }
            let cond: i32 = cond.parse().unwrap();
            assert_eq!(
                quest_cond(&world, PLAYER, quest),
                Some(if counted { after } else { cond }),
                "{quest} {label}"
            );
        }
    }
}

#[test]
fn q462_champions_two_to_ten_are_silent() {
    let (mut world, mut rx) = ti_world(95);
    give_quest(&mut world, PLAYER, Q462, "1");
    drain(&mut rx);
    kill(&mut world, 25760);
    assert!(heard(&sounds(&mut rx), quest_sounds::MIDDLE));
    for _ in 2..=10 {
        kill(&mut world, 25760);
        let played = sounds(&mut rx);
        assert!(!heard(&played, quest_sounds::MIDDLE), "{played:?}");
        assert!(!heard(&played, quest_sounds::ITEMGET), "{played:?}");
    }
    assert_eq!(quest_cond(&world, PLAYER, Q462), Some(3));
    kill(&mut world, 25760);
    assert!(heard(&sounds(&mut rx), quest_sounds::ITEMGET));
    assert_eq!(quest_var_int(&world, PLAYER, Q462, "KillCount"), 11);
}

#[test]
fn q466_the_tonics_move_on_quietly() {
    let (mut world, mut rx) = ti_world(90);
    let noeti = npc_here(&mut world, 32895);
    give_quest(&mut world, PLAYER, Q466, "4");
    {
        let script = world.quests.by_name(Q466).expect("registered").clone();
        let mut ctx = quests::QuestCtx::outside_event(&mut world, 1, PLAYER, script);
        ctx.give_items(17596, 5);
    }
    drain(&mut rx);
    talk(&mut world, noeti, Q466);
    assert_eq!(quest_cond(&world, PLAYER, Q466), Some(5));
    assert!(!heard(&sounds(&mut rx), quest_sounds::MIDDLE));
}

fn spawn_away(world: &mut World, npc_id: i32, distance: i32) -> i32 {
    let (x, y, z) = SPOT;
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + distance, y, z, 0).expect("spawned")
}

#[test]
fn q645_kill_far_from_the_monster_does_not_count() {
    let batur_falls = |world: &mut World, batur| {
        world.force_rolls([0]);
        quests::notify_kill(world, PLAYER, batur, 22703, false);
        world.clear_forced_rolls();
    };
    let (mut world, _rx) = ti_world(80);
    give_quest(&mut world, PLAYER, "Q00645_GhostsOfBatur", "1");
    let far = spawn_away(&mut world, 22703, 4000);
    batur_falls(&mut world, far);
    assert_eq!(item_count(&world, PLAYER, 46434), 0);

    let near = npc_here(&mut world, 22703);
    batur_falls(&mut world, near);
    assert_eq!(item_count(&world, PLAYER, 46434), 1);
}

#[test]
fn q386_the_killer_far_off_still_gets_the_ore() {
    let (mut world, _rx) = ti_world(60);
    give_quest(&mut world, PLAYER, "Q00386_StolenDignity", "1");
    let prefect = spawn_away(&mut world, 21116, 5000);
    world.force_rolls([0, 0, 0, 0]);
    quests::notify_kill(&mut world, PLAYER, prefect, 21116, false);
    assert!(
        item_count(&world, PLAYER, 6363) >= 1,
        "an ore for the killer"
    );
}

#[test]
fn dimensional_warp_credits_one_random_member_per_party_member() {
    const PART_1: &str = "Q10801_TheDimensionalWarpPart1";
    const BUGBEAR: i32 = 23465;
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, PART_1, "1");
    mate_on(&mut world, PART_1, 1, 0);
    set_level(&mut world, MATE, 99);
    let mob = npc_here(&mut world, BUGBEAR);
    // Run 1 (member A): candidates [A, A, A, B], roll 0 gives A. Run 2 (member
    // B): candidates [B, B, B, A], roll 3 gives A.
    world.force_rolls([0, 3]);
    quests::notify_kill(&mut world, PLAYER, mob, BUGBEAR, false);
    let first = crate::game_loop::party::party_members(&world, PLAYER).unwrap()[0];
    let other = if first == PLAYER { MATE } else { PLAYER };
    let var = format!("killed_{BUGBEAR}");
    assert_eq!(quest_var_int(&world, first, PART_1, &var), 2);
    assert_eq!(quest_var_int(&world, other, PART_1, &var), 0);
}

#[test]
fn q10371_count_sound_goes_to_the_killer() {
    const Q10371: &str = "Q10371_GraspThyPower";
    let (mut world, mut rx) = ti_world(78);
    let mut rx2 = ingame_player(&mut world, 2, MATE, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, MATE, 78);
    give_quest(&mut world, MATE, Q10371, "1");
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    let mob = npc_here(&mut world, 23181);
    drain(&mut rx);
    drain(&mut rx2);
    crate::game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
    assert_eq!(quest_var_int(&world, MATE, Q10371, "23181"), 1);
    assert!(
        sound_names(&drain(&mut rx))
            .iter()
            .any(|s| s == quest_sounds::ITEMGET),
        "the killer hears the count"
    );
    assert!(
        !sound_names(&drain(&mut rx2))
            .iter()
            .any(|s| s == quest_sounds::ITEMGET),
        "the member does not"
    );
}

#[test]
fn the_kill_count_goes_out_once_a_kill() {
    // (quest, level, the kills, what an Embryo hunt lists after the first)
    let hunts: [(&str, i32, &[i32], Option<i32>); 6] = [
        (
            "Q10838_TheReasonForNotBeingAbleToGetOut",
            102,
            &[23506],
            Some(583_811),
        ),
        ("Q10839_BlackbirdsNameValue", 102, &[23512], Some(583_911)),
        ("Q10840_TimeToRecover", 102, &[23512], Some(584_011)),
        ("Q10852_TheMotherTreeRevivalProject", 102, &[23566], None),
        (
            "Q10853_ToWeakenTheGiants",
            100,
            &[26138, 26139, 26140],
            None,
        ),
        ("Q10883_ImmortalHonor", 104, &[26236, 26235], None),
    ];
    for (quest, level, mobs, listed) in hunts {
        let (mut world, mut rx) = ti_world(level);
        give_quest(&mut world, PLAYER, quest, "1");
        if listed.is_some() {
            assert!(quest_log(&mut world, PLAYER, quest).is_empty(), "{quest}");
        }
        drain(&mut rx);
        for &mob in mobs {
            kill(&mut world, mob);
            let last = mobs.len() > 1 && Some(&mob) == mobs.last();
            let lists = if last { 2 } else { 1 };
            assert_eq!(log_lists(&mut rx), lists, "{quest}: {mob}");
            let cond = if last { 2 } else { 1 };
            assert_eq!(quest_cond(&world, PLAYER, quest), Some(cond), "{quest}");
        }
        if let Some(string) = listed {
            assert_eq!(
                quest_log(&mut world, PLAYER, quest),
                [(string, true, 1)],
                "{quest}"
            );
        }
    }
}

#[test]
fn q10568_the_member_who_takes_the_kill_gets_the_list() {
    let (mut world, mut rx) = ti_world(102);
    let mut partner_rx = ingame_player(&mut world, 2, MATE, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, MATE, 102);
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    give_quest(&mut world, MATE, Q10568, "1");
    drain(&mut rx);
    drain(&mut partner_rx);
    kill(&mut world, 23816);
    assert_eq!(quest_var_int(&world, MATE, Q10568, "AncientGhosts"), 1);
    assert_eq!(log_lists(&mut partner_rx), 1);
    assert_eq!(log_lists(&mut rx), 0, "the killer holds no quest");
}

#[test]
fn fergasons_count_is_sent_at_login() {
    let (mut world, mut rx) = ti_world(97);
    give_quest(&mut world, PLAYER, Q10594, "4");
    world
        .comp_mut::<model::components::social::Quests>(PLAYER)
        .0
        .get_mut(Q10594)
        .unwrap()
        .vars
        .insert("KILLED_COUNT".into(), "57".into());
    drain(&mut rx);
    quests::notify_login(&mut world, 1, PLAYER);
    let log = find_ex_opcode(&mut rx, server_packets::opcodes::EX_QUEST_NPC_LOG_LIST)
        .expect("ExQuestNpcLogList");
    assert_eq!(npc_log_counts(&log).len(), 1);
    assert_eq!(npc_log_counts(&log)[0].1, 57);
}

#[test]
fn blacksmiths_soul_counts_the_whole_enchanted_valley() {
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10355, "7");
    kill(&mut world, 23567);
    kill(&mut world, 19600);
    kill(&mut world, 26102);
    kill(&mut world, 23579);
    kill(&mut world, 23566);
    assert_eq!(quest_var_int(&world, PLAYER, Q10355, "KillCount"), 5);
    kill(&mut world, 23584);
    assert_eq!(quest_var_int(&world, PLAYER, Q10355, "KillCount"), 5);
}

#[test]
fn q10874_proofs_ignore_height_and_the_step_waits_for_level_103() {
    const PROOF_OF_QUALIFICATION: i32 = 47839;
    let (mut world, mut rx) = ti_world(102);
    world.cfg.character.alt_party_range = 1500;
    give_quest(&mut world, PLAYER, Q10874, "1");
    give_item(
        &mut world,
        PLAYER,
        0x4783_9000,
        PROOF_OF_QUALIFICATION,
        9_998,
    );
    set_position(&mut world, PLAYER, (SPOT.0, SPOT.1, SPOT.2 + 2_000));
    world.force_rolls([0; 1000]);
    kill(&mut world, 23811);
    assert_eq!(
        item_count(&world, PLAYER, PROOF_OF_QUALIFICATION),
        9_999,
        "the height is not counted"
    );
    kill(&mut world, 23811);
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_QUALIFICATION), 10_000);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10874),
        Some(1),
        "not below level 103"
    );

    set_position(&mut world, PLAYER, SPOT);
    let sporcha = npc_here(&mut world, 34230);
    drain(&mut rx);
    talk(&mut world, sporcha, Q10874);
    assert!(any_html(&mut rx).contains("You have 10.000"));

    set_level(&mut world, PLAYER, 103);
    kill(&mut world, 23811);
    world.clear_forced_rolls();
    assert_eq!(
        item_count(&world, PLAYER, PROOF_OF_QUALIFICATION),
        10_000,
        "no proof past ten thousand"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10874), Some(2));
}

pub(super) fn generous_champions(world: &mut World) {
    world.cfg.champion = data::config::ChampionConfig {
        enable: true,
        rewards_amount: 5.0,
        ..Default::default()
    };
    world.cfg.rates.quest_item_drop_amount_multiplier = 1.0;
}

pub(super) fn kill_as_champion(world: &mut World, mob: i32) {
    world.comp_mut::<data::model::npc::Npc>(mob).champion = true;
    world.force_rolls([0; 1000]);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
    world.clear_forced_rolls();
}

#[test]
fn q10857_map_pieces_take_no_champion_bonus() {
    const SUPERION_MAP_PIECE: i32 = 47191;
    let (mut world, _rx) = ti_world(102);
    generous_champions(&mut world);
    give_quest(&mut world, PLAYER, "Q10857_SecretTeleport", "2");
    let mob = npc_here(&mut world, 23774);
    kill_as_champion(&mut world, mob);
    assert_eq!(item_count(&world, PLAYER, SUPERION_MAP_PIECE), 1);
}

#[test]
fn q10447_the_quest_key_and_the_stray_key() {
    const Q10447: &str = "Q10447_TimingIsEverything";
    const NERVA_ORC_RAIDER: i32 = 23314;
    const NARVAS_PRISON_KEY: i32 = 36665;
    // (the case, a key held, out of range, the rolls, rolls left, keys, cond)
    let cases: [(&str, i64, bool, &[i32], usize, i64, i32); 5] = [
        ("out of range", 0, true, &[0, 0], 2, 0, 1),
        ("the quest key", 0, false, &[100_000], 0, 1, 2),
        ("no key", 0, false, &[100_001, 3], 0, 0, 1),
        ("the stray key", 0, false, &[100_001, 2], 0, 1, 1),
        ("a held key", 1, false, &[999_999], 1, 1, 2),
    ];
    for (label, held, far, rolls, left, keys, cond) in cases {
        let (mut world, _rx) = ti_world(99);
        give_quest(&mut world, PLAYER, Q10447, "1");
        if held > 0 {
            give_item(&mut world, PLAYER, 990_447, NARVAS_PRISON_KEY, held);
        }
        let orc = npc_here(&mut world, NERVA_ORC_RAIDER);
        if far {
            set_position(&mut world, PLAYER, (SPOT.0 + 5000, SPOT.1, SPOT.2));
        }
        world.force_rolls(rolls.iter().copied());
        quests::notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
        assert_eq!(world.forced_rolls_len(), left, "{label}: rolls left");
        let has = item_count(&world, PLAYER, NARVAS_PRISON_KEY);
        assert_eq!(has, keys, "{label}");
        assert_eq!(quest_cond(&world, PLAYER, Q10447), Some(cond), "{label}");
    }
}

#[test]
fn the_last_proof_plays_the_item_sound_and_the_steps() {
    const Q10812: &str = "Q10812_FacingSadness";
    const PROOF_OF_DISPOSAL: i32 = 45871;
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10812, "1");
    give_item(&mut world, PLAYER, 0x4823_0001, PROOF_OF_DISPOSAL, 7_999);
    drain(&mut rx);
    kill(&mut world, 23811);
    assert_eq!(quest_cond(&world, PLAYER, Q10812), Some(2));
    let played = sounds(&mut rx);
    assert!(heard(&played, quest_sounds::ITEMGET), "{played:?}");
    assert!(heard(&played, quest_sounds::MIDDLE), "{played:?}");
}

#[test]
fn the_valakas_call_fragment_sounds_and_needs_the_same_instance() {
    const Q906: &str = "Q00906_TheCallOfValakas";
    const LAVASAURUS_ALPHA: i32 = 29029;
    const FRAGMENT: i32 = 21993;
    let (mut world, mut rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q906, "1");
    world
        .objects
        .add_components(&PLAYER, data::model::components::space::InstanceId(77));
    kill(&mut world, LAVASAURUS_ALPHA);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 0, "another instance");
    assert_eq!(quest_cond(&world, PLAYER, Q906), Some(1));

    world
        .objects
        .add_components(&PLAYER, data::model::components::space::InstanceId(0));
    drain(&mut rx);
    kill(&mut world, LAVASAURUS_ALPHA);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q906), Some(2));
    let played = sounds(&mut rx);
    assert!(heard(&played, quest_sounds::ITEMGET), "{played:?}");
}

#[test]
fn kelbim_gives_a_piece_at_every_kill_while_the_quest_is_on() {
    const Q10841: &str = "Q10841_DeepInsideAteliaFortress";
    const KELBIM: i32 = 26124;
    const PIECE: i32 = 46144;
    let (mut world, _rx) = ti_world(101);
    give_quest(&mut world, PLAYER, Q10841, "1");
    kill(&mut world, KELBIM);
    assert_eq!(quest_cond(&world, PLAYER, Q10841), Some(2));
    kill(&mut world, KELBIM);
    assert_eq!(item_count(&world, PLAYER, PIECE), 2);
}

#[test]
fn q10814_an_accessory_handed_in_makes_no_step_sound() {
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10814, "1");
    give_item(&mut world, PLAYER, 0x4783_9003, 6844, 1);
    let galladucci = npc_here(&mut world, 30097);
    drain(&mut rx);
    event(&mut world, galladucci, Q10814, "insertItem_6844");
    assert_eq!(quest_cond(&world, PLAYER, Q10814), Some(2));
    assert_eq!(item_count(&world, PLAYER, 6844), 0);
    let played = sounds(&mut rx);
    assert!(!heard(&played, quest_sounds::MIDDLE), "{played:?}");
}

#[test]
fn q181_contract_and_reward_play_the_item_sound() {
    let (mut world, mut rx) = ti_world(97);
    give_quest(&mut world, PLAYER, Q181, "1");
    drain(&mut rx);
    kill(&mut world, 29218);
    assert_eq!(quest_cond(&world, PLAYER, Q181), Some(2));
    let played = sounds(&mut rx);
    assert!(heard(&played, quest_sounds::ITEMGET), "{played:?}");

    let fioren = npc_here(&mut world, 33044);
    event(&mut world, fioren, Q181, "reward");
    let played = sounds(&mut rx);
    assert!(heard(&played, quest_sounds::ITEMGET), "{played:?}");
    assert!(heard(&played, quest_sounds::FINISH), "{played:?}");
}
