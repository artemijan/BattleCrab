//! Clan / pledge packets (G11).

use commons::network::PacketWriter;

use super::ex;
use super::opcodes;

/// Java `Clan.getCastleId`/`getHideoutId`/`getFortId`/`isAtWar` — what the
/// pledge windows show of the clan's residences and wars.
#[derive(Debug, Clone, Copy, Default)]
pub struct PledgeStanding {
    pub castle_id: i32,
    pub hideout_id: i32,
    pub fort_id: i32,
    pub at_war: bool,
}

/// Port of `serverpackets/PledgeShowInfoUpdate` — the clan-info refresh.
pub fn pledge_show_info_update(
    clan: &crate::model::clan::Clan,
    standing: PledgeStanding,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_INFO_UPDATE);
    w.write_i32(clan.id);
    w.write_i32(1); // Config.SERVER_ID
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    w.write_i32(0); // castle state
    w.write_i32(standing.hideout_id);
    w.write_i32(standing.fort_id);
    w.write_i32(clan.rank);
    w.write_i32(clan.reputation_score); // reputation score
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(clan.ally_id);
    w.write_string(&clan.ally_name);
    w.write_i32(clan.ally_crest_id);
    w.write_i32(i32::from(standing.at_war));
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeInfo` — the compact clan name/ally answer
/// to `RequestPledgeInfo`, sent when the client needs a clan's display names
/// (e.g. rendering another player's pledge). Ally name is empty until the
/// alliance system lands (a later milestone).
pub fn pledge_info(clan: &crate::model::clan::Clan) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_INFO);
    w.write_i32(1); // Config.SERVER_ID
    w.write_i32(clan.id);
    w.write_string(&clan.name);
    w.write_string(&clan.ally_name);
    w.into_bytes()
}

/// The roster header fields that come from outside the clan itself: the
/// server id and the alliance leader's names (Java's `_allyMasterLeaderName`,
/// `_allyMasterName`, `_allyClansNames`; empty outside an alliance).
#[derive(Debug, Default, Clone)]
pub struct PledgeRosterContext {
    pub server_id: i32,
    pub ally_master_leader: String,
    pub ally_master: String,
    pub ally_clans: String,
    /// `AltClanMembersTimeForBonus`, for each member's online status.
    pub members_time_for_bonus_ms: i64,
}

/// Port of `serverpackets/PledgeShowMemberListAll` — one unit's roster, with
/// per-member online status resolved live against the world registry.
/// `pledge` is the sub-unit and its leader's name, `None` for the main clan.
pub fn pledge_show_member_list_all(
    clan: &crate::model::clan::Clan,
    pledge: Option<(&crate::model::clan::SubPledge, &str)>,
    is_sub_pledge: bool,
    standing: PledgeStanding,
    ctx: &PledgeRosterContext,
    objects: &crate::store::EntityStore,
) -> Vec<u8> {
    let pledge_id = pledge.map_or(0, |(p, _)| p.id);
    let (name, leader_name) = match pledge {
        Some((p, leader)) => (p.name.as_str(), leader),
        None => (clan.name.as_str(), clan.leader_name()),
    };
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL);
    w.write_i32(i32::from(!is_sub_pledge));
    w.write_i32(clan.id);
    w.write_i32(ctx.server_id);
    w.write_i32(pledge_id);
    w.write_string(name);
    w.write_string(leader_name);
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    w.write_i32(0);
    w.write_i32(standing.hideout_id);
    w.write_i32(standing.fort_id);
    w.write_i32(clan.rank);
    w.write_i32(clan.reputation_score); // reputation score
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(clan.ally_id);
    w.write_string(&clan.ally_name);
    w.write_i32(clan.ally_crest_id);
    w.write_string(&ctx.ally_master_leader);
    w.write_string(&ctx.ally_master);
    w.write_string(&ctx.ally_clans);
    w.write_i32(i32::from(standing.at_war));
    w.write_i32(0); // territory castle id
    let members: Vec<_> = clan
        .members
        .iter()
        .filter(|m| m.pledge_type == pledge_id)
        .collect();
    w.write_i32(members.len() as i32);
    for m in members {
        let player = objects.get_component::<crate::model::Player>(&m.char_id);
        w.write_string(&m.name);
        w.write_i32(m.level);
        w.write_i32(m.class_id);
        // An offline member reads as 1/1, as in Java.
        w.write_i32(player.map_or(1, |p| i32::from(p.is_female)));
        w.write_i32(player.map_or(1, |p| p.race));
        w.write_i32(if player.is_some() { m.char_id } else { 0 });
        w.write_i32(i32::from(m.sponsor != 0));
        w.write_u8(m.online_status(player.is_some(), ctx.members_time_for_bonus_ms));
    }
    w.into_bytes()
}

/// Java `PledgeShowMemberListAll.sendAllTo(player)`: one roster per founded
/// sub-unit, then the main clan's (sent with `isSubPledge` set, so its first
/// field is 0).
pub fn pledge_show_member_list_send_all(
    clan: &crate::model::clan::Clan,
    standing: PledgeStanding,
    ctx: &PledgeRosterContext,
    objects: &crate::store::EntityStore,
) -> Vec<Vec<u8>> {
    let mut units: Vec<_> = clan.sub_pledges.values().collect();
    units.sort_by_key(|p| p.id);
    let mut out: Vec<Vec<u8>> = units
        .into_iter()
        .map(|p| {
            let leader = clan
                .member(p.leader_id)
                .map(|m| m.name.as_str())
                .unwrap_or("");
            pledge_show_member_list_all(clan, Some((p, leader)), false, standing, ctx, objects)
        })
        .collect();
    out.push(pledge_show_member_list_all(
        clan, None, true, standing, ctx, objects,
    ));
    out
}

/// Port of `serverpackets/PledgeShowMemberListUpdate` — one member's
/// online-status/level/unit refresh, pushed to the rest of the clan. An
/// offline member goes out with object id and unit 0; the sponsor flag is
/// set only for an academy member with a sponsor. `online_status` is
/// `ClanMember.getOnlineStatus`: 0 offline, 1 online, 2 online past
/// `AltClanMembersTimeForBonus`.
pub fn pledge_show_member_list_update(
    m: &crate::model::clan::ClanMember,
    online_status: u8,
) -> Vec<u8> {
    let online = online_status > 0;
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE);
    w.write_string(&m.name);
    w.write_i32(m.level);
    w.write_i32(m.class_id);
    w.write_i32(m.sex);
    w.write_i32(m.race);
    if online {
        w.write_i32(m.char_id);
        w.write_i32(m.pledge_type);
    } else {
        w.write_i32(0);
        w.write_i32(0);
    }
    let academy = m.pledge_type == crate::model::clan::SUBUNIT_ACADEMY;
    w.write_i32(i32::from(academy && m.sponsor != 0));
    w.write_u8(online_status);
    w.into_bytes()
}

/// Port of `serverpackets/AskJoinPledge` — the clan-invite confirm dialog on
/// the invited player's screen. Essence always ends it with a 0 and an empty
/// string, whatever unit the invite is for.
pub fn ask_join_pledge(requestor_oid: i32, requestor_name: &str, pledge_name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ASK_JOIN_PLEDGE);
    w.write_i32(requestor_oid);
    w.write_string(requestor_name);
    w.write_string(pledge_name);
    w.write_i32(0);
    w.write_string("");
    w.into_bytes()
}

/// Port of `serverpackets/JoinPledge` — tells the accepting client which clan
/// it just entered (sent before the roster/info burst).
pub fn join_pledge(clan_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::JOIN_PLEDGE);
    w.write_i32(clan_id);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeShowMemberListAdd` — one new member appended
/// to the other members' open clan windows. Only sent for a member who just
/// accepted, so the online field is always their object id.
pub fn pledge_show_member_list_add(m: &crate::model::clan::ClanMember) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_ADD);
    w.write_string(&m.name);
    w.write_i32(m.level);
    w.write_i32(m.class_id);
    w.write_i32(0);
    w.write_i32(1);
    w.write_i32(m.char_id); // online
    w.write_i32(m.pledge_type);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeShowMemberListDelete` — one member removed
/// from the online members' clan windows (leave/oust).
pub fn pledge_show_member_list_delete(name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE);
    w.write_string(name);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeCount` — the member-count refresh the
/// Classic client shows in the clan window header.
/// `ExShowCreatePledge` (0xFE:0x1F0): open the client's clan-creation dialog.
pub fn ex_show_create_pledge() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_CREATE_PLEDGE);
    w.into_bytes()
}

pub fn ex_pledge_count(count: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_COUNT);
    w.write_i32(count);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeShowMemberListDeleteAll` — the opcode-only
/// packet that tells the client to close/clear its clan window. Sent to each
/// member when their clan is dissolved (`//pledge dismiss`).
pub fn pledge_show_member_list_delete_all() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeSkillList` — the clan window's skill tab. The
/// port folds sub-unit (squad) skills into the main clan skill set (no
/// sub-pledges modelled), so the squad-skill section is always empty.
pub fn pledge_skill_list(skills: &[(i32, i32)], sub_skills: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_SKILL_LIST);
    w.write_i32(skills.len() as i32);
    w.write_i32(sub_skills.len() as i32);
    for &(id, level) in skills {
        w.write_i32(id);
        w.write_i16(level as i16);
        w.write_i16(0); // sub level
    }
    // The squad skills: the sub-unit type, the skill, its level.
    for &(sub_type, id, level) in sub_skills {
        w.write_i32(sub_type);
        w.write_i32(id);
        w.write_i16(level as i16);
        w.write_i16(0); // sub level
    }
    w.into_bytes()
}

/// `ExSubPledgeSkillAdd` (0xFE:0x77): a squad skill a unit just learned.
pub fn ex_sub_pledge_skill_add(sub_type: i32, skill_id: i32, level: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SUB_PLEDGE_SKILL_ADD);
    w.write_i32(sub_type);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeSkillListAdd` — one clan skill just learned.
pub fn pledge_skill_list_add(skill_id: i32, level: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_SKILL_LIST_ADD);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.into_bytes()
}

/// Port of `serverpackets/GMViewPledgeInfo` — the GM `//pledge info` clan dump.
/// `viewer_name` is Java's `_player.getName()` (the inspected clan member the GM
/// targeted). Ally and war stay zero; the residences, reputation, level and
/// rank are live.
pub fn gm_view_pledge_info(
    clan: &crate::model::clan::Clan,
    standing: PledgeStanding,
    viewer_name: &str,
    objects: &crate::store::EntityStore,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_VIEW_PLEDGE_INFO);
    w.write_i32(0);
    w.write_string(viewer_name);
    w.write_i32(clan.id);
    w.write_i32(0);
    w.write_string(&clan.name);
    w.write_string(clan.leader_name());
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    w.write_i32(standing.hideout_id);
    w.write_i32(standing.fort_id);
    w.write_i32(clan.rank);
    w.write_i32(clan.reputation_score);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(clan.ally_id);
    w.write_string(&clan.ally_name);
    w.write_i32(clan.ally_crest_id);
    w.write_i32(i32::from(standing.at_war));
    w.write_i32(0); // T3 unknown
    w.write_i32(clan.members.len() as i32);
    for m in &clan.members {
        let online = objects.has_component::<crate::model::Player>(&m.char_id);
        w.write_string(&m.name);
        w.write_i32(m.level);
        w.write_i32(m.class_id);
        w.write_i32(m.sex);
        w.write_i32(m.race);
        // Protocol 140 writes the online object id as a byte, so only its low
        // eight bits reach the client, as in Java.
        w.write_u8(if online { m.char_id as u8 } else { 0 });
        w.write_i32((m.sponsor != 0) as i32);
        w.write_i32(0);
    }
    w.into_bytes()
}

// ---------------------------------------------------------------------------
// Clan entry (recruitment) — the query slice; the full ClanEntryManager
// board/waiting-list system is G18.
// ---------------------------------------------------------------------------

/// Port of `serverpackets/ExPledgeRecruitApplyInfo` (0xFE:0x140) — the
/// player's clan-entry state, driving which recruitment buttons the clan
/// window shows. The int is Java's `ClanEntryStatus` ordinal: 0 DEFAULT,
/// 1 WAITING (clanless, application pending), 2 ORDERED (leader of a
/// recruiting clan).
pub fn ex_pledge_recruit_apply_info(status: i32) -> Vec<u8> {
    let mut w = ex(0x143);
    w.write_i32(status);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeRecruitBoardSearch` (0xFE:0x141) — one page
/// (`CLAN_PER_PAGE` = 12) of the clan recruitment board. `entries` are
/// `(clan_id, ally_id, crest_id, ally_crest_id, name, leader_name, level,
/// member_count, karma, information, application_type, recruit_type)` —
/// already the caller's sorted/filtered/paginated slice.
pub fn ex_pledge_recruit_board_search(
    current_page: i32,
    total_matching: usize,
    entries: &[(
        i32,
        i32,
        i32,
        i32,
        String,
        String,
        i32,
        i32,
        i32,
        String,
        i32,
        i32,
    )],
) -> Vec<u8> {
    const CLAN_PER_PAGE: usize = 12;
    let mut w = ex(0x144);
    w.write_i32(current_page);
    w.write_i32(total_matching.div_ceil(CLAN_PER_PAGE) as i32);
    w.write_i32(entries.len() as i32);
    for e in entries {
        w.write_i32(e.0); // clan id
        w.write_i32(e.1); // ally id
    }
    for e in entries {
        w.write_i32(e.2); // crest id
        w.write_i32(e.3); // ally crest id
        w.write_string(&e.4); // clan name
        w.write_string(&e.5); // leader name
        w.write_i32(e.6); // level
        w.write_i32(e.7); // member count
        w.write_i32(e.8); // karma
        w.write_string(&e.9); // information
        w.write_i32(e.10); // application type
        w.write_i32(e.11); // recruit type
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeRecruitInfo` (0xFE:0x13F) — a clan's
/// summary for the recruitment UI, with its founded sub-units.
pub fn ex_pledge_recruit_info(clan: &crate::model::clan::Clan) -> Vec<u8> {
    let mut w = ex(0x142);
    w.write_string(&clan.name);
    w.write_string(clan.leader_name());
    w.write_i32(clan.level);
    w.write_i32(clan.members.len() as i32);
    w.write_i32(clan.sub_pledges.len() as i32);
    for sp in clan.sub_pledges.values() {
        w.write_i32(sp.id);
        w.write_string(&sp.name);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ManagePledgePower` — the rank-privilege editor's
/// answer: the (possibly just-updated) privilege mask of one rank.
pub fn manage_pledge_power(rank: i32, action: i32, privs: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MANAGE_PLEDGE_POWER);
    w.write_i32(rank);
    w.write_i32(action);
    w.write_i32(privs);
    w.into_bytes()
}

/// Port of `serverpackets/PledgePowerGradeList` — the rank list (rank id +
/// `party`, the latter always 0 as in Java's `RankPrivs`).
pub fn pledge_power_grade_list(ranks: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_POWER_GRADE_LIST);
    w.write_i32(ranks.len() as i32);
    for &rank in ranks {
        w.write_i32(rank);
        w.write_i32(0); // party
    }
    w.into_bytes()
}

/// Port of `serverpackets/PledgeReceivePowerInfo` — one member's rank + the
/// privilege mask that rank currently holds.
pub fn pledge_receive_power_info(power_grade: i32, name: &str, privs: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_RECEIVE_POWER_INFO);
    w.write_i32(power_grade);
    w.write_string(name);
    w.write_i32(privs);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeReceiveMemberInfo` — the member-detail pane of
/// the clan window.
///
/// `clan_name` is always the clan's own name; Salvation no longer names the
/// sub-unit. `partner_name` is Java's `getApprenticeOrSponsorName()`: this
/// member's apprentice if they sponsor one, else their sponsor, else empty.
pub fn pledge_receive_member_info(
    m: &crate::model::clan::ClanMember,
    clan_name: &str,
    partner_name: &str,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_RECEIVE_MEMBER_INFO);
    w.write_i32(m.pledge_type);
    w.write_string(&m.name);
    w.write_string(&m.title);
    w.write_i32(m.power_grade);
    w.write_string(clan_name);
    w.write_string(partner_name);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeReceiveWarList` — the clan window's war tab.
/// Entries: `(clan_name, state_ordinal, remaining_time, score, kill_to_start)`.
pub fn pledge_receive_war_list(tab: i32, wars: &[(String, i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_RECEIVE_WAR_LIST);
    w.write_i32(tab);
    w.write_i32(wars.len() as i32);
    for (name, state, remaining, score, to_start) in wars {
        w.write_string(name);
        w.write_i32(*state);
        w.write_i32(*remaining);
        w.write_i32(*score);
        w.write_i32(0); // recent change in points
        w.write_i32(*to_start);
    }
    w.into_bytes()
}

/// Port of `serverpackets/SurrenderPledgeWar` — the ack sent to the player who
/// declared defeat.
pub fn surrender_pledge_war(pledge_name: &str, player_name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SURRENDER_PLEDGE_WAR);
    w.write_string(pledge_name);
    w.write_string(player_name);
    w.into_bytes()
}

/// Port of `serverpackets/AskJoinAlly` — the alliance-invite dialog on the
/// target clan leader's screen (the two null strings match Java's writes).
pub fn ask_join_ally(requestor_oid: i32, requestor_name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ASK_JOIN_ALLIANCE);
    w.write_i32(requestor_oid);
    w.write_string(""); // ally name — Java writes null
    w.write_string(""); // unknown — Java writes null
    w.write_string(requestor_name);
    w.into_bytes()
}

/// Port of `serverpackets/AllianceInfo` — the ally window: header (name,
/// totals, leader clan + player) and one row per member clan
/// `(name, level, leader_name, total, online)`.
pub fn alliance_info(
    ally_name: &str,
    total: i32,
    online: i32,
    leader_clan: &str,
    leader_player: &str,
    clans: &[(String, i32, String, i32, i32)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ALLIANCE_INFO);
    w.write_string(ally_name);
    w.write_i32(total);
    w.write_i32(online);
    w.write_string(leader_clan);
    w.write_string(leader_player);
    w.write_i32(clans.len() as i32);
    for (name, level, leader, c_total, c_online) in clans {
        w.write_string(name);
        w.write_i32(0);
        w.write_i32(*level);
        w.write_string(leader);
        w.write_i32(*c_total);
        w.write_i32(*c_online);
    }
    w.into_bytes()
}

/// Port of `serverpackets/PledgeReceiveSubPledgeCreated` — announces a newly
/// founded sub-unit to the clan window.
pub fn pledge_receive_sub_pledge_created(pledge_id: i32, name: &str, leader_name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED);
    w.write_i32(1);
    w.write_i32(pledge_id);
    w.write_string(name);
    w.write_string(leader_name);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeCrest` — the small-crest bitmap answer to
/// `RequestPledgeCrest`. Essence leads with the clan id and writes the length
/// twice.
pub fn pledge_crest(clan_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_CREST);
    w.write_i32(clan_id);
    w.write_i32(crest_id);
    write_crest_data(&mut w, data);
    w.into_bytes()
}

/// Port of `serverpackets/AllyCrest` — the ally-crest bitmap answer to
/// `RequestAllyCrest`: crest id, then the clan id, then the data.
pub fn ally_crest(crest_id: i32, clan_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ALLIANCE_CREST);
    w.write_i32(crest_id);
    w.write_i32(clan_id);
    write_crest_data(&mut w, data);
    w.into_bytes()
}

/// The crest tail both packets share: the length twice and the bytes, or a
/// lone 0 without a crest.
fn write_crest_data(w: &mut PacketWriter, data: Option<&[u8]>) {
    match data {
        Some(d) => {
            w.write_i32(d.len() as i32);
            w.write_i32(d.len() as i32);
            w.write_bytes(d);
        }
        None => w.write_i32(0),
    }
}

/// Port of `serverpackets/ExPledgeEmblem` — one 14336-byte chunk of the large
/// clan-crest bitmap (Java sends up to 5 chunks; on this dist's 2176-byte cap
/// a large crest always fits in a single chunk, but the loop is kept general).
pub fn ex_pledge_emblem(clan_id: i32, crest_id: i32, chunk_id: i32, chunk: &[u8]) -> Vec<u8> {
    const TOTAL_SIZE: i32 = 65_664;
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PLEDGE_EMBLEM);
    w.write_i32(1); // Config.SERVER_ID
    w.write_i32(clan_id);
    w.write_i32(crest_id);
    w.write_i32(chunk_id);
    w.write_i32(TOTAL_SIZE);
    w.write_i32(chunk.len() as i32);
    w.write_bytes(chunk);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeRecruitBoardDetail` (0xFE:0x142) — the
/// full detail pane for one recruiting clan (the board search only carries
/// the short `information` blurb).
pub fn ex_pledge_recruit_board_detail(
    clan_id: i32,
    karma: i32,
    information: &str,
    detailed_information: &str,
    application_type: i32,
    recruit_type: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_RECRUIT_BOARD_DETAIL);
    w.write_i32(clan_id);
    w.write_i32(karma);
    w.write_string(information);
    w.write_string(detailed_information);
    w.write_i32(application_type);
    w.write_i32(recruit_type);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeWaitingListApplied` (0xFE:0x143) — the
/// clan + application detail shown to a clanless player checking their own
/// pending application.
pub fn ex_pledge_waiting_list_applied(
    clan_id: i32,
    clan_name: &str,
    leader_name: &str,
    clan_level: i32,
    member_count: i32,
    karma: i32,
    information: &str,
    applicant_message: &str,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_WAITING_LIST_APPLIED);
    w.write_i32(clan_id);
    w.write_string(clan_name);
    w.write_string(leader_name);
    w.write_i32(clan_level);
    w.write_i32(member_count);
    w.write_i32(karma);
    w.write_string(information);
    w.write_string(applicant_message);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeWaitingList` (0xFE:0x144) — a clan
/// leader's applicant queue, `(player_id, name, class_id, level)` rows.
pub fn ex_pledge_waiting_list(applicants: &[(i32, String, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_WAITING_LIST);
    w.write_i32(applicants.len() as i32);
    for a in applicants {
        w.write_i32(a.0);
        w.write_string(&a.1);
        w.write_i32(a.2);
        w.write_i32(a.3);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeWaitingUser` (0xFE:0x145) — one
/// applicant's detail (their message to the clan).
pub fn ex_pledge_waiting_user(player_id: i32, message: &str) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_WAITING_USER);
    w.write_i32(player_id);
    w.write_string(message);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeDraftListSearch` (0xFE:0x146) — the
/// leader's search of clanless players, `(player_id, name, karma, class_id,
/// level)` rows.
pub fn ex_pledge_draft_list_search(rows: &[(i32, String, i32, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_DRAFT_LIST_SEARCH);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i32(r.0);
        w.write_string(&r.1);
        w.write_i32(r.2);
        w.write_i32(r.3);
        w.write_i32(r.4);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeWaitingListAlarm` (0xFE:0x147) — the
/// opcode-only ping that tells a clan leader a new application arrived.
pub fn ex_pledge_waiting_list_alarm() -> Vec<u8> {
    ex(opcodes::EX_PLEDGE_WAITING_LIST_ALARM).into_bytes()
}

/// One side of `ExPledgeBonusOpen`: the top level's threshold, the clan's
/// current count, the reached level and whether this member may claim.
pub struct PledgeBonusLine {
    pub highest_required: i32,
    pub current: i32,
    pub highest_skill_id: i32,
    /// The level the clan's previous count reached, if any.
    pub level: Option<i32>,
    pub can_claim: bool,
}

/// Port of `serverpackets/pledgebonus/ExPledgeBonusOpen`: members online,
/// then hunting. As Java writes it, a reached level shows the *top* level's
/// skill id.
pub fn ex_pledge_bonus_open(online: &PledgeBonusLine, hunting: &PledgeBonusLine) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_BONUS_UI_OPEN);
    for line in [online, hunting] {
        w.write_i32(line.highest_required);
        w.write_i32(line.current);
        w.write_u8(2);
        w.write_i32(if line.level.is_some() {
            line.highest_skill_id
        } else {
            0
        });
        w.write_u8(line.level.unwrap_or(0) as u8);
        w.write_u8(u8::from(line.can_claim));
    }
    w.into_bytes()
}

/// Port of `serverpackets/pledgebonus/ExPledgeBonusList`: each type's skill
/// ids by level, each list behind a 0 byte.
pub fn ex_pledge_bonus_list(online: &[i32], hunting: &[i32]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_BONUS_LIST);
    for ids in [online, hunting] {
        w.write_u8(0);
        for &id in ids {
            w.write_i32(id);
        }
    }
    w.into_bytes()
}

/// Port of `serverpackets/pledgebonus/ExPledgeBonusMarkReset` — the daily
/// clan bonus reset.
pub fn ex_pledge_activity_mark_reset() -> Vec<u8> {
    super::ex(opcodes::EX_PLEDGE_ACTIVITY_MARK_RESET).into_bytes()
}

/// Port of `serverpackets/pledgedonation/ExPledgeDonationInfo`: the points
/// left today, then whether the member is still too new to donate.
pub fn ex_pledge_donation_info(points: i32, accepted: bool) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_DONATION_INFO);
    w.write_i32(points);
    w.write_u8(u8::from(!accepted));
    w.into_bytes()
}

/// Port of `serverpackets/pledgedonation/ExPledgeDonationRequest`: the type,
/// the outcome, fixed filler, and the points left.
pub fn ex_pledge_donation_request(success: bool, kind: i32, points: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_DONATION_REQUEST);
    w.write_u8(kind as u8);
    w.write_i32(i32::from(success));
    w.write_i16(0);
    w.write_i32(3);
    w.write_i32(14);
    w.write_i64(0);
    w.write_i16(0);
    w.write_i32(points);
    w.into_bytes()
}

/// One member of `ExPledgeContributionList`.
pub struct PledgeContributionRow {
    pub name: String,
    pub weekly: i32,
    pub total: i32,
}

/// Port of `serverpackets/pledgedonation/ExPledgeContributionList`.
pub fn ex_pledge_contribution_list(rows: &[PledgeContributionRow]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_CONTRIBUTION_LIST);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_sized_string(&row.name);
        w.write_i32(row.weekly);
        w.write_i32(row.total);
    }
    w.into_bytes()
}

/// Port of `serverpackets/pledgeV3/ExPledgeV3Info`: the clan exp, its rank,
/// the announcement and whether it shows at login.
pub fn ex_pledge_v3_info(points: i32, rank: i32, announce: &str, show_on_enter: bool) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_V3_INFO);
    w.write_i32(points);
    w.write_i32(rank);
    w.write_sized_string(announce);
    w.write_u8(u8::from(show_on_enter));
    w.into_bytes()
}

/// One row of `ExPledgeEnemyInfoList`: the enemy clan's rank, id, name,
/// leader name, and the war's start in epoch seconds.
pub struct PledgeEnemyRow {
    pub rank: i32,
    pub clan_id: i32,
    pub name: String,
    pub leader_name: String,
    pub start_secs: i32,
}

/// Port of `serverpackets/pledgeV3/ExPledgeEnemyInfoList`.
pub fn ex_pledge_enemy_info_list(rows: &[PledgeEnemyRow]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_ENEMY_INFO_LIST);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.rank);
        w.write_i32(row.clan_id);
        w.write_sized_string(&row.name);
        w.write_sized_string(&row.leader_name);
        w.write_i32(row.start_secs);
    }
    w.into_bytes()
}

/// Port of `serverpackets/pledgeV3/ExPledgeClassicRaidInfo`: a clanless
/// player gets a bare 0; a clan member the Monster Arena stage and five
/// fixed `(1867, i)` pairs.
pub fn ex_pledge_classic_raid_info(stage: Option<i32>) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_CLASSIC_RAID_INFO);
    match stage {
        None => w.write_i32(0),
        Some(stage) => {
            w.write_i32(stage);
            w.write_i32(5);
            for i in 1..=5 {
                w.write_i32(1867);
                w.write_i32(i);
            }
        }
    }
    w.into_bytes()
}

/// Port of `serverpackets/pledgeV3/ExPledgeLevelUp`.
pub fn ex_pledge_level_up(level: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PLEDGE_LEVEL_UP);
    w.write_i32(level);
    w.into_bytes()
}

/// Port of `serverpackets/pledgeV3/ExAllianceCreateResult`: 1 created, 0
/// refused.
pub fn ex_alliance_create_result(result: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_ALLIANCE_CREATE);
    w.write_i32(result);
    w.into_bytes()
}

/// One side of `ExEnemyKillLog`.
pub struct EnemyKillLogLine {
    pub name: String,
    pub class_id: i32,
    pub race: i32,
    pub sex: i32,
    /// `getPvpStreak`.
    pub kills: i32,
}

/// Port of `serverpackets/ExEnemyKillLog` — a clan-war kill, to the killer's
/// clan (`is_enemy`) and to the victim's.
pub fn ex_enemy_kill_log(
    is_enemy: bool,
    killer: &EnemyKillLogLine,
    victim: &EnemyKillLogLine,
) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_ENEMY_KILL_LOG);
    w.write_u8(u8::from(is_enemy));
    for side in [killer, victim] {
        w.write_i16(100);
        w.write_sized_string(&side.name);
        w.write_i32(side.class_id);
        w.write_i32(side.race);
        w.write_i32(side.sex);
        w.write_i32(side.kills);
    }
    w.into_bytes()
}

/// `GetPledgeCrestPreset`: the clan and emblem ids the client asked about.
pub fn get_pledge_crest_preset(clan_id: i32, emblem_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_GET_PLEDGE_CREST_PRESET);
    w.write_i32(1);
    w.write_i32(clan_id);
    w.write_i32(emblem_id);
    w.into_bytes()
}
