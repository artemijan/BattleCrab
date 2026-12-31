//! Row 15's base opcodes — the client packets Java wires that the port had no
//! arm for. Each is a *re-request*: the client asking for state it was already
//! sent, usually because a window was reopened.
//!
//! `SnoopQuit` (0xB4) is covered in `snoop_tests` beside the rest of snooping.

use super::*;
use commons::unsigned::ToUnsigned;
use data::model::Player;
use network::server_packets::sm_ids;

/// `SkillList` — Java writes 0x5F.
const SKILL_LIST_OPCODE: u8 = 0x5F;

/// **`RequestMagicSkillList` (0x38) resends the skill list, the player's own
/// only.** That is the entire reason the packet carries an object id it could
/// have derived from the connection: the check stops a hand-built packet
/// reading another character's book.
#[test]
fn the_skill_list_can_be_re_requested_for_oneself_only() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut other = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut rx);
    drain(&mut other);

    for (whose, answered) in [(3001, true), (3002, false)] {
        let mut body = vec![cop::REQUEST_MAGIC_SKILL_LIST];
        body.extend_from_slice(&i32::to_le_bytes(whose));
        on_packet(&mut world, 1, &body);
        let sent = has_opcode(&drain(&mut rx), SKILL_LIST_OPCODE);
        assert_eq!(sent, answered, "{whose}");
        assert!(
            !has_opcode(&drain(&mut other), SKILL_LIST_OPCODE),
            "{whose}: nor is the other player sent one"
        );
    }
}

pub(super) fn with_clan(world: &mut World, clan_id: i32, members: &[i32]) {
    let clan = Clan {
        level: 0,
        ..test_clan(clan_id, members[0])
    };
    found_clan(world, clan, members);
}

/// Puts `clan` in the world, with `members` on its roster and, those who are
/// online, in it.
pub(super) fn found_clan(world: &mut World, mut clan: Clan, members: &[i32]) {
    let clan_id = clan.id;
    clan.members = members.iter().map(|&o| clan_member_p(o)).collect();
    world.clans.insert(clan_id, clan);
    for &oid in members {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_id = clan_id;
        }
    }
}

/// Client 1 gives the member `name` the title `title`.
fn give_title(world: &mut World, name: &str, title: &str) {
    let body = [name_body(name), name_body(title)].concat();
    send(world, 1, cop::REQUEST_GIVE_NICK_NAME, body);
}

/// **`RequestPledgeMemberList` (0x4D) resends the roster; a clanless player is
/// answered with nothing at all.** Java's `if (clan != null)` has no else
/// branch: no empty-roster packet and no error.
#[test]
fn the_clan_roster_can_be_re_requested() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut rx);

    on_packet(&mut world, 1, &[cop::REQUEST_PLEDGE_MEMBER_LIST]);
    assert!(
        drain(&mut rx).is_empty(),
        "no roster, and no complaint either"
    );

    with_clan(&mut world, 5000, &[3001, 3002]);
    drain(&mut rx);
    on_packet(&mut world, 1, &[cop::REQUEST_PLEDGE_MEMBER_LIST]);
    assert!(
        has_opcode(
            &drain(&mut rx),
            server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL
        ),
        "the roster goes back out"
    );
}

/// **`/gmlist` from a plain player reports no GMs even with one online.**
///
/// Not a stub: `GMStartupAutoList = False` on this dist, so `AdminData.addGm`
/// flags every GM hidden, and `sendListToPlayer` passes `includeHidden =
/// player.isGM()`. A normal player's list is therefore always empty. The test
/// exists because "GM online but list says none" reads like a bug.
#[test]
fn gmlist_hides_every_gm_from_a_plain_player() {
    let (mut world, ..) = admin_world();
    let _gm = ingame_player_access(&mut world, 1, 3001, 100);
    // `EnterWorld` → `AdminData.addGm(player, hidden)`; the fixture's login
    // shortcut skips it, and the flag is only ever set there.
    assert!(
        !world.data.gm.startup_auto_list,
        "this dist ships GMStartupAutoList = False"
    );
    crate::game_loop::admin::apply_gm_startup(&mut world, 1, 3001);
    let mut rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut rx);

    on_packet(&mut world, 2, &[cop::REQUEST_GM_LIST]);

    let msgs = sm_ids_of(&drain(&mut rx));
    assert!(
        msgs.contains(&sm_ids::THERE_ARE_NO_GMS_CURRENTLY_VISIBLE_IN_THE_PUBLIC_LIST_AS_THEY_MAY_BE_PERFORMING_OTHER_FUNCTIONS_AT_THE_MOMENT),
        "the player is told no GMs are visible, got {msgs:?}"
    );
    assert!(!msgs.contains(&sm_ids::GM_LIST), "and gets no header");
}

/// **A GM asking sees every GM, annotated `(invis)`.** `includeHidden` is
/// `player.isGM()`, which is the whole difference between the two callers.
#[test]
fn gmlist_shows_hidden_gms_to_a_gm() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 3001, 100);
    let _other_gm = ingame_player_access(&mut world, 2, 3002, 100);
    crate::game_loop::admin::apply_gm_startup(&mut world, 1, 3001);
    crate::game_loop::admin::apply_gm_startup(&mut world, 2, 3002);
    drain(&mut rx);

    on_packet(&mut world, 1, &[cop::REQUEST_GM_LIST]);

    let msgs = sm_ids_of(&drain(&mut rx));
    assert!(msgs.contains(&sm_ids::GM_LIST), "header sent, got {msgs:?}");
    assert_eq!(
        msgs.iter().filter(|&&m| m == sm_ids::GM_C1).count(),
        2,
        "one line per GM"
    );
    assert!(
        !msgs.contains(&sm_ids::THERE_ARE_NO_GMS_CURRENTLY_VISIBLE_IN_THE_PUBLIC_LIST_AS_THEY_MAY_BE_PERFORMING_OTHER_FUNCTIONS_AT_THE_MOMENT),
        "and no empty-list message"
    );
}

/// **`StartRotating` (0x5B) is broadcast but changes no state; `FinishRotating`
/// (0x5C) commits the new heading.** Without the commit a keyboard turn is a
/// client-side animation the server never learns about, and the next
/// `ValidatePosition` snaps the character back to its old heading.
#[test]
fn a_keyboard_turn_commits_the_heading_at_its_finish() {
    let (mut world, _db, _l) = quest_test_world();
    let mut turner_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    // A second player standing in range is who the rotation is *for*.
    let mut watcher_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let before = world.position(3001).heading;
    drain(&mut watcher_rx);
    let turn = |world: &mut World, opcode: u8, last: i32| {
        let mut body = vec![opcode];
        body.extend_from_slice(&32_000i32.to_le_bytes());
        body.extend_from_slice(&last.to_le_bytes());
        on_packet(world, 1, &body);
    };

    turn(&mut world, cop::START_ROTATING, 1);
    assert_eq!(world.position(3001).heading, before, "not until the finish");
    assert!(
        has_opcode(&drain(&mut watcher_rx), 0x7A),
        "but onlookers see the spin start (StartRotation)"
    );

    drain(&mut turner_rx);
    turn(&mut world, cop::FINISH_ROTATING, 0);
    assert_eq!(world.position(3001).heading, 32_000, "the server's too");
    assert!(
        has_opcode(&drain(&mut watcher_rx), 0x61),
        "onlookers are told the turn settled (StopRotation)"
    );
    assert!(
        has_opcode(&drain(&mut turner_rx), 0x61),
        "and so is the turner: `Player.broadcastPacket` includes self"
    );
}

/// **`Appearing` (0x3A) outside a teleport still refreshes `UserInfo`.**
/// Java's handler calls `onTeleported()` only while teleporting, but
/// `updateUserInfo()` unconditionally.
#[test]
fn appearing_without_a_teleport_sends_user_info() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    on_packet(&mut world, 1, &[cop::APPEARING]);

    assert!(
        has_opcode(&drain(&mut rx), network::user_info::OPCODE_USER_INFO),
        "the client gets its UserInfo"
    );
}

/// **`KeyboardMovement = False` silences both halves**, which is Java's own
/// early return and the only thing the config does.
#[test]
fn rotation_packets_are_inert_when_keyboard_movement_is_off() {
    let (mut world, _db, _l) = quest_test_world();
    world.cfg.character.keyboard_movement = false;
    let _turner = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut watcher_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut watcher_rx);

    for opcode in [cop::START_ROTATING, cop::FINISH_ROTATING] {
        let mut body = vec![opcode];
        body.extend_from_slice(&32_000i32.to_le_bytes());
        body.extend_from_slice(&0i32.to_le_bytes());
        on_packet(&mut world, 1, &body);
        assert!(
            drain(&mut watcher_rx).is_empty(),
            "nothing is sent for {opcode:#04x}"
        );
    }

    assert_ne!(
        world.position(3001).heading,
        32_000,
        "the heading is not committed"
    );
}

/// A world whose datapack root points at the real `dist/game`, so
/// `data/html/...` resolves to actual files.
fn dist_html_world() -> World {
    let (mut world, _db, _l) = quest_test_world();
    world.data.root = data::DIST_GAME.to_string();
    world
}

/// `shop_world` plus an actually-equipable product, since every stock fixture
/// item has `body_part: 0` and so occupies no paperdoll slot at all — which
/// is exactly what `RequestPreviewItem` filters on.
fn preview_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, rx) = shop_world();
    world.cfg.general.wear_price = 10;
    world.cfg.general.wear_delay = 5;
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: PREVIEW_CHEST,
            name: "Preview Tunic".into(),
            kind: data::item_data::kinds::ItemKind::Armor,
            body_part: data::item_data::SLOT_CHEST,
            type2: 1,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .buy_lists
        .insert_for_test(data::buy_list_data::BuyList {
            list_id: 3,
            npcs: vec![30001],
            products: vec![
                data::buy_list_data::Product::unlimited(PREVIEW_CHEST, 100, 0),
                // An etc item with no paperdoll slot. Salvation charges it a
                // slot and draws nothing.
                data::buy_list_data::Product::unlimited(1061, 10, 0),
            ],
        });
    (world, rx)
}

/// `RequestPreviewItem` for lines of `preview_world`'s list.
fn preview_packet(items: &[i32]) -> Vec<u8> {
    let mut body = vec![cop::REQUEST_PREVIEW_ITEM];
    // An unknown, the list id and the count.
    for n in [0, 3, items.len() as i32].iter().chain(items) {
        body.extend_from_slice(&n.to_le_bytes());
    }
    body
}

/// The equipable line `preview_world` adds.
const PREVIEW_CHEST: i32 = 7_770_001;

/// **A noble titles themselves with no clan involved**: the self-branch runs
/// before every clan test. A commoner falls through to the clan branch and is
/// refused for want of the privilege.
#[test]
fn only_a_noble_can_title_themselves() {
    for noble in [true, false] {
        let (mut world, _db, _l) = quest_test_world();
        let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        world.player_mut(3001).is_noble = noble;
        assert_eq!(world.player(3001).clan_id, 0, "no clan at all");
        let name = world.player(3001).name.clone();
        drain(&mut rx);

        let mut body = vec![cop::REQUEST_GIVE_NICK_NAME];
        body.extend_from_slice(&name_body(&name));
        body.extend_from_slice(&name_body("Wanderer"));
        on_packet(&mut world, 1, &body);

        let (title, message) = if noble {
            ("Wanderer", sm_ids::YOUR_TITLE_HAS_BEEN_CHANGED)
        } else {
            ("", sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT)
        };
        assert_eq!(world.player(3001).title, title, "noble: {noble}");
        let out = drain(&mut rx);
        assert!(sm_ids_of(&out).contains(&message), "noble: {noble}");
        if noble {
            assert!(
                has_opcode(&out, server_packets::opcodes::NICK_NAME_CHANGED),
                "and onlookers get NicknameChanged"
            );
        }
    }
}

/// **A clan leader below level 3 cannot grant titles**, even holding the
/// privilege — the level gate sits after the privilege check.
#[test]
fn granting_a_title_needs_clan_level_three() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    with_clan(&mut world, 5000, &[3001, 3002]);
    world.player_mut(3001).clan_leader = true;
    drain(&mut rx);

    give_title(&mut world, "P3002", "Recruit");

    assert_eq!(world.player(3002).title, "", "no title at clan level 0");
    assert!(
        sm_ids_of(&drain(&mut rx))
            .contains(&sm_ids::THE_CLAN_MUST_BE_LEVEL_3_OR_ABOVE_TO_GRANT_A_TITLE),
        "and the reason is the clan level"
    );

    // Raise the clan to 3 and the same grant lands — on the *member*.
    world.clans.get_mut(&5000).unwrap().level = 3;
    give_title(&mut world, "P3002", "Recruit");
    assert_eq!(world.player(3002).title, "Recruit");
}

/// **A target outside the clan is a different refusal from an offline one.**
#[test]
fn a_title_target_must_be_a_clan_member() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _stranger = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    with_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    world.player_mut(3001).clan_leader = true;
    drain(&mut rx);

    give_title(&mut world, "P3002", "Outsider");

    assert_eq!(world.player(3002).title, "");
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER));
}

/// **`RequestLinkHtml` (0x22) serves a page out of `data/html/`.**
#[test]
fn a_link_html_serves_the_named_page() {
    let mut world = dist_html_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    offer_html_action(&world, 1, "link villagemaster/30031.htm");
    let mut body = vec![cop::REQUEST_LINK_HTML];
    body.extend_from_slice(&name_body("villagemaster/30031.htm"));
    on_packet(&mut world, 1, &body);

    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        "the page is served"
    );
}

/// **A path that climbs out of the html root is refused even when it would
/// otherwise resolve.**
///
/// `data/html/../html/villagemaster/30031.htm` normalises straight back to a
/// real page, and a page did offer the link — so the `..` check is the only
/// thing that says no. The same page by its plain path is served.
#[test]
fn a_link_html_path_cannot_escape_the_html_root() {
    let mut world = dist_html_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    for (link, served) in [
        ("", false),
        ("../html/villagemaster/30031.htm", false),
        ("villagemaster/30031.htm", true),
    ] {
        offer_html_action(&world, 1, &format!("link {link}"));
        let mut body = vec![cop::REQUEST_LINK_HTML];
        body.extend_from_slice(&name_body(link));
        on_packet(&mut world, 1, &body);
        assert_eq!(
            has_opcode(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
            served,
            "link {link:?}"
        );
    }
}

/// **`RequestPreviewItem` (0xC7) charges `WearPrice` per slot and sends the
/// outfit.** Nothing is equipped and nothing enters the bag — only the client's
/// drawing changes.
#[test]
fn trying_items_on_charges_per_slot_and_previews_them() {
    let (mut world, mut rx) = preview_world();
    let before = adena_of(&world, 3001);
    let inv_before = world.bag(3001).items().len();

    // Both products on the fixture list: the chest piece, and 1061, an etc
    // item with no paperdoll slot at all.
    let body = preview_packet(&[PREVIEW_CHEST, 1061]);
    on_packet(&mut world, 1, &body);

    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::SHOP_PREVIEW_INFO),
        "the outfit is sent"
    );
    // Both lines cost a slot: Salvation's `getPaperdollIndex` puts a slotless
    // item at `PAPERDOLL_TOTALSLOTS` rather than skipping it.
    assert_eq!(
        before - adena_of(&world, 3001),
        2 * i64::from(world.cfg.general.wear_price),
        "two slots charged"
    );
    assert_eq!(
        world.bag(3001).items().len(),
        inv_before,
        "nothing was actually given"
    );
}

/// **Two items competing for one paperdoll slot are refused**, and nothing is
/// charged — the check sits inside the pricing loop, before any adena moves.
#[test]
fn two_items_for_one_slot_are_refused() {
    let (mut world, mut rx) = preview_world();
    let before = adena_of(&world, 3001);

    let body = preview_packet(&[PREVIEW_CHEST, PREVIEW_CHEST]);
    on_packet(&mut world, 1, &body);

    let out = drain(&mut rx);
    assert!(
        !has_opcode(&out, server_packets::opcodes::SHOP_PREVIEW_INFO),
        "no outfit sent"
    );
    assert!(
        sm_ids_of(&out).contains(&sm_ids::YOU_CAN_NOT_TRY_THOSE_ITEMS_ON_AT_THE_SAME_TIME),
        "and the reason is given"
    );
    assert_eq!(adena_of(&world, 3001), before, "nothing charged");
}

/// **The fee goes through `reduceAdena(…, true)`**: a paid try-on says what
/// it cost, and one the player cannot afford is refused with "not enough
/// adena" twice (once from `reduceAdena`, once from `RequestPreviewItem`).
#[test]
fn a_try_on_pays_through_reduce_adena() {
    let (mut world, mut rx) = preview_world();
    let body = preview_packet(&[PREVIEW_CHEST]);
    on_packet(&mut world, 1, &body.clone());
    let out = drain(&mut rx);
    assert!(sm_ids_of(&out).contains(&sm_ids::S1_ADENA_DISAPPEARED));

    let held = adena_of(&world, 3001);
    world
        .bag_mut(3001)
        .remove_item(data::item_data::ADENA_ID, held);
    world.tick += 100; // past the transaction flood gate
    on_packet(&mut world, 1, &body);
    let out = drain(&mut rx);
    assert!(!has_opcode(
        &out,
        server_packets::opcodes::SHOP_PREVIEW_INFO
    ));
    assert_eq!(
        sm_ids_of(&out)
            .iter()
            .filter(|&&id| id == sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA)
            .count(),
        2
    );
}

/// **A GM with no merchant targeted gets nothing**: Java lets a GM past the
/// range gate, then stops at its "Null merchant!" return.
#[test]
fn a_gm_try_on_needs_a_merchant_targeted() {
    let (mut world, mut rx) = preview_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.player_mut(3001).access_level = 100;
    assert!(crate::game_loop::helpers::is_gm(&world, 3001));
    crate::game_loop::combat::target::set_ref(&mut world, 3001, None);
    let before = adena_of(&world, 3001);
    let body = preview_packet(&[PREVIEW_CHEST]);
    on_packet(&mut world, 1, &body);
    assert!(!has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::SHOP_PREVIEW_INFO
    ));
    assert_eq!(adena_of(&world, 3001), before);
}

/// **The try-on wears off after `WearDelay`**, telling the client to redraw
/// the real outfit.
#[test]
fn the_try_on_wears_off_after_the_delay() {
    let (mut world, mut rx) = preview_world();
    let body = preview_packet(&[PREVIEW_CHEST]);
    on_packet(&mut world, 1, &body);
    drain(&mut rx);

    let ticks = world.cfg.general.wear_delay.to_u64() * 10;
    advance_ticks(&mut world, ticks - 1);
    assert!(drain(&mut rx).is_empty(), "not yet");
    advance_ticks(&mut world, 1);
    let pkts = drain(&mut rx);
    assert!(
        sm_ids_of(&pkts).contains(&sm_ids::YOU_ARE_NO_LONGER_TRYING_ON_EQUIPMENT_2),
        "the outfit comes off"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == 0xFE && u16::from_le_bytes([p[1], p[2]]) == 0x156),
        "ExUserInfoEquipSlot redraws the real paperdoll"
    );
}

/// **`RequestGMCommand` (0x7E) answers each pane with its own packet, and
/// refuses a GM whose access level lacks `allowAltg`.**
#[test]
fn the_gm_view_panes_answer_and_honour_allow_alt_g() {
    // Java asks `isGM()` and `allowAltG()` apart, and either one alone is
    // refused without a word: made-up levels, since the dist's GM levels all
    // have both.
    const GM_WITHOUT_ALT_G: i32 = 77;
    const ALT_G_WITHOUT_GM: i32 = 78;

    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 3001, 100);
    let _target = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let target_name = world.player(3002).name.clone();
    drain(&mut rx);

    let pane = |world: &mut World, cmd: i32, name: &str| {
        let mut body = vec![cop::REQUEST_GM_COMMAND];
        body.extend_from_slice(&name_body(name));
        body.extend_from_slice(&cmd.to_le_bytes());
        on_packet(world, 1, &body);
    };

    pane(&mut world, 1, &target_name);
    let out = drain(&mut rx);
    assert!(
        has_opcode(&out, server_packets::opcodes::GM_VIEW_CHARACTER_INFO),
        "status pane"
    );
    assert!(
        has_opcode(&out, server_packets::opcodes::GM_HENNA_INFO),
        "with the dye panel beside it"
    );

    pane(&mut world, 3, &target_name);
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::GM_VIEW_SKILL_INFO),
        "skills pane"
    );

    pane(&mut world, 4, &target_name);
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::GM_VIEW_QUEST_INFO),
        "quests pane"
    );

    pane(&mut world, 6, &target_name);
    assert!(
        has_opcode(
            &drain(&mut rx),
            server_packets::opcodes::GM_VIEW_WAREHOUSE_WITHDRAW_LIST
        ),
        "warehouse pane"
    );

    for (level, is_gm) in [(GM_WITHOUT_ALT_G, true), (ALT_G_WITHOUT_GM, false)] {
        world
            .data
            .admin
            .insert_level_for_test(data::admin_data::AccessLevel {
                level,
                is_gm,
                allow_alt_g: !is_gm,
                ..Default::default()
            });
    }
    for level in [GM_WITHOUT_ALT_G, ALT_G_WITHOUT_GM, 0] {
        world.player_mut(3001).access_level = level;
        for command in [1, 3, 4, 6] {
            pane(&mut world, command, &target_name);
            assert!(
                drain(&mut rx).is_empty(),
                "access level {level} is refused pane {command}"
            );
        }
    }
}
