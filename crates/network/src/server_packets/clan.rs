use super::opcodes;
use commons::network::{
    Field::{I32, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;
use data::model::clan_entry::PledgeRecruitInfo;

#[derive(Debug, Clone, Copy, Default)]
pub struct PledgeStanding {
    pub castle_id: i32,
    pub hideout_id: i32,
    pub fort_id: i32,
    /// 0 below clan level 3, else 1 + the clans ranked above.
    pub rank: i32,
    pub at_war: bool,
}

/// The state byte is 2 when learned, 1 when learnable, else 0; only nodes with
/// id below 17 are sent.
#[must_use]
pub fn ex_pledge_mastery_info(
    clan: &data::model::clan::Clan,
    masteries: &data::clan_mastery_data::ClanMasteryData,
) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_MASTERY_INFO.writer();
    w.write_i32(clan.used_development_points());
    w.write_i32(clan.total_development_points());
    w.write_i32(16);
    for m in masteries.masteries().filter(|m| m.id < 17) {
        w.write_i32(m.id);
        w.write_i32(0);
        let available = if clan.level < m.clan_level {
            false
        } else if m.previous_mastery_alt > 0 {
            clan.has_mastery(m.previous_mastery) || clan.has_mastery(m.previous_mastery_alt)
        } else if m.previous_mastery > 0 {
            clan.has_mastery(m.previous_mastery)
        } else {
            true
        };
        w.write_u8(if clan.has_mastery(m.id) {
            2
        } else {
            u8::from(available)
        });
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_pledge_skill_info(id: i32, level: i32, time_left: i32, availability: u8) -> Vec<u8> {
    opcodes::EX_PLEDGE_SKILL_INFO.packet(&[I32(id), I32(level), I32(time_left), U8(availability)])
}

/// State is 0 when locked below the product's clan level, 2 when available.
#[must_use]
pub fn ex_pledge_item_list(
    clan_level: i32,
    shop: &data::clan_shop_data::ClanShopData,
    data: &data::GameData,
) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_ITEM_LIST.writer();
    let products = shop.products();
    w.write_i16(products.len().to_i16());
    for p in products {
        if let Some(t) = data.item_data.get(p.item_id) {
            let mut item = data::model::inventory::ItemInstance::detached(0, p.item_id, 0, 0);
            item.mana_left = -1;
            crate::enter_world::write_item_entry(&mut w, &item, t, false);
        }
        w.write_u8(if clan_level < p.clan_level { 0 } else { 2 });
        w.write_i64(p.adena);
        w.write_i32(p.fame);
        w.write_byte(p.clan_level);
        w.write_u8(0);
        w.write_i64(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i16(0);
        w.write_i16(0);
    }
    w.into_bytes()
}

/// 0 success, 1 invalid, 2 locked, 3 requirements not met.
#[must_use]
pub fn ex_pledge_item_buy(result: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_ITEM_BUY.ints(&[result])
}

const CONTRIBUTION_REPUTATION_TIERS: [i32; 5] = [2000, 7000, 15000, 30000, 45000];
const CONTRIBUTION_FAME_TIERS: [i32; 5] = [1300, 3300, 5400, 10300, 10600];

/// With four or more claims the next tier is computed. These are display
/// figures, not what the reward pays.
#[must_use]
pub fn ex_pledge_contribution_info(score: i32, total: i32, claims: i32) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_CONTRIBUTION_INFO.writer();
    w.write_i32(score);
    w.write_i32(total);
    let (reputation, fame) = if claims < 4 {
        let i = claims.to_usize();
        (CONTRIBUTION_REPUTATION_TIERS[i], CONTRIBUTION_FAME_TIERS[i])
    } else {
        (15_000 * claims, 10_600 + (claims - 4) * 200)
    };
    w.write_i32(reputation);
    w.write_i32(-1);
    w.write_i32(0);
    w.write_i32(fame);
    w.into_bytes()
}

/// Cycle 1 shows the current and total scores, any other cycle the previous and
/// previous total. Names are padded to 24 characters.
#[must_use]
pub fn ex_pledge_contribution_rank(
    cycle: u8,
    rows: &[(String, i32, data::model::clan::MemberContribution)],
) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_CONTRIBUTION_RANK.writer();
    w.write_u8(cycle);
    w.write_i32(rows.len().to_i32());
    for (order, (name, pledge_type, c)) in rows.iter().enumerate() {
        w.write_i32(order.to_i32() + 1);
        w.write_string(&format!("{name:<24}"));
        w.write_i32(*pledge_type);
        if cycle == 1 {
            w.write_i32(c.current);
            w.write_i32(c.total);
        } else {
            w.write_i32(c.previous);
            w.write_i32(c.total_previous);
        }
    }
    w.into_bytes()
}

/// `rows` are `(id, progress, status)`; status 0 hidden, 1 locked, 2 available,
/// 3 completed.
#[must_use]
pub fn ex_pledge_mission_info(rows: &[(i32, i32, u8)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_MISSION_INFO.rows(rows, |&(id, progress, status)| {
        [I32(id), I32(progress), U8(status)]
    })
}

#[must_use]
pub fn ex_pledge_mission_reward_count(done: i32, available: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_MISSION_REWARD_COUNT.ints(&[done, available])
}

#[must_use]
pub fn ex_pledge_announce(notice: &str, enabled: bool) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_ANNOUNCE.writer();
    w.write_sized_string(notice);
    w.write_u8(u8::from(enabled));
    w.into_bytes()
}

#[must_use]
pub fn ex_pledge_show_info_update(
    clan: &data::model::clan::Clan,
    levels: &data::clan_level_data::ClanLevelData,
) -> Vec<u8> {
    opcodes::EX_PLEDGE_SHOW_INFO_UPDATE.ints(&[
        clan.id,
        levels.level_exp(clan.level),
        levels.common_member_limit(clan.level),
        levels.elite_member_limit(clan.level),
    ])
}

fn write_pledge_homes_and_rank(
    w: &mut PacketWriter,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) {
    w.write_i32(standing.hideout_id);
    w.write_i32(standing.fort_id);
    w.write_i32(standing.rank);
    w.write_i32(clan.reputation_score);
    w.write_i32(0);
    w.write_i32(0);
}

fn write_pledge_alliance(
    w: &mut PacketWriter,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) {
    w.write_i32(clan.ally_id);
    w.write_string(&clan.ally_name);
    w.write_i32(clan.ally_crest_id);
    w.write_i32(i32::from(standing.at_war));
}

pub fn write_pledge_state(
    w: &mut PacketWriter,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) {
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    w.write_i32(0);
    write_pledge_homes_and_rank(w, clan, standing);
    write_pledge_alliance(w, clan, standing);
}

#[must_use]
pub fn pledge_show_info_update(
    server_id: i32,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) -> Vec<u8> {
    let mut w = opcodes::PLEDGE_SHOW_INFO_UPDATE.writer();
    w.write_i32(clan.id);
    w.write_i32(server_id);
    write_pledge_state(&mut w, clan, standing);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

#[must_use]
pub fn pledge_info(server_id: i32, clan: &data::model::clan::Clan) -> Vec<u8> {
    opcodes::PLEDGE_INFO.packet(&[
        I32(server_id),
        I32(clan.id),
        Str(&clan.name),
        Str(&clan.ally_name),
    ])
}

#[must_use]
pub fn pledge_show_member_list_update(m: &data::model::clan::ClanMember, online: bool) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE.packet(&[
        Str(&m.name),
        I32(m.level),
        I32(m.class_id),
        I32(0),
        I32(0),
        I32(if online { m.char_id } else { 0 }),
        I32(m.pledge_type),
        I32(0),
        U8(0),
    ])
}

/// The pledge type is appended only when non-zero (academy or sub-unit invite).
#[must_use]
pub fn ask_join_pledge(
    requestor_oid: i32,
    requestor_name: &str,
    pledge_type: i32,
    pledge_name: &str,
) -> Vec<u8> {
    let mut w = opcodes::ASK_JOIN_PLEDGE.writer();
    w.write_i32(requestor_oid);
    w.write_string(requestor_name);
    w.write_string(pledge_name);
    if pledge_type != 0 {
        w.write_i32(pledge_type);
    }
    w.into_bytes()
}

#[must_use]
pub fn join_pledge(clan_id: i32) -> Vec<u8> {
    opcodes::JOIN_PLEDGE.ints(&[clan_id])
}

#[must_use]
pub fn pledge_show_member_list_add(m: &data::model::clan::ClanMember) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_ADD.packet(&[
        Str(&m.name),
        I32(m.level),
        I32(m.class_id),
        I32(0),
        I32(1),
        I32(m.char_id),
        I32(m.pledge_type),
    ])
}

#[must_use]
pub fn pledge_show_member_list_delete(name: &str) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE.packet(&[Str(name)])
}

#[must_use]
pub fn ex_pledge_count(count: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_COUNT.ints(&[count])
}

#[must_use]
pub fn pledge_show_member_list_delete_all() -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL.packet(&[])
}

/// `sub_skills` are `(sub type, skill id, level)`.
#[must_use]
pub fn pledge_skill_list(skills: &[(i32, i32)], sub_skills: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_SKILL_LIST.writer();
    w.write_i32(skills.len().to_i32());
    w.write_i32(sub_skills.len().to_i32());
    for &(id, level) in skills {
        w.write_i32(id);
        w.write_short(level);
        w.write_i16(0);
    }
    for &(sub_type, id, level) in sub_skills {
        w.write_i32(sub_type);
        w.write_i32(id);
        w.write_short(level);
        w.write_i16(0);
    }
    w.into_bytes()
}

#[must_use]
pub fn pledge_skill_list_add(skill_id: i32, level: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_SKILL_LIST_ADD.ints(&[skill_id, level])
}

/// `member_name` is the name of the inspected clan member.
pub fn gm_view_pledge_info(
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
    member_name: &str,
    objects: &data::store::EntityStore,
) -> Vec<u8> {
    let mut w = opcodes::GM_VIEW_PLEDGE_INFO.writer();
    w.write_i32(0);
    w.write_string(member_name);
    w.write_i32(clan.id);
    w.write_i32(0);
    w.write_string(&clan.name);
    w.write_string(clan.leader_name());
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    write_pledge_homes_and_rank(&mut w, clan, standing);
    w.write_i32(0);
    write_pledge_alliance(&mut w, clan, standing);
    w.write_i32(0);
    w.write_i32(clan.members.len().to_i32());
    for m in &clan.members {
        let online = objects.has_component::<data::model::Player>(&m.char_id);
        w.write_string(&m.name);
        w.write_i32(m.level);
        w.write_i32(m.class_id);
        w.write_i32(m.sex);
        w.write_i32(m.race);
        // The client reads an int id, an int active flag and one unused byte.
        w.write_i32(if online { m.char_id } else { 0 });
        w.write_i32(i32::from(online));
        w.write_u8(0);
    }
    w.into_bytes()
}

/// 0 default, 1 waiting (clanless, application pending), 2 ordered (leader of a
/// recruiting clan).
#[must_use]
pub fn ex_pledge_recruit_apply_info(status: i32) -> Vec<u8> {
    0x140_i16.ints(&[status])
}

/// `entries` are `(clan_id, ally_id, crest_id, ally_crest_id, name,
/// leader_name, level, member_count, karma, information, application_type,
/// recruit_type)`, already one page.
#[must_use]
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
    let mut w = 0x141_i16.writer();
    w.write_i32(current_page);
    w.write_i32(total_matching.div_ceil(CLAN_PER_PAGE).to_i32());
    w.write_i32(entries.len().to_i32());
    for e in entries {
        w.write_i32(e.0);
        w.write_i32(e.1);
    }
    for e in entries {
        w.write_i32(e.2);
        w.write_i32(e.3);
        w.write_string(&e.4);
        w.write_string(&e.5);
        w.write_i32(e.6);
        w.write_i32(e.7);
        w.write_i32(e.8);
        w.write_string(&e.9);
        w.write_i32(e.10);
        w.write_i32(e.11);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_pledge_recruit_info(clan: &data::model::clan::Clan) -> Vec<u8> {
    let mut w = 0x13F_i16.writer();
    w.write_string(&clan.name);
    w.write_string(clan.leader_name());
    w.write_i32(clan.level);
    w.write_i32(clan.members.len().to_i32());
    w.write_i32(clan.sub_pledges.len().to_i32());
    for sp in clan.sub_pledges.values() {
        w.write_i32(sp.id);
        w.write_string(&sp.name);
    }
    w.into_bytes()
}

#[must_use]
pub fn manage_pledge_power(rank: i32, action: i32, privs: i32) -> Vec<u8> {
    opcodes::MANAGE_PLEDGE_POWER.ints(&[rank, action, privs])
}

#[must_use]
pub fn pledge_power_grade_list(ranks: &[i32]) -> Vec<u8> {
    opcodes::EX_PLEDGE_POWER_GRADE_LIST.rows(ranks, |&rank| [I32(rank), I32(0)])
}

#[must_use]
pub fn pledge_receive_power_info(power_grade: i32, name: &str, privs: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECEIVE_POWER_INFO.packet(&[I32(power_grade), Str(name), I32(privs)])
}

/// `partner_name` is the member's apprentice if they sponsor one, else their
/// sponsor, else empty.
#[must_use]
pub fn pledge_receive_member_info(
    m: &data::model::clan::ClanMember,
    clan_name: &str,
    partner_name: &str,
) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECEIVE_MEMBER_INFO.packet(&[
        I32(m.pledge_type),
        Str(&m.name),
        Str(&m.title),
        I32(m.power_grade),
        Str(clan_name),
        Str(partner_name),
    ])
}

/// Entries are `(clan_name, state, remaining_time, score, progress,
/// kill_to_start)`.
#[must_use]
pub fn pledge_receive_war_list(tab: i32, wars: &[(String, i32, i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_RECEIVE_WAR_LIST.writer();
    w.write_i32(tab);
    w.write_i32(wars.len().to_i32());
    for (name, state, remaining, score, progress, to_start) in wars {
        w.write_string(name);
        w.write_i32s(&[*state, *remaining, *score, *progress, *to_start]);
    }
    w.into_bytes()
}

#[must_use]
pub fn surrender_pledge_war(pledge_name: &str, player_name: &str) -> Vec<u8> {
    opcodes::SURRENDER_PLEDGE_WAR.packet(&[Str(pledge_name), Str(player_name)])
}

#[must_use]
pub fn ask_join_ally(requestor_oid: i32, requestor_name: &str, ally_name: &str) -> Vec<u8> {
    opcodes::ASK_JOIN_ALLIANCE.packet(&[
        I32(requestor_oid),
        Str(ally_name),
        Str(""),
        Str(requestor_name),
    ])
}

/// Rows are `(name, level, leader_name, total, online)`.
#[must_use]
pub fn alliance_info(
    ally_name: &str,
    total: i32,
    online: i32,
    leader_clan: &str,
    leader_player: &str,
    clans: &[(String, i32, String, i32, i32)],
) -> Vec<u8> {
    let mut w = opcodes::ALLIANCE_INFO.writer();
    w.write_string(ally_name);
    w.write_i32(total);
    w.write_i32(online);
    w.write_string(leader_clan);
    w.write_string(leader_player);
    w.write_i32(clans.len().to_i32());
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

#[must_use]
pub fn pledge_receive_sub_pledge_created(pledge_id: i32, name: &str, leader_name: &str) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED.packet(&[
        I32(1),
        I32(pledge_id),
        Str(name),
        Str(leader_name),
    ])
}

#[must_use]
pub fn pledge_crest(server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    crest_bitmap(opcodes::PLEDGE_CREST, server_id, crest_id, data)
}

#[must_use]
pub fn ally_crest(server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    crest_bitmap(opcodes::ALLIANCE_CREST, server_id, crest_id, data)
}

fn crest_bitmap(opcode: u8, server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    let data = data.unwrap_or_default();
    let mut w = opcode.writer();
    w.write_i32(server_id);
    w.write_i32(crest_id);
    w.write_i32(data.len().to_i32());
    w.write_bytes(data);
    w.into_bytes()
}

/// One chunk, of at most 14336 bytes, of the large crest.
#[must_use]
pub fn ex_pledge_emblem(
    server_id: i32,
    clan_id: i32,
    crest_id: i32,
    chunk_id: i32,
    chunk: &[u8],
) -> Vec<u8> {
    const TOTAL_SIZE: i32 = 65_664;
    let mut w = opcodes::EX_PLEDGE_EMBLEM.writer();
    w.write_i32(server_id);
    w.write_i32(clan_id);
    w.write_i32(crest_id);
    w.write_i32(chunk_id);
    w.write_i32(TOTAL_SIZE);
    w.write_i32(chunk.len().to_i32());
    w.write_bytes(chunk);
    w.into_bytes()
}

#[must_use]
pub fn ex_pledge_recruit_board_detail(recruit: &PledgeRecruitInfo) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECRUIT_BOARD_DETAIL.packet(&[
        I32(recruit.clan_id),
        I32(recruit.karma),
        Str(&recruit.information),
        Str(&recruit.detailed_information),
        I32(recruit.application_type),
        I32(recruit.recruit_type),
    ])
}

#[must_use]
pub fn ex_pledge_waiting_list_applied(
    clan: &data::model::clan::Clan,
    recruit: Option<&PledgeRecruitInfo>,
    applicant_message: &str,
) -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_LIST_APPLIED.packet(&[
        I32(clan.id),
        Str(&clan.name),
        Str(clan.leader_name()),
        I32(clan.level),
        I32(clan.members.len().to_i32()),
        I32(recruit.map_or(0, |r| r.karma)),
        Str(recruit.map_or("", |r| &r.information)),
        Str(applicant_message),
    ])
}

/// `(player_id, name, class_id, level)` rows.
#[must_use]
pub fn ex_pledge_waiting_list(applicants: &[(i32, String, i32, i32)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_LIST.rows(applicants, |a| [I32(a.0), Str(&a.1), I32(a.2), I32(a.3)])
}

#[must_use]
pub fn ex_pledge_waiting_user(player_id: i32, message: &str) -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_USER.packet(&[I32(player_id), Str(message)])
}

/// `(player_id, name, karma, class_id, level)` rows.
#[must_use]
pub fn ex_pledge_draft_list_search(rows: &[(i32, String, i32, i32, i32)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_DRAFT_LIST_SEARCH.rows(rows, |r| {
        [I32(r.0), Str(&r.1), I32(r.2), I32(r.3), I32(r.4)]
    })
}

#[must_use]
pub fn ex_pledge_waiting_list_alarm() -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_LIST_ALARM.packet(&[])
}
