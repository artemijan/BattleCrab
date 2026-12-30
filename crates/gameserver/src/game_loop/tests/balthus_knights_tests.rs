//! The Balthus Knights: their start at level 80, the Hatchling Nest (269) and
//! Cage (270), Antharas' Nest (271), the halls of the powers (272–279) and
//! Faeron Village (280). F253.

use super::ai_others_tests::first_talk;
use super::crystal_caverns_tests::{pass, stand};
use super::talking_island_tests::{PLAYER, complete, npc_here, ti_world};
use super::tauti_tests::{alive, give_quest, strike};
use super::*;
use crate::game_loop::client::lobby::create::handle_character_create;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;
use data::model::components::player::AdminFlags;
use data::model::components::stats::Vitals;

const Q10552: &str = "Q10552_ChallengeBalthusKnight";
const Q10553: &str = "Q10553_WhatMattersMoreThanAbility";
const Q10555: &str = "Q10555_ChargeAtAntharas";
const Q10556: &str = "Q10556_ForgottenPowerStartOfFate";
const Q10557: &str = "Q10557_NewPowerWindsOfFate";

const TARTI: i32 = 34365;
const STIG: i32 = 34366;
const HERPHAH: i32 = 34367;
const KNIGHT: i32 = 34372;
const ROIEN: i32 = 34373;
const ANTHARAS: i32 = 24087;
const OTHER_SHAPE: i32 = 24088;
const GEM_DRAGON: i32 = 24091;

pub(super) type Rx = UnboundedReceiver<bytes::Bytes>;

/// A Balthus Knight of `class`, whom nothing hurts, on the first step of
/// `quest`.
pub(super) fn knight(class: i32, race: i32, quest: &str) -> (World, Rx) {
    let (mut world, rx) = ti_world(80);
    set_level_class(&mut world, PLAYER, 80, class);
    let p = world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap();
    p.race = race;
    p.base_class_id = class;
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    give_quest(&mut world, PLAYER, quest, "1");
    (world, rx)
}

pub(super) fn inside(world: &mut World, template: i32) -> i32 {
    game_loop::death::handle_appearing(world, 1);
    let id = instance_of(world, PLAYER);
    assert_eq!(
        world.instances.get(id).map(|i| i.template_id),
        Some(template)
    );
    id
}

fn one(world: &World, id: i32, npc: i32) -> i32 {
    alive(world, id, npc)[0]
}

fn phase(world: &World) -> Option<&str> {
    game_loop::helpers::player_var(world, PLAYER, "BALTHUS_PHASE")
}

/// Three hatchlings, then one after another until the scales are had; Tarti
/// keeps up, and the Expertise of S grade is the player's.
#[test]
fn the_hatchling_nest_sends_one_more_until_the_scales_are_had() {
    let (mut world, mut rx) = knight(139, 0, Q10552);
    let tarti = npc_here(&mut world, 34359);
    quests::dispatch::notify_first_talk(&mut world, 1, PLAYER, tarti, 34359);
    assert!(any_html(&mut rx).contains("raise your weapon"), "bare");
    event(&mut world, tarti, "HatchlingNest", "enterInstance");
    let id = inside(&mut world, 269);
    assert!(knows(&world, 239, PLAYER), "Expertise S");
    assert!(says(&drain(&mut rx), 1_803_473), "Attack a Hatchling");
    // Three may already have all the scales: the walk comes before the third.
    for oid in alive(&world, id, 24089).into_iter().skip(1) {
        npc_do_die(&mut world, oid, PLAYER);
    }
    let friend = one(&world, id, TARTI);
    stand(&mut world, PLAYER, (179_700, 167_600, -11232));
    pass(&mut world, 20);
    let (fx, ..) = pos_of(&world, friend).unwrap();
    assert!(fx > 179_400, "Tarti comes along: {fx}");
    let heard = drain(&mut rx);
    assert!((1_717_915..=1_717_917).any(|line| says(&heard, line)));
    let mut more = 0;
    while quest_cond(&world, PLAYER, Q10552) == Some(1) {
        more += 1;
        assert!(more < 60);
        assert_eq!(alive(&world, id, 24089).len(), 1);
        let next = one(&world, id, 24089);
        npc_do_die(&mut world, next, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10552), Some(5));
    assert_eq!(phase(&world), Some("2"));
    pass(&mut world, 3);
    assert_eq!(instance_of(&world, PLAYER), 0);
}

/// Five hatchlings, then four gem dragons in the yoke: a blow does nothing to
/// them, a skill breaks it and takes half, the next the other half.
#[test]
fn only_a_skill_breaks_the_yoke_of_the_gem_dragons() {
    let (mut world, mut rx) = knight(139, 0, Q10553);
    let mccoy = npc_here(&mut world, 34383);
    menu(&mut world, PLAYER, mccoy, 10553, 2);
    menu(&mut world, PLAYER, mccoy, 10553, 3);
    let id = inside(&mut world, 270);
    for oid in alive(&world, id, 24089) {
        npc_do_die(&mut world, oid, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10553), Some(3));
    pass(&mut world, 8);
    let dragons = alive(&world, id, 24097);
    assert_eq!(dragons.len(), 4);
    drain(&mut rx);
    for &dragon in &dragons {
        let full = hp(&world, dragon);
        let landed = combat::npc_receive_damage(
            &mut world,
            dragon,
            PLAYER,
            300.0,
            combat::DamageHit::default(),
        );
        // `DamageReturn(terminate)`: `reduceCurrentHp` returns before the HP
        // cut and the damage message, so no "0 damage" line either.
        assert_eq!(landed, None, "the blow is terminated, not zeroed");
        assert_eq!(hp(&world, dragon), full, "in the yoke");
        assert!(says(&drain(&mut rx), 1_803_461), "Use a skill");
        combat::npc_receive_damage(&mut world, dragon, PLAYER, 1.0, combat::DamageHit::SKILL);
        assert!((hp(&world, dragon) - full / 2.0).abs() < 1.0);
        combat::npc_receive_damage(&mut world, dragon, PLAYER, 1.0, combat::DamageHit::SKILL);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10553), Some(4));
    pass(&mut world, 3);
    assert_eq!(instance_of(&world, PLAYER), 0);
    game_loop::death::handle_appearing(&mut world, 1);
    let mccoy = npc_here(&mut world, 34383);
    let (x, y, z) = pos_of(&world, mccoy).unwrap();
    stand(&mut world, PLAYER, (x + 40, y, z));
    talk(&mut world, mccoy, Q10553);
    let quests = world
        .objects
        .get_component::<data::model::components::social::Quests>(&PLAYER)
        .unwrap();
    assert_eq!(
        quests.0.get(Q10553).map(|qs| qs.state),
        Some(data::model::quest::state::COMPLETED)
    );
}

/// Into Antharas' nest, and the five gem dragons killed one after another.
fn charge(class: i32, race: i32) -> (World, Rx, i32) {
    let (mut world, mut rx) = knight(class, race, Q10555);
    let stig = npc_here(&mut world, 34361);
    menu(&mut world, PLAYER, stig, 10555, 3);
    let id = inside(&mut world, 271);
    assert_eq!(phase(&world), Some("2"));
    assert_eq!(alive(&world, id, KNIGHT).len(), 14);
    let young = alive(&world, id, 24090).len() + alive(&world, id, GEM_DRAGON).len();
    assert_eq!(young, 14, "one for each knight");
    let stig = one(&world, id, STIG);
    let (x, y, z) = pos_of(&world, stig).unwrap();
    stand(&mut world, PLAYER, (x + 60, y, z));
    first_talk(&mut world, stig);
    assert!(any_html(&mut rx).contains("Antharas hasn't appeared yet"));
    let before = alive(&world, id, GEM_DRAGON);
    menu(&mut world, PLAYER, stig, 10555, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(2));
    let mut seen = before;
    for n in 1..=5 {
        let fresh = alive(&world, id, GEM_DRAGON)
            .into_iter()
            .find(|oid| !seen.contains(oid))
            .expect("another gem dragon for Stig");
        if n == 1 {
            drain(&mut rx);
            // Of level 1 against his 85, it misses most of its blows.
            let mut shouts = false;
            for _ in 0..120 {
                pass(&mut world, 1);
                shouts |= says(&drain(&mut rx), 1_803_456);
            }
            assert!(shouts, "it goes for Stig");
        }
        seen.push(fresh);
        strike(&mut world, fresh, 0.0);
        pass(&mut world, 1);
        if world
            .objects
            .get_component::<Vitals>(&fresh)
            .is_some_and(|v| !v.dead)
        {
            npc_do_die(&mut world, fresh, PLAYER);
        }
        if n < 5 {
            pass(&mut world, 5);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(3));
    (world, rx, id)
}

fn breathe(world: &mut World, id: i32) {
    let dragon = one(world, id, OTHER_SHAPE);
    quests::dispatch::notify_skill_see(world, PLAYER, dragon, OTHER_SHAPE, 32160, 1, &[], false);
}

/// The whole charge, for a knight of `class` whose friend is `friend`.
fn the_charge_goes_to_its_end(class: i32, race: i32, friend: i32, cond: i32, weapon: i32) {
    let (mut world, mut rx, id) = charge(class, race);
    pass(&mut world, 5);
    assert!(alive(&world, id, KNIGHT).is_empty() && alive(&world, id, GEM_DRAGON).is_empty());
    pass(&mut world, 20);
    let dragon = one(&world, id, ANTHARAS);
    assert_eq!(alive(&world, id, friend).len(), 1);
    let fighter = one(&world, id, friend);
    first_talk(&mut world, fighter);
    assert_eq!(any_html(&mut rx), "", "in the midst of the fight");
    let full = hp(&world, dragon);
    pass(&mut world, 34);
    assert!(hp(&world, dragon) < full, "the friends strike him");
    let mut young = false;
    let mut bombers = false;
    for _ in 0..130 {
        pass(&mut world, 1);
        young |= alive(&world, id, 24090).len() == 9 && alive(&world, id, KNIGHT).len() == 9;
        bombers |= alive(&world, id, 24098).len() == 9;
        if alive(&world, id, ANTHARAS).is_empty() {
            break;
        }
    }
    assert!(young && bombers, "the first wave: {young} {bombers}");
    assert!(
        alive(&world, id, ANTHARAS).is_empty(),
        "he changes his shape"
    );
    pass(&mut world, 7);
    assert_eq!(alive(&world, id, friend).len(), 1);
    assert!(
        alive(&world, id, 34374 + i32::from(friend == 34374)).is_empty(),
        "the others are gone"
    );
    let calls = one(&world, id, friend);
    assert!(super::crystal_caverns_tests::targetable(&world, calls));
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(3));
    drain(&mut rx);
    pass(&mut world, 12);
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(cond));
    assert_eq!(alive(&world, id, HERPHAH).len(), 1);

    let (x, y, z) = pos_of(&world, calls).unwrap();
    stand(&mut world, PLAYER, (x + 40, y, z));
    drain(&mut rx);
    first_talk(&mut world, calls);
    assert!(any_html(&mut rx).contains("ask=10555&reply=1"));
    menu(&mut world, PLAYER, calls, 10555, 1);
    assert_eq!(item_count(&world, PLAYER, weapon), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(14));
    menu(&mut world, PLAYER, calls, 10555, 1);
    assert_eq!(item_count(&world, PLAYER, weapon), 1, "one only");
    pass(&mut world, 6);
    assert!(alive(&world, id, friend).is_empty());

    breathe(&mut world, id);
    pass(&mut world, 7);
    assert_eq!(alive(&world, id, 24098).len(), 14, "his bombers");
    pass(&mut world, 15);
    assert!(alive(&world, id, 24098).is_empty(), "they blow up");
    breathe(&mut world, id);
    breathe(&mut world, id);
    pass(&mut world, 8);
    assert!(alive(&world, id, OTHER_SHAPE).is_empty());
    assert!(alive(&world, id, STIG).is_empty() && alive(&world, id, TARTI).is_empty());
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(15));

    let herphah = one(&world, id, HERPHAH);
    super::crystal_caverns_tests::step_to(&mut world, herphah);
    first_talk(&mut world, herphah);
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(16));
    pass(&mut world, 8);
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(item_count(&world, PLAYER, weapon), 0);
}

#[test]
fn a_sigel_knight_charges_at_antharas() {
    the_charge_goes_to_its_end(139, 0, ROIEN, 4, 48198);
}

#[test]
fn a_seer_charges_at_antharas() {
    the_charge_goes_to_its_end(191, 6, 34381, 13, 48199);
}

/// The other shape killed without its breath, and the weapon does not leave
/// the nest.
#[test]
fn antharas_may_fall_without_his_breath() {
    let (mut world, _rx, id) = charge(146, 1);
    pass(&mut world, 180);
    let dragon = one(&world, id, OTHER_SHAPE);
    npc_do_die(&mut world, dragon, PLAYER);
    give_item(&mut world, PLAYER, 999_001, 48197, 1);
    pass(&mut world, 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10555), Some(15));
    game_loop::space::instances::exit(&mut world, PLAYER);
    assert_eq!(item_count(&world, PLAYER, 48197), 0);
}

/// Each people has its page in each hall, and the class of it.
#[test]
fn the_halls_of_the_powers_awaken_a_balthus_knight() {
    for (class, race, hall, button, reply, becomes) in [
        (139, 0, 272, 1148, 1, 148),
        (140, 3, 273, 2154, 2, 154),
        (141, 4, 274, 3161, 3, 161),
        (142, 5, 275, 4165, 4, 165),
        (145, 1, 276, 7177, 7, 177),
        // Iss and Aeore are retired: the button gives nothing.
        (144, 2, 277, 6173, 6, 144),
        (143, 5, 278, 5170, 5, 170),
        (146, 0, 279, 8179, 8, 146),
    ] {
        let (mut world, mut rx) = knight(class, race, Q10556);
        let stig = npc_here(&mut world, 34361);
        menu(&mut world, PLAYER, stig, 10556, hall);
        let id = inside(&mut world, hall);
        let keeper = [34386, 34387, 34388, 34389, 34392, 34391, 34390, 34393]
            .into_iter()
            .find_map(|npc| alive(&world, id, npc).first().copied())
            .unwrap();
        super::crystal_caverns_tests::step_to(&mut world, keeper);
        drain(&mut rx);
        first_talk(&mut world, keeper);
        let mut page = any_html(&mut rx);
        assert!(!page.is_empty(), "{class}");
        let next = format!("awakening_symbol{button}.htm");
        if page.contains(&next) {
            let hall = page.split("Script ").nth(1).unwrap();
            let hall = hall.split(' ').next().unwrap().to_string();
            event(&mut world, keeper, &hall, &next);
            page = any_html(&mut rx);
        }
        assert!(
            page.contains(&format!("reply={reply}\"")),
            "{class}: {page}"
        );
        menu(&mut world, PLAYER, keeper, 10338, reply);
        let p = world
            .objects
            .get_component::<data::model::Player>(&PLAYER)
            .unwrap();
        assert_eq!((p.class_id, p.race), (becomes, race));
    }
}

#[test]
fn faeron_village_awakens_an_ertheia() {
    for (class, reply, becomes) in [(190, 3000, 188), (191, 3001, 189)] {
        let (mut world, mut rx) = knight(class, 6, Q10557);
        let stig = npc_here(&mut world, 34361);
        menu(&mut world, PLAYER, stig, 10557, 280);
        let id = inside(&mut world, 280);
        let navari = one(&world, id, 34394);
        super::crystal_caverns_tests::step_to(&mut world, navari);
        drain(&mut rx);
        first_talk(&mut world, navari);
        let page = any_html(&mut rx);
        assert!(page.contains(&format!("reply={reply}")), "{page}");
        drain(&mut rx);
        menu(&mut world, PLAYER, navari, 10338, reply);
        let p = world
            .objects
            .get_component::<data::model::Player>(&PLAYER)
            .unwrap();
        assert_eq!(p.class_id, becomes);
        // Round 6: the class-transfer flash and the banner with its effect.
        let seen = drain(&mut rx);
        assert!(super::frintezza_tests::cast_ids(&seen).contains(&5103));
        let banner =
            server_packets::ex_show_screen_message_npc_string_effect(1_803_438, 2, 5000, true, &[]);
        assert!(seen.contains(&banner), "the banner with its effect");
    }
}

/// Stig gives his buff from the second phase on, Tarti looks at what is worn.
#[test]
fn stig_and_tarti_know_how_far_the_knight_is() {
    let (mut world, mut rx) = knight(191, 6, Q10552);
    let tarti = npc_here(&mut world, 34359);
    pass(&mut world, 3);
    let seen = drain(&mut rx);
    assert!(says(&seen, 1_717_898), "Tarti is worried");
    equip_test_item(&mut world);
    first_talk(&mut world, tarti);
    let seen = drain(&mut rx);
    assert!(says(&seen, 1_803_458), "Hydro Attack for the seer");
    let stig = npc_here(&mut world, 34361);
    first_talk(&mut world, stig);
    assert!(!any_html(&mut rx).contains("ask=-10552"));
    complete(&mut world, Q10552);
    game_loop::helpers::set_player_var(&mut world, PLAYER, "BALTHUS_PHASE", "3".to_string());
    first_talk(&mut world, stig);
    assert!(any_html(&mut rx).contains("ask=-10552"));
    first_talk(&mut world, tarti);
    assert!(any_html(&mut rx).contains("hunt it down at once"));
}

fn equip_test_item(world: &mut World) {
    use data::model::inventory::{Inventory, OpenSlots};
    give_item(world, PLAYER, 999_002, 48194, 1);
    let World { data, objects, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
    inv.equip_item(&data.item_data, 999_002, OpenSlots::BEFORE_ENTER_WORLD);
}

/// Whoever logs in where a Balthus Knight fights wakes in their camp.
#[test]
fn a_knight_who_logs_in_inside_a_nest_wakes_in_the_camp() {
    for (phase_was, class, to) in [
        (None, 139, Some((190_441, 168_020))),
        (Some("2"), 139, Some((178_306, 177_018))),
        (Some("3"), 139, Some((178_306, 177_018))),
        (None, 88, None),
    ] {
        let (mut world, _rx) = knight(class, 0, Q10552);
        if let Some(p) = phase_was {
            game_loop::helpers::set_player_var(&mut world, PLAYER, "BALTHUS_PHASE", p.to_string());
        }
        stand(&mut world, PLAYER, (172_355, 190_298, -11536));
        quests::notify_login(&mut world, 1, PLAYER);
        let (x, y, _) = pos_of(&world, PLAYER).unwrap();
        assert_eq!((x, y), to.unwrap_or((172_355, 190_298)));
        if phase_was.is_some() {
            assert_eq!(phase(&world), Some("2"));
        }
    }
}

/// The race a client asks for goes right behind the name.
fn create_body(name: &str, class: i32, race: i32, female: bool) -> Vec<u8> {
    let mut body = character_create_body(name, class);
    let at = (name.len() + 1) * 2;
    body[at..at + 4].copy_from_slice(&race.to_le_bytes());
    body[at + 4..at + 8].copy_from_slice(&i32::from(female).to_le_bytes());
    body
}

/// `BalthusKnightsEnabled` lets nobody, the premium accounts, or all begin at
/// level 80, and nobody with a people their class does not know.
#[test]
fn a_balthus_knight_begins_at_level_80() {
    let (mut world, mut db, _link) = combat_test_world();
    world.data = dist::game_data_owned();
    let (out, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![]);
    world.clients.insert(9, ClientSession::InLobby(s));
    let mut create = |world: &mut World, class, race, female| {
        while db.try_recv().is_ok() {}
        handle_character_create(world, 9, &create_body("Knight", class, race, female));
        drain(&mut rx);
        std::iter::from_fn(|| db.try_recv().ok()).find_map(|cmd| match cmd {
            db::DbCommand::CreateCharacter { data, .. } => Some(data),
            _ => None,
        })
    };
    assert!(create(&mut world, 139, 0, false).is_none(), "switched off");
    world.cfg.balthus_knights.enabled = 1;
    assert!(create(&mut world, 139, 0, false).is_none(), "no premium");
    world.premium.insert("acct".to_string(), i64::MAX);
    let sigel = create(&mut world, 139, 1, false).expect("premium");
    assert_eq!((sigel.level, sigel.race, sigel.class_id), (80, 1, 139));
    assert_eq!(sigel.exp, world.data.experience.exp_for_level(80));
    assert!(sigel.max_hp > 2000, "{}", sigel.max_hp);
    assert!(
        sigel.items.iter().any(|i| i.item_id == 46852),
        "Paulina's set"
    );
    assert!((190_000..191_000).contains(&sigel.x), "by Stig's camp");
    world.cfg.balthus_knights.enabled = 2;
    world.premium.clear();
    let seer = create(&mut world, 191, 6, true).expect("for all");
    assert!(seer.skills.contains(&(30001, 1)), "Hydro Attack");
    assert!(create(&mut world, 142, 3, false).is_none(), "an Orc archer");
    assert!(
        create(&mut world, 190, 0, false).is_none(),
        "a Human of 190"
    );
    let human = create(&mut world, 0, 0, false).expect("as ever");
    assert_eq!((human.level, human.exp), (1, 0));
}

/// Round 6: Java's 10552–10554 pay with `player.addExpAndSp`, not the quest
/// helper, so the quest reward rates leave the knight's pay as it is.
#[test]
fn a_balthus_reward_takes_no_quest_rate() {
    let (mut world, _rx) = knight(139, 0, Q10552);
    give_quest(&mut world, PLAYER, Q10552, "5");
    world.cfg.rates.rate_quest_reward_xp = 2.0;
    world.cfg.rates.rate_quest_reward_sp = 2.0;
    let stig = npc_here(&mut world, 34361);
    let before = {
        let p = world
            .objects
            .get_component::<data::model::Player>(&PLAYER)
            .unwrap();
        (p.exp, p.sp)
    };
    quests::dispatch::notify_menu_select(
        &mut world,
        1,
        PLAYER,
        stig,
        "menu_select?ask=10552&reply=10",
    );
    assert!(quest_completed(&world, PLAYER, Q10552));
    let p = world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap();
    assert_eq!(p.exp - before.0, 414_745_398);
    assert_eq!(p.sp - before.1, 50_000);
}
