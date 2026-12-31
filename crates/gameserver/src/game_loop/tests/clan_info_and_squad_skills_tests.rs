//! What a player sees of the clan: the CLAN block of `UserInfo`, and the
//! squad skills of a sub-unit.

use super::admin_player_commands_tests::{GM, PL, gm_and_player};
use super::*;
use commons::number::ToNumber;

use data::enums::UserInfoType;
use data::model::components::skills::ClanSkills;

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
    let title_units = v.p.title.encode_utf16().count().to_i32();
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
    assert_eq!(pkt.len().to_i32(), 9 + size);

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
        let p = world.player_mut(oid);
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
