//! Hardin, the Agent of Chaos (`ai/areas/TalkingIsland/Hardin`): the
//! re-awakening and the original class it records.

use super::*;
use crate::game_loop::quests;
use data::model::components::player::LastFolkNpc;
use data::model::components::skills::SkillBook;

const PLAYER: i32 = 7511;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const HARDIN: i32 = 33870;

const HUMAN: i32 = 0;
const PHOENIX_KNIGHT: i32 = 90;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;
const SIGEL_HELL_KNIGHT: i32 = 149;
const SIGEL_EVA_TEMPLAR: i32 = 150;
const SIGEL_SHILLIEN_TEMPLAR: i32 = 151;
const TYRR_DUELIST: i32 = 152;

const CHAOS_ESSENCE: i32 = 36949;
const CHAOS_POMANDER: i32 = 37374;

fn hardin_world(class: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    // A GM, for `//setclass`.
    let mut chr = dummy_char(PLAYER, "Hardin");
    (chr.x, chr.y, chr.z) = SPOT;
    chr.access_level = 100;
    let bundle = Player::from_char(&world.data, &chr);
    let rx = ingame_bundle(&mut world, 1, vec![], bundle);
    set_level_race_class(&mut world, PLAYER, 90, HUMAN, class);
    let hardin =
        game_loop::npc::spawn::spawn_npc_at(&mut world, HARDIN, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
            .unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(hardin));
    (world, rx, hardin)
}

fn event(world: &mut World, npc: i32, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script Hardin {event}")),
    );
}

fn page(name: &str, npc: i32) -> String {
    dist_page(
        &format!("data/scripts/ai/areas/TalkingIsland/Hardin/{name}"),
        npc,
    )
}

fn offers(html: &str, class: i32) -> bool {
    html.contains(&format!("Script Hardin try_{class}\""))
}

#[test]
fn hardin_turns_away_the_unawakened_and_the_already_reawakened() {
    let (mut world, mut rx, hardin) = hardin_world(PHOENIX_KNIGHT);
    quests::notify_first_talk(&mut world, 1, PLAYER, hardin, HARDIN);
    assert_eq!(served_html(&mut rx), Some(page("33870-no.html", hardin)));

    let (mut world, mut rx, hardin) = hardin_world(SIGEL_PHOENIX_KNIGHT);
    quests::notify_first_talk(&mut world, 1, PLAYER, hardin, HARDIN);
    assert_eq!(
        served_html(&mut rx),
        Some(page("33870-no_already_reawakened.html", hardin))
    );

    give_item(&mut world, PLAYER, 990_100, CHAOS_ESSENCE, 1);
    quests::notify_first_talk(&mut world, 1, PLAYER, hardin, HARDIN);
    assert_eq!(served_html(&mut rx), Some(page("33870-01.html", hardin)));
}

#[test]
fn hardin_lists_the_same_awakening_group_only() {
    let (mut world, mut rx, hardin) = hardin_world(SIGEL_PHOENIX_KNIGHT);
    give_item(&mut world, PLAYER, 990_101, CHAOS_ESSENCE, 1);
    drain(&mut rx);
    event(&mut world, hardin, "list");
    let html = served_html(&mut rx).expect("the list");
    assert!(!offers(&html, SIGEL_PHOENIX_KNIGHT), "the class held");
    for class in [SIGEL_HELL_KNIGHT, SIGEL_EVA_TEMPLAR, SIGEL_SHILLIEN_TEMPLAR] {
        assert!(offers(&html, class), "{class}");
    }
    assert!(!offers(&html, TYRR_DUELIST), "another group");
    assert!(!html.contains("%CLASS_LIST%"));
}

#[test]
fn hardin_reawakens_and_records_the_original_class() {
    let (mut world, mut rx, hardin) = hardin_world(SIGEL_PHOENIX_KNIGHT);
    give_item(&mut world, PLAYER, 990_102, CHAOS_ESSENCE, 1);
    // A skill `HardinRemovedSkills` takes from a Sigel Hell Knight. (The GM
    // skips `checkPlayerSkills`, so only this list can take it.)
    world
        .cfg
        .character
        .hardin_removed_skills
        .insert(SIGEL_HELL_KNIGHT, vec![10105]);
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(10105, 1);

    event(&mut world, hardin, &format!("try_{SIGEL_HELL_KNIGHT}"));

    let p = player(&world, PLAYER);
    assert_eq!(p.class_id, SIGEL_HELL_KNIGHT);
    assert_eq!(p.base_class_id, SIGEL_HELL_KNIGHT);
    assert_eq!(p.original_class_id, Some(SIGEL_PHOENIX_KNIGHT));
    assert_eq!(p.base_template_class(), SIGEL_PHOENIX_KNIGHT);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, PLAYER, data::model::ORIGINAL_CLASS_VAR),
        Some("SIGEL_PHOENIX_KNIGHT")
    );
    assert_eq!(item_count(&world, PLAYER, CHAOS_ESSENCE), 0);
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 2);
    let book = &world.objects.get_component::<SkillBook>(&PLAYER).unwrap().0;
    assert!(!book.contains_key(&10105), "removed for the new class");
    assert!(!drain(&mut rx).is_empty());

    // A second re-awakening keeps the first original class.
    give_item(&mut world, PLAYER, 990_103, CHAOS_ESSENCE, 1);
    event(&mut world, hardin, &format!("try_{SIGEL_EVA_TEMPLAR}"));
    assert_eq!(player(&world, PLAYER).class_id, SIGEL_EVA_TEMPLAR);
    assert_eq!(
        player(&world, PLAYER).original_class_id,
        Some(SIGEL_PHOENIX_KNIGHT)
    );
}

/// F94: a class the list does not offer is refused.
#[test]
fn hardin_refuses_a_class_off_the_list() {
    let (mut world, _rx, hardin) = hardin_world(SIGEL_PHOENIX_KNIGHT);
    give_item(&mut world, PLAYER, 990_104, CHAOS_ESSENCE, 1);
    event(&mut world, hardin, &format!("try_{TYRR_DUELIST}"));
    assert_eq!(player(&world, PLAYER).class_id, SIGEL_PHOENIX_KNIGHT);
    assert_eq!(item_count(&world, PLAYER, CHAOS_ESSENCE), 1);
}

#[test]
fn admin_setclass_on_the_base_class_forgets_the_original_class() {
    let (mut world, _rx, hardin) = hardin_world(SIGEL_PHOENIX_KNIGHT);
    give_item(&mut world, PLAYER, 990_105, CHAOS_ESSENCE, 1);
    event(&mut world, hardin, &format!("try_{SIGEL_HELL_KNIGHT}"));
    assert_eq!(
        player(&world, PLAYER).original_class_id,
        Some(SIGEL_PHOENIX_KNIGHT)
    );

    // `//setclass` acts on the targeted player only.
    world
        .objects
        .add_components(&PLAYER, TargetRef(Some(PLAYER)));
    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        &format!("admin_setclass {SIGEL_EVA_TEMPLAR}"),
        false,
    );
    assert_eq!(player(&world, PLAYER).class_id, SIGEL_EVA_TEMPLAR);
    assert_eq!(player(&world, PLAYER).original_class_id, None);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, PLAYER, data::model::ORIGINAL_CLASS_VAR),
        None
    );
}

#[test]
fn the_original_class_is_restored_at_login() {
    let data = dist::game_data_owned();
    let mut chr = dummy_char(PLAYER, "Hardin");
    chr.class_id = SIGEL_HELL_KNIGHT;
    chr.base_class_id = SIGEL_HELL_KNIGHT;
    chr.variables.push((
        data::model::ORIGINAL_CLASS_VAR.to_string(),
        "SIGEL_PHOENIX_KNIGHT".to_string(),
    ));
    let bundle = Player::from_char(&data, &chr);
    assert_eq!(bundle.player.original_class_id, Some(SIGEL_PHOENIX_KNIGHT));
    assert_eq!(bundle.player.base_template_class(), SIGEL_PHOENIX_KNIGHT);
}

/// He re-awakens nobody into a retired class, whatever class they come from.
#[test]
fn hardin_offers_no_retired_class() {
    for class in 148..=181 {
        let (mut world, mut rx, hardin) = hardin_world(class);
        give_item(&mut world, PLAYER, 990_103, CHAOS_ESSENCE, 1);
        drain(&mut rx);
        event(&mut world, hardin, "list");
        let html = served_html(&mut rx).expect("the list");
        for c in data::model::class_names::all_class_ids()
            .filter(|&c| data::model::class_names::is_retired(c))
        {
            assert!(!offers(&html, c), "{class} to {c}");
        }
    }
}
