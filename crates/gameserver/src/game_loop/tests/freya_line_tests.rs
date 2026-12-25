//! Level 82: Rafforty's line to Freya (10283–10285) with Jinia's hideouts,
//! the Mithril Mine and the Ice Queen's Castle, the fight with Freya and its
//! two quests (10286, 10287), and Fade to Black (10289).

use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, complete, kill, ti_world};
use super::*;
use data::model::components::space::InMovie;
use game_loop::space::instances;

const ADENA: i32 = 57;
const RAFFORTY: i32 = 32020;
const JINIA: i32 = 32760;
const Q115: &str = "Q00115_TheOtherSideOfTruth";
const Q10283: &str = "Q10283_RequestOfIceMerchant";
const Q10284: &str = "Q10284_AcquisitionOfDivineSword";
const Q10285: &str = "Q10285_MeetingSirra";
const Q10286: &str = "Q10286_ReunionWithSirra";
const Q10287: &str = "Q10287_StoryOfThoseLeft";
const BATTLE: &str = "IceQueensCastleBattle";
const Q10288: &str = "Q10288_SecretMission";
const Q10289: &str = "Q10289_FadeToBlack";

/// A new NPC wherever the player now stands.
pub(super) fn beside(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = at(world, PLAYER);
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + 30, y, z, 0).expect("spawned")
}

pub(super) fn stand_by(world: &mut World, npc: i32) {
    let (x, y, z) = at(world, npc);
    game_loop::death::teleport_player(world, PLAYER, x + 30, y, z);
    game_loop::death::handle_appearing(world, 1);
}

pub(super) fn seconds(world: &mut World, s: u64) {
    advance_ticks(world, data::model::ticks::ms_to_ticks(s * 1000));
}

/// The player's instance, 0 outside.
pub(super) fn inside(world: &World) -> i32 {
    game_loop::helpers::instance_of(world, PLAYER)
}

/// The live NPCs of `npc_id` in the player's instance.
pub(super) fn inner(world: &World, npc_id: i32) -> Vec<i32> {
    let Some(instance) = world.instances.get(inside(world)) else {
        return Vec::new();
    };
    let mut npcs: Vec<i32> = instance
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            game_loop::npc::npc_id_of(world, o) == Some(npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&o)
                    .is_some_and(|v| !v.dead)
        })
        .collect();
    npcs.sort_unstable();
    npcs
}

/// Walks up to the instance's `npc_id` and opens `script` there.
pub(super) fn inner_talk(world: &mut World, npc_id: i32, script: &str) -> i32 {
    let npc = inner(world, npc_id)[0];
    stand_by(world, npc);
    talk(world, npc, script);
    npc
}

/// Rafforty, Kier's sculpture, Jinia. F176, F207.
#[test]
fn q10283_request_of_ice_merchant() {
    let (mut world, _rx) = ti_world(82);
    let rafforty = beside(&mut world, RAFFORTY);
    let kier = beside(&mut world, 32022);
    created(&mut world, Q10283);
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(0), "F176: 115");
    complete(&mut world, Q115);
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(0), "F207");
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(2));

    event(&mut world, kier, Q10283, "spawn");
    event(&mut world, kier, Q10283, "spawn");
    let jinia = npcs_of(&mut world, JINIA);
    assert_eq!(jinia.len(), 1, "one Jinia at a time");
    let jinia = jinia[0];
    stand_by(&mut world, jinia);
    talk(&mut world, jinia, Q10283);
    event(&mut world, jinia, Q10283, "32760-04.html");
    assert!(quest_completed(&world, PLAYER, Q10283));
    assert_eq!(item_count(&world, PLAYER, ADENA), 190_000);
    event(&mut world, jinia, Q10283, "32760-04.html");
    assert_eq!(item_count(&world, PLAYER, ADENA), 190_000, "F207: once");
    assert_eq!(npcs_of(&mut world, JINIA).len(), 1, "F207: she walks off");

    // F207: the sculpture is free again as soon as she has answered.
    created(&mut world, Q10283);
    set_level(&mut world, PLAYER, 82);
    stand_by(&mut world, rafforty);
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    stand_by(&mut world, kier);
    event(&mut world, kier, Q10283, "spawn");
    assert_eq!(npcs_of(&mut world, JINIA).len(), 2);
    seconds(&mut world, 6);
    assert_eq!(npcs_of(&mut world, JINIA).len(), 1, "the first is gone");
}

/// Starts 10284 and tells Jinia's three stories in hideout 1.
pub(super) fn to_the_mine(world: &mut World) {
    complete(world, Q10283);
    let rafforty = beside(world, RAFFORTY);
    talk(world, rafforty, Q10284);
    event(world, rafforty, Q10284, "32020-02.html");
    talk(world, rafforty, "JiniaGuildHideout1");
    assert_ne!(inside(world), 0, "in the hideout");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(2));
    let jinia = inner_talk(world, JINIA, Q10284);
    event(world, jinia, Q10284, "32760-07.html");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(2), "stories first");
    event(world, jinia, Q10284, "32760-02c.html");

    // F207: leaving closes the hideout; the player may come back, and the
    // story told stays told.
    instances::exit(world, PLAYER);
    seconds(world, 2);
    assert_eq!(inside(world), 0);
    stand_by(world, rafforty);
    talk(world, rafforty, "JiniaGuildHideout1");
    assert_ne!(inside(world), 0, "F207: back in at cond 2");
    let jinia = inner_talk(world, JINIA, Q10284);
    for page in ["32760-03c.html", "32760-04c.html", "32760-07.html"] {
        event(world, jinia, Q10284, page);
    }
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(3));
    assert_eq!(inside(world), 0, "Jinia shows the player out");
}

/// Krun's way into the mine, and the antidote for Kegor.
pub(super) fn feed_kegor(world: &mut World) -> i32 {
    let krun = beside(world, 32653);
    talk(world, krun, "MithrilMine");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(4));
    assert_eq!(item_count(world, PLAYER, 15514), 1);
    let kegor = inner_talk(world, 18846, "MithrilMine");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(5));
    assert_eq!(item_count(world, PLAYER, 15514), 0);
    kegor
}

fn attackers(world: &World) -> Vec<i32> {
    inner(world, 22766)
        .into_iter()
        .filter(|o| {
            world
                .objects
                .get_component::<model::npc::Npc>(o)
                .is_some_and(|n| n.script_value == 1)
        })
        .collect()
}

/// Three stories, the mine, five millipedes, Kegor's reward. F176, F207.
#[test]
fn q10284_acquisition_of_divine_sword() {
    let (mut world, mut rx) = ti_world(82);
    world.cfg.general.instance_finish_time_min = 5;
    let rafforty = beside(&mut world, RAFFORTY);
    created(&mut world, Q10284);
    event(&mut world, rafforty, Q10284, "32020-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(0), "F176: 10283");
    talk(&mut world, rafforty, "JiniaGuildHideout1");
    assert_eq!(inside(&world), 0, "no quest, no hideout");

    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    drain(&mut rx);
    let mut killed = 0;
    for _ in 0..40 {
        advance_ticks(&mut world, 1);
        if !attackers(&world).is_empty() {
            break;
        }
    }
    for mob in attackers(&world) {
        // F207: Kegor's own kill counts too.
        let killer = if killed == 0 { kegor } else { PLAYER };
        game_loop::npc::death::npc_do_die(&mut world, mob, killer);
        killed += 1;
    }
    assert_eq!(killed, 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(6), "F207");
    seconds(&mut world, 4);
    assert!(says(&drain(&mut rx), 1801099), "Kegor's thanks");
    stand_by(&mut world, kegor);
    game_loop::quests::dispatch::notify_first_talk(&mut world, 1, PLAYER, kegor, 18846);
    assert!(quest_completed(&world, PLAYER, Q10284));
    assert_eq!(item_count(&world, PLAYER, ADENA), 296_425);
    assert_eq!(inside(&world), 0, "out of the mine");
}

/// Kegor's death closes the mine; Krun gives another antidote.
#[test]
fn the_mithril_mine_closes_when_kegor_falls() {
    let (mut world, mut rx) = ti_world(82);
    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    // Someone on the same ground outside the mine hears nothing of it.
    let (x, y, z) = at(&world, kegor);
    let mut outsider = ingame_player(&mut world, 2, PLAYER + 1, x, y, z);
    drain(&mut outsider);
    drain(&mut rx);
    let mob = inner(&world, 22766)[0];
    game_loop::npc::death::npc_do_die(&mut world, kegor, mob);
    assert!(says(&drain(&mut rx), 1801098), "his last line");
    assert!(!says(&drain(&mut outsider), 1801098), "kept inside");
    seconds(&mut world, 62);
    assert_eq!(inside(&world), 0, "closed after a minute");
    feed_kegor(&mut world);
}

/// The hideout talk, the steward, the castle. F207: Sirra again after a
/// break, and the castle only for the quest.
#[test]
fn q10285_meeting_sirra() {
    let (mut world, mut rx) = ti_world(82);
    complete(&mut world, Q10284);
    let gate = beside(&mut world, 32781);
    talk(&mut world, gate, "IceQueensCastle");
    assert_eq!(inside(&world), 0, "F207: no quest, no castle");

    let rafforty = beside(&mut world, RAFFORTY);
    talk(&mut world, rafforty, Q10285);
    event(&mut world, rafforty, Q10285, "32020-03.htm");
    talk(&mut world, rafforty, "JiniaGuildHideout2");
    let jinia = inner_talk(&mut world, JINIA, Q10285);
    event(&mut world, jinia, Q10285, "32760-02.html");
    let kegor = inner_talk(&mut world, 32761, Q10285);
    event(&mut world, kegor, Q10285, "32761-02.html");
    stand_by(&mut world, jinia);
    event(&mut world, jinia, Q10285, "32760-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(5));
    assert_eq!(inner(&world, 32762).len(), 1, "Sirra");

    instances::exit(&mut world, PLAYER);
    seconds(&mut world, 2);
    stand_by(&mut world, rafforty);
    talk(&mut world, rafforty, "JiniaGuildHideout2");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(5), "F207: kept");
    assert_eq!(inner(&world, 32762).len(), 1, "F207: Sirra is back");
    let sirra = inner_talk(&mut world, 32762, Q10285);
    event(&mut world, sirra, Q10285, "32762-08.html");
    assert!(inner(&world, 32762).is_empty());
    let jinia = inner_talk(&mut world, JINIA, Q10285);
    event(&mut world, jinia, Q10285, "32760-12.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(7));
    event(&mut world, jinia, Q10285, "32760-13.html");
    assert_ne!(inside(&world), 0, "F208: the page has a button yet");
    event(&mut world, jinia, Q10285, "32760-14.html");
    assert_eq!(inside(&world), 0);
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (113793, -109342), "outside the castle");

    let steward = beside(&mut world, 32029);
    talk(&mut world, steward, Q10285);
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(8));
    event(&mut world, steward, Q10285, "TELEPORT");
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (103045, -124361));

    let gate = beside(&mut world, 32781);
    talk(&mut world, gate, "IceQueensCastle");
    assert_ne!(inside(&world), 0, "in the castle");
    assert_eq!(inner(&world, 18847).len(), 1, "Freya");
    let soldier = inner(&world, 18848)[0];
    drain(&mut rx);
    stand_by(&mut world, soldier);
    game_loop::quests::dispatch::handle_creature_see_sweep(&mut world);
    assert!(says(&drain(&mut rx), 1801096), "the soldier's blessing");
    let aggro = world
        .objects
        .get_component::<model::npc::AggroList>(&soldier)
        .unwrap();
    assert!(!aggro.0.is_empty(), "he turns on the knights");

    // Freya walks in, casts and is beaten; the player is kept alive. Topping
    // HP up once a second is not enough: a second's hits can add up to more
    // than the player has.
    world.objects.add_components(
        &PLAYER,
        model::components::player::AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    let mut heard = false;
    let mut movie = false;
    for _ in 0..230 {
        advance_world(&mut world, data::model::ticks::ms_to_ticks(1000));
        heard |= says(&drain(&mut rx), 1801125);
        movie |= world.objects.has_component::<InMovie>(&PLAYER);
        assert!(inside(&world) != 0 || movie, "still in the castle");
    }
    assert!(heard, "Freya's line");
    assert!(movie, "the defeat");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(10));
    assert_eq!(inside(&world), 0);

    let rafforty = beside(&mut world, RAFFORTY);
    talk(&mut world, rafforty, Q10285);
    assert!(quest_completed(&world, PLAYER, Q10285));
    assert_eq!(item_count(&world, PLAYER, ADENA), 283_425);
}

/// The steward's own teleport and Jinia's one Frozen Core.
#[test]
fn the_steward_and_jinia_at_the_gate() {
    let (mut world, mut rx) = ti_world(81);
    let steward = beside(&mut world, 32029);
    talk(&mut world, steward, "FreyasSteward");
    assert!(any_html(&mut rx).contains("beyond you"));
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, steward, "FreyasSteward");
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (103045, -124361));
    let jinia = beside(&mut world, 32781);
    event(&mut world, jinia, "Jinia", "check");
    event(&mut world, jinia, "Jinia", "check");
    assert_eq!(item_count(&world, PLAYER, 15470), 1);
    assert_eq!(item_count(&world, PLAYER, 15469), 0);
}

fn fade_to_black(world: &mut World) -> i32 {
    complete(world, Q10288);
    let greymore = beside(world, 32757);
    talk(world, greymore, Q10289);
    event(world, greymore, Q10289, "32757-03.htm");
    assert_eq!(quest_cond(world, PLAYER, Q10289), Some(1));
    greymore
}

/// Alone the mark is the player's. F207: each button gives the recipe its
/// page names.
#[test]
fn q10289_gives_the_recipe_named() {
    for (choice, recipe, adena) in [
        ("14", 15778, 0),
        ("24", 15788, 505_100),
        ("28", 15812, 563_860),
        ("30", 15814, 454_240),
    ] {
        let (mut world, _rx) = ti_world(82);
        let greymore = fade_to_black(&mut world);
        event(&mut world, greymore, Q10289, choice);
        assert_eq!(item_count(&world, PLAYER, recipe), 0, "no mark yet");
        kill(&mut world, 25701);
        assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(3));
        event(&mut world, greymore, Q10289, choice);
        assert_eq!(item_count(&world, PLAYER, recipe), 1, "{choice}");
        assert_eq!(item_count(&world, PLAYER, ADENA), adena, "{choice}");
        assert!(quest_completed(&world, PLAYER, Q10289));
    }
}

/// F207: the unlucky member's Darkness mark does not end the hunt.
#[test]
fn q10289_darkness_then_splendor() {
    let (mut world, _rx) = ti_world(82);
    let mate = PLAYER + 1;
    let _mate_rx = ingame_player(&mut world, 2, mate, -114500, 255000, -1440);
    make_party(&mut world, &[PLAYER, mate], LootRule::FindersKeepers);
    created(&mut world, Q10289);
    let greymore = beside(&mut world, 32757);
    event(&mut world, greymore, Q10289, "32757-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(0), "F176: 10288");
    let _ = fade_to_black(&mut world);
    let anays = beside(&mut world, 25701);
    for (lucky, cond) in [(1, 2), (0, 3)] {
        world.force_rolls([0, lucky]); // the pick, then the lucky member
        game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, anays, 25701, false);
        assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(cond));
    }
    assert_eq!(item_count(&world, PLAYER, 15528), 1);
    assert_eq!(item_count(&world, PLAYER, 15527), 1);
}

fn first_page(world: &mut World, rx: &mut Outbox, npc: i32, npc_id: i32) -> String {
    drain(rx);
    game_loop::quests::dispatch::notify_first_talk(world, 1, PLAYER, npc, npc_id);
    any_html(rx)
}

/// The hideout talk with Jinia and Sirra, up to cond 5. F176, F208.
#[test]
fn q10286_the_hideout() {
    let (mut world, _rx) = ti_world(82);
    let rafforty = beside(&mut world, RAFFORTY);
    created(&mut world, Q10286);
    event(&mut world, rafforty, Q10286, "32020-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(0), "F176: 10285");
    complete(&mut world, Q10285);
    event(&mut world, rafforty, Q10286, "32020-02.htm");
    talk(&mut world, rafforty, "JiniaGuildHideout3");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(2));
    let jinia = inner_talk(&mut world, JINIA, Q10286);
    event(&mut world, jinia, Q10286, "32760-05.html");
    event(&mut world, jinia, Q10286, "32760-05.html");
    assert_eq!(inner(&world, 32762).len(), 1, "one Sirra");

    instances::exit(&mut world, PLAYER);
    seconds(&mut world, 2);
    stand_by(&mut world, rafforty);
    talk(&mut world, rafforty, "JiniaGuildHideout3");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(3), "F208: kept");
    let sirra = inner_talk(&mut world, 32762, Q10286);
    event(&mut world, sirra, Q10286, "32762-04.html");
    assert_eq!(item_count(&world, PLAYER, 15470), 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(4));
    let jinia = inner_talk(&mut world, JINIA, Q10286);
    event(&mut world, jinia, Q10286, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(5), "F208");
    event(&mut world, jinia, Q10286, "32760-08.html");
    assert_eq!(inside(&world), 0);
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (113793, -109342), "outside the castle");
}

/// Jinia, Kegor, Jinia, and one scroll. F176, F208.
#[test]
fn q10287_story_of_those_left() {
    let (mut world, _rx) = ti_world(82);
    let rafforty = beside(&mut world, RAFFORTY);
    created(&mut world, Q10287);
    event(&mut world, rafforty, Q10287, "32020-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10287), Some(0), "F176: 10286");
    complete(&mut world, Q10286);
    event(&mut world, rafforty, Q10287, "32020-02.htm");
    event(&mut world, rafforty, Q10287, "10549");
    assert_eq!(item_count(&world, PLAYER, 10549), 0, "not yet");
    talk(&mut world, rafforty, "JiniaGuildHideout4");
    let jinia = inner_talk(&mut world, JINIA, Q10287);
    event(&mut world, jinia, Q10287, "32760-03.html");
    let kegor = inner_talk(&mut world, 32761, Q10287);
    event(&mut world, kegor, Q10287, "32761-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10287), Some(4));
    let jinia = inner_talk(&mut world, JINIA, Q10287);
    assert_eq!(quest_cond(&world, PLAYER, Q10287), Some(5));
    event(&mut world, jinia, Q10287, "32760-06.html");
    assert_eq!(inside(&world), 0, "F208: the button works");
    stand_by(&mut world, rafforty);
    event(&mut world, rafforty, Q10287, "57");
    assert!(!quest_completed(&world, PLAYER, Q10287));
    event(&mut world, rafforty, Q10287, "14219");
    assert_eq!(item_count(&world, PLAYER, 14219), 1);
    assert!(quest_completed(&world, PLAYER, Q10287));
}

type Outbox = tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>;

/// `size` players of 90 in a command channel of two parties at Jinia's gate,
/// each with 10286 at cond 5.
fn raid_at_the_gate(world: &mut World, size: i32) -> (i32, Vec<Outbox>) {
    use game_loop::party::command_channel as cc;
    let gate = beside(world, 32781);
    let (x, y, z) = at(world, PLAYER);
    let mut rxs = Vec::new();
    for i in 1..size {
        rxs.push(ingame_player(world, 1 + i as u32, PLAYER + i, x, y, z));
        set_level(world, PLAYER + i, 90);
    }
    let members: Vec<i32> = (0..size).map(|i| PLAYER + i).collect();
    let (one, two) = members.split_at(3);
    let first = make_party(world, one, LootRule::FindersKeepers);
    let second = make_party(world, two, LootRule::FindersKeepers);
    let channel = cc::create_channel(world, PLAYER, first);
    cc::add_party_to_channel(world, channel, second);
    for i in 0..size {
        at_the_castle(world, PLAYER + i);
    }
    (gate, rxs)
}

fn at_the_castle(world: &mut World, oid: i32) {
    let script = world.quests.by_name(Q10286).unwrap().clone();
    let client = game_loop::helpers::client_for_player(world, oid).unwrap();
    let mut qs = game_loop::quests::QuestCtx::outside_event(world, client, oid, script);
    qs.ensure_qs();
    qs.start_quest();
    qs.set_memo_state(2);
    qs.set_cond(5, false);
}

/// Runs `s` seconds with everyone kept alive.
fn fight_on(world: &mut World, s: u64) {
    for _ in 0..s {
        advance_world(world, data::model::ticks::ms_to_ticks(1000));
        for i in 0..14 {
            game_loop::helpers::restore_hp_mp(world, PLAYER + i);
        }
    }
}

/// `PLAYER` takes `npc` down to `share` of its health.
fn hit_to(world: &mut World, npc: i32, share: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&npc).unwrap();
    v.cur_hp = f64::from(v.max_hp) * share + 1.0;
    game_loop::combat::npc_receive_damage(
        world,
        npc,
        PLAYER,
        1.0,
        game_loop::combat::DamageHit::default(),
    );
}

/// In through the door, to stage 1.
fn to_stage_1(world: &mut World, gate: i32, enter: &str) {
    event(world, gate, BATTLE, enter);
    assert_ne!(inside(world), 0, "in the castle");
    let sirra = inner(world, 32762)[0];
    stand_by(world, sirra);
    event(world, sirra, BATTLE, "openDoor");
    fight_on(world, 61);
    stand_by(world, sirra);
    event(world, sirra, BATTLE, "portInside");
    // The stage's wave brings one Glacier (as many as the status); it casts
    // Ice Stone on itself 21.4 s later and dies, and its replacement comes
    // 30–60 s after that on an unpinned roll, so count it as the wave lands.
    let mut glaciers = None;
    for _ in 0..57 {
        fight_on(world, 1);
        if glaciers.is_none() && !inner(world, 18853).is_empty() {
            glaciers = Some(inner(world, 18853).len());
        }
    }
    assert_eq!(glaciers, Some(1), "a Glacier");
    assert_eq!(world.instances.status(inside(world)), 1);
    assert_eq!(inner(world, 29177).len(), 1, "Freya on her throne");
}

/// From stage 1 to the last Freya.
fn to_stage_3(world: &mut World, knight: i32, glakias: i32, last: i32) {
    let throne = inner(world, 29177)[0];
    fight_on(world, 3);
    let felled = inner(world, knight)[0];
    slay(world, PLAYER, felled);
    fight_on(world, 30);
    let (_, y, _) = at(world, throne);
    assert!(y > -115500, "a knight's fall brings her down, {y}");
    hit_to(world, throne, 0.5);
    hit_to(world, throne, 0.01);
    assert!(inner(world, 29177).is_empty(), "she withdraws");
    assert!(inner(world, knight).is_empty(), "and her knights fall");
    fight_on(world, 24);
    assert_eq!(world.instances.status(inside(world)), 2);
    assert_eq!(inner(world, 29178).len(), 1);
    fight_on(world, 60);
    assert_eq!(inner(world, knight).len(), 11, "eight statues and three");
    for knight in inner(world, knight).into_iter().take(10) {
        slay(world, PLAYER, knight);
    }
    fight_on(world, 8);
    let captain = inner(world, glakias)[0];
    slay(world, PLAYER, captain);
    fight_on(world, 83);
    assert_eq!(world.instances.status(inside(world)), 4);
    assert!(inner(world, 29178).is_empty());
    assert_eq!(inner(world, last).len(), 1, "the last Freya");
}

/// The way in: a command channel of seven from 90, its leader, all near.
#[test]
fn the_castle_asks_for_a_raid() {
    let (mut world, mut rx) = ti_world(90);
    let gate = beside(&mut world, 32781);
    drain(&mut rx);
    event(&mut world, gate, BATTLE, "enterEasy");
    assert!(has_system_message(&drain(&mut rx), 2101), "no party");
    let (mut world, mut rx) = ti_world(90);
    let (gate, _rxs) = raid_at_the_gate(&mut world, 7);
    drain(&mut rx);
    event(&mut world, gate, BATTLE, "enterHardcore");
    assert!(
        has_system_message(&drain(&mut rx), 2793),
        "fourteen at least"
    );
    set_level(&mut world, PLAYER + 4, 89);
    event(&mut world, gate, BATTLE, "enterEasy");
    assert!(has_system_message(&drain(&mut rx), 2097), "level 90");
    set_level(&mut world, PLAYER + 4, 90);
    let (x, y, z) = at(&world, PLAYER);
    game_loop::death::teleport_player(&mut world, PLAYER + 5, x + 1500, y, z);
    event(&mut world, gate, BATTLE, "enterEasy");
    assert!(has_system_message(&drain(&mut rx), 2096), "too far");
    game_loop::death::teleport_player(&mut world, PLAYER + 5, x, y, z);
    let cc = *world.command_channels.keys().next().unwrap();
    world.command_channels.get_mut(&cc).unwrap().leader = PLAYER + 3;
    event(&mut world, gate, BATTLE, "enterEasy");
    assert!(
        has_system_message(&drain(&mut rx), 2185),
        "the channel's leader"
    );
    assert_eq!(inside(&world), 0);
    world.command_channels.get_mut(&cc).unwrap().leader = PLAYER;
    event(&mut world, gate, BATTLE, "enterEasy");
    for i in 0..7 {
        assert_ne!(
            game_loop::helpers::instance_of(&world, PLAYER + i),
            0,
            "member {i}"
        );
    }
}

/// The whole easy fight; Kegor strikes Freya down himself, and everyone's
/// quest goes on. F208.
#[test]
fn the_fight_with_freya() {
    let (mut world, mut rx) = ti_world(90);
    world.cfg.general.instance_finish_time_min = 5;
    let (gate, _rxs) = raid_at_the_gate(&mut world, 7);
    let wind_walk = world.data.skill_data.get(1204, 2).unwrap().clone();
    game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &wind_walk);
    assert!(game_loop::skills::abnormal::has_buff(&world, PLAYER, 1204));
    to_stage_1(&mut world, gate, "enterEasy");
    assert!(
        !game_loop::skills::abnormal::has_buff(&world, PLAYER, 1204),
        "the castle strips buffs"
    );
    for i in 0..7 {
        assert_eq!(quest_cond(&world, PLAYER + i, Q10286), Some(6), "F208: {i}");
    }
    fight_on(&mut world, 3);
    assert_eq!(inner(&world, 18855).len(), 11);
    to_stage_3(&mut world, 18855, 25699, 29179);

    let freya = inner(&world, 29179)[0];
    hit_to(&mut world, freya, 0.15);
    // The flag alone: these players never report the end of their teleport.
    let invul = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<model::components::player::AdminFlags>(&oid)
            .is_some_and(|f| f.invul)
    };
    assert!(invul(&world, PLAYER + 2) && invul(&world, freya));
    // F208: a player who leaves now is an ordinary mortal again.
    instances::exit(&mut world, PLAYER + 6);
    fight_on(&mut world, 28);
    assert!(!invul(&world, PLAYER + 2) && !invul(&world, freya));
    assert!(!invul(&world, PLAYER + 6), "F208");
    let kegor = inner(&world, 18851)[0];
    assert!(
        world
            .objects
            .get_component::<model::npc::AggroList>(&kegor)
            .unwrap()
            .0
            .contains_key(&freya),
        "Kegor is after her"
    );
    stand_by(&mut world, kegor);
    assert!(first_page(&mut world, &mut rx, kegor, 18851).is_empty());
    event(&mut world, kegor, BATTLE, "killFreya");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(6), "F208: alive");

    game_loop::npc::death::npc_do_die(&mut world, freya, kegor);
    fight_on(&mut world, 1);
    let kegor = inner(&world, 18851)[0];
    stand_by(&mut world, kegor);
    assert!(first_page(&mut world, &mut rx, kegor, 18851).contains("killFreya"));
    assert!(
        instances::instance_time(&mut world, PLAYER, 139).is_some(),
        "not again before the reset"
    );
    event(&mut world, kegor, BATTLE, "killFreya");
    for i in 0..6 {
        assert_eq!(quest_cond(&world, PLAYER + i, Q10286), Some(7), "{i}");
    }
    fight_on(&mut world, 60);
    assert_eq!(inside(&world), 0);

    let gate = beside(&mut world, 32781);
    talk(&mut world, gate, Q10286);
    assert!(quest_completed(&world, PLAYER, Q10286));
    event(&mut world, gate, BATTLE, "enterEasy");
    assert_eq!(inside(&world), 0, "locked out");
}

/// One blow from above 20% leaves Kegor waiting all the same. F208.
#[test]
fn freya_in_one_blow_still_brings_kegor() {
    let (mut world, _rx) = ti_world(90);
    world.cfg.general.instance_finish_time_min = 5;
    let (gate, _rxs) = raid_at_the_gate(&mut world, 7);
    to_stage_1(&mut world, gate, "enterEasy");
    to_stage_3(&mut world, 18855, 25699, 29179);
    let freya = inner(&world, 29179)[0];
    slay(&mut world, PLAYER, freya);
    fight_on(&mut world, 1);
    assert_eq!(inner(&world, 18851).len(), 1);
    assert!(inner(&world, 18855).is_empty(), "no knights left");
}

/// Freya's blizzard is not lost to another cast of hers. F208.
#[test]
fn freyas_blizzard_waits_for_her() {
    let (mut world, _rx) = ti_world(90);
    let (gate, _rxs) = raid_at_the_gate(&mut world, 7);
    to_stage_1(&mut world, gate, "enterEasy");
    let freya = inner(&world, 29177)[0];
    let cast = |world: &World| {
        world
            .objects
            .get_component::<model::components::combat::Casting>(&freya)
            .map(|c| c.0.skill_id)
    };
    let mut seen = false;
    for _ in 0..70 {
        if cast(&world).is_none() {
            game_loop::npc::cast::cast_skill(&mut world, freya, freya, 6279, 1);
        }
        for _ in 0..10 {
            advance_world(&mut world, 1);
            seen |= cast(&world) == Some(6274);
        }
        for i in 0..14 {
            game_loop::helpers::restore_hp_mp(&mut world, PLAYER + i);
        }
    }
    assert!(seen, "Eternal Blizzard");
}

/// Hard mode: fourteen go in, and Glakias must fall within six minutes; the
/// last Freya then calls the storm that burns all MP.
#[test]
fn hard_mode() {
    let (mut world, _rx) = ti_world(90);
    let (gate, _rxs) = raid_at_the_gate(&mut world, 14);
    to_stage_1(&mut world, gate, "enterHardcore");
    assert_eq!(quest_cond(&world, PLAYER, Q10286), Some(5), "easy only");
    to_stage_3(&mut world, 18856, 25700, 29180);
    fight_on(&mut world, 310);
    assert_ne!(inside(&world), 0, "Glakias fell in time");
    let freya = inner(&world, 29180)[0];
    hit_to(&mut world, freya, 0.7);
    let mut burnt = false;
    for _ in 0..60 {
        for _ in 0..10 {
            advance_world(&mut world, 1);
            burnt |= world
                .objects
                .get_component::<Vitals>(&PLAYER)
                .is_some_and(|v| v.cur_mp == 0.0);
        }
        for i in 0..14 {
            game_loop::helpers::restore_hp_mp(&mut world, PLAYER + i);
        }
    }
    assert!(burnt, "the mana burn");
}

/// Hard mode out of time: the defeat, and everyone outside with no penalty.
#[test]
fn hard_mode_runs_out() {
    let (mut world, _rx) = ti_world(90);
    let (gate, _rxs) = raid_at_the_gate(&mut world, 14);
    to_stage_1(&mut world, gate, "enterHardcore");
    let throne = inner(&world, 29177)[0];
    hit_to(&mut world, throne, 0.01);
    fight_on(&mut world, 24 + 60 + 355);
    assert_ne!(inside(&world), 0);
    fight_on(&mut world, 30);
    assert_eq!(inside(&world), 0);
    assert!(instances::instance_time(&mut world, PLAYER, 144).is_none());
}
