//! R13: the `ai/others` NPC services, on the real templates and htmls.

use super::*;
use crate::game_loop::space::position;

const PLAYER: i32 = 7601;
const SPOT: (i32, i32, i32) = (43000, -47700, -792);

fn others_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    (world, rx)
}

/// An NPC next to wherever the player is now.
fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = position::pos_of(world, PLAYER).unwrap();
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + 50, y, z, 0).expect("spawned")
}

fn bypass(world: &mut World, npc: i32, rest: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Script {rest}")));
}

fn near(world: &World, (x, y, _): (i32, i32, i32), radius: i32) -> bool {
    let (px, py, _) = position::pos_of(world, PLAYER).unwrap();
    (px - x).abs() <= radius && (py - y).abs() <= radius
}

/// The Pathfinder Worker sends a player into the hall and a seal guardian
/// sends them back, to Rune since no worker names a town.
#[test]
fn delusion_teleport_goes_in_and_comes_back() {
    let (mut world, _rx) = others_world();
    let worker = npc_here(&mut world, 32484);
    bypass(&mut world, worker, "DelusionTeleport");
    assert!(
        near(&world, (-114597, -152501, 0), 10) || near(&world, (-114589, -154162, 0), 10),
        "in the hall"
    );
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "DELUSION_RETURN"),
        Some("0")
    );

    let guardian = npc_here(&mut world, 32662);
    bypass(&mut world, guardian, "DelusionTeleport");
    assert!(near(&world, (43835, -47749, 0), 200), "back in Rune");
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "DELUSION_RETURN"),
        None
    );
}

/// A gatekeeper sends a player to the isle and Paddies returns them to that
/// gatekeeper; without a remembered gatekeeper, Paddies says so and sends
/// them to Rune.
#[test]
fn teleport_to_fantasy_returns_to_the_gatekeeper() {
    let (mut world, mut rx) = others_world();
    let bella = npc_here(&mut world, 30256);
    bypass(&mut world, bella, "TeleportToFantasy TELEPORT");
    assert!(near(&world, (-59720, -56893, 0), 1100), "on Fantasy Isle");

    let paddies = npc_here(&mut world, 32378);
    bypass(&mut world, paddies, "TeleportToFantasy TELEPORT");
    assert!(near(&world, (-12672, 122776, 0), 10), "back at Bella");
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "FANTASY_RETURN"),
        None
    );

    drain(&mut rx);
    let paddies = npc_here(&mut world, 32378);
    bypass(&mut world, paddies, "TeleportToFantasy TELEPORT");
    assert!(near(&world, (43835, -47749, 0), 10), "sent to Rune");
    assert!(says(&drain(&mut rx), 1600019));
}

/// Moe calls for donations five minutes after spawning, three lines a
/// second apart.
#[test]
fn aden_reconstructor_calls_for_donations() {
    let (mut world, mut rx) = others_world();
    npc_here(&mut world, 33584);
    drain(&mut rx);
    advance_ticks(&mut world, 5 * 60 * 10 + 1);
    assert!(says(&drain(&mut rx), 1811313));
    advance_ticks(&mut world, 10);
    assert!(says(&drain(&mut rx), 1811314));
    advance_ticks(&mut world, 10);
    assert!(says(&drain(&mut rx), 1811315));
}

pub(super) fn first_talk(world: &mut World, npc: i32) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Chat 0")));
}

fn count_of(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&PLAYER)
        .map_or(0, |i| i.count_of(item_id))
}

/// Ancient adena for adena, one for one, with the bad-number and
/// not-enough pages.
#[test]
fn the_black_marketeer_exchanges_ancient_adena() {
    let (mut world, mut rx) = others_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    give_item(&mut world, PLAYER, 60_051, 5575, 100);
    let marketeer = npc_here(&mut world, 31092);
    drain(&mut rx);

    bypass(&mut world, marketeer, "BlackMarketeerOfMammon exchange 0");
    assert!(any_html(&mut rx).contains("invalid value"));
    bypass(&mut world, marketeer, "BlackMarketeerOfMammon exchange 101");
    assert_eq!(count_of(&world, 5575), 100, "not enough");
    bypass(&mut world, marketeer, "BlackMarketeerOfMammon exchange 40");
    assert_eq!(count_of(&world, 5575), 60);
    assert_eq!(count_of(&world, 57), 40);
}

/// Round 9: the success page's Back button is a script bypass, as on the
/// other pages; Java's `action="Quest …"` (no `bypass`) did nothing.
#[test]
fn the_black_marketeer_success_page_leads_back() {
    let (mut world, mut rx) = others_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    give_item(&mut world, PLAYER, 60_051, 5575, 10);
    let marketeer = npc_here(&mut world, 31092);
    drain(&mut rx);

    bypass(&mut world, marketeer, "BlackMarketeerOfMammon exchange 5");
    let page = any_html(&mut rx);
    assert!(
        page.contains("Script BlackMarketeerOfMammon 31092-01.html") && !page.contains("\"Quest "),
        "Back is a bypass: {page}"
    );
}

/// The device page follows its `device_place`, and `teleport_N` moves the
/// player to the N-th point.
#[test]
fn the_nornil_device_teleports_by_number() {
    let (mut world, mut rx) = others_world();
    let device = npc_here(&mut world, 33790);
    // A device offers every place but its own.
    for (place, own, other) in [
        ("2", "teleport_2", "teleport_3"),
        ("3", "teleport_3", "teleport_2"),
    ] {
        let mut t = world.data.npc_data.get(33790).unwrap().clone();
        t.ai_params.insert("device_place".into(), place.into());
        world.data.npc_data.insert_for_test(t);
        let page = first_talk_html(&mut world, &mut rx, device);
        assert!(!page.contains(own) && page.contains(other), "{page}");
    }

    bypass(&mut world, device, "NornilTeleportDevice teleport_3");
    assert!(near(&world, (-87839, 49803, 0), 10));
    let device = npc_here(&mut world, 33790);
    bypass(&mut world, device, "NornilTeleportDevice teleport_9");
    assert!(near(&world, (-87839, 49803, 0), 10), "no sixth point");
}

/// Star Stone Collection at level 3 on a red stone: a first roll under 33
/// gives two stones; the stone is gone either way.
#[test]
fn collecting_a_star_stone() {
    let (mut world, mut rx) = others_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let stone = npc_here(&mut world, 18684);
    drain(&mut rx);
    world.force_roll(0);
    crate::game_loop::quests::notify_skill_see(
        &mut world,
        PLAYER,
        stone,
        18684,
        932,
        3,
        &[stone],
        false,
    );
    assert_eq!(count_of(&world, 14009), 2);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_COLLECTION_HAS_SUCCEEDED
    ));
    assert!(
        !world.objects.has_component::<data::model::npc::Npc>(&stone),
        "consumed"
    );
}

/// A neutral player gets the whisper and the castle owner's greeting, and
/// the button casts Blessing of Light; a player whose clan holds a Dark
/// castle is turned away.
#[test]
fn the_proclaimer_greets_and_blesses() {
    let (mut world, mut rx) = others_world();
    world.castles = vec![castle_row(8, "Rune")];
    world.clans.insert(77, test_clan(77, 0));
    world.clans.get_mut(&77).unwrap().castle_id = 8;
    let proclaimer = npc_here(&mut world, 36616);
    drain(&mut rx);
    first_talk(&mut world, proclaimer);
    let out = drain(&mut rx);
    assert!(says(&out, 1300172), "the whisper");
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap_or_default();
    assert!(
        html.contains("Clan77") && html.contains("Rune Castle"),
        "{html}"
    );

    bypass(&mut world, proclaimer, "Proclaimer giveBuff");
    advance_ticks(&mut world, 30);
    assert!(
        crate::game_loop::skills::abnormal::has_buff(&world, PLAYER, 19036),
        "Blessing of Light"
    );

    world.castles[0].side = data::model::castle::CastleSide::Dark;
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    drain(&mut rx);
    first_talk(&mut world, proclaimer);
    let out = drain(&mut rx);
    assert!(!says(&out, 1300172), "no whisper for the Dark side");
}

fn first_talk_html(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
) -> String {
    drain(rx);
    first_talk(world, npc);
    any_html(rx)
}

/// Clanless, plain member and leader see their pages; the leader trades ten
/// Blood Oaths for the configured reputation.
#[test]
fn the_clan_trader_buys_blood_oaths() {
    let (mut world, mut rx) = others_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let trader = npc_here(&mut world, 32024);
    let clanless = first_talk_html(&mut world, &mut rx, trader);

    world.clans.insert(77, test_clan(77, 0));
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    let member = first_talk_html(&mut world, &mut rx, trader);
    assert_ne!(clanless, member);

    world.clans.get_mut(&77).unwrap().leader_id = PLAYER;
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_leader = true;
    give_item(&mut world, PLAYER, 60_061, 9910, 12);
    drain(&mut rx);
    bypass(&mut world, trader, "ClanTrader exchange-bo");
    assert_eq!(count_of(&world, 9910), 2);
    assert_eq!(world.clans[&77].reputation_score, 200);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_CLAN_HAS_ADDED_S1_POINT_S_TO_ITS_CLAN_REPUTATION
    ));
    bypass(&mut world, trader, "ClanTrader exchange-bo");
    assert_eq!(count_of(&world, 9910), 2, "two are not ten");
}

/// 5000 fame takes one PK off a second-class level-40 player; without PKs
/// the manager says so.
#[test]
fn the_fame_manager_trades_fame_for_a_pk() {
    let (mut world, mut rx) = others_world();
    set_level_class(&mut world, PLAYER, 40, 2); // Gladiator
    {
        let p = world
            .objects
            .get_component_mut::<data::model::Player>(&PLAYER)
            .unwrap();
        p.fame = 6000;
        p.pk_kills = 2;
    }
    let manager = npc_here(&mut world, 36479);
    bypass(&mut world, manager, "FameManager decreasePk");
    let p = world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap();
    assert_eq!((p.fame, p.pk_kills), (1000, 1));
    bypass(&mut world, manager, "FameManager decreasePk");
    let p = world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap();
    assert_eq!((p.fame, p.pk_kills), (1000, 1), "not enough fame");

    let p = world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap();
    p.fame = 6000;
    p.pk_kills = 0;
    drain(&mut rx);
    bypass(&mut world, manager, "FameManager decreasePk");
    assert!(any_html(&mut rx).contains("You have no sins"));
    let p = world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap();
    assert_eq!((p.fame, p.pk_kills), (6000, 0), "nothing to pay for");
}

// ---------------------------------------------------------------------------
// R13b
// ---------------------------------------------------------------------------

/// An NPC `dist` units east of the player.
fn npc_east(world: &mut World, npc_id: i32, dist: i32) -> i32 {
    let (x, y, z) = position::pos_of(world, PLAYER).unwrap();
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + dist, y, z, 0).expect("spawned")
}

fn attack(world: &mut World, npc: i32) {
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    crate::game_loop::quests::notify_attack(world, PLAYER, npc, npc_id, None, false, 1.0);
}

fn alive(world: &World, oid: i32) -> bool {
    world.objects.has_component::<data::model::npc::Npc>(&oid)
}

/// A Prison Guard hates only racers: `onNpcHate` answers by the Event Timer.
#[test]
fn prison_guards_hate_only_racers() {
    let (mut world, _rx) = others_world();
    let guard = npc_east(&mut world, 18368, 100);
    let hate = |world: &mut World| {
        crate::game_loop::quests::dispatch::notify_npc_hate(world, guard, 18368, PLAYER)
    };
    assert!(!hate(&mut world));
    let timer = world.data.skill_data.get(5239, 1).cloned().unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &timer);
    assert!(hate(&mut world));
}

/// The Divine Beast leaves when its owner is not the Divine Beast
/// transformation.
#[test]
fn the_divine_beast_leaves_an_untransformed_owner() {
    let (mut world, _rx) = others_world();
    let beast = crate::game_loop::servitor::summon_servitor(&mut world, PLAYER, 14870, 0, 0, 0, 0);
    assert!(beast.is_some());
    advance_ticks(&mut world, 25);
    assert!(crate::game_loop::servitor::servitors_of(&world, PLAYER).is_empty());
}

/// The Clan Flag blesses its summoner's clan; with a clanless summoner it
/// falls at once.
#[test]
fn the_clan_flag_blesses_the_clan() {
    let (mut world, _rx) = others_world();
    world.clans.insert(77, test_clan(77, PLAYER));
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    let at = position::pos_of(&world, PLAYER).unwrap();
    let flag =
        game_loop::npc::spawn::spawn_summoned_npc_at(&mut world, 19269, at, 0, PLAYER).unwrap();
    advance_ticks(&mut world, 11);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 15095
    ));
    assert!(alive(&world, flag));

    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 0;
    advance_ticks(&mut world, 32);
    assert!(!alive(&world, flag), "no clan, no flag");
}

/// A Death Gate a player summoned closes after 30 s; one nobody summoned
/// does nothing.
#[test]
fn a_death_gate_closes_after_thirty_seconds() {
    let (mut world, _rx) = others_world();
    let at = position::pos_of(&world, PLAYER).unwrap();
    let gate =
        game_loop::npc::spawn::spawn_summoned_npc_at(&mut world, 14927, at, 0, PLAYER).unwrap();
    let stray = npc_east(&mut world, 14927, 300);
    advance_ticks(&mut world, 301);
    assert!(!alive(&world, gate));
    assert!(alive(&world, stray));
}

/// The Dimensional Rifter pulls a far attacker to itself.
#[test]
fn the_dimensional_rifter_pulls_its_attacker() {
    let (mut world, mut rx) = others_world();
    let rifter = npc_east(&mut world, 23179, 400);
    attack(&mut world, rifter);
    advance_ticks(&mut world, 30);
    let (rx_, ry, _) = position::pos_of(&world, rifter).unwrap();
    assert!(near(&world, (rx_, ry, 0), 100), "pulled to the Rifter");
    assert!(says(&drain(&mut rx), 1811218));
}

/// Crimson Hatu Otis shouts once under 30 % HP.
#[test]
fn crimson_hatu_otis_rages_under_thirty_percent() {
    let (mut world, mut rx) = others_world();
    let otis = npc_east(&mut world, 18558, 100);
    drain(&mut rx);
    attack(&mut world, otis);
    attack(&mut world, otis);
    assert!(!says(&drain(&mut rx), 1800178), "not at full HP");
    world
        .objects
        .get_component_mut::<data::model::components::stats::Vitals>(&otis)
        .unwrap()
        .cur_hp = 1.0;
    attack(&mut world, otis);
    assert!(says(&drain(&mut rx), 1800178));
    attack(&mut world, otis);
    assert!(!says(&drain(&mut rx), 1800178), "only once");
}

// ---------------------------------------------------------------------------
// R13c
// ---------------------------------------------------------------------------

const TICKET: i32 = 23622;
const TICKET_OID: i32 = 0x3000_0001;

fn player_name(world: &World) -> String {
    world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap()
        .name
        .clone()
}

fn inv_count_of(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |i| i.count_of(item_id))
}

fn ticket_bypass(world: &mut World, name: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("item_{TICKET_OID}_Script NameChangeTicket {name}")),
    );
}

/// The ticket's page carries its own object id in the rename button.
#[test]
fn the_name_change_ticket_opens_its_page() {
    let (mut world, mut rx) = others_world();
    give_item(&mut world, PLAYER, TICKET_OID, TICKET, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(TICKET_OID));
    let html = any_html(&mut rx);
    assert!(
        html.contains(&format!("item_{TICKET_OID}_Script NameChangeTicket")),
        "{html}"
    );
}

/// A free alphanumeric name is taken and the ticket spent; a taken or
/// non-alphanumeric one is refused and the ticket kept.
#[test]
fn the_name_change_ticket_renames_its_holder() {
    let (mut world, mut rx) = others_world();
    give_item(&mut world, PLAYER, TICKET_OID, TICKET, 2);
    world.char_ids_by_name.insert("taken".into(), 42);

    ticket_bypass(&mut world, "Taken");
    ticket_bypass(&mut world, "Bad_Name");
    assert_ne!(player_name(&world), "Taken");
    assert_eq!(inv_count_of(&world, PLAYER, TICKET), 2);
    let text: String = drain(&mut rx)
        .iter()
        .map(|p| String::from_utf8_lossy(p).replace('\0', ""))
        .collect();
    assert!(text.contains("Name Taken already exists."), "{text}");
    assert!(text.contains("Name must only contain alphanumeric characters."));

    let old = player_name(&world).to_lowercase();
    ticket_bypass(&mut world, "Fresh");
    assert_eq!(player_name(&world), "Fresh");
    assert_eq!(inv_count_of(&world, PLAYER, TICKET), 1);
    assert_eq!(world.char_ids_by_name.get("fresh"), Some(&PLAYER));
    assert!(
        !world.char_ids_by_name.contains_key(&old),
        "the old name is free"
    );
}

/// Without a ticket the bypass does nothing.
#[test]
fn no_ticket_no_rename() {
    let (mut world, _rx) = others_world();
    let before = player_name(&world);
    ticket_bypass(&mut world, "Fresh");
    assert_eq!(player_name(&world), before);
}

/// A caught monster with no player targeted vanishes after 2 s; one aimed at
/// a player goes for them and leaves 50 s later.
#[test]
fn a_caught_monster_turns_on_its_target_then_leaves() {
    let (mut world, _rx) = others_world();
    let stray = npc_east(&mut world, 18319, 200);
    let frog = npc_east(&mut world, 18319, 100);
    world.objects.add_components(
        &frog,
        data::model::components::combat::TargetRef(Some(PLAYER)),
    );
    advance_ticks(&mut world, 21);
    assert!(!alive(&world, stray));
    assert!(alive(&world, frog));
    let hated = world
        .objects
        .get_component::<data::model::npc::AggroList>(&frog)
        .is_some_and(|a| a.0.get(&PLAYER).is_some_and(|e| e.hate >= 2000.0));
    assert!(hated);
    advance_ticks(&mut world, 500);
    assert!(!alive(&world, frog));
}

fn awaken(world: &mut World, level: i32) {
    // Sigel Phoenix Knight (148): `SIXTH_CLASS_GROUP`.
    set_level_class(world, PLAYER, level, 148);
}

/// The minion lists the level 85 places, the level 90 ones from 90, never
/// its own; a non-awakened player is turned away.
#[test]
fn hermuncus_minion_lists_by_level() {
    let (mut world, mut rx) = others_world();
    let minion = npc_here(&mut world, 33560); // stands at Schuttgart
    set_level_class(&mut world, PLAYER, 90, 88);
    bypass(&mut world, minion, "HermuncusMinion teleportList");
    assert!(!any_html(&mut rx).contains("Script HermuncusMinion teleport "));

    awaken(&mut world, 85);
    bypass(&mut world, minion, "HermuncusMinion teleportList");
    let html = any_html(&mut rx);
    assert!(html.contains("teleport 1010721"), "{html}");
    assert!(!html.contains("teleport 1010720"), "not its own place");
    assert!(
        !html.contains("teleport 1010724"),
        "no level 90 places at 85"
    );

    awaken(&mut world, 90);
    bypass(&mut world, minion, "HermuncusMinion teleportList");
    assert!(any_html(&mut rx).contains("teleport 1010724"));
}

/// F137: a level 90 place is refused below 90 even by hand; at 85 a listed
/// one costs 150 000.
#[test]
fn hermuncus_minion_answers_only_its_list() {
    let (mut world, _rx) = others_world();
    let minion = npc_here(&mut world, 33560);
    awaken(&mut world, 85);
    give_item(&mut world, PLAYER, 0x3000_0002, 57, 300_000);
    bypass(&mut world, minion, "HermuncusMinion teleport 1010724");
    assert_eq!(inv_count_of(&world, PLAYER, 57), 300_000);
    assert!(near(&world, SPOT, 500));

    bypass(&mut world, minion, "HermuncusMinion teleport 1010722");
    assert_eq!(inv_count_of(&world, PLAYER, 57), 150_000);
    assert!(near(&world, (-15826, 30477, 0), 200));
}

/// F138: exactly the fee unseals; the roll picks the grade.
#[test]
fn weaver_olf_unseals_for_exactly_the_fee() {
    let (mut world, _rx) = others_world();
    let olf = npc_here(&mut world, 32610);
    give_item(&mut world, PLAYER, 0x3000_0002, 57, 3200);
    give_item(&mut world, PLAYER, 0x3000_0003, 13898, 1);
    world.force_rolls([5]); // high grade
    bypass(&mut world, olf, "WeaverOlf 0_grade_pin");
    assert_eq!(inv_count_of(&world, PLAYER, 57), 0);
    assert_eq!(inv_count_of(&world, PLAYER, 13898), 0);
    assert_eq!(inv_count_of(&world, PLAYER, 13904), 1);
}

/// Without the sealed item, or the fee, Olf says so.
#[test]
fn weaver_olf_refuses_without_the_item_or_fee() {
    let (mut world, mut rx) = others_world();
    let olf = npc_here(&mut world, 32610);
    bypass(&mut world, olf, "WeaverOlf 3_grade_ornament");
    let no = any_html(&mut rx);
    give_item(&mut world, PLAYER, 0x3000_0003, 14905, 1);
    bypass(&mut world, olf, "WeaverOlf 3_grade_ornament");
    let low = any_html(&mut rx);
    assert!(!no.is_empty() && !low.is_empty() && no != low);
    assert_eq!(inv_count_of(&world, PLAYER, 14905), 1);
}

/// A slain dragon is announced, Tersi's Heralds stand in the nine towns,
/// shout every five minutes, buff, and leave after four hours.
#[test]
fn tersis_heralds_celebrate_a_dragon() {
    let (mut world, mut rx) = others_world();
    let valakas = npc_east(&mut world, VALAKAS_ID, 300);
    crate::game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, valakas, VALAKAS_ID, false);
    assert!(says(&drain(&mut rx), 901900151));
    assert_eq!(world.npcs_with_id(4326).len(), 9);

    // Stand next to the Rune herald (44153, -48520): `broadcastSay(NPC_GENERAL)`
    // reaches 1250.
    game_loop::death::teleport_player(&mut world, PLAYER, 44100, -48520, -792);
    advance_ticks(&mut world, 3001);
    let out = drain(&mut rx);
    assert!(
        [1910172, 1910173, 1910174].iter().any(|&m| says(&out, m)),
        "the Rune herald shouts"
    );
    // A herald at hand (the towns' ones are out of reach of the test spot).
    let rune = npc_here(&mut world, 4326);
    bypass(&mut world, rune, "TersisHerald giveBuff");
    advance_ticks(&mut world, 30);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 23312
    ));

    advance_ticks(&mut world, 144_000);
    assert_eq!(world.npcs_with_id(4326).len(), 0, "all the heralds leave");
}

const VALAKAS_ID: i32 = 29028;

/// A provisional hall's members enter through Kerry and leave through the
/// maid, back where they stood.
#[test]
fn a_provisional_hall_is_entered_and_left() {
    let (mut world, mut rx) = others_world();
    world.clans.insert(77, test_clan(77, PLAYER));
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    let kerry = npc_here(&mut world, 33359);
    bypass(&mut world, kerry, "ProvisionalHalls enter");
    assert!(!any_html(&mut rx).is_empty(), "33359-02.html");
    assert!(near(&world, SPOT, 100), "no hall, no entry");

    crate::game_loop::upkeep::global_vars::set(&mut world, "PCH_OWNER_188", 77);
    bypass(&mut world, kerry, "ProvisionalHalls enter");
    assert!(near(&world, (-121864, -111240, 0), 50));

    let maid = npc_here(&mut world, 33360);
    bypass(&mut world, maid, "ProvisionalHalls leave");
    assert!(near(&world, SPOT, 100), "back where they stood");
}

/// When the lease runs out the hall is free again.
#[test]
fn a_provisional_lease_runs_out() {
    let (mut world, _rx) = others_world();
    let gv = |w: &mut World, k: &str, v: i64| crate::game_loop::upkeep::global_vars::set(w, k, v);
    gv(&mut world, "PCH_OWNER_190", 77);
    gv(&mut world, "PCH_TIME_190", 1);
    // A lease still running is left alone.
    gv(&mut world, "PCH_OWNER_191", 78);
    gv(&mut world, "PCH_TIME_191", commons::util::now_millis());
    crate::scripts::ai::others::provisional_halls::restore_resets(&mut world);
    advance_ticks(&mut world, 12);
    assert!(!world.global_vars.contains_key("PCH_OWNER_190"));
    assert!(!world.global_vars.contains_key("PCH_TIME_190"));
    assert!(world.global_vars.contains_key("PCH_OWNER_191"));
}

fn pc_points(world: &World) -> i32 {
    crate::game_loop::character::pc_cafe::points_of(world, PLAYER)
}

fn set_pc_points(world: &mut World, points: i32) {
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .pccafe_points = points;
}

/// F140: the Harp and Lute buttons work, and the set gives all six.
#[test]
fn the_guildsman_plays_all_six_melodies() {
    let (mut world, _rx) = others_world();
    let guildsman = npc_here(&mut world, 33946);
    set_pc_points(&mut world, 200);
    bypass(&mut world, guildsman, "AdventureGuildsman melody 4");
    advance_ticks(&mut world, 30);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 9278
    ));
    assert_eq!(pc_points(&world), 180);

    bypass(&mut world, guildsman, "AdventureGuildsman buff_group");
    advance_ticks(&mut world, 5);
    // Guitar (9277) and Lute (9275) share `BUFF_SPECIAL_MOVE` at one level:
    // Lute, cast after it, takes the slot.
    for melody in [9273, 9274, 9275, 9276, 9278] {
        assert!(
            crate::game_loop::skills::abnormal::has_buff(&world, PLAYER, melody),
            "{melody}"
        );
    }
    assert_eq!(pc_points(&world), 60);
}

/// F141: one lottery ticket a day; the daily reset hands out the next.
#[test]
fn one_pc_lottery_ticket_a_day() {
    let (mut world, mut rx) = others_world();
    let guildsman = npc_here(&mut world, 33946);
    bypass(
        &mut world,
        guildsman,
        "AdventureGuildsman give_lottery_ticket",
    );
    bypass(
        &mut world,
        guildsman,
        "AdventureGuildsman give_lottery_ticket",
    );
    assert_eq!(inv_count_of(&world, PLAYER, 15358), 1);
    assert!(any_html(&mut rx).contains("once a day"));
    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false);
    bypass(
        &mut world,
        guildsman,
        "AdventureGuildsman give_lottery_ticket",
    );
    assert_eq!(inv_count_of(&world, PLAYER, 15358), 2);
}

/// A prize ticket pays its points, and the client's counter hears of it.
#[test]
fn a_prize_ticket_pays_pc_points() {
    let (mut world, mut rx) = others_world();
    let guildsman = npc_here(&mut world, 33946);
    give_item(&mut world, PLAYER, 0x3000_0004, 15360, 1);
    drain(&mut rx);
    bypass(&mut world, guildsman, "AdventureGuildsman trade_1000");
    assert_eq!(pc_points(&world), 1000);
    assert_eq!(inv_count_of(&world, PLAYER, 15360), 0);
    let ex_pccafe = network::server_packets::opcodes::EX_PCCAFE_POINT_INFO.to_le_bytes();
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == 0xFE && p[1..3] == ex_pccafe)
    );
}

/// The talisman multisell follows the class group; a seal needs an
/// awakened class.
#[test]
fn the_guildsman_trades_by_class() {
    let (mut world, mut rx) = others_world();
    let guildsman = npc_here(&mut world, 33946);
    give_item(&mut world, PLAYER, 0x3000_0005, 17739, 1);
    bypass(&mut world, guildsman, "AdventureGuildsman trade_seal85");
    assert!(!any_html(&mut rx).is_empty(), "voucher_trader1007.htm");
    assert_eq!(inv_count_of(&world, PLAYER, 17739), 1);

    awaken(&mut world, 85);
    bypass(&mut world, guildsman, "AdventureGuildsman trade_seal85");
    assert_eq!(inv_count_of(&world, PLAYER, 17743), 20);
    assert_eq!(inv_count_of(&world, PLAYER, 17739), 0);

    // Sigel (148) has the first list of a grade, Tyrr (152) the second.
    for (class, r_grade, r90_grade) in [(148, 735, 743), (152, 736, 744)] {
        set_level_class(&mut world, PLAYER, 85, class);
        for (grade, list) in [("R", r_grade), ("R90", r90_grade)] {
            drain(&mut rx);
            let ask = format!("AdventureGuildsman give_talisman{grade}_by_class");
            bypass(&mut world, guildsman, &ask);
            assert_eq!(opened_multisell(&mut rx), Some(list), "{class} {grade}");
        }
    }
}

/// A court magician in the castle the player's clan holds.
fn court_magician(world: &mut World) -> i32 {
    let magician = npc_here(world, 35648);
    let castle = world
        .data
        .zone_data
        .nearest_castle_at(SPOT.0, SPOT.1, SPOT.2)
        .expect("a castle");
    own_castle(world, castle);
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 500;
    magician
}

fn opened_multisell(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<i32> {
    drain(rx)
        .iter()
        .find(|p| p[0] == network::server_packets::opcodes::MULTI_SELL_LIST)
        .map(|p| i32::from_le_bytes(p[2..6].try_into().unwrap()))
}

#[test]
fn the_court_magician_serves_only_the_castle_clan() {
    let (mut world, mut rx) = others_world();
    let magician = npc_here(&mut world, 35648);
    let page = first_talk_html(&mut world, &mut rx, magician);
    assert!(!page.is_empty());
    bypass(&mut world, magician, "CastleCourtMagician giveCloak");
    assert_eq!(inv_count_of(&world, PLAYER, 34925), 0);
}

/// The castle's side picks the cloak, once.
#[test]
fn the_court_magician_hands_out_the_castles_cloak() {
    let (mut world, mut rx) = others_world();
    let magician = court_magician(&mut world);
    world.castles = vec![castle_row(8, "Rune")];
    world.castles[0].side = data::model::castle::CastleSide::Dark;
    bypass(&mut world, magician, "CastleCourtMagician giveCloak");
    bypass(&mut world, magician, "CastleCourtMagician giveCloak");
    assert_eq!(inv_count_of(&world, PLAYER, 34926), 1);
    assert_eq!(inv_count_of(&world, PLAYER, 34925), 0);
    assert!(!any_html(&mut rx).is_empty(), "courtmagician-08.html");
}

/// F143: an 85 asking for active talismans gets the active list.
#[test]
fn the_court_magician_opens_the_active_r85_list() {
    let (mut world, mut rx) = others_world();
    let magician = court_magician(&mut world);
    set_level_class(&mut world, PLAYER, 85, 148);
    drain(&mut rx);
    bypass(
        &mut world,
        magician,
        "CastleCourtMagician giveTalismanR_active",
    );
    assert_eq!(opened_multisell(&mut rx), Some(793));
    bypass(
        &mut world,
        magician,
        "CastleCourtMagician giveTalismanR_passive",
    );
    assert_eq!(opened_multisell(&mut rx), Some(789));
    bypass(
        &mut world,
        magician,
        "CastleCourtMagician giveTalismanR_classSpecific",
    );
    assert_eq!(
        opened_multisell(&mut rx),
        Some(797),
        "Sigel, the first group"
    );
}

#[test]
fn the_court_magician_trades_epaulettes_for_a_talisman() {
    let (mut world, _rx) = others_world();
    let magician = court_magician(&mut world);
    give_item(&mut world, PLAYER, 0x3000_0006, 9912, 10);
    world.force_rolls([40, 0]);
    bypass(&mut world, magician, "CastleCourtMagician giveTalisman");
    assert_eq!(inv_count_of(&world, PLAYER, 9912), 0);
    assert_eq!(inv_count_of(&world, PLAYER, 9914), 1);
}

/// No Clan Gate on the lord: the "not now" page.
#[test]
fn the_clan_gate_jump_needs_the_lords_gate() {
    let (mut world, mut rx) = others_world();
    let magician = court_magician(&mut world);
    drain(&mut rx);
    bypass(&mut world, magician, "CastleCourtMagician clanTeleport");
    assert!(!any_html(&mut rx).is_empty(), "courtmagician-02.html");
    assert!(near(&world, SPOT, 100));
}

/// The lord's Clan Gate (3632) is up: the member lands where the lord stands.
#[test]
fn the_clan_gate_jump_goes_to_the_lord() {
    const LORD: i32 = 7602;
    let (mut world, mut rx) = others_world();
    world.cfg.character.max_offset_on_teleport = 0;
    let magician = court_magician(&mut world);
    world.clans.get_mut(&500).unwrap().leader_id = LORD;
    let there = (SPOT.0 + 3000, SPOT.1, SPOT.2);
    let _lord = ingame_player(&mut world, 2, LORD, there.0, there.1, there.2);
    give_flag_buff(&mut world, LORD, 3632, 0);
    drain(&mut rx);
    bypass(&mut world, magician, "CastleCourtMagician clanTeleport");
    assert!(near(&world, there, 10));
    assert!(any_html(&mut rx).is_empty(), "no refusal");
}

fn summoned_here(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = position::pos_of(world, PLAYER).unwrap();
    game_loop::npc::spawn::spawn_summoned_npc_at(world, npc_id, (x + 50, y, z), 0, PLAYER)
        .expect("spawned")
}

/// F144: the cake from 22034 casts its own buff, 22035, on those around.
#[test]
fn the_birthday_cake_casts_its_own_buff() {
    let (mut world, _rx) = others_world();
    summoned_here(&mut world, 106);
    advance_ticks(&mut world, 30);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 22035
    ));
}

/// F145: a one-creature buff goes to the summoner, and the stone raises it
/// a level each reuse up to three.
#[test]
fn the_protection_stone_raises_its_summoners_buff() {
    let (mut world, _rx) = others_world();
    summoned_here(&mut world, 13423);
    // First cast at 3 s, landing after its 1.5 s hit time; then every 4 s.
    advance_ticks(&mut world, 50);
    let level = |w: &World| {
        w.objects
            .get_component::<data::model::components::skills::Buffs>(&PLAYER)
            .and_then(|b| {
                b.0.iter()
                    .find(|e| e.skill_id == 11360)
                    .map(|e| e.skill_level)
            })
    };
    assert_eq!(level(&world), Some(1));
    advance_ticks(&mut world, 40);
    assert_eq!(level(&world), Some(2));
    advance_ticks(&mut world, 80);
    assert_eq!(level(&world), Some(3), "capped at three");
}

/// No summoner, no buff.
#[test]
fn a_buffer_nobody_set_down_stays_idle() {
    let (mut world, _rx) = others_world();
    npc_here(&mut world, 106);
    advance_ticks(&mut world, 30);
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 22035
    ));
}

/// Sumiel with her nine furnaces in a row east of the player.
fn furnace_room(world: &mut World) -> (i32, Vec<i32>) {
    let (x, y, z) = position::pos_of(world, PLAYER).unwrap();
    let burners: Vec<i32> = (0..9)
        .map(|i| {
            game_loop::npc::spawn::spawn_npc_at(world, 18913, x + 100 + i * 40, y + 60, z, 0)
                .unwrap()
        })
        .collect();
    (npc_here(world, 32758), burners)
}

fn order_of(world: &World, sumiel: i32) -> Vec<usize> {
    let vars = &world
        .objects
        .get_component::<data::model::npc::Npc>(&sumiel)
        .unwrap()
        .vars;
    (0..9)
        .map(|i| vars.get(&format!("order{i}")).copied().unwrap_or(0) as usize)
        .collect()
}

fn torch(world: &mut World, burner: i32) {
    crate::game_loop::quests::notify_skill_see(
        world,
        PLAYER,
        burner,
        18913,
        9059,
        1,
        &[burner],
        false,
    );
}

/// Start the game and sit through the pattern (1 s + 4 s + nine 3 s pots).
fn play_pattern(world: &mut World, sumiel: i32) {
    bypass(world, sumiel, "Minigame restart");
    advance_ticks(world, 330);
}

/// The furnaces take Torch Light; the pattern uses all nine (F149); lighting
/// it in order wins the chest, which does not fight.
#[test]
fn lighting_the_furnaces_in_order_wins_the_chest() {
    let (mut world, mut rx) = others_world();
    let (sumiel, burners) = furnace_room(&mut world);
    assert!(
        crate::game_loop::combat::target::attackable::is_auto_attackable(
            &world, PLAYER, burners[0]
        )
    );
    give_item(&mut world, PLAYER, 0x3000_0007, 15540, 1);
    world.force_rolls([8, 0, 1, 2, 3, 4, 5, 6, 7]);
    play_pattern(&mut world, sumiel);
    assert_eq!(inv_count_of(&world, PLAYER, 15485), 1, "the lit torch");
    let order = order_of(&world, sumiel);
    assert_eq!(order[0], 8, "the ninth furnace can lead");
    assert!(says(&drain(&mut rx), 60003));
    for pot in order {
        torch(&mut world, burners[pot]);
    }
    assert!(says(&drain(&mut rx), 60005));
    let chest = *world.npcs_with_id(18911).first().expect("the chest");
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::CoreAiDisabled>(&chest)
    );
    advance_ticks(&mut world, 50);
    assert!(
        !first_talk_html(&mut world, &mut rx, sumiel).is_empty(),
        "32758.html again"
    );
}

/// F148: a miss costs one attempt, the next hit carries on, and nothing
/// counts before the pattern ends or after the try is over.
#[test]
fn a_miss_costs_one_attempt_and_play_goes_on() {
    let (mut world, mut rx) = others_world();
    let (sumiel, burners) = furnace_room(&mut world);
    give_item(&mut world, PLAYER, 0x3000_0007, 15540, 1);
    world.force_rolls([0, 1, 2, 3, 4, 5, 6, 7, 8]);
    bypass(&mut world, sumiel, "Minigame restart");
    let pot = |w: &World| {
        w.objects
            .get_component::<data::model::npc::Npc>(&sumiel)
            .unwrap()
            .vars
            .get("pot")
            .copied()
    };
    advance_ticks(&mut world, 60);
    let before = pot(&world);
    torch(&mut world, burners[5]);
    assert_eq!(
        pot(&world),
        before,
        "the pattern still showing ignores the torch"
    );
    assert!(!says(&drain(&mut rx), 60006));
    advance_ticks(&mut world, 270);
    drain(&mut rx);

    torch(&mut world, burners[0]);
    torch(&mut world, burners[5]);
    assert!(says(&drain(&mut rx), 60006), "too bad");
    assert_eq!(pot(&world), Some(1));
    torch(&mut world, burners[1]);
    assert_eq!(pot(&world), Some(2), "one pot per hit");
    torch(&mut world, burners[7]);
    torch(&mut world, burners[7]);
    assert!(says(&drain(&mut rx), 60007), "the third miss ends it");
    torch(&mut world, burners[2]);
    assert_eq!(pot(&world), Some(2), "nothing counts once it is over");
    advance_ticks(&mut world, 50);
    assert_eq!(pot(&world), Some(0));
}

/// F150: the teleport sends no chat line.
#[test]
fn sumiels_teleport_says_nothing() {
    let (mut world, mut rx) = others_world();
    let (sumiel, _) = furnace_room(&mut world);
    drain(&mut rx);
    bypass(&mut world, sumiel, "Minigame teleport1");
    assert!(near(&world, (113187, -85388, -3424), 100));
    use network::server_packets::opcodes::{NPC_SAY, SAY2};
    let out = drain(&mut rx);
    assert!(!out.is_empty(), "he was told of the teleport");
    assert!(!out.iter().any(|p| [NPC_SAY, SAY2].contains(&p[0])));
}

fn beauty_send(world: &mut World, sub: u16, ints: &[i32]) {
    let mut w = commons::network::PacketWriter::new();
    for &i in ints {
        w.write_i32(i);
    }
    on_packet(world, 1, ex_packet(sub, &w.into_bytes()));
}

fn ex_sub(p: &[u8]) -> Option<i16> {
    (p.first() == Some(&0xFE)).then(|| i16::from_le_bytes([p[1], p[2]]))
}

fn beauty_result(out: &[Vec<u8>]) -> Option<i32> {
    use network::server_packets::opcodes::EX_RESPONSE_BEAUTY_REGIST_RESET;
    // adena (8), tickets (8), type (4), then the result.
    out.iter()
        .find(|p| ex_sub(p) == Some(EX_RESPONSE_BEAUTY_REGIST_RESET))
        .map(|p| i32::from_le_bytes(p[23..27].try_into().unwrap()))
}

fn look(world: &World) -> (i32, i32, i32) {
    crate::game_loop::character::beauty_shop::current_look(world, PLAYER)
}

/// The hostess opens the shop on its change page with the face list.
#[test]
fn la_vie_en_rose_opens_the_beauty_shop() {
    use network::server_packets::opcodes::{EX_RESPONSE_BEAUTY_LIST, EX_SHOW_BEAUTY_MENU};
    let (mut world, mut rx) = others_world();
    let hostess = npc_here(&mut world, 33825);
    drain(&mut rx);
    bypass(&mut world, hostess, "LaVieEnRose beauty-change");
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| ex_sub(p) == Some(EX_SHOW_BEAUTY_MENU)));
    assert!(
        out.iter()
            .any(|p| ex_sub(p) == Some(EX_RESPONSE_BEAUTY_LIST))
    );
    bypass(&mut world, hostess, "LaVieEnRose restore_appearance");
    assert!(!any_html(&mut rx).is_empty(), "33825-norestore.html");
}

/// A new hair and colour for tickets and adena; then the same hair and
/// colour with a new face charges only the face (F154); then the reset.
#[test]
fn the_beauty_shop_changes_and_restores_the_look() {
    use network::client_packets::ex_opcodes as exop;
    let (mut world, mut rx) = others_world();
    give_item(&mut world, PLAYER, 0x3000_0008, 57, 20_000_000);
    give_item(&mut world, PLAYER, 0x3000_0009, 36308, 4);
    drain(&mut rx);
    beauty_send(&mut world, exop::REQUEST_REGIST_BEAUTY, &[10003, 0, 104]);
    assert_eq!(beauty_result(&drain(&mut rx)), Some(1));
    assert_eq!(look(&world).0, 10003);
    assert_eq!(look(&world).1, 104);
    assert_eq!(inv_count_of(&world, PLAYER, 57), 17_000_000);
    assert_eq!(inv_count_of(&world, PLAYER, 36308), 0);

    beauty_send(
        &mut world,
        exop::REQUEST_REGIST_BEAUTY,
        &[10003, 20001, 104],
    );
    assert_eq!(beauty_result(&drain(&mut rx)), Some(1));
    assert_eq!(look(&world).2, 20001);
    assert_eq!(
        inv_count_of(&world, PLAYER, 57),
        15_000_000,
        "the face only"
    );

    // Restore: hair 1M + colour 0 + face 0.5M.
    beauty_send(
        &mut world,
        exop::REQUEST_SHOW_RESET_SHOP_LIST,
        &[10003, 20001, 104],
    );
    assert_eq!(beauty_result(&drain(&mut rx)), Some(1));
    assert_eq!(inv_count_of(&world, PLAYER, 57), 13_500_000);
    assert!(!crate::game_loop::character::beauty_shop::has_changed_look(
        &world, PLAYER
    ));
}

/// Not enough tickets: refused, nothing taken.
#[test]
fn the_beauty_shop_refuses_a_short_wallet() {
    use network::client_packets::ex_opcodes as exop;
    let (mut world, mut rx) = others_world();
    give_item(&mut world, PLAYER, 0x3000_0008, 57, 20_000_000);
    drain(&mut rx);
    beauty_send(&mut world, exop::REQUEST_REGIST_BEAUTY, &[10003, 0, 104]);
    assert_eq!(beauty_result(&drain(&mut rx)), Some(0));
    assert_eq!(inv_count_of(&world, PLAYER, 57), 20_000_000);
    assert!(!crate::game_loop::character::beauty_shop::has_changed_look(
        &world, PLAYER
    ));
}

/// F153: a race and sex with no list of its own is refused.
#[test]
fn a_kamael_woman_has_no_beauty_list() {
    use network::client_packets::ex_opcodes as exop;
    let (mut world, mut rx) = others_world();
    {
        let p = world
            .objects
            .get_component_mut::<data::model::Player>(&PLAYER)
            .unwrap();
        p.race = 5;
        p.is_female = true;
    }
    give_item(&mut world, PLAYER, 0x3000_0008, 57, 20_000_000);
    drain(&mut rx);
    beauty_send(&mut world, exop::REQUEST_REGIST_BEAUTY, &[10001, 0, 0]);
    assert_eq!(beauty_result(&drain(&mut rx)), Some(0));
}

fn talk_script(world: &mut World, npc: i32, script: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script}")),
    );
}

/// R14: the Proof of Courage master (Gludio's 32153) turns away a base class
/// and a class it doesn't serve, and opens multisell 717 to a Warrior.
#[test]
fn proof_of_courage_serves_its_classes() {
    let (mut world, mut rx) = others_world();
    let npc = npc_here(&mut world, 32153);
    set_level_class(&mut world, PLAYER, 20, 0);
    drain(&mut rx);
    talk_script(&mut world, npc, "ProofOfCourage");
    assert!(
        any_html(&mut rx).contains("1st class transfer"),
        "noclass page"
    );

    set_level_class(&mut world, PLAYER, 20, 19);
    drain(&mut rx);
    talk_script(&mut world, npc, "ProofOfCourage");
    let out = drain(&mut rx);
    assert!(
        !out.iter().any(|p| p[0] == 0xD0),
        "Elven Knight goes elsewhere"
    );

    set_level_class(&mut world, PLAYER, 20, 1);
    talk_script(&mut world, npc, "ProofOfCourage");
    assert!(drain(&mut rx).iter().any(|p| p[0] == 0xD0), "multisell");
}

/// R14: the Proof of Justice master wants the proof in the bag as well as a
/// second-transfer class it serves.
#[test]
fn proof_of_justice_wants_the_proof() {
    let (mut world, mut rx) = others_world();
    let npc = npc_here(&mut world, 30288);
    set_level_class(&mut world, PLAYER, 40, 2);
    drain(&mut rx);
    talk_script(&mut world, npc, "ProofOfJustice");
    assert!(!drain(&mut rx).iter().any(|p| p[0] == 0xD0), "no proof");

    give_item(&mut world, PLAYER, 0x4000_1000, 17822, 1);
    talk_script(&mut world, npc, "ProofOfJustice");
    assert!(drain(&mut rx).iter().any(|p| p[0] == 0xD0), "multisell");
}

/// Franco answers the first-transfer question by race and calling, and his
/// mystic page's own links lead on.
#[test]
fn franco_explains_the_first_transfer() {
    let (mut world, mut rx) = others_world();
    let npc = npc_here(&mut world, 32153);
    set_level_class(&mut world, PLAYER, 1, 10);
    drain(&mut rx);
    talk_script(&mut world, npc, "ClassTransferTalk");
    let page = any_html(&mut rx);
    assert!(
        page.contains("ClassTransferTalk 32153-03.html"),
        "mystic page: {page}"
    );
    talk_script(&mut world, npc, "ClassTransferTalk 32153-03.html");
    assert!(
        any_html(&mut rx).contains("ClassTransferTalk 32153-04.html"),
        "its sub-page"
    );

    // An elf is sent elsewhere.
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = 1;
    set_level_class(&mut world, PLAYER, 1, 25);
    drain(&mut rx);
    talk_script(&mut world, npc, "ClassTransferTalk");
    assert!(
        !any_html(&mut rx).contains("32153-03.html"),
        "the refusal page"
    );
}

/// Round 9: Devon's fighter page links the Assassin pages `32160-10` and
/// `32160-11`, which Java's `onEvent` list leaves out; both open.
#[test]
fn devon_serves_the_assassin_pages() {
    let (mut world, mut rx) = others_world();
    let npc = npc_here(&mut world, 32160);
    drain(&mut rx);
    talk_script(&mut world, npc, "ClassTransferTalk 32160-10.html");
    assert!(
        any_html(&mut rx).contains("ClassTransferTalk 32160-11.html"),
        "the Assassin page"
    );
    talk_script(&mut world, npc, "ClassTransferTalk 32160-11.html");
    assert!(
        any_html(&mut rx).contains("ClassTransferTalk 32160-07.html"),
        "its sub-page"
    );
}

/// Zenya's and Belas's teleports: Belas wants a Mark of Trust first.
#[test]
fn area_teleporters_send_the_player_on() {
    let (mut world, mut rx) = others_world();
    let zenya = npc_here(&mut world, 32140);
    bypass(&mut world, zenya, "Zenya teleport");
    assert!(near(&world, (183400, -81208, 0), 100), "the Imperial Tomb");

    let belas = npc_here(&mut world, 34056);
    drain(&mut rx);
    bypass(&mut world, belas, "Belas West");
    assert!(!near(&world, (-59485, 79782, 0), 100), "no mark, no trip");
    assert!(!any_html(&mut rx).is_empty(), "the refusal page");
    give_item(&mut world, PLAYER, 0x4000_2000, 45843, 1);
    bypass(&mut world, belas, "Belas West");
    assert!(near(&world, (-59485, 79782, 0), 100), "the west side");
}

/// Alexandria takes the whole material set for an agathion, or nothing.
#[test]
fn alexandria_trades_materials_for_an_agathion() {
    let (mut world, mut rx) = others_world();
    let npc = npc_here(&mut world, 30098);
    let materials = [
        (57, 3_550_000),
        (5094, 400),
        (6471, 200),
        (9814, 40),
        (9815, 30),
        (9816, 50),
    ];
    for (i, (id, count)) in materials.into_iter().enumerate() {
        give_item(&mut world, PLAYER, 0x4000_3000 + i as i32, id, count);
    }
    drain(&mut rx);
    bypass(&mut world, npc, "Alexandria littleAngel");
    assert_eq!(item_count(&world, PLAYER, 5094), 400, "one item short");

    give_item(&mut world, PLAYER, 0x4000_3010, 9817, 50);
    bypass(&mut world, npc, "Alexandria littleAngel");
    assert_eq!(item_count(&world, PLAYER, 5094), 0, "materials taken");
    let agathions: i64 = (10315..=10320)
        .map(|id| item_count(&world, PLAYER, id))
        .sum();
    assert_eq!(agathions, 1, "one agathion");
}

/// A Genesis statue calls its keeper once, then waits out its reuse.
#[test]
fn a_genesis_statue_calls_its_keeper_once() {
    let (mut world, mut rx) = others_world();
    let statue = npc_here(&mut world, 33138);
    bypass(&mut world, statue, "Statues fight");
    assert!(
        find_npc_object_id(&mut world, 23038).is_some(),
        "the keeper came"
    );
    drain(&mut rx);
    bypass(&mut world, statue, "Statues fight");
    assert!(!any_html(&mut rx).is_empty(), "the wait page");
}

fn kamaloka_buff(world: &World, oid: i32, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|e| e.skill_id == skill_id))
}

/// A party enters the level 29 labyrinth through a captain, weakens the boss
/// by killing the shaman, and is locked out once the boss is dead.
#[test]
fn a_party_runs_a_kamaloka_labyrinth() {
    use crate::game_loop::space::instances;
    const MATE: i32 = 7602;
    let (mut world, mut rx) = others_world();
    let _rx2 = ingame_player(&mut world, 2, MATE, SPOT.0 + 40, SPOT.1, SPOT.2);
    let captain = npc_here(&mut world, 30332);

    // Alone, then with a party of the wrong level: no way in.
    set_level_class(&mut world, PLAYER, 29, 1);
    bypass(&mut world, captain, "Kamaloka 2");
    assert_eq!(
        instances::instance_of_for_test(&world, PLAYER),
        0,
        "no party"
    );
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    set_level_class(&mut world, MATE, 60, 1);
    bypass(&mut world, captain, "Kamaloka 2");
    assert_eq!(instances::instance_of_for_test(&world, PLAYER), 0, "level");

    set_level_class(&mut world, MATE, 30, 1);
    drain(&mut rx);
    bypass(&mut world, captain, "Kamaloka 2");
    let instance = instances::instance_of_for_test(&world, PLAYER);
    assert_ne!(instance, 0, "the leader is in");
    assert_eq!(instances::instance_of_for_test(&world, MATE), instance);
    assert!(near(&world, (-10700, -174882, 0), 50), "at the entrance");

    let npcs = world.instances.get(instance).unwrap().npcs.clone();
    let of = |world: &World, id: i32| -> Vec<i32> {
        npcs.iter()
            .copied()
            .filter(|n| crate::game_loop::npc::npc_id_of(world, *n) == Some(id))
            .collect()
    };
    assert_eq!(
        of(&world, 22486).len(),
        9,
        "the first room, shaman among it"
    );
    assert_eq!(of(&world, 22487).len(), 5, "the second room");
    let boss = of(&world, 29129)[0];
    assert_eq!(of(&world, 25616).len(), 1, "the miniboss");
    assert_eq!(of(&world, 32496).len(), 1, "the way out");

    // A minion comes back; the shaman's death stops that and marks the boss.
    let shaman = world.instances.get_var(instance, "shaman") as i32;
    let minion = of(&world, 22486)
        .into_iter()
        .find(|&n| n != shaman)
        .unwrap();
    game_loop::npc::death::npc_do_die(&mut world, minion, PLAYER);
    advance_world(&mut world, 260);
    let alive = |world: &World| {
        world
            .instances
            .get(instance)
            .unwrap()
            .npcs
            .iter()
            .filter(|n| {
                crate::game_loop::npc::npc_id_of(world, **n) == Some(22486)
                    && !crate::game_loop::helpers::is_dead(world, **n)
            })
            .count()
    };
    assert_eq!(alive(&world), 9, "the minion is back");
    game_loop::npc::death::npc_do_die(&mut world, shaman, PLAYER);
    assert!(kamaloka_buff(&world, boss, 5699), "the boss is weakened");

    game_loop::npc::death::npc_do_die(&mut world, boss, PLAYER);
    assert!(
        instances::instance_time(&mut world, MATE, 73).is_some(),
        "locked out"
    );
}
