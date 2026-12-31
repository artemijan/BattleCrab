use super::*;
use crate::game_loop::client::user_commands;

fn teleports_shown_at(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    level: i32,
) -> Vec<Vec<u8>> {
    world.player_mut(3001).level = level;
    bypass(world, 1, &format!("npc_{NPC_OID}_showTeleports"));
    drain(rx)
}

#[test]
fn teleporter_list_shows_fee_only_above_free_level() {
    let (mut world, mut rx) = teleporter_world(10_000);

    let pkts = teleports_shown_at(&mut world, &mut rx, 45);
    let html = html_among(&pkts).expect("list html");
    assert!(
        html.contains(&format!("npc_{NPC_OID}_teleport NORMAL 0")),
        "teleport button bypass"
    );
    assert!(
        html.contains("<fstring>1010004</fstring> - 9400"),
        "fee suffix at level 45"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "npc_ terminator"
    );

    let pkts = teleports_shown_at(&mut world, &mut rx, 30);
    let html = html_among(&pkts).expect("list html");
    assert!(
        html.contains("<fstring>1010004</fstring>"),
        "destination still listed"
    );
    assert!(
        !html.contains(" - 9400"),
        "no fee suffix below the free level"
    );
}

#[test]
fn teleporter_charges_fee_and_teleports() {
    for (what, level, class_index, adena, after, goes) in [
        ("level 45 pays", 45, 0, 10_000, 600, true),
        ("level 1 is free", 1, 0, 10_000, 10_000, true),
        ("level 20 is free", 20, 0, 20_000, 20_000, true),
        ("a level 20 subclass pays", 20, 1, 20_000, 10_600, true),
        ("a shortfall", 45, 0, 100, 100, false),
    ] {
        let (mut world, mut rx) = teleporter_world(adena);
        set_level_class(&mut world, 3001, level, 0);
        world.player_mut(3001).class_index = class_index;
        bypass(&mut world, 1, &format!("npc_{NPC_OID}_teleport NORMAL 0"));
        let pkts = drain(&mut rx);
        assert_eq!(adena_of(&world, 3001), after, "{what}");
        assert_eq!(
            has_opcode(&pkts, server_packets::opcodes::TELEPORT_TO_LOCATION),
            goes,
            "{what}"
        );
        let spot = if goes { (1000, 2000, -25) } else { (0, 0, 0) };
        assert_eq!(at(&world, 3001), spot, "{what}");
        assert_eq!(
            has_sm(&pkts, server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA),
            !goes,
            "{what}"
        );
    }
}

#[test]
fn teleporter_rejects_malformed_and_wrong_npc() {
    let (mut world, mut rx) = teleporter_world(10_000);
    for cmd in [
        "teleport NORMAL 5",
        "teleport NOPE 0",
        "teleport NORMAL",
        "teleport NORMAL 0 extra",
    ] {
        bypass(&mut world, 1, &format!("npc_{NPC_OID}_{cmd}"));
        let pkts = drain(&mut rx);
        let teleported = has_opcode(&pkts, server_packets::opcodes::TELEPORT_TO_LOCATION);
        assert!(!teleported, "for {cmd}");
        assert_eq!(pos(&world, 3001), (0, 0), "for {cmd}");
    }
    assert_eq!(adena_of(&world, 3001), 10_000, "nothing ever charged");

    add_test_npc(&mut world, NPC_OID + 1, 30002, "Folk", 5, 100, 0, 0);
    world.data.teleporters.insert_for_test(
        30002,
        data::teleporter_data::TeleportHolder {
            name: "NORMAL".into(),
            teleport_type: data::teleporter_data::TeleportType::Normal,
            locations: vec![data::teleporter_data::TeleportLocation {
                x: 1,
                y: 2,
                z: 3,
                name: None,
                npc_string_id: -1,
                fee_id: 57,
                fee_count: 0,
                castle_ids: Vec::new(),
            }],
        },
    );
    bypass(
        &mut world,
        1,
        &format!("npc_{}_teleport NORMAL 0", NPC_OID + 1),
    );
    drain(&mut rx);
    let pos = world.position(3001);
    assert_eq!(
        (pos.x, pos.y),
        (0, 0),
        "non-teleporter NPC must not teleport"
    );
}

fn unstuck_skill() -> Skill {
    Skill {
        id: 2099,
        name: "Escape".into(),
        magic_type: 2,
        magic_level: 0,
        hit_time: 300_000,
        effects: vec![model::skill::effects::SkillEffect::Escape {
            dest: model::skill::effects::EscapeDest::Town,
        }],
        ..Default::default()
    }
}

#[test]
fn unstuck_casts_escape_and_teleports_to_town() {
    let (mut world, ..) = test_world();
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
    world.cfg.character.unstuck_interval = 30;
    with_town(&mut world);
    world.data.skill_data.insert_for_test(unstuck_skill());
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    // The bare test template spawns at 0 HP, and the finish phase's HP check
    // needs a live caster.
    world.vitals_mut(3001).cur_hp = 100.0;

    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(52));
    let pkts = drain(&mut rx);
    let sms = ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    let use_s1 = sms
        .iter()
        .position(|id| *id == server_packets::sm_ids::YOU_USE_S1)
        .expect("YOU_USE_S1 for the escape skill");
    let chat = sms
        .iter()
        .position(|id| *id == server_packets::sm_ids::S1_2)
        .expect("'You use Escape: 30 seconds.' chat line");
    assert!(
        use_s1 < chat,
        "the skill's YOU_USE_S1 precedes the handler's chat line (sms: {sms:?})"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "cast started"
    );
    assert!(world.objects.has_component::<Casting>(&3001));

    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(52));
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
    );

    advance_ticks(&mut world, 310);
    assert_eq!(
        at(&world, 3001),
        (5000, 6000, -25),
        "escaped to the town respawn (z lifted by 5)"
    );
    let landed = drain(&mut rx);
    assert!(
        landed
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION)
    );
    assert!(
        landed
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_CANCELED),
        "teleport must cancel the cast animation client-side"
    );
    assert!(
        !world.objects.has_component::<Casting>(&3001),
        "cast slot freed by the abort"
    );
}

#[test]
fn unstuck_says_nothing_when_the_cast_is_refused() {
    let (mut world, ..) = test_world();
    world.cfg.character.unstuck_interval = 30;
    world.data.skill_data.insert_for_test(Skill {
        mp_initial_consume: 50,
        ..unstuck_skill()
    });
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    {
        let vitals = world.vitals_mut(3001);
        vitals.cur_hp = 100.0;
        vitals.cur_mp = 0.0;
    }
    drain(&mut rx);

    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(52));
    let pkts = drain(&mut rx);
    assert!(
        !world.objects.has_component::<Casting>(&3001),
        "the cast must not have started"
    );
    assert!(
        !ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_2),
        "no 'You use Escape' line when the escape was refused"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "Java answers the refusal with ActionFailed"
    );
}

#[test]
fn loc_user_command_reports_region() {
    let (mut world, ..) = test_world();
    with_town(&mut world);
    let mut rx = ingame_player(&mut world, 1, 3001, 123, 456, -78);
    drain(&mut rx);
    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(0));
    let pkts = drain(&mut rx);
    assert_eq!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE),
        vec![924],
        "region locId is the SM id"
    );

    let mut rx2 = ingame_player(&mut world, 2, 3002, 500_000, 500_000, 0);
    drain(&mut rx2);
    user_commands::handle_bypass_user_cmd(&mut world, 2, &user_cmd_body(0));
    let pkts = drain(&mut rx2);
    assert_eq!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::CURRENT_LOCATION_S1]
    );

    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(255));
    assert!(
        drain(&mut rx).is_empty(),
        "unknown user command must be silent"
    );
}

/// The half-price window is computed in UTC; epoch day 0 was a Thursday, so day
/// 4 is a Monday.
#[test]
fn the_monday_tuesday_evening_window_halves_the_fee() {
    use crate::game_loop::npc::teleporter::is_half_price_window;

    const DAY: i64 = 86_400_000;
    const HOUR: i64 = 3_600_000;
    assert!(is_half_price_window(4 * DAY + 20 * HOUR));
    assert!(!is_half_price_window(4 * DAY + 19 * HOUR + 59 * 60_000));
    assert!(is_half_price_window(5 * DAY + 23 * HOUR));
    assert!(!is_half_price_window(6 * DAY + 20 * HOUR));
    assert!(!is_half_price_window(3 * DAY + 20 * HOUR));

    assert!(
        !is_half_price_window(FULL_PRICE_CLOCK),
        "FULL_PRICE_CLOCK drifted into the discount window"
    );

    let (mut world, _rx) = teleporter_world(0);
    world.player_mut(3001).level = 80;
    let holder = world
        .data
        .teleporters
        .holder(30001, "NORMAL")
        .expect("the fixture list")
        .clone();
    let loc = holder.locations[0].clone();
    let fee_at = |world: &World, now: i64| {
        crate::game_loop::npc::teleporter::calculate_fee_at(world, 80, 3001, &holder, &loc, now)
    };
    assert_eq!(
        fee_at(&world, 6 * DAY + 20 * HOUR),
        9_400,
        "Wednesday: full"
    );
    assert_eq!(
        fee_at(&world, 4 * DAY + 20 * HOUR),
        4_700,
        "Monday 20:00: half"
    );
}

#[test]
fn a_besieged_destination_and_a_ward_carrier_are_refused() {
    let (mut world, mut rx) = teleporter_world(20_000);
    world.cfg.character.teleport_while_siege_in_progress = false;
    world.player_mut(3001).level = 80;
    let mut click = |world: &mut World| {
        bypass(world, 1, &format!("npc_{NPC_OID}_teleport NORMAL 0"));
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
    };
    let mut holder = world
        .data
        .teleporters
        .holder(30001, "NORMAL")
        .expect("the fixture list")
        .clone();
    holder.locations[0].castle_ids = vec![1];
    world.data.teleporters.insert_for_test(30001, holder);
    let mut siege = model::siege::Siege::new(1);
    siege.in_progress = true;
    world.sieges.insert(1, siege);

    assert!(
        click(&mut world)
            .contains(&server_packets::sm_ids::YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE)
    );
    assert_eq!(pos(&world, 3001), (0, 0), "besieged: nobody moved");
    assert_eq!(adena_of(&world, 3001), 20_000, "nothing was charged");

    world.sieges.get_mut(&1).unwrap().in_progress = false;
    let mut flag = world.data.item_data.get(57).cloned().unwrap();
    flag.item_id = 9819;
    flag.name = "Combat Flag".into();
    world.data.item_data.insert_for_test(flag);
    let flag = inventory::add_inventory_item(&mut world, 3001, 9819, 1).unwrap()[0];

    assert!(
        click(&mut world)
            .contains(&server_packets::sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_POSSESSION_OF_A_WARD)
    );
    assert_eq!(pos(&world, 3001), (0, 0), "a ward: nobody moved");
    assert_eq!(adena_of(&world, 3001), 20_000, "nothing was charged");

    world.bag_mut(3001).remove_by_object_id(flag, 1);
    click(&mut world);
    assert_eq!(pos(&world, 3001), (1000, 2000), "nothing in the way");
}

#[test]
fn the_noble_list_page_gates_on_nobless() {
    let (mut world, mut rx) = teleporter_world(0);
    world.data.root = data::DIST_GAME.to_string();

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_showNoblesSelect"));
    let page = served_html(&mut rx).expect("the refusal page");
    assert!(
        page.contains("Only a Noblesse can use") && !page.contains("showTeleports"),
        "a non-noble gets the refusal page: {page}"
    );

    world.player_mut(3001).is_noble = true;
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_showNoblesSelect"));
    let page = served_html(&mut rx).expect("the noble page");
    assert!(
        page.contains("showTeleports"),
        "a noble gets the destination menu: {page}"
    );
}

const TELE_DIST: &str = data::DIST_GAME;

const ROXXY: (i32, i32, i32) = (-84108, 244_604, -3729);
const IN_GLUDIO_CASTLE: (i32, i32, i32) = (-17680, 109_519, -2656);

#[test]
fn town_gatekeeper_is_not_on_castle_ground() {
    let (mut world, mut rx) = teleporter_world(0);
    world.data.root = TELE_DIST.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(TELE_DIST).into();

    let roxxy = NPC_OID + 50;
    add_test_npc(
        &mut world,
        roxxy,
        30006,
        "Teleporter",
        70,
        ROXXY.0,
        ROXXY.1,
        ROXXY.2,
    );
    assert!(
        world
            .data
            .zone_data
            .nearest_castle_at(ROXXY.0, ROXXY.1, ROXXY.2)
            .is_some(),
        "findNearestCastle has no distance bound, so it answers for Talking Island too"
    );
    assert_eq!(
        crate::game_loop::npc::teleporter::castle_landing_page(&world, roxxy, 3001),
        None,
        "Roxxy stands in no castle's siege zone: Java falls through to super.showChatWindow"
    );

    show_chat_window(&mut world, 1, roxxy, 0);
    let page = served_html(&mut rx).expect("Roxxy's landing page");
    assert!(
        !page.contains("How dare you talk to me"),
        "no castle refusal for a town gatekeeper: {page}"
    );
    assert!(
        page.contains("showTeleports"),
        "she offers the teleport menu: {page}"
    );

    let castle_gk = NPC_OID + 51;
    add_test_npc(
        &mut world,
        castle_gk,
        30006,
        "Teleporter",
        70,
        IN_GLUDIO_CASTLE.0,
        IN_GLUDIO_CASTLE.1,
        IN_GLUDIO_CASTLE.2,
    );
    assert_eq!(
        crate::game_loop::npc::teleporter::castle_landing_page(&world, castle_gk, 3001),
        Some("castleteleporter-no.htm".to_string()),
        "inside the siege zone the castle branch still runs"
    );
}

#[test]
fn a_criminal_is_refused_by_merchants_that_have_a_pk_page() {
    const LECTOR: i32 = 30001;
    const NO_PK_PAGE: i32 = 30847;

    let (mut world, ..) = test_world();
    world.data.root = TELE_DIST.to_string();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    let lector = NPC_OID + 60;
    let ferris = NPC_OID + 61;
    add_test_npc(&mut world, lector, LECTOR, "Merchant", 40, 0, 0, 0);
    add_test_npc(&mut world, ferris, NO_PK_PAGE, "Merchant", 40, 0, 0, 0);

    let page = |w: &mut World, rx: &mut _, npc: i32| {
        drain(rx);
        show_chat_window(w, 1, npc, 0);
        served_html(rx)
    };

    let clean = page(&mut world, &mut rx, lector).expect("a page");
    assert!(
        !clean.contains("scoundrel"),
        "an honest player is served: {clean}"
    );

    world.player_mut(3001).reputation = -500;
    let refused = page(&mut world, &mut rx, lector).expect("a page");
    assert!(
        refused.contains("scoundrel"),
        "the criminal gets 30001-pk.htm: {refused}"
    );

    let served = page(&mut world, &mut rx, ferris).expect("a page");
    assert!(
        !served.contains("scoundrel"),
        "no -pk.htm means no refusal: {served}"
    );
}
