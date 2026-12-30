//! Round 23 backlog: the quests slice.

use super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;
use network::server_packets::quest_sounds;

const NO_QUEST: &str = "You are either not on a quest that involves this NPC";

fn kill_one(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    crate::game_loop::npc::death::npc_do_die(world, mob, PLAYER);
}

/// 10812's last proof plays the item sound and the step's together, as
/// Java's `playSound(ITEMGET)` before `setCond(2, true)`.
#[test]
fn the_last_proof_plays_the_item_sound_and_the_steps() {
    const Q10812: &str = "Q10812_FacingSadness";
    const PROOF_OF_DISPOSAL: i32 = 45871;
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10812, "1");
    give_item(&mut world, PLAYER, 0x4823_0001, PROOF_OF_DISPOSAL, 7_999);
    drain(&mut rx);
    kill_one(&mut world, 23811);
    assert_eq!(quest_cond(&world, PLAYER, Q10812), Some(2));
    let sounds = sound_names(&drain(&mut rx));
    assert!(
        sounds.iter().any(|s| s == quest_sounds::ITEMGET),
        "{sounds:?}"
    );
    assert!(
        sounds.iter().any(|s| s == quest_sounds::MIDDLE),
        "{sounds:?}"
    );
}

/// 906's fragment plays the item sound (Java's `actionForEachPlayer`), and
/// the kill counts only in the dragon's own instance (`checkIfInRange`).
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
    kill_one(&mut world, LAVASAURUS_ALPHA);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 0, "another instance");
    assert_eq!(quest_cond(&world, PLAYER, Q906), Some(1));

    world
        .objects
        .add_components(&PLAYER, data::model::components::space::InstanceId(0));
    drain(&mut rx);
    kill_one(&mut world, LAVASAURUS_ALPHA);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q906), Some(2));
    let sounds = sound_names(&drain(&mut rx));
    assert!(
        sounds.iter().any(|s| s == quest_sounds::ITEMGET),
        "{sounds:?}"
    );
}

/// An accept button pressed again once the quest is under way shows its
/// page (Java's `startQuest` is a no-op past CREATED) and changes nothing.
#[test]
fn a_stale_accept_button_shows_its_page() {
    const Q10398: &str = "Q10398_ASuspiciousBadge";
    let (mut world, mut rx) = ti_world(52);
    give_quest(&mut world, PLAYER, Q10398, "2");
    let andy = npc_here(&mut world, 33845);
    drain(&mut rx);
    event(&mut world, andy, Q10398, "33845-03.html");
    let page = any_html(&mut rx);
    assert!(page.contains("Andy the Patrol"), "{page}");
    assert_eq!(quest_cond(&world, PLAYER, Q10398), Some(2));
}

/// Every Kelbim kill while 10841 is on gives another armor piece.
#[test]
fn kelbim_gives_a_piece_at_every_kill_while_the_quest_is_on() {
    const Q10841: &str = "Q10841_DeepInsideAteliaFortress";
    const KELBIM: i32 = 26124;
    const PIECE: i32 = 46144;
    let (mut world, _rx) = ti_world(101);
    give_quest(&mut world, PLAYER, Q10841, "1");
    kill_one(&mut world, KELBIM);
    assert_eq!(quest_cond(&world, PLAYER, Q10841), Some(2));
    kill_one(&mut world, KELBIM);
    assert_eq!(item_count(&world, PLAYER, PIECE), 2);
}

/// 10388's `addCondMinLevel(…, getNoQuestMsg)` answers a low-level player
/// with the no-quest page, not the quest's own `nolvl.html`.
#[test]
fn conspiracy_behind_door_refuses_low_levels_with_the_no_quest_page() {
    const Q10388: &str = "Q10388_ConspiracyBehindDoor";
    let (mut world, mut rx) = ti_world(90);
    let elia = npc_here(&mut world, 31329);
    drain(&mut rx);
    talk(&mut world, elia, Q10388);
    let page = any_html(&mut rx);
    assert!(page.contains(NO_QUEST), "{page}");
}

/// 149's reward button answers with the reward page even when it does not
/// pay.
#[test]
fn istinas_reward_button_shows_its_page_without_pay() {
    const Q149: &str = "Q00149_PrimalMotherIstina";
    const BRACELET: i32 = 19455;
    let (mut world, mut rx) = ti_world(90);
    give_quest(&mut world, PLAYER, Q149, "1");
    let rumiese = npc_here(&mut world, 33293);
    drain(&mut rx);
    event(&mut world, rumiese, Q149, "reward_9546");
    let page = any_html(&mut rx);
    assert!(page.contains("Officer Limier"), "{page}");
    assert_eq!(item_count(&world, PLAYER, BRACELET), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q149), Some(1));
}

/// 10800's event without a quest state answers with the no-quest page.
#[test]
fn reconnaissance_event_without_a_quest_shows_the_no_quest_page() {
    const Q10800: &str = "Q10800_ReconnaissanceAtDragonValley";
    let (mut world, mut rx) = ti_world(80);
    let namo = npc_here(&mut world, 33973);
    drain(&mut rx);
    event(&mut world, namo, Q10800, "33973-02.htm");
    let page = any_html(&mut rx);
    assert!(page.contains(NO_QUEST), "{page}");
}

/// 468's level refusal names `32892-00a.html`, which the datapack lacks: as in
/// Java a missing page shows nothing, not even the no-quest page.
#[test]
fn mysterious_scent_level_refusal_shows_nothing() {
    const Q468: &str = "Q00468_BeLostInTheMysteriousScent";
    let (mut world, mut rx) = ti_world(85);
    let selina = npc_here(&mut world, 33032);
    let no_quest = ("data/html/noquest.htm", "<html>no quest</html>");
    let refusal = format!("data/scripts/quests/{Q468}/32892-00a.html");
    let mut answer = |files: &[(&str, &str)]| {
        super::misc_tests::with_datapack_root("scent", files, |root| {
            world.data.root = root.to_string();
            drain(&mut rx);
            talk(&mut world, selina, Q468);
            any_html(&mut rx)
        })
    };
    assert_eq!(answer(&[no_quest]), "", "the page is missing");
    let too_low = "<html>too low</html>";
    assert_eq!(answer(&[no_quest, (refusal.as_str(), too_low)]), too_low);
}
