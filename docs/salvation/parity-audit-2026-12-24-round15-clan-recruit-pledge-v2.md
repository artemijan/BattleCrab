# Parity audit 15: clan recruitment board and pledge V2 (core-network batch 8)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestPledgeRecruitApplyInfo,RequestPledgeRecruitBoardAccess,RequestPledgeRecruitBoardDetail,RequestPledgeRecruitBoardSearch,RequestPledgeRecruitInfo,RequestPledgeSignInForOpenJoiningMethod,RequestPledgeWaitingApplied,RequestPledgeWaitingApply,RequestPledgeWaitingList,RequestPledgeWaitingUser,RequestPledgeWaitingUserAccept,RequestPledgeDraftListApply,RequestPledgeDraftListSearch}.java`, `serverpackets/{ExPledgeRecruitApplyInfo,ExPledgeRecruitBoardDetail,ExPledgeRecruitBoardSearch,ExPledgeRecruitInfo,ExPledgeWaitingList,ExPledgeWaitingListAlarm,ExPledgeWaitingListApplied,ExPledgeWaitingUser,ExPledgeDraftListSearch,ExPledgeCount}.java`, `clientpackets/pledgeV2/*.java` (15 files), `serverpackets/pledgeV2/*.java` (11 files), with the code they lean on (`ClanEntryManager`, `PledgeApplicantInfo`, `PledgeWaitingInfo`, `ClanEntryStatus`, `Clan.levelUpClan`/`takeReputationScore`, `ClanTable.destroyClan`, `EnterWorld`'s alarm, `ServerPackets`/`ExClientPackets` ids). Port = `crates/gameserver/src`: `game_loop/clans/{recruit,announce,contribution,shop,mastery,mission,ranks,mod}.rs`, `model/clan_entry.rs`, `network/server_packets/clan.rs`, `game_loop/client/{dispatch,flood,lobby}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round15_clan_recruit_pledge_v2_tests.rs`.

Every packet layout in the batch was compared field by field against Java's `writeImpl`/`readImpl`, and every opcode against `ServerPackets`/`ExClientPackets` (0xFE:0x13D–0x147 and 0x1D9–0x1EF out; ex 0xD3–0xDE, 0x111, 0x13E–0x14F in). The data managers behind them (`ClanEntryManager`'s storage and locks, `ClanLevelData`, `ClanMasteryData`, `ClanShopData`, `DailyMissionData`) were round 14's.

## 1. Recruitment board: client requests

Java `RequestPledge{Recruit*,Waiting*,DraftList*,SignInForOpenJoiningMethod}` vs `game_loop/clans/recruit.rs`, `clans/mod.rs::handle_request_pledge_recruit_{info,apply_info}`.

1. **J: `RequestPledgeWaitingUserAccept` had no privilege gate.** Java takes an accept or a reject from any member of the clan. **F** the invite privilege (`CL_JOIN_CLAN`, as `RequestJoinPledge` asks) is required for both; anyone else gets SM "You are not authorized to do that" and the application stays. Test `accepting_an_application_needs_the_invite_privilege`.
2. **J: accepting skipped the clan-side join checks.** Java's accept checks only the applicant (clanless, rejoin day passed), so a clan could take a member the day it dismissed one, or past its member cap. Its own open-joining sign-in checks both. **F** the accept makes the same two checks, with the same messages to the acceptor; the application stays. Test `accepting_an_application_checks_penalty_and_member_cap`.
3. **J: an open-joining sign-in ignored the joining method.** Java joins anyone who names a listed clan, so a crafted `RequestPledgeSignInForOpenJoiningMethod` skipped the leader's approval on an "apply" listing. **F** only an open listing (`application_type` 1, Java's "0 - Allow, 1 - Public") takes a self-join (`model/clan_entry.rs::APPLICATION_TYPE_OPEN`). Test `open_joining_needs_an_open_listing`.
4. **M: the draft search did not clamp its bounds.** Java clamps `levelMin`/`levelMax` to 0..107 as it reads them. **F** test `draft_search_clamps_bounds_and_reads_the_live_level`.
5. **M: the draft search and the applicant list used the stored name, level and class.** `PledgeWaitingInfo`/`PledgeApplicantInfo`'s getters read them from the player while online, so the filter, the sort and the rows follow a level-up or rename. The port used the copy taken at registration. **F** `recruit::live_identity`; the draft search filters and sorts on the live values. Tests `draft_search_clamps_bounds_and_reads_the_live_level`, `waiting_list_reads_an_online_applicants_class_and_level`.
6. **J: `RequestPledgeDraftListApply` refused everyone but a clan leader.** Java's gate is `clan == null || leader != player` → refuse, so no clanless player could join the waiting list it exists for. The port already took the clanless and refused clan members (with Java's message); now marked "J, fixed" in the code.
7. **M: a dissolved clan stayed on the board.** `ClanTable.destroyClan` calls `ClanEntryManager.removeFromClanList`; the port's `destroy_clan` did not, so the listing stayed in memory (searched, page count off by one) and its row until the next boot. **F** `destroy_clan` removes it. Test `a_dissolved_clan_leaves_the_recruitment_board`.
8. Compared and matching: every read order (including the unused trailing ints of the board search, the accept and the sign-in), `RequestPledgeRecruitApplyInfo`'s three states (ORDERED 1 / WAITING 4 / DEFAULT 0 from `ClanEntryStatus` ordinals), the board access's privilege gate and 0/1/2 actions with their lock messages, the board search's unsorted / sorted (clamped 1..4, filters as in `getSortedClanList`) / by-name branches, `RequestPledgeWaitingApply`'s WAITING ack and the leader's alarm, `RequestPledgeWaitingApplied`/`WaitingList`/`WaitingUser`'s clan-id gates and the queue fallback, the sign-in's penalty, rejoin-day and common-cap checks and the shared join path (`add_clan_member`: JoinPledge, grade 5, privileges, messages, residential skills, member-list add, info update, `ExPledgeCount`, member list to the joiner, user info), `RequestPledgeRecruitInfo`'s silent miss.

## 2. Recruitment board: server packets

Java `ExPledgeRecruit*`, `ExPledgeWaiting*`, `ExPledgeDraftListSearch`, `ExPledgeCount` vs `network/server_packets/clan.rs`.

1. **M: `ExPledgeWaitingList` wrote class 0 for every applicant.** Java writes `getClassId()`, the player's class while online (§1.5). **F**
2. **M: duplicate `ExPledgeWaitingListAlarm` builder.** `network/enter_world.rs` had a copy of `server_packets::ex_pledge_waiting_list_alarm`. **F** the copy is gone; `lobby.rs` sends the one in `server_packets/clan.rs` (Java's `EnterWorld` sends it to the clanless).
3. Java's `ExPledgeWaitingListApplied` dereferences the clan's listing and throws when the clan has left the board; the port answers with karma 0 and an empty blurb. Kept (J).
4. Compared and matching, byte for byte: `ExPledgeRecruitApplyInfo` (int), `ExPledgeRecruitBoardSearch` (page, `ceil(n/12)` pages, count, the id/ally pairs, then crest/ally crest/name/leader/level/members/karma/blurb/application/recruit type; start index clamped at 0), `ExPledgeRecruitBoardDetail`, `ExPledgeRecruitInfo` (sub-pledges without the main clan), `ExPledgeWaitingListApplied`, `ExPledgeWaitingUser`, `ExPledgeDraftListSearch` (id, name, karma, class, level), `ExPledgeWaitingListAlarm` (no body), `ExPledgeCount` (online members).

## 3. Pledge V2: announcement, level, info panel

Java `RequestExPledgeAnnounce`, `RequestExPledgeAnnounceSet`, `RequestExPledgeLevelUp`, `ExPledgeAnnounce`, `ExPledgeShowInfoUpdate`, `Clan.levelUpClan` vs `clans/announce.rs`, `clans/ranks.rs`.

1. Compared and matching: the announce pair (`ExPledgeShowInfoUpdate` then `ExPledgeAnnounce`: sized string + byte), the set's sized string + byte read, the leader-only set (plan F12) and `storeNotice`'s cut, the sanitised notice, `levelUpClan`'s leader / dissolution / level-15 / reputation gates, SM 1787 with the amount and the info update, the info panel (clan id, next-level cost, common and elite caps). `ON_PLAYER_CLAN_LEVELUP` has no listener on this dist.

## 4. Pledge V2: contribution

Java `RequestExPledgeContribution{Info,Rank,Reward}`, `ExPledgeContribution{Info,Rank}` vs `clans/contribution.rs`.

1. Compared and matching: the boolean / byte cycle reads, the info's score (current or previous) and total, the four display tiers and the computed fifth onward, the rank's byte cycle, member count, 1-based order, `%-24s` name, pledge type and the two scores (online from the player, offline from the record; F11 kept), the reward's Transaction flood slot, requirement, five-claim refusal, fame and message, the resend for this cycle.

## 5. Pledge V2: clan shop

Java `RequestExPledgeItem{List,Buy}`, `ExPledgeItem{List,Buy}` vs `clans/shop.rs`.

1. Compared and matching: the item block of each product then the state (0 locked / 2 available), prices, level and the zero fields; the buy's result codes in Java's order (clanless, count 1..10000, unknown product → 1; level → 2; weight/slots, adena/fame → 3), F6's real weight and slot check, the adena fee message, fame and user info, the obtained message and inventory update.

## 6. Pledge V2: mastery and timed skills

Java `RequestExPledgeMastery{Info,Set,Reset}`, `RequestExPledgeSkill{Info,Activate}`, `ExPledgeMasteryInfo`, `ExPledgeSkillInfo` vs `clans/mastery.rs`.

1. Compared and matching: the leader gates and their text, the set's checks in Java's order (with F1's lookup first and F5's spelling), the reputation take, flag, points and skills; the reset's 10000 price and teardown; the skill info's previous-mastery table, seconds left and 2/1/0 states; the activate's switch-off first (F2, F3), price, prerequisite and the 15-day `ExPledgeSkillInfo(id, 1, 1296000, 2)`; `ExPledgeMasteryInfo`'s fixed count 16 and the id < 17 rows. `ExPledgeSkillActivate` is never sent by Java (n/a).

## 7. Pledge V2: missions

Java `RequestExPledgeMission{Info,Reward}`, `ExPledgeMission{Info,RewardCount}` vs `clans/mission.rs`.

1. **M: stale doc.** `send_reward_count` said Java's 20 for an honorable noble had no counterpart; the code already answered 20 for an exalted player. **F** comment.
2. Compared and matching: the info's row states (claimed one-time 0, under level 1, level missions 3 or hidden by class kind, others 3/2) and the reward count's `min(done, available)` with 16/18/20; the reward's PlayerAction flood slot, clan gate, displayable and unclaimed filter, one info row per claim, then the count (F14, F117–F119 kept). Java's 300 ms `RewardRequest` lock is moot in the single-threaded loop.

## Left

- **M** `PledgeWaitingInfo`/`PledgeApplicantInfo` cache the last-seen name, level and class; once the player logs out the port falls back to the copy from registration time (an applicant's class to 0, as Java's at boot). Needs a write-back on logout.
- **M** `ExPledgeItemList` writes the rest of a product's row without its item block when the item template is missing; `ClanShopData` never loads such a product on this dist.
- **M** Unsorted board and waiting-list order is the port's map order; Java's is its `ConcurrentHashMap`'s. Neither is defined.
- **M** `RequestPledgeWaitingList`/`RequestPledgeWaitingUser` let any member of the clan read the applicant queue, as in Java (read-only).
