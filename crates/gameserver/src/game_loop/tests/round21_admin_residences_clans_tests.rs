//! Round 21 parity: admin batch A4 — residences and clans
//! (`docs/salvation/parity-audit-2026-12-24-round21-admin-residences-clans.md`).

use super::*;

use crate::model::components::combat::TargetRef;
use crate::model::components::space::Position;
use crate::network::server_packets::sm_ids;

const GM: i32 = 8401;
const PL: i32 = 8402;
const OTHER: i32 = 8403;

/// A level-100 GM (client 1, "P8401") and two players (clients 2 and 3,
/// "P8402" / "P8403"), all drained.
fn gm_and_players() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    let mut other = ingame_player_access(&mut world, 3, OTHER, 0);
    drain(&mut gm);
    drain(&mut pl);
    drain(&mut other);
    (world, gm, pl, other)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, build_admin(line));
}

fn gm_cmd_confirmed(world: &mut World, line: &str) {
    gm_cmd(world, line);
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

fn aim(world: &mut World, at: Option<i32>) {
    world.objects.add_components(&GM, TargetRef(at));
}

/// Clan `id` led by `leader`, with `members` on the roster and in the clan.
fn clan(world: &mut World, id: i32, leader: i32, members: &[i32]) {
    let mut c = test_clan(id, leader);
    c.members = members.iter().map(|&m| clan_member_p(m)).collect();
    world.clans.insert(id, c);
    for &m in members {
        if let Some(p) = world.objects.get_component_mut::<Player>(&m) {
            p.clan_id = id;
        }
    }
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

fn html(pkts: &[Vec<u8>]) -> Option<String> {
    pkts.iter().find_map(|p| decode_npc_html(p))
}

// --- AdminCastle -----------------------------------------------------------------

/// `setOwner` is `Castle.setOwner`: the new owner's members get the pledge
/// window and the victory fanfare (`updateOwnerInDB`).
#[test]
fn castle_set_owner_tells_the_clan() {
    let (mut world, mut gm, mut pl, _) = gm_and_players();
    world.castles = vec![castle_row(3, "Giran")];
    clan(&mut world, 700, PL, &[PL]);
    aim(&mut world, Some(PL));

    gm_cmd(&mut world, "castlemanage 3 setOwner LIGHT");
    assert_eq!(world.clans[&700].castle_id, 3);
    let to_owner = drain(&mut pl);
    assert!(has_opcode(
        &to_owner,
        server_packets::opcodes::PLEDGE_SHOW_INFO_UPDATE
    ));
    assert!(has_opcode(&to_owner, server_packets::opcodes::PLAY_SOUND));
    assert!(html(&drain(&mut gm)).is_some_and(|h| h.contains("Light")));

    // A side that is not LIGHT/DARK/NEUTRAL: Java threw; the port refuses.
    world.castles.push(castle_row(4, "Oren"));
    clan(&mut world, 701, OTHER, &[OTHER]);
    aim(&mut world, Some(OTHER));
    gm_cmd(&mut world, "castlemanage 4 setOwner PURPLE");
    assert_eq!(world.clans[&701].castle_id, 0);
    assert_eq!(texts(&drain(&mut gm)), vec!["Invalid parameters!!"]);
}

/// `takeCastle` is `Castle.removeOwner`: rented castle functions go, the
/// crest flag is left alone (only `setOwner` resets it).
#[test]
fn castle_take_removes_functions_but_not_the_crest_flag() {
    let (mut world, mut gm, mut pl, _) = gm_and_players();
    world.castles = vec![castle_row(3, "Giran")];
    clan(&mut world, 700, PL, &[PL]);
    world.clans.get_mut(&700).unwrap().castle_id = 3;
    world.castle_mut(3).unwrap().show_npc_crest = true;
    world.castle_functions.insert(
        (3, 1),
        model::castle::CastleFunc {
            level: 1,
            lease: 100,
            rate_ms: 1000,
            end_time: 0,
        },
    );

    gm_cmd(&mut world, "castlemanage 3 takeCastle");
    assert_eq!(world.clans[&700].castle_id, 0);
    assert!(world.castle_functions.is_empty(), "functions removed");
    assert!(world.castle(3).unwrap().show_npc_crest, "crest untouched");
    assert!(has_opcode(
        &drain(&mut pl),
        server_packets::opcodes::PLEDGE_SHOW_INFO_UPDATE
    ));
    drain(&mut gm);
}

/// `removeAttacker` strikes the target's clan (Java passed the GM: J, fixed);
/// the refusals of `addAttacker` / `addDeffender` go to the target; and
/// `showRegWindow` is the `SiegeInfo` window alone.
#[test]
fn castle_siege_roster_actions() {
    let (mut world, mut gm, mut pl, _) = gm_and_players();
    world.castles = vec![castle_row(3, "Giran"), castle_row(4, "Oren")];
    world.sieges.insert(3, model::siege::Siege::new(3));
    clan(&mut world, 700, PL, &[PL]);
    clan(&mut world, 800, GM, &[GM]);
    aim(&mut world, Some(PL));

    // An NPC castle has no defence: the line goes to the target.
    gm_cmd(&mut world, "castlemanage 3 addDeffender");
    assert_eq!(
        texts(&drain(&mut pl)),
        vec!["You cannot register as a defender because Giran is owned by NPC."]
    );
    assert!(texts(&drain(&mut gm)).is_empty());

    world
        .sieges
        .get_mut(&3)
        .unwrap()
        .add_clan(800, model::siege::SiegeClanType::Attacker);
    gm_cmd(&mut world, "castlemanage 3 addAttacker");
    assert!(world.sieges[&3].is_registered(700));
    gm_cmd(&mut world, "castlemanage 3 addAttacker");
    assert_eq!(
        sm_ids_of(&drain(&mut pl)),
        vec![sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE]
    );

    gm_cmd(&mut world, "castlemanage 3 removeAttacker");
    assert!(!world.sieges[&3].is_registered(700), "the target's clan");
    assert!(world.sieges[&3].is_registered(800), "not the GM's");

    // A clan owning another castle counts as registered (`checkIsRegistered`).
    world.clans.get_mut(&700).unwrap().castle_id = 4;
    gm_cmd(&mut world, "castlemanage 3 addAttacker");
    assert!(!world.sieges[&3].is_registered(700));
    assert_eq!(
        sm_ids_of(&drain(&mut pl)),
        vec![sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE]
    );

    drain(&mut gm);
    gm_cmd(&mut world, "castlemanage 3 showRegWindow");
    let pkts = drain(&mut gm);
    assert!(texts(&pkts).is_empty(), "no roster summary line");
}

// --- AdminFortSiege --------------------------------------------------------------

/// `THAT_IS_AN_INCORRECT_TARGET` (144), not `INVALID_TARGET`, and the fort
/// list's row break after every third cell.
#[test]
fn fort_siege_incorrect_target_and_list_rows() {
    let (mut world, mut gm, ..) = gm_and_players();
    for (id, name) in [(101, "Shanty"), (102, "Southern"), (103, "Hive")] {
        world.forts.insert(
            id,
            model::fort::Fort {
                id,
                name: name.into(),
                ..Default::default()
            },
        );
    }
    aim(&mut world, None);
    gm_cmd(&mut world, "add_fortattacker 101");
    gm_cmd(&mut world, "setfort 101");
    let pkts = drain(&mut gm);
    assert_eq!(
        sm_ids_of(&pkts),
        vec![
            sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            sm_ids::THAT_IS_AN_INCORRECT_TARGET
        ]
    );

    gm_cmd(&mut world, "fortsiege");
    let page = html(&drain(&mut gm)).expect("forts.htm");
    assert!(page.contains("Hive id: 103</a></td></tr><tr>"), "{page}");
}

// --- AdminClanHall ---------------------------------------------------------------

/// The list is `clanhall_list.htm`, four halls a page with the strip; one
/// hall's page is `clanhall_detail.htm` with grade, size and functions.
#[test]
fn clan_hall_list_and_detail_pages() {
    let (mut world, mut gm, ..) = gm_and_players();
    for id in 21..=26 {
        world.clan_halls.insert(id, hall(id, 0, (0, 0, 0)));
    }
    world.clan_halls.get_mut(&22).unwrap().grade = model::clan_hall::ClanHallGrade::B;
    world.clan_hall_functions.entry(22).or_default().insert(
        3,
        model::clan_hall::ActiveFunction {
            level: 2,
            expiration: 0,
        },
    );

    gm_cmd(&mut world, "clanhall");
    let page = html(&drain(&mut gm)).expect("list");
    assert!(page.contains("Clan Hall List:"));
    assert!(page.contains("&%24; (24)") && !page.contains("&%25; (25)"));
    assert!(page.contains("admin_clanhall page=1"), "pager");

    gm_cmd(&mut world, "clanhall page=1");
    let page = html(&drain(&mut gm)).expect("page 2");
    assert!(page.contains("&%25; (25)") && !page.contains("&%24; (24)"));

    gm_cmd(&mut world, "clanhall id=22");
    let page = html(&drain(&mut gm)).expect("detail");
    assert!(page.contains("B Grade"));
    assert!(page.contains("30 square feet"));
    assert!(page.contains("action=cancelFunc actionVal=3"));
    assert!(page.contains("01/01 00:00"), "dd/MM HH:mm");

    gm_cmd(&mut world, "clanhall id=22 action=cancelFunc actionVal=3");
    let page = html(&drain(&mut gm)).expect("detail after remove");
    assert!(page.contains("This Clan Hall doesn't have any Function yet."));

    gm_cmd(&mut world, "clanhall id=99 action=take");
    let pkts = drain(&mut gm);
    assert_eq!(
        texts(&pkts),
        vec!["Clan Hall with id 99 does not exist!"],
        "said once"
    );
    assert!(html(&pkts).is_some_and(|h| h.contains("Clan Hall List:")));
}

/// `give` needs a target in a clan without a hall; a refused give takes
/// nothing (Java called `setOwner(null)`: J, fixed). `take`, and the
/// teleports.
#[test]
fn clan_hall_give_take_and_teleport() {
    let (mut world, mut gm, ..) = gm_and_players();
    world.clan_halls.insert(21, hall(21, 0, (7000, 7000, 0)));
    world.clan_halls.insert(22, hall(22, 0, (0, 0, 0)));
    world.clan_halls.get_mut(&21).unwrap().banish = (9000, 9000, 0);
    clan(&mut world, 700, PL, &[PL]);
    clan(&mut world, 701, OTHER, &[OTHER]);
    world.clan_halls.get_mut(&22).unwrap().owner_id = 701;

    aim(&mut world, Some(PL));
    gm_cmd(&mut world, "clanhall id=21 action=give");
    assert_eq!(world.clan_halls[&21].owner_id, 700);
    drain(&mut gm);

    // A clan that already holds a hall is refused, and the hall stays put.
    aim(&mut world, Some(OTHER));
    gm_cmd(&mut world, "clanhall id=21 action=give");
    assert_eq!(world.clan_halls[&21].owner_id, 700);
    assert_eq!(
        sm_ids_of(&drain(&mut gm)),
        vec![sm_ids::THAT_IS_AN_INCORRECT_TARGET]
    );

    gm_cmd(&mut world, "clanhall id=21 action=take");
    assert_eq!(world.clan_halls[&21].owner_id, 0);
    gm_cmd(&mut world, "clanhall id=21 action=take");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["You cannot take Clan Hall which don't have any owner."]
    );

    gm_cmd(
        &mut world,
        "clanhall id=21 action=teleport actionVal=inside",
    );
    let p = world.objects.get_component::<Position>(&GM).unwrap();
    assert_eq!((p.x, p.y), (7000, 7000));
    gm_cmd(
        &mut world,
        "clanhall id=21 action=teleport actionVal=outside",
    );
    let p = world.objects.get_component::<Position>(&GM).unwrap();
    assert_eq!((p.x, p.y), (9000, 9000));
}

// --- AdminPledge -----------------------------------------------------------------

/// Salvation's `//pledge`: the GM when the target is not a player, a leader
/// check before every action but `create`, `info` by clan name, and the
/// Game panel after `rep` but not after a done `setlevel`.
#[test]
fn pledge_targets_checks_and_panel() {
    let (mut world, mut gm, ..) = gm_and_players();
    clan(&mut world, 700, PL, &[PL, OTHER]);
    world.clans.get_mut(&700).unwrap().name = "Lions".into();

    gm_cmd(&mut world, "pledge");
    let pkts = drain(&mut gm);
    assert_eq!(texts(&pkts), vec!["Not allowed Action on Clan"]);
    assert!(html(&pkts).is_some(), "the Game panel");

    // No target → the GM, who leads nothing.
    aim(&mut world, None);
    gm_cmd(&mut world, "pledge setlevel 3");
    assert_eq!(
        sm_ids_of(&drain(&mut gm)),
        vec![sm_ids::S1_IS_NOT_A_CLAN_LEADER]
    );

    aim(&mut world, Some(OTHER));
    gm_cmd(&mut world, "pledge rep 100");
    assert_eq!(
        sm_ids_of(&drain(&mut gm)),
        vec![sm_ids::S1_IS_NOT_A_CLAN_LEADER]
    );

    aim(&mut world, Some(PL));
    gm_cmd(&mut world, "pledge setlevel 6");
    let pkts = drain(&mut gm);
    assert_eq!(texts(&pkts), vec!["You set level 6 for clan Lions"]);
    assert!(html(&pkts).is_none(), "no panel after a done setlevel");

    gm_cmd(&mut world, "pledge rep 100");
    let pkts = drain(&mut gm);
    assert_eq!(
        texts(&pkts),
        vec!["You add 100 points to Lions's reputation. Their current score is 100"]
    );
    assert!(html(&pkts).is_some(), "rep re-shows the panel");

    gm_cmd(&mut world, "pledge info lions");
    assert!(has_opcode(
        &drain(&mut gm),
        server_packets::opcodes::GM_VIEW_PLEDGE_INFO
    ));
    gm_cmd(&mut world, "pledge info Nobody");
    assert!(drain(&mut gm).is_empty(), "an unknown clan sends nothing");

    gm_cmd(&mut world, "pledge create");
    assert_eq!(texts(&drain(&mut gm)), vec!["Please, enter clan name."]);
    gm_cmd(&mut world, "pledge fly");
    assert_eq!(texts(&drain(&mut gm)), vec!["Clan action not allowed."]);
}

// --- AdminClan -------------------------------------------------------------------

/// `getPlayer`: an object id must be online, a name must exist; the page
/// fills the castle, reputation and alliance.
#[test]
fn clan_info_player_lookup_and_fields() {
    let (mut world, mut gm, ..) = gm_and_players();
    world.castles = vec![castle_row(3, "Giran")];
    clan(&mut world, 700, PL, &[PL]);
    {
        let c = world.clans.get_mut(&700).unwrap();
        c.castle_id = 3;
        c.reputation_score = 1234;
        c.ally_id = 9;
        c.ally_name = "Pride".into();
    }

    gm_cmd(&mut world, "clan_info 99999");
    gm_cmd(&mut world, "clan_info Nobody");
    aim(&mut world, None);
    gm_cmd(&mut world, "clan_info");
    gm_cmd(&mut world, "clan_info P8401");
    assert_eq!(
        sm_ids_of(&drain(&mut gm)),
        vec![
            sm_ids::THAT_PLAYER_IS_NOT_ONLINE,
            sm_ids::INCORRECT_NAME_PLEASE_TRY_AGAIN,
            sm_ids::INVALID_TARGET,
            sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER
        ]
    );

    gm_cmd(&mut world, &format!("clan_info {PL}"));
    let page = html(&drain(&mut gm)).expect("claninfo.htm");
    assert!(page.contains("Giran"), "{page}");
    assert!(page.contains("1234"));
    assert!(page.contains("Pride"));
}

/// `//clan_changeleader` by name; an academy member is refused with the
/// message going to that member; the GM gets no line.
#[test]
fn clan_changeleader_by_name_and_academy() {
    let (mut world, mut gm, _pl, mut other) = gm_and_players();
    clan(&mut world, 700, PL, &[PL, OTHER]);
    world
        .objects
        .get_component_mut::<Player>(&OTHER)
        .unwrap()
        .lvl_joined_academy = 40;

    gm_cmd_confirmed(&mut world, "clan_changeleader P8403");
    assert_eq!(world.clans[&700].leader_id, PL);
    assert_eq!(
        sm_ids_of(&drain(&mut other)),
        vec![sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER]
    );

    world
        .objects
        .get_component_mut::<Player>(&OTHER)
        .unwrap()
        .lvl_joined_academy = 0;
    drain(&mut gm);
    gm_cmd_confirmed(&mut world, "clan_changeleader P8403");
    assert_eq!(world.clans[&700].leader_id, OTHER);
    assert!(texts(&drain(&mut gm)).is_empty(), "no port-only GM line");
}

/// `//clan_force_pending` takes digits only (`StringUtil.isNumeric`).
#[test]
fn clan_force_pending_needs_digits() {
    let (mut world, mut gm, ..) = gm_and_players();
    clan(&mut world, 700, PL, &[PL, OTHER]);
    world.clans.get_mut(&700).unwrap().new_leader_id = OTHER;

    gm_cmd_confirmed(&mut world, "clan_force_pending +700");
    assert_eq!(world.clans[&700].leader_id, PL);
    gm_cmd_confirmed(&mut world, "clan_force_pending 700");
    assert_eq!(world.clans[&700].leader_id, OTHER);
    assert!(texts(&drain(&mut gm)).contains(&"Task have been forcely executed.".to_string()));
}
