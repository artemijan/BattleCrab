//! The Salvation awakening: Seize Your Destiny (10338), its instance Harnak
//! Underground Ruins (195) and the Awakening Masters, on the real templates
//! and htmls.

use super::*;
use crate::game_loop::quests;
use crate::game_loop::testutils::story::page_after;

pub(super) const PLAYER: i32 = 7304;
pub(super) const Q10338: &str = "Q10338_SeizeYourDestiny";
pub(super) const HARNAK: &str = "HarnakUndergroundRuins";
const MASTER: &str = "AwakeningMaster";
const HARNAK_TEMPLATE: i32 = 195;

const CELLPHINE: i32 = 33477;
const HADEL: i32 = 33344;
pub(super) const HERMUNCUS: i32 = 33340;
const SIGEL_MASTER: i32 = 33397;
const TYRR_MASTER: i32 = 33398;
pub(super) const HARNAKS_WRAITH: i32 = 27445;
const POWER_SOURCES: [i32; 3] = [33501, 33556, 33557];
/// The first room's guards, in the order they are called up.
const FIRST_ROOM: [i32; 8] = [27440, 27437, 27442, 27438, 27441, 27443, 27439, 27454];
pub(super) const KRAKIA_BATHUS: i32 = 27437;
pub(super) const SEAL_CONTROL_DEVICE: i32 = 33548;

const SCROLL_OF_AFTERLIFE: i32 = 17600;
const STEEL_DOOR_GUILD_COIN: i32 = 37045;
const TYRR_AWAKE_POWER: i32 = 32265;
const CHAOS_POMANDER: i32 = 37374;

const HUMAN: i32 = 0;
const ERTHEIA: i32 = 6;
const DUELIST: i32 = 88;
const TYRR_DUELIST: i32 = 152;
const POWER_STRIKE: i32 = 3;
const RACE_SKILLS: [i32; 2] = [1901, 1902]; // Aim, Mental Fortress

const ZONE_ROOM_2: i32 = 200_032;
const ZONE_ROOM_3: i32 = 200_033;

const SPOT: (i32, i32, i32) = (-114_962, 226_564, -2_864);

/// A level-85 Human Duelist.
fn destiny_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    // The dist's `MaximumPlayerLevel = 110`, incremented; the config
    // default is still 81, which would cap Harnak's level-85 entry.
    world.cfg.character.maximum_player_level = 111;
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, 85, HUMAN, DUELIST);
    let exp = world.data.experience.exp_for_level(85);
    world.player_mut(PLAYER).exp = exp;
    (world, rx)
}

fn spawn(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
        .expect("spawned")
}

/// The player steps up to `npc` and presses the button.
pub(super) fn event_beside(world: &mut World, npc: i32, script: &str, button: &str) {
    stand_by(world, PLAYER, npc);
    event(world, npc, script, button);
}

/// The player steps up to `npc` and asks about Q10338.
fn talk_beside(world: &mut World, npc: i32) {
    stand_by(world, PLAYER, npc);
    talk(world, npc, Q10338);
}

fn page(file: &str, npc: i32) -> String {
    script_page("quests/Q10338_SeizeYourDestiny", file, npc)
}

fn master_page(file: &str, npc: i32) -> String {
    script_page("ai/areas/TalkingIsland/AwakeningMaster", file, npc)
}

/// The page `master` answers `awakening` with, empty when there is none.
fn awakening_page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    master: i32,
) -> String {
    page_after(world, rx, |w| event_beside(w, master, MASTER, "awakening"))
}

pub(super) fn cond(world: &World) -> Option<i32> {
    quest_cond(world, PLAYER, Q10338)
}

/// Strike `npc` at `hp_percent` of its HP (`onAttack`).
pub(super) fn strike_at(world: &mut World, npc: i32, hp_percent: f64) {
    let v = world.vitals_mut(npc);
    v.cur_hp = f64::from(v.max_hp) * hp_percent / 100.0;
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    quests::notify_attack(world, PLAYER, npc, npc_id, None, false, 1.0);
}

/// Q10338 at cond 2: Cellphine's start and Hadel's errand.
pub(super) fn started_at_cond_2() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = destiny_world();
    let cellphine = spawn(&mut world, CELLPHINE);
    talk_beside(&mut world, cellphine);
    event_beside(&mut world, cellphine, Q10338, "33477-03.html");
    assert_eq!(cond(&world), Some(1));
    assert_eq!(
        quest_var_int(&world, PLAYER, Q10338, "STARTED_CLASS"),
        DUELIST
    );
    let hadel = spawn(&mut world, HADEL);
    event_beside(&mut world, hadel, Q10338, "33344-05.html");
    assert_eq!(cond(&world), Some(2));
    (world, rx)
}

/// Hadel's `enter_instance`: the player is in a fresh Harnak world.
pub(super) fn enter_harnak(world: &mut World) -> i32 {
    let hadel = spawn(world, HADEL);
    event_beside(world, hadel, HARNAK, "enter_instance");
    let id = world
        .instances
        .allowed_instance_of(PLAYER)
        .expect("entered");
    assert_eq!(
        world.instances.get(id).unwrap().template_id,
        HARNAK_TEMPLATE
    );
    id
}

/// Harnak at status 3: the opening's timer has spawned the Wraith's room.
pub(super) fn at_the_wraith(world: &mut World, id: i32) -> i32 {
    quests::dispatch::notify_enter_zone(world, PLAYER, ZONE_ROOM_3);
    advance_ticks(world, 300);
    assert_eq!(status(world, id), 3);
    alive(world, id, HARNAKS_WRAITH)[0]
}

/// Cellphine: an Ertheia gets `-08`, a level 84 `-07`, and a level-85
/// fourth class her `-01.htm` as a plain chat window.
#[test]
fn cellphine_gates_on_race_level_and_class() {
    let (mut world, mut rx) = destiny_world();
    let cellphine = spawn(&mut world, CELLPHINE);
    set_level_race_class(&mut world, PLAYER, 85, ERTHEIA, 182);
    drain(&mut rx);
    talk_beside(&mut world, cellphine);
    assert_eq!(any_html(&mut rx), page("33477-08.html", cellphine));

    set_level_race_class(&mut world, PLAYER, 84, HUMAN, DUELIST);
    talk_beside(&mut world, cellphine);
    assert_eq!(any_html(&mut rx), page("33477-07.html", cellphine));

    set_level_race_class(&mut world, PLAYER, 85, HUMAN, DUELIST);
    talk_beside(&mut world, cellphine);
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        page("33477-01.htm", cellphine)
    );
}

/// The start conditions with an empty page: a Judicator, a subclass and a
/// dual class (`addCondIsNotSubClassActive` is
/// `!isSubClassActive() && !isDualClassActive()`) get no window at all; a
/// level-85 third class gets `-07`. None of them starts the quest by the
/// button's bypass.
#[test]
fn cellphine_turns_away_judicators_subclasses_and_third_classes() {
    const JUDICATOR: i32 = 136;
    const GLADIATOR: i32 = 2;
    let (mut world, mut rx) = destiny_world();
    let cellphine = spawn(&mut world, CELLPHINE);

    set_level_race_class(&mut world, PLAYER, 85, HUMAN, JUDICATOR);
    drain(&mut rx);
    talk_beside(&mut world, cellphine);
    assert_eq!(served_any_html(&mut rx), None, "a Judicator: no page");
    event_beside(&mut world, cellphine, Q10338, "33477-03.html");
    assert_eq!(cond(&world), None);

    set_level_race_class(&mut world, PLAYER, 85, HUMAN, DUELIST);
    for dual in [false, true] {
        let p = world.player_mut(PLAYER);
        p.class_index = 1;
        p.subclasses = vec![model::SubClass {
            class_id: DUELIST,
            class_index: 1,
            level: 85,
            exp: 0,
            sp: 0,
            vitality_points: 0,
            dual,
        }];
        drain(&mut rx);
        talk_beside(&mut world, cellphine);
        assert_eq!(served_any_html(&mut rx), None, "dual {dual}: no page");
        event_beside(&mut world, cellphine, Q10338, "33477-03.html");
        assert_eq!(cond(&world), None, "dual {dual}");
    }
    let p = world.player_mut(PLAYER);
    p.class_index = 0;
    p.subclasses.clear();

    set_level_race_class(&mut world, PLAYER, 85, HUMAN, GLADIATOR);
    drain(&mut rx);
    talk_beside(&mut world, cellphine);
    assert_eq!(any_html(&mut rx), page("33477-07.html", cellphine));
    event_beside(&mut world, cellphine, Q10338, "33477-03.html");
    assert_eq!(cond(&world), None);

    set_level_race_class(&mut world, PLAYER, 85, HUMAN, DUELIST);
    talk_beside(&mut world, cellphine);
    event_beside(&mut world, cellphine, Q10338, "33477-03.html");
    assert_eq!(cond(&world), Some(1));
}

/// The whole quest: Harnak's three rooms on a Duelist (the warrior wave is
/// Krakia Bathus), the Wraith's fall (cond 3) and Hermuncus, then the
/// Scroll of Afterlife.
#[test]
fn a_duelist_frees_hermuncus_and_gets_the_scroll() {
    let (mut world, _rx) = started_at_cond_2();
    let id = enter_harnak(&mut world);

    // `onEnter`'s 10 s timer brings the first room, Rakzan first.
    advance_ticks(&mut world, 101);
    assert_eq!(status(&world, id), 1);
    assert_eq!(world.instances.get_var(id, "currentNpc"), 27440);
    for (i, &guard) in FIRST_ROOM.iter().enumerate() {
        slay_every(&mut world, PLAYER, id, guard);
        if let Some(&next) = FIRST_ROOM.get(i + 1) {
            assert_eq!(world.instances.get_var(id, "currentNpc"), i64::from(next));
        }
    }
    advance_ticks(&mut world, 2);
    for source in POWER_SOURCES {
        assert_eq!(alive(&world, id, source).len(), 1, "power source {source}");
    }

    // The second room: three waves of the warrior monster.
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, ZONE_ROOM_2);
    assert_eq!(status(&world, id), 2);
    advance_ticks(&mut world, 52);
    for (wave, count) in [(1, 1), (2, 3), (3, 11)] {
        assert_eq!(world.instances.get_var(id, "wave"), wave);
        assert_eq!(alive(&world, id, KRAKIA_BATHUS).len(), count, "wave {wave}");
        slay_every(&mut world, PLAYER, id, KRAKIA_BATHUS);
        advance_ticks(&mut world, 2);
    }

    // The third room: the Wraith's thresholds, then its fall.
    let wraith = at_the_wraith(&mut world, id);
    strike_at(&mut world, wraith, 70.0);
    assert_eq!(status(&world, id), 3);
    game_loop::npc::death::npc_do_die(&mut world, wraith, PLAYER);
    assert_eq!(cond(&world), Some(3));
    assert!(alive(&world, id, HERMUNCUS).is_empty(), "removeNpcs");
    advance_ticks(&mut world, 251);
    let hermuncus = alive(&world, id, HERMUNCUS)[0];

    event_beside(&mut world, hermuncus, Q10338, "33340-02.html");
    assert_eq!(item_count(&world, PLAYER, SCROLL_OF_AFTERLIFE), 1);
    assert_eq!(item_count(&world, PLAYER, STEEL_DOOR_GUILD_COIN), 400);
    assert!(!quest_started(&world, PLAYER, Q10338));
}

/// Hitting a guard other than the one called up turns the whole first room
/// on the player; clearing it still opens the way.
#[test]
fn striking_out_of_turn_rouses_the_first_room() {
    let (mut world, _rx) = started_at_cond_2();
    let id = enter_harnak(&mut world);
    advance_ticks(&mut world, 101);
    let seknus = alive(&world, id, 27443)[0];
    strike_at(&mut world, seknus, 100.0);
    assert_eq!(status(&world, id), 0);
    for guard in FIRST_ROOM {
        slay_every(&mut world, PLAYER, id, guard);
    }
    assert_eq!(status(&world, id), 1);
    advance_ticks(&mut world, 2);
    assert_eq!(alive(&world, id, POWER_SOURCES[0]).len(), 1);
}

/// Into Harnak and on to the Wraith struck below half HP, which brings out the
/// seals in two ticks. Returns the instance.
pub(super) fn wraith_at_half_hp(world: &mut World) -> i32 {
    let id = enter_harnak(world);
    // Skip ahead to the second room cleared.
    advance_ticks(world, 101);
    world.instances.set_status(id, 2);
    let wave = i64::from(KRAKIA_BATHUS);
    world.instances.set_var(id, "waveNpcId", wave);
    let wraith = at_the_wraith(world, id);
    // One message per strike: below 80, below 60, then the seals.
    for hp in [70.0, 55.0, 45.0] {
        strike_at(world, wraith, hp);
    }
    id
}

/// The Wraith at half HP exposes the seals on a 60 s clock; letting it run
/// out clears the room and ends the instance.
#[test]
fn the_seal_clock_running_out_fails_the_instance() {
    let (mut world, _rx) = started_at_cond_2();
    let id = wraith_at_half_hp(&mut world);
    assert_eq!(status(&world, id), 4);
    // The first room's Krakia Bathus is still standing in this shortcut.
    let before = alive(&world, id, KRAKIA_BATHUS).len();
    advance_ticks(&mut world, 2);
    assert_eq!(alive(&world, id, SEAL_CONTROL_DEVICE).len(), 2);
    assert_eq!(alive(&world, id, KRAKIA_BATHUS).len(), before + 4);

    advance_ticks(&mut world, 600);
    assert!(alive(&world, id, HARNAKS_WRAITH).is_empty(), "removeNpcs");
    advance_ticks(&mut world, 140);
    assert_eq!(game_loop::helpers::instance_of(&world, PLAYER), 0);
    assert_eq!(cond(&world), Some(2));
}

/// The masters' `awakening`: no scroll is `-no.htm`, the wrong category's
/// master `-no_class.htm`, and the right one sends the awakening dialog.
#[test]
fn the_masters_answer_by_scroll_and_category() {
    let (mut world, mut rx) = destiny_world();
    let tyrr = spawn(&mut world, TYRR_MASTER);
    let sigel = spawn(&mut world, SIGEL_MASTER);
    drain(&mut rx);
    assert_eq!(
        awakening_page(&mut world, &mut rx, tyrr),
        master_page("33398-no.htm", tyrr)
    );

    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    assert_eq!(
        awakening_page(&mut world, &mut rx, sigel),
        master_page("33397-no_class.htm", sigel)
    );

    event_beside(&mut world, tyrr, MASTER, "awakening");
    let dialog = find_ex_opcode(
        &mut rx,
        server_packets::opcodes::EX_CHANGE_TO_AWAKENED_CLASS,
    )
    .expect("ExChangeToAwakenedClass");
    assert_eq!(
        i32::from_le_bytes(dialog[3..7].try_into().unwrap()),
        TYRR_DUELIST
    );
}

/// Accepting the dialog: a Tyrr Duelist, the scroll spent, the Tyrr power
/// and two Chaos Pomanders, the Duelist skills gone for the race ones, and
/// the closing video 10 s later.
#[test]
fn accepting_the_dialog_awakens_a_duelist() {
    let (mut world, mut rx) = destiny_world();
    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    let max = world.data.skill_data.max_level(POWER_STRIKE);
    assert!(
        !world
            .data
            .skill_trees
            .kept_upon_awakening(TYRR_DUELIST, POWER_STRIKE, max, max)
    );
    world
        .comp_mut::<SkillBook>(PLAYER)
        .0
        .insert(POWER_STRIKE, max);
    drain(&mut rx);

    quests::dispatch::handle_request_change_to_awakened_class(&mut world, 1, &1i32.to_le_bytes());
    assert_eq!(class_id(&world, PLAYER), TYRR_DUELIST);
    let p = world.player(PLAYER);
    assert_eq!(p.base_class_id, TYRR_DUELIST);
    assert_eq!(item_count(&world, PLAYER, SCROLL_OF_AFTERLIFE), 0);
    assert_eq!(item_count(&world, PLAYER, TYRR_AWAKE_POWER), 1);
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 2);
    assert!(!knows(&world, POWER_STRIKE, PLAYER));
    for skill in RACE_SKILLS {
        assert!(knows(&world, skill, PLAYER), "race skill {skill}");
    }
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_A_CLASS_TRANSFER
    ));

    advance_ticks(&mut world, 101);
    let usm = find_ex_opcode(&mut rx, server_packets::opcodes::EX_SHOW_USM).expect("ExShowUsm");
    assert_eq!(i32::from_le_bytes(usm[3..7].try_into().unwrap()), 10);
}

/// The refusals: a declined dialog is `ActionFailed`, a hero and a rider
/// get their messages, and none of them changes the class.
#[test]
fn awakening_refuses_heroes_riders_and_a_declined_dialog() {
    let (mut world, mut rx) = destiny_world();
    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    drain(&mut rx);
    quests::dispatch::handle_request_change_to_awakened_class(&mut world, 1, &0i32.to_le_bytes());
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::ACTION_FAIL
    ));

    world.player_mut(PLAYER).is_hero = true;
    quests::dispatch::handle_request_change_to_awakened_class(&mut world, 1, &1i32.to_le_bytes());
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_AWAKEN_WHEN_YOU_ARE_A_HERO_OR_ON_THE_WAIT_LIST_FOR_HERO_STATUS
    ));

    let p = world.player_mut(PLAYER);
    p.is_hero = false;
    p.mount_type = 1;
    quests::dispatch::handle_request_change_to_awakened_class(&mut world, 1, &1i32.to_le_bytes());
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_AWAKEN_WHILE_YOU_RE_TRANSFORMED_OR_RIDING
    ));
    assert_eq!(class_id(&world, PLAYER), DUELIST);
    assert_eq!(item_count(&world, PLAYER, SCROLL_OF_AFTERLIFE), 1);
}

/// This server's Earth Lord awakens at the Feoh master, not the Iss one: a
/// Feoh Earth Lord with the Feoh power, his self-buffs kept and his third-class
/// skills gone.
#[test]
fn an_earth_lord_awakens_as_feoh() {
    const ORC: i32 = 3;
    const EARTH_LORD: i32 = 115;
    const FEOH_EARTH_LORD: i32 = 174;
    const FEOH_POWER: i32 = 32268;
    const EARTHQUAKE: i32 = 1774;
    const EMPOWER: i32 = 1059;
    const COUNTER_CRITICAL: i32 = 1542;
    let (mut world, mut rx) = destiny_world();
    set_level_race_class(&mut world, PLAYER, 85, ORC, EARTH_LORD);
    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    let book = world.comp_mut::<SkillBook>(PLAYER);
    book.0
        .extend([(EARTHQUAKE, 28), (EMPOWER, 3), (COUNTER_CRITICAL, 1)]);
    let iss = spawn(&mut world, 33402);
    let feoh = spawn(&mut world, 33401);
    drain(&mut rx);
    assert_eq!(
        awakening_page(&mut world, &mut rx, iss),
        master_page("33402-no_class.htm", iss)
    );
    event_beside(&mut world, feoh, MASTER, "awakening");
    assert!(
        find_ex_opcode(
            &mut rx,
            server_packets::opcodes::EX_CHANGE_TO_AWAKENED_CLASS
        )
        .is_some()
    );

    quests::dispatch::handle_request_change_to_awakened_class(&mut world, 1, &1i32.to_le_bytes());
    assert_eq!(class_id(&world, PLAYER), FEOH_EARTH_LORD);
    assert_eq!(item_count(&world, PLAYER, FEOH_POWER), 1);
    assert!(!knows(&world, EARTHQUAKE, PLAYER));
    assert!(knows(&world, EMPOWER, PLAYER));
    assert!(knows(&world, COUNTER_CRITICAL, PLAYER));
}

/// The master answers with `page`, and the awakening dialog accepted all the
/// same leaves the player `class` and the scroll in the bag.
#[track_caller]
fn assert_turned_away(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    master: i32,
    page: &str,
    class: i32,
) {
    drain(rx);
    let shown = awakening_page(world, rx, master);
    assert_eq!(shown, master_page(page, master));
    quests::dispatch::handle_request_change_to_awakened_class(world, 1, &1i32.to_le_bytes());
    assert_eq!(class_id(world, PLAYER), class);
    assert_eq!(item_count(world, PLAYER, SCROLL_OF_AFTERLIFE), 1);
}

/// A retired support class does not awaken: the masters send it to Raina.
#[test]
fn a_retired_support_does_not_awaken() {
    const HIEROPHANT: i32 = 98;
    let (mut world, mut rx) = destiny_world();
    set_level_race_class(&mut world, PLAYER, 85, 0, HIEROPHANT);
    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    let iss = spawn(&mut world, 33402);
    assert_turned_away(&mut world, &mut rx, iss, "retired_class.htm", HIEROPHANT);
}

/// `AwakeningEnabled = False`: the master, the quest and an accepted dialog
/// all turn the player away, and nothing is taken.
#[test]
fn closed_awakening_leaves_a_fourth_class_as_it_is() {
    let (mut world, mut rx) = destiny_world();
    world.cfg.character.awakening_enabled = false;

    // The quest first: a held scroll would refuse it as well.
    let cellphine = spawn(&mut world, CELLPHINE);
    drain(&mut rx);
    talk_beside(&mut world, cellphine);
    assert_eq!(any_html(&mut rx), page("33477-closed.html", cellphine));
    event_beside(&mut world, cellphine, Q10338, "33477-03.html");
    assert!(!quest_started(&world, PLAYER, Q10338));

    give_item(&mut world, PLAYER, 9_000_001, SCROLL_OF_AFTERLIFE, 1);
    let tyrr = spawn(&mut world, TYRR_MASTER);
    assert_turned_away(&mut world, &mut rx, tyrr, "awakening_closed.htm", DUELIST);
}
