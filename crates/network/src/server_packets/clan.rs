//! Clan / pledge packets (G11).

use super::opcodes;
use commons::network::{
    Field::{I32, Str, U8},
    Opcode, PacketWriter,
};
use commons::unsigned::ToUnsigned;
use data::model::clan_entry::PledgeRecruitInfo;

/// Java `Clan.getCastleId`/`getHideoutId`/`getRank`/`isAtWar` — what the
/// pledge windows show of the clan's residences, rank and wars.
#[derive(Debug, Clone, Copy, Default)]
pub struct PledgeStanding {
    pub castle_id: i32,
    pub hideout_id: i32,
    pub fort_id: i32,
    /// `ClanTable.getClanRank`: 0 below clan level 3, else 1 + the clans
    /// ranked above.
    pub rank: i32,
    pub at_war: bool,
}

/// Port of `pledgeV2/ExPledgeMasteryInfo`: used and total development
/// points, a fixed count of 16, then for each node with id below 17 its id, a
/// zero, and a state byte. The state is 2 when learned, 1 when learnable
/// (the clan level is met and the previous node, or either alternative, is
/// known), else 0.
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

/// Port of `pledgeV2/ExPledgeSkillInfo`.
#[must_use]
pub fn ex_pledge_skill_info(id: i32, level: i32, time_left: i32, availability: u8) -> Vec<u8> {
    opcodes::EX_PLEDGE_SKILL_INFO.packet(&[I32(id), I32(level), I32(time_left), U8(availability)])
}

/// Port of `pledgeV2/ExPledgeItemList`: the clan shop. Each product is the
/// item block of a count-0 `TradeItem` (object id 0, mana -1, time -9999),
/// then its state (0 locked below the product's clan level, 2 available),
/// the adena and fame prices, the level, and the activation and stock fields
/// Java leaves at zero.
#[must_use]
pub fn ex_pledge_item_list(
    clan_level: i32,
    shop: &data::clan_shop_data::ClanShopData,
    data: &data::GameData,
) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_ITEM_LIST.writer();
    let products = shop.products();
    w.write_i16(products.len() as i16);
    for p in products {
        if let Some(t) = data.item_data.get(p.item_id) {
            let mut item = data::model::inventory::ItemInstance::detached(0, p.item_id, 0, 0);
            item.mana_left = -1;
            crate::enter_world::write_item_entry(&mut w, &item, t, false);
        }
        w.write_u8(if clan_level < p.clan_level { 0 } else { 2 });
        w.write_i64(p.adena);
        w.write_i32(p.fame);
        w.write_u8(p.clan_level.cast_unsigned() as u8);
        w.write_u8(0); // required mastery
        w.write_i64(0); // activation price: adena
        w.write_i32(0); // activation price: reputation
        w.write_i32(0); // time to deactivation
        w.write_i32(0); // time to restock
        w.write_i16(0); // current stock
        w.write_i16(0); // total stock
    }
    w.into_bytes()
}

/// Port of `pledgeV2/ExPledgeItemBuy`: 0 success, 1 invalid, 2 locked,
/// 3 requirements not met.
#[must_use]
pub fn ex_pledge_item_buy(result: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_ITEM_BUY.ints(&[result])
}

/// `ExPledgeContributionInfo`'s first four reward tiers: the reputation shown
/// as needed and the fame shown as the reward, by claims made.
const CONTRIBUTION_REPUTATION_TIERS: [i32; 5] = [2000, 7000, 15000, 30000, 45000];
const CONTRIBUTION_FAME_TIERS: [i32; 5] = [1300, 3300, 5400, 10300, 10600];

/// Port of `pledgeV2/ExPledgeContributionInfo`: the cycle's score, the total,
/// then the next tier as reputation, -1, 0 and fame. With four or more claims
/// the tier is computed: `15000 × claims` and `10600 + (claims − 4) × 200`.
/// These display figures are not what the reward pays.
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

/// Port of `pledgeV2/ExPledgeContributionRank`: the cycle byte, the member
/// count, then per member a 1-based order, the name padded to 24 characters
/// (`%-24s`), the pledge type, and the cycle's two scores: current and total
/// for cycle 1, previous and previous total for any other. Java wrote no
/// scores for a cycle other than 0 or 1, which broke the rows (plan F11).
#[must_use]
pub fn ex_pledge_contribution_rank(
    cycle: u8,
    rows: &[(String, i32, data::model::clan::MemberContribution)],
) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_CONTRIBUTION_RANK.writer();
    w.write_u8(cycle);
    w.write_i32(rows.len() as i32);
    for (order, (name, pledge_type, c)) in rows.iter().enumerate() {
        w.write_i32(order as i32 + 1);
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

/// Port of `pledgeV2/ExPledgeMissionInfo`: the row count, then per mission
/// its id, progress and client status byte (0 hidden, 1 locked, 2 available,
/// 3 completed).
#[must_use]
pub fn ex_pledge_mission_info(rows: &[(i32, i32, u8)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_MISSION_INFO.rows(rows, |&(id, progress, status)| {
        [I32(id), I32(progress), U8(status)]
    })
}

/// Port of `pledgeV2/ExPledgeMissionRewardCount`: claims made, claims
/// available.
#[must_use]
pub fn ex_pledge_mission_reward_count(done: i32, available: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_MISSION_REWARD_COUNT.ints(&[done, available])
}

/// Port of `pledgeV2/ExPledgeAnnounce`: the clan notice and its on/off flag.
#[must_use]
pub fn ex_pledge_announce(notice: &str, enabled: bool) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_ANNOUNCE.writer();
    w.write_sized_string(notice);
    w.write_u8(u8::from(enabled));
    w.into_bytes()
}

/// Port of `pledgeV2/ExPledgeShowInfoUpdate` — the clan window's level
/// panel: the clan id, then `ClanLevelData`'s next-level cost and the common
/// and elite caps at the clan's level.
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

/// The clan hall, the fort, the rank (`getRank()`) and the reputation, with
/// the two zeros Java writes behind them.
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

/// What `PledgeShowInfoUpdate` and `PledgeShowMemberListAll` tell of a clan:
/// crest, level, residences, rank, reputation, alliance and the war flag.
pub fn write_pledge_state(
    w: &mut PacketWriter,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) {
    w.write_i32(clan.crest_id);
    w.write_i32(clan.level);
    w.write_i32(standing.castle_id);
    w.write_i32(0); // castle state
    write_pledge_homes_and_rank(w, clan, standing);
    write_pledge_alliance(w, clan, standing);
}

/// Port of `serverpackets/PledgeShowInfoUpdate` — the clan-info refresh.
#[must_use]
pub fn pledge_show_info_update(
    server_id: i32,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
) -> Vec<u8> {
    let mut w = opcodes::PLEDGE_SHOW_INFO_UPDATE.writer();
    w.write_i32(clan.id);
    w.write_i32(server_id); // Config.SERVER_ID
    write_pledge_state(&mut w, clan, standing);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/PledgeInfo` — the compact clan name/ally answer
/// to `RequestPledgeInfo`, sent when the client needs a clan's display names
/// (e.g. rendering another player's pledge).
#[must_use]
pub fn pledge_info(server_id: i32, clan: &data::model::clan::Clan) -> Vec<u8> {
    opcodes::PLEDGE_INFO.packet(&[
        I32(server_id), // Config.SERVER_ID
        I32(clan.id),
        Str(&clan.name),
        Str(&clan.ally_name),
    ])
}

/// Port of `serverpackets/PledgeShowMemberListUpdate` — one member's
/// online-status/level/unit refresh, pushed to the rest of the clan.
#[must_use]
pub fn pledge_show_member_list_update(m: &data::model::clan::ClanMember, online: bool) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE.packet(&[
        Str(&m.name),
        I32(m.level),
        I32(m.class_id),
        I32(0), // sex
        I32(0), // race
        I32(if online { m.char_id } else { 0 }),
        I32(m.pledge_type),
        I32(0), // has sponsor
        U8(0),
    ])
}

/// Port of `serverpackets/AskJoinPledge` — the clan-invite confirm dialog on
/// the invited player's screen. Java appends the pledge-type int only when
/// non-zero (the academy/sub-unit variant of the dialog).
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

/// Port of `serverpackets/JoinPledge` — tells the accepting client which clan
/// it just entered (sent before the roster/info burst).
#[must_use]
pub fn join_pledge(clan_id: i32) -> Vec<u8> {
    opcodes::JOIN_PLEDGE.ints(&[clan_id])
}

/// Port of `serverpackets/PledgeShowMemberListAdd` — one new member appended
/// to the other members' open clan windows. Only sent for a member who just
/// accepted, so the online field is always their object id.
#[must_use]
pub fn pledge_show_member_list_add(m: &data::model::clan::ClanMember) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_ADD.packet(&[
        Str(&m.name),
        I32(m.level),
        I32(m.class_id),
        I32(0),
        I32(1),
        I32(m.char_id), // online
        I32(m.pledge_type),
    ])
}

/// Port of `serverpackets/PledgeShowMemberListDelete` — one member removed
/// from the online members' clan windows (leave/oust).
#[must_use]
pub fn pledge_show_member_list_delete(name: &str) -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE.packet(&[Str(name)])
}

/// Port of `serverpackets/ExPledgeCount` — the member-count refresh the
/// Classic client shows in the clan window header.
#[must_use]
pub fn ex_pledge_count(count: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_COUNT.ints(&[count])
}

/// Port of `serverpackets/PledgeShowMemberListDeleteAll` — the opcode-only
/// packet that tells the client to close/clear its clan window. Sent to each
/// member when their clan is dissolved (`//pledge dismiss`).
#[must_use]
pub fn pledge_show_member_list_delete_all() -> Vec<u8> {
    opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL.packet(&[])
}

/// Port of `serverpackets/PledgeSkillList` — the clan window's skill tab:
/// the main set, then the squad skills as `(sub type, skill id, level)`.
#[must_use]
pub fn pledge_skill_list(skills: &[(i32, i32)], sub_skills: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_SKILL_LIST.writer();
    w.write_i32(skills.len() as i32);
    w.write_i32(sub_skills.len() as i32); // squad-skill count
    for &(id, level) in skills {
        w.write_i32(id);
        w.write_i16(level as i16);
        w.write_i16(0); // sub level
    }
    for &(sub_type, id, level) in sub_skills {
        w.write_i32(sub_type);
        w.write_i32(id);
        w.write_i16(level as i16);
        w.write_i16(0); // sub level
    }
    w.into_bytes()
}

/// Port of `serverpackets/PledgeSkillListAdd` — one clan skill just learned.
#[must_use]
pub fn pledge_skill_list_add(skill_id: i32, level: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_SKILL_LIST_ADD.ints(&[skill_id, level])
}

/// Port of `serverpackets/GMViewPledgeInfo` — the GM `//pledge info` clan dump.
/// `viewer_name` is Java's `_player.getName()` (the inspected clan member the GM
/// targeted). The castle, hideout, fort, rank and war flag come from
/// `standing`.
pub fn gm_view_pledge_info(
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
    viewer_name: &str,
    objects: &data::store::EntityStore,
) -> Vec<u8> {
    let mut w = opcodes::GM_VIEW_PLEDGE_INFO.writer();
    w.write_i32(0);
    w.write_string(viewer_name);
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
    w.write_i32(0); // `JoinDominionWarID`: territory wars are not in this chronicle
    w.write_i32(clan.members.len() as i32);
    for m in &clan.members {
        let online = objects.has_component::<data::model::Player>(&m.char_id);
        w.write_string(&m.name);
        w.write_i32(m.level);
        w.write_i32(m.class_id);
        w.write_i32(m.sex);
        w.write_i32(m.race);
        // The client reads `d` id, `d` active, `c` unused here. Java writes
        // the id as a byte and two ints after it: the same nine bytes, but
        // the id and the active flag arrive scrambled.
        w.write_i32(if online { m.char_id } else { 0 }); // `ID`: 0 is offline
        w.write_i32(i32::from(online)); // `MemberActive`
        w.write_u8(0); // unused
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
#[must_use]
pub fn ex_pledge_recruit_apply_info(status: i32) -> Vec<u8> {
    0x140_i16.ints(&[status])
}

/// Port of `serverpackets/ExPledgeRecruitBoardSearch` (0xFE:0x141) — one page
/// (`CLAN_PER_PAGE` = 12) of the clan recruitment board. `entries` are
/// `(clan_id, ally_id, crest_id, ally_crest_id, name, leader_name, level,
/// member_count, karma, information, application_type, recruit_type)` —
/// already the caller's sorted/filtered/paginated slice.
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
#[must_use]
pub fn ex_pledge_recruit_info(clan: &data::model::clan::Clan) -> Vec<u8> {
    let mut w = 0x13F_i16.writer();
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
#[must_use]
pub fn manage_pledge_power(rank: i32, action: i32, privs: i32) -> Vec<u8> {
    opcodes::MANAGE_PLEDGE_POWER.ints(&[rank, action, privs])
}

/// Port of `serverpackets/PledgePowerGradeList` — the rank list (rank id +
/// `party`, the latter always 0 as in Java's `RankPrivs`).
#[must_use]
pub fn pledge_power_grade_list(ranks: &[i32]) -> Vec<u8> {
    opcodes::EX_PLEDGE_POWER_GRADE_LIST.rows(ranks, |&rank| [I32(rank), I32(0)])
}

/// Port of `serverpackets/PledgeReceivePowerInfo` — one member's rank + the
/// privilege mask that rank currently holds.
#[must_use]
pub fn pledge_receive_power_info(power_grade: i32, name: &str, privs: i32) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECEIVE_POWER_INFO.packet(&[I32(power_grade), Str(name), I32(privs)])
}

/// Port of `serverpackets/PledgeReceiveMemberInfo` — the member-detail pane of
/// the clan window.
///
/// `clan_name` is always the clan's own name; Salvation no longer names the
/// sub-unit. `partner_name` is Java's `getApprenticeOrSponsorName()`: this
/// member's apprentice if they sponsor one, else their sponsor, else empty.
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

/// Port of `serverpackets/PledgeReceiveWarList` — the clan window's war tab.
/// Entries: `(clan_name, state_ordinal, remaining_time, score, progress,
/// kill_to_start)`; `progress` is `ClanWar.calculateWarProgress` as an
/// ordinal.
#[must_use]
pub fn pledge_receive_war_list(tab: i32, wars: &[(String, i32, i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_PLEDGE_RECEIVE_WAR_LIST.writer();
    w.write_i32(tab);
    w.write_i32(wars.len() as i32);
    for (name, state, remaining, score, progress, to_start) in wars {
        w.write_string(name);
        w.write_i32(*state);
        w.write_i32(*remaining);
        w.write_i32(*score);
        w.write_i32(*progress);
        w.write_i32(*to_start);
    }
    w.into_bytes()
}

/// Port of `serverpackets/SurrenderPledgeWar` — the ack sent to the player who
/// declared defeat.
#[must_use]
pub fn surrender_pledge_war(pledge_name: &str, player_name: &str) -> Vec<u8> {
    opcodes::SURRENDER_PLEDGE_WAR.packet(&[Str(pledge_name), Str(player_name)])
}

/// Port of `serverpackets/AskJoinAlly` — the alliance-invite dialog on the
/// target clan leader's screen: the inviter's object id, their alliance's
/// name, a string the client reads and drops, and the inviter's name.
#[must_use]
pub fn ask_join_ally(requestor_oid: i32, requestor_name: &str, ally_name: &str) -> Vec<u8> {
    opcodes::ASK_JOIN_ALLIANCE.packet(&[
        I32(requestor_oid),
        Str(ally_name),
        Str(""), // unused: the client reads this string and drops it
        Str(requestor_name),
    ])
}

/// Port of `serverpackets/AllianceInfo` — the ally window: header (name,
/// totals, leader clan + player) and one row per member clan
/// `(name, level, leader_name, total, online)`.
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
/// founded sub-unit to the clan window. Salvation never sends it
/// (`Clan.createSubPledge` has the broadcast commented out), and neither does
/// the port.
#[must_use]
pub fn pledge_receive_sub_pledge_created(pledge_id: i32, name: &str, leader_name: &str) -> Vec<u8> {
    opcodes::EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED.packet(&[
        I32(1),
        I32(pledge_id),
        Str(name),
        Str(leader_name),
    ])
}

/// Port of `serverpackets/PledgeCrest` — the small clan-crest bitmap answer
/// to `RequestPledgeCrest`. `data` is `None` for a missing/unset crest.
#[must_use]
pub fn pledge_crest(server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    crest_bitmap(opcodes::PLEDGE_CREST, server_id, crest_id, data)
}

/// Port of `serverpackets/AllyCrest` — the ally-crest bitmap answer to
/// `RequestAllyCrest`.
#[must_use]
pub fn ally_crest(server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    crest_bitmap(opcodes::ALLIANCE_CREST, server_id, crest_id, data)
}

fn crest_bitmap(opcode: u8, server_id: i32, crest_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    let data = data.unwrap_or_default();
    let mut w = opcode.writer();
    w.write_i32(server_id); // Config.SERVER_ID
    w.write_i32(crest_id);
    w.write_i32(data.len() as i32);
    w.write_bytes(data);
    w.into_bytes()
}

/// Port of `serverpackets/ExPledgeEmblem` — one 14336-byte chunk of the large
/// clan-crest bitmap (Java sends up to 5 chunks; on this dist's 2176-byte cap
/// a large crest always fits in a single chunk, but the loop is kept general).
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
    w.write_i32(server_id); // Config.SERVER_ID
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

/// Port of `serverpackets/ExPledgeWaitingListApplied` (0xFE:0x143) — the
/// clan + application detail shown to a clanless player checking their own
/// pending application.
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
        I32(clan.members.len() as i32),
        I32(recruit.map_or(0, |r| r.karma)),
        Str(recruit.map_or("", |r| &r.information)),
        Str(applicant_message),
    ])
}

/// Port of `serverpackets/ExPledgeWaitingList` (0xFE:0x144) — a clan
/// leader's applicant queue, `(player_id, name, class_id, level)` rows.
#[must_use]
pub fn ex_pledge_waiting_list(applicants: &[(i32, String, i32, i32)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_LIST.rows(applicants, |a| [I32(a.0), Str(&a.1), I32(a.2), I32(a.3)])
}

/// Port of `serverpackets/ExPledgeWaitingUser` (0xFE:0x145) — one
/// applicant's detail (their message to the clan).
#[must_use]
pub fn ex_pledge_waiting_user(player_id: i32, message: &str) -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_USER.packet(&[I32(player_id), Str(message)])
}

/// Port of `serverpackets/ExPledgeDraftListSearch` (0xFE:0x146) — the
/// leader's search of clanless players, `(player_id, name, karma, class_id,
/// level)` rows.
#[must_use]
pub fn ex_pledge_draft_list_search(rows: &[(i32, String, i32, i32, i32)]) -> Vec<u8> {
    opcodes::EX_PLEDGE_DRAFT_LIST_SEARCH.rows(rows, |r| {
        [I32(r.0), Str(&r.1), I32(r.2), I32(r.3), I32(r.4)]
    })
}

/// Port of `serverpackets/ExPledgeWaitingListAlarm` (0xFE:0x147) — the
/// opcode-only ping that tells a clan leader a new application arrived.
#[must_use]
pub fn ex_pledge_waiting_list_alarm() -> Vec<u8> {
    opcodes::EX_PLEDGE_WAITING_LIST_ALARM.packet(&[])
}
