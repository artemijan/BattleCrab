# Parity audit 16: clans, command channels, clan halls (core-model batch 17)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `clan/{Clan,ClanMember,ClanPrivileges,ClanWar}.java`, `actor/instance/VillageMaster.java`, `groups/{AbstractPlayerGroup,CommandChannel}.java`, `groups/matching/{MatchingRoom,PartyMatchingRoom,CommandChannelMatchingRoom}.java`, `residences/{AbstractResidence,ClanHall,ResidenceFunction}.java`, with the parts of `actor/Player.java` (`restore`'s pledge class) and `data/sql/ClanTable.java` (`createClan`) they lean on. Port = `crates/gameserver/src`: `model/clan.rs`, `game_loop/clans/{mod,clan_skills,membership,ranks,wars,alliance,hall_auction,hall_function}.rs`, `game_loop/party/command_channel.rs`, `game_loop/client/{bypass,lobby}.rs`, `db/queries/clans.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers are not quoted; the port side is as it stood before this pass. The pass was built and passed clippy (`-D warnings`); the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_clans_tests.rs`.

Already audited and not redone: the clan administration packets (`parity-audit-2026-12-24-round14-clan-admin.md`, which also read `checkClanJoinCondition`, `checkAllyJoinCondition`, `dissolveAlly`, the crest changers and `setRankPrivs`), the clan data managers (`-round14-pets-clans-daily.md`), the recruitment board and pledge V2 packets (`-round15-clan-recruit-pledge-v2.md`), the party room packets with the party-room half of `MatchingRoom` (`-round15-party-window-rooms.md` §2), `ClanVariables` (`-round15-quest-runtime-instances.md` §9), the clan hall auction, rent and functions' renewal (`parity-audit-2026-12-22-round2` §3).

## 1. Clan reputation and clan skills

Java `Clan.addReputationScore`/`takeReputationScore`/`setReputationScore`, `addNewSkill`, `addSkillEffects`, `removeSkillEffects`, `skillsStatus`, `removeSkill`, `restoreSkills`, the mastery-skill timers vs `clans::add_clan_reputation`, `clans/clan_skills.rs`, `clans/mastery.rs`, `db/queries/clans.rs`.

1. **M: the zero crossing said nothing.** `setReputationScore` tells the online members "Since the Clan Reputation has dropped below 0, your clan skill(s) will be de-activated" (SM 1789) when the score goes from 0 or more to below 0, and "Clan skills will now be activated…" (SM 1862) on the way back; the port's model comment left it to callers and no caller did it. **F** in `add_clan_reputation`, the one path every reputation change takes. Java then runs `skillsStatus`, whose `disableSkill(skill, -1)` only refuses a cast; every clan skill this datapack can hold (the masteries 19538–19542, the residence skills) is passive, so the locks change nothing, and the `SkillList`'s greyed-out flag already reads `reputation < 0` live. Test `the_reputation_zero_crossing_is_announced`.
2. Compared and matching: the ±100 000 000 clamp; `addNewSkill`'s member gate (`skill.getMinPledgeClass()`, 0 on every clan skill of the dist, so every online member) against the port's social-class gate (none of the clan skills the dist can grant carries a `socialClass`, so the same members); `PledgeSkillListAdd`, SM 1788 and the skill list per member; `removeSkill` resending the skill list to every online member; `addSkillEffects`' social-class test (`pledgeClass + 1 >= socialClass.ordinal()`); `removeSkillEffects` on leaving; the mastery skills' 15-day timers and their restore.
3. **M: sub-pledge skills.** `restoreSkills` keeps `sub_pledge_id = 0` rows apart (`_subPledgeSkills`, applied only to main-pledge members) and gives a sub-unit its own; the port folds 0 into the main set and drops the sub-unit rows. Left: nothing on this dist writes either (the pledge tree holds residence skills only, `//add_clan_skill` writes −2).

## 2. Pledge class (`ClanMember.calculatePledgeClass`)

Java `ClanMember.calculatePledgeClass`, `Player.restore`, `ClanTable.createClan` vs `Clan::pledge_class_of` and its callers.

1. **V: clans of level 12–15 had the wrong ranks.** Java's switch gives levels 11–15 one row (leader 11, member 8, royal 7, knight 6, captains 10/9). The port extrapolated by level, so a level-13 clan's leader read 13 and its members 10 — rank crowns and `pledgeClass` item conditions off by up to four. **F** levels 12–15 use level 11's row. Test `the_pledge_class_table_covers_every_clan_level`.
2. **M: clans below level 4 gave 0.** Java's `default` arm gives everyone of a level 0–3 clan pledge class 1 (only level 4 has a 0, for members). The port returned 0 ("matching retail"). **F** Java's 1. Existing tests `pledge_class_table_matches_calculate_pledge_class` and `set_clan_level_leaves_member_pledge_class_alone` updated.
3. **M: level-6 knights.** At level 6 Java has no knight case: a knight-unit member keeps 0, and a knight captain falls to the plain member's 3. The port gave 1 and 4. **F** (no clan reaches a knight unit at level 6 through the game; a GM reorganisation can).
4. **V: nobles and heroes lost their floor.** `calculatePledgeClass` ends with "a noble holds at least 5, a hero at least 8", and `Player.restore` gives a clanless noble 5 and a clanless hero 8. The port had neither: a noble or hero in a young clan, or with none, had no rank crown and failed the `pledgeClass` gear conditions and the Baron+ command channel right. **F** `model::clan::pledge_class_floor`, applied at login (`lobby`), clan creation, joining, leaving and dissolution, the leader handover, and the clan-skill and residence-skill gates (`clans::pledge_class_in`). The command channel's forming right now reads the player's pledge class as Java's `getPledgeClass()` does, floor included. Test `nobles_and_heroes_keep_their_pledge_class_floor`.
5. **J (kept): Java's pledge class goes stale.** `addClanMember` and `setNewLeader` set `PLEDGE_CLASS_COMMON` (0), and only login and clan creation compute the real value, so a new member or a new leader shows rank 0 until a relog. The port computes it at once on join, leave and handover; kept. (`changeLevel` recomputes nothing in either, as the round-14 test pins.)

## 3. Leader handover (`Clan.setNewLeader`)

Java `Clan.setNewLeader` vs `clans::force_new_leader` (run by `//clan_changeleader`, the weekly delivery of a nominee, and now the village master's instant activation).

1. **M: the new leader held every bit.** `enableAll()` is `ClanPrivileges.getCompleteMask()`, the 24 `ClanAccess` bits; the port wrote `i32::MAX`, which UserInfo then carried. **F** `ALL_CLAN_PRIVILEGES`.
2. **V: the clan window kept the old leader.** Java ends with `broadcastClanStatus()` (member-list reset) before the message; the port sent only the message, so every open clan window showed the former leader until reopened. **F**. Test `a_leader_handover_resets_the_clan_window_and_names_the_successor`.
3. **M: an offline successor was named "".** The message carries `member.getName()` from the roster; the port read the online player's name, empty for the weekly delivery to an offline nominee. **F** the roster name (same test).
4. **M: a flying ex-leader stayed on the wyvern.** Java dismounts `exLeader.isFlying()` first. **F** (`dismount_leader_wyvern` before the swap).
5. Compared and matching: the siege skills moving at the siege level, `new_leader_id` cleared and stored, the leader row, the ex-leader's mask cleared, both UserInfos and item checks. Java writes `clan_privs` for an offline party; the port derives the mask from leadership at login, the same result.

## 4. Members, store and restore

Java `Clan.addClanMember`, `removeClanMember`, `removeMemberInDatabase`, `store`, `updateClanInDB`, `restore`, `restoreSubPledges`, `restoreRankPrivs`, `createSubPledge`, `updateSubPledgeInDB`, `getLeaderSubPledge`, `initializePrivs`, `getRankPrivs`, `ClanMember` (getters, `setPlayer`, `isOnline`, `saveApprenticeAndSponsor`) vs `clans/membership.rs`, `clans/ranks.rs`, `db/queries/clans.rs`, `model/clan.rs`.

1. Cleanup: `remove_clan_member` vacated a departing captain's sub-unit twice (a second, dead copy of the first block). Removed.
2. **M: expired penalties are kept on restore.** Java zeroes an expired ally penalty and a character penalty older than `ALT_CLAN_JOIN_DAYS` at load. Left: every reader compares the expiry with the clock, so a stale value refuses nothing.
3. Compared and matching: `createSubPledge`'s "ELITE" unit led by the clan leader and its refusal of type 0; the sub-unit captain's slot vacated on leaving; the apprentice/sponsor unlinking; the castle circlet; the title cleared unless noble; contribution variables; the leader's create cooldown and the academy's missing join penalty (J, already fixed); rank 1–9 privileges restored (rank −1 skipped); `ClanMember.isOnline` excluding a detached client (round 14); `ClanPrivileges` (mask set/clear, the 24-bit complete mask).

## 5. Clan wars (`ClanWar`)

Java `ClanWar` (both constructors, `onKill`, `cancel`, `clanWarTimeout`, `mutualClanWarAccepted`, `getKillDifference`, `getClanWarState`, `calculateWarProgress`, `getKillToStart`, `getRemainingTime`) vs `clans/wars.rs`.

1. **J (already fixed, decided): the mutual-war flags.** `mutualClanWarAccepted` is called with the two clans swapped, so its two "declared" flags never describe who declared. The port implements the rule the flags mean: the attacker declared by opening the war; the attacked clan declaring back makes it MUTUAL, the attacker declaring again changes nothing. Kept; the backlog line asking for a decision is closed.
2. **J (already fixed): the restore constructor's timers.** It arms the 7-day timeout for any war younger than 7 days, MUTUAL included (whose timeout would turn it into a TIE), and schedules an ended war's deletion 10 s out while its retention period lasts but at the absolute epoch time once it is over (never). The port times out only a pending declaration and deletes every ended war shortly after boot, which is what the live path (deletion 5 s after the end) leaves behind.
3. Compared and matching: the BLOOD_DECLARATION start and its two messages; MUTUAL kills (victim above level 4, reputation moved only while the victim clan has some, the two messages to the other members, the kill tally); the five kills of a declarer that force MUTUAL (only a non-PK victim of the attacker clan) with SM 215 to both sides and the countdown message; `cancel`'s 5 000 reputation, `SurrenderPledgeWar`, the two messages and the winner; the timeout's two messages and TIE; the progress bands (−50/−20/19/49); `getKillToStart`; the remaining time.

## 6. Village master

Java `VillageMaster.onBypassFeedback` (`create_clan`, `create_ally`, `dissolve_ally`, `dissolve_clan`, `change_clan_leader`, `cancel_clan_leader_change`, `recover_clan`, `increase_clan_level`), `dissolveClan`, `recoverClan`, `Clan.createAlly` vs `client/bypass.rs`, `clans/{mod,ranks,alliance,membership}.rs`. Salvation's `VillageMaster` has no sub-pledge, rename or academy bypasses; the coverage row's "subpledges, rename" have no Java counterpart here (sub-units come from `RequestPledgeReorganizeMember`, round 14).

1. **M: `change_clan_leader` with no name.** Java answers "Please create your clan name." (SM 188) before anything else; the port went on to the leader check and then "does not exist" with an empty name. **F**. Test `change_clan_leader_without_a_name_asks_for_one`.
2. **M: `AltClanLeaderInstantActivation` was read and ignored.** With it on, Java runs `setNewLeader` at once and sends no page; the port always stamped a nominee. **F** (the dist ships `False`). Test `instant_activation_hands_the_clan_over_at_once`.
3. **J (already fixed):** `dissolve_ally` and `increase_clan_level` dereference the clan without a check and throw for a clanless player; the port does nothing.
4. Compared and matching: `create_clan`'s empty and two-word names, `createAlly`'s guard order and messages, the "Alliance … has been created." line, `dissolveAlly`, `dissolveClan`'s gates and the leader's death penalty, `recover_clan`, `cancel_clan_leader_change`'s two answers, the level-up flourish (MagicSkillUse/Launched 5103).
5. **M: alliance names accept non-decimal numerics.** `char::is_alphanumeric` admits characters such as "²" that Java's `isLetterOrDigit` refuses. Left: the same open item as pet names (backlog).

## 7. Command channel and `AbstractPlayerGroup`

Java `CommandChannel` (constructor, `addParty`, `removeParty`, `disbandChannel`, `setLeader`, `getLevel`, `getMembers`, `containsPlayer`, `meetRaidWarCondition`) and `AbstractPlayerGroup` vs `party/command_channel.rs`, `party/mod.rs`.

1. **J (already fixed): who hears "The Command Channel has been disbanded".** Java's `disbandChannel` removes the parties one by one through `removeParty`, so only the party left last hears the message (and the others get an `ExMPCCPartyInfoUpdate` while the channel collapses). The port tells every party once and closes every window; kept.
2. Compared and matching: the formation message and `ExOpenMPCC`, `addParty`'s order (the info update to the channel before the party joins), the level as the highest party level (recomputed on removal, raised by a new leader), `ExCloseMPCC` to a removed party, the two-party minimum, the leader-party collapse, `getLeaderObjectId`/`isLeader`, `broadcastCreatureSay`'s block list.

## 8. Matching rooms

Java `MatchingRoom`, `PartyMatchingRoom`, `CommandChannelMatchingRoom` vs `party/rooms.rs`, `party/command_channel.rs`, `model/matching_room.rs`. The party-room half was compared in round 15 §2; this pass read the base class and the command channel room.

1. **M: a command channel room said "created" before it showed.** The constructor runs `addMember(leader)` (off the waiting list, `ExMPCCRoomInfo`, `ExMPCCRoomMember`, the CLAN UserInfo) before `onRoomCreation`'s "The Command Channel matching room was created." The port sent the message first. **F** (the same fix round 15 made for party rooms). Test `a_cc_room_opens_its_window_before_the_created_message`.
2. Compared and matching: `addMember`'s band and capacity refusal (SM 2996), `getMemberType` (leader, own party or a party of the leader's channel, partyless, other party), `notifyRemovedMember`'s two exit messages, `disbandRoom` (SM 2994, `ExDissmissMPCCRoom`, back to the waiting list). The J fixes already in the port are kept: `notifyNewMember` sends each member its own row instead of the joiner's, `notifyRemovedMember` builds the member list with the leaver's type.

## 9. Residences

Java `AbstractResidence` (residential skills, `initFunctions`, `addFunction`, `removeFunction(s)`, `hasFunction`, `getFunction*`), `ResidenceFunction` (`init`, `reactivate`, `onFunctionExpiration`, `cancelExpiration`), `ClanHall` (`setOwner`, `CheckPaymentTask`, `banishOthers`, `openCloseDoors`, `getCostFailDay`) vs `clans/{hall_function,hall_auction,clan_skills}.rs`.

1. **M: a stale lease check charged the rent.** Java keeps one `_checkPaymentTask` and cancels it when the hall changes hands; the port's queued checks cannot be withdrawn, and the check charged whoever owned the hall when it fired. A hall revoked (clan dissolved) and resold within the week was charged to its new owner early and again on the due date, and a second arming (a GM owner change) charged twice. **F** a check that fires before `paidUntil` (every live check falls on or after it) charges nothing. Test `a_lease_check_before_the_due_date_charges_nothing`.
2. Compared and matching: `giveResidentialSkills`' social-class gate and the unconditional removal; `initFunctions` (an expired function renews or goes at load: the port arms it due at once); `addFunction` replacing a function of the same id; `reactivate`'s warehouse charge and the new expiry counted from now; `onFunctionExpiration`'s `AgitDecoInfo` to the clan; `setOwner(clan)`'s first week, `PledgeShowInfoUpdate` and arrears formula; `setOwner(null)` removing the functions; `CheckPaymentTask`'s three branches and messages; `banishOthers` through the hall zone; `openCloseDoors`. The function durations on this dist are 1–7 days, so the port's 24-day cap on a function timer never bites.

## Left

- **M** Sub-pledge clan skills (`sub_pledge_id` 0 and sub-unit ids) are folded into or dropped from the main set at restore; nothing on this dist writes them (§1.3).
- **M** Expired ally and character penalties are not zeroed at clan restore; every reader compares with the clock (§4.2).
- **M** Alliance names accept non-decimal numerics that Java's `isLetterOrDigit` refuses (§6.5, same as the pet-name item).
