//! Round 26 backlog: the admin/other slice.

use super::*;

use data::enums::UserInfoType;
use data::model::components::combat::TargetRef;
use data::model::components::player::{AdminFlags, AdminVisuals};
use data::model::components::skills::ClanSkills;
use data::model::components::space::HiddenNpc;

const GM: i32 = 8901;
const PL: i32 = 8902;

/// A level-100 GM (client 1) and a plain player (client 2) near the test
/// door at (100, 0, -100), drained.
fn gm_and_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    set_position(&mut world, GM, (200, 0, -100));
    set_position(&mut world, PL, (250, 0, -100));
    drain(&mut gm);
    drain(&mut pl);
    (world, db_rx, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, &format!("admin_{line}"), false);
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

fn spawn_test_door(world: &mut World) -> i32 {
    crate::game_loop::npc::doors::spawn_door_for_test(
        world,
        test_door(26_000_001, data::door_data::DoorOpenMethod::None),
    )
}

/// The mask bytes and declared size of a `UserInfo` packet.
fn user_info_mask(pkt: &[u8]) -> ([u8; 3], i32) {
    let size = i32::from_le_bytes(pkt[5..9].try_into().unwrap());
    (pkt[11..14].try_into().unwrap(), size)
}

/// `new UserInfo(player, false)` + `addComponentType(CLAN)`: the CLAN bit
/// alone (mask index 15, the low bit of byte 1), the size counting only that
/// block, and the packet ending right after it.
#[test]
fn a_partial_user_info_carries_only_its_blocks() {
    let (world, _db, _gm, _pl) = gm_and_player();
    let v = crate::game_loop::character::player_info::player_view(&world, PL).unwrap();
    let title_units = v.p.title.encode_utf16().count() as i32;
    let pkt = network::user_info::user_info_of(
        &v,
        &world.data,
        &world.cfg.character,
        0,
        &[UserInfoType::Clan, UserInfoType::Clan],
    );
    let (mask, size) = user_info_mask(&pkt);
    assert_eq!(mask, [0x00, 0x01, 0x00]);
    assert_eq!(size, 5 + 32 + title_units * 2, "a doubled type counts once");
    assert_eq!(pkt.len() as i32, 9 + size);

    let full = network::user_info::user_info(&v, &world.data, &world.cfg.character, 0);
    assert_eq!(user_info_mask(&full).0, [0xFF, 0xFF, 0xFE]);
}

/// `RequestResetNickname` → `broadcastTitleInfo` → `broadcastUserInfo(CLAN)`.
#[test]
fn a_title_reset_sends_the_clan_block_alone() {
    let (mut world, _db, _gm, mut pl) = gm_and_player();
    crate::game_loop::character::nickname::handle_request_reset_nickname(&mut world, 2);
    let pkts = drain(&mut pl);
    let ui = pkts
        .iter()
        .find(|p| p[0] == network::user_info::OPCODE_USER_INFO)
        .expect("a UserInfo");
    assert_eq!(user_info_mask(ui).0, [0x00, 0x01, 0x00]);
}

/// `//setundying` on a door: Java's `Door` is a `Creature`, and its HP stops
/// at 1 (`CreatureStatus.reduceHp`).
#[test]
fn setundying_holds_a_door_at_one_hp() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let door = spawn_test_door(&mut world);
    world.objects.add_components(&GM, TargetRef(Some(door)));
    gm_cmd(&mut world, "setundying");
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&door)
            .is_some_and(|f| f.undying)
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "You made test_door undying."),
        "the door is named by its template"
    );
    let broke = crate::game_loop::siege::damage_door(&mut world, door, 5000);
    assert!(!broke);
    assert_eq!(
        world
            .objects
            .get_component::<data::model::door::Door>(&door)
            .unwrap()
            .current_hp,
        1
    );
}

/// `//setinvis` on a door hides it from players who are no GM; shown again
/// it is visible to all.
#[test]
fn setinvis_hides_a_door_from_players() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let door = spawn_test_door(&mut world);
    world.objects.add_components(&GM, TargetRef(Some(door)));
    gm_cmd(&mut world, "setinvis");
    assert!(world.objects.has_component::<HiddenNpc>(&door));
    assert!(crate::game_loop::space::visibility::hidden_from(
        &world, door, PL
    ));
    assert!(!crate::game_loop::space::visibility::hidden_from(
        &world, door, GM
    ));
    gm_cmd(&mut world, "setinvis");
    assert!(!crate::game_loop::space::visibility::hidden_from(
        &world, door, PL
    ));
}

/// `//ave_abnormal` on a door puts the effect on it (Java's door draws
/// nothing for it: `Creature.updateAbnormalVisualEffects` is empty).
#[test]
fn ave_abnormal_reaches_a_door() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let door = spawn_test_door(&mut world);
    world.objects.add_components(&GM, TargetRef(Some(door)));
    gm_cmd(&mut world, "ave_abnormal STEALTH");
    assert!(
        world
            .objects
            .get_component::<AdminVisuals>(&door)
            .is_some_and(|v| !v.0.is_empty())
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "test_door affected by STEALTH abnormal visual effect.")
    );
}

/// `//fight_calculator_show` against a targeted door: no `INVALID_TARGET`;
/// the door's column is its template HP and its zero regen.
#[test]
fn fight_calculator_takes_a_door() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let door = spawn_test_door(&mut world);
    world.objects.add_components(&GM, TargetRef(Some(door)));
    gm_cmd(&mut world, "fight_calculator_show");
    let html = served_any_html(&mut gm).expect("the report");
    assert!(
        html.contains("</td><td>1000</td></tr><tr><td>die</td>"),
        "{html}"
    );
    assert!(html.contains("<tr><td>got regen</td><td>"), "{html}");
    assert!(
        html.contains("</td><td>0</td></tr><tr><td>had HP</td>"),
        "{html}"
    );
}

/// The gatekeeper spawned at boot, before the global variables arrived: with
/// Venom dead, `start` takes him away as his `onSpawn` would have.
#[test]
fn venom_start_removes_the_gatekeeper_when_venom_is_dead() {
    const GATEKEEPER: i32 = 35506;
    for (venom_status, keepers) in [(0, 1), (1, 0)] {
        let (mut world, _db, _gm, _pl) = gm_and_player();
        register_npc_vitals(&mut world, GATEKEEPER, "Npc", 85, 1000.0, 100.0);
        crate::game_loop::npc::spawn::spawn_npc_at(&mut world, GATEKEEPER, 300, 0, -100, 0)
            .unwrap();
        crate::game_loop::upkeep::global_vars::set(&mut world, "VenomStatus", venom_status);
        crate::scripts::ai::areas::rune::rune_castle::venom::start(&mut world);
        advance_ticks(&mut world, 1);
        assert_eq!(
            world.npcs_with_id(GATEKEEPER).len(),
            keepers,
            "VenomStatus {venom_status}"
        );
    }
}

/// `Clan.addSkillEffects`: `_subPledgeSkills` (sub type 0) go to main-pledge
/// members, a sub-unit's skills to that unit's members; `PledgeSkillList`
/// carries both as squad skills.
#[test]
fn sub_pledge_skills_reach_their_members() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let clan_id = 0x3000_2601;
    let mut clan = test_clan(clan_id, GM);
    clan.sub_pledge_skills
        .insert(0, std::collections::BTreeMap::from([(370, 1)]));
    clan.sub_pledge_skills
        .insert(100, std::collections::BTreeMap::from([(371, 1)]));
    clan.sub_pledges.insert(
        100,
        data::model::clan::SubPledge {
            id: 100,
            name: "Royal".into(),
            leader_id: 0,
        },
    );
    world.clans.insert(clan_id, clan);
    for (oid, pledge_type) in [(GM, 0), (PL, 100)] {
        let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
        p.clan_id = clan_id;
        p.pledge_type = pledge_type;
        if !world.objects.has_component::<ClanSkills>(&oid) {
            world.objects.add_components(&oid, ClanSkills::default());
        }
    }
    crate::game_loop::clans::clan_skills::apply_clan_skills_to_member(&mut world, clan_id, GM);
    crate::game_loop::clans::clan_skills::apply_clan_skills_to_member(&mut world, clan_id, PL);
    assert!(has_clan_skill(&world, GM, 370));
    assert!(!has_clan_skill(&world, GM, 371));
    assert!(has_clan_skill(&world, PL, 371));
    assert!(!has_clan_skill(&world, PL, 370));

    let pkt = crate::game_loop::clans::clan_skills::pledge_skill_list_of(&world, clan_id);
    // ex opcode (1 + 2), main count, squad count.
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 2);
}
