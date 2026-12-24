# Parity audit 14: clan administration, crests and alliances (core-network batch 7)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestPledgeInfo,RequestPledgeMemberInfo,RequestPledgeMemberList,RequestPledgeMemberPowerInfo,RequestPledgePower,RequestPledgePowerGradeList,RequestPledgeReorganizeMember,RequestPledgeSetAcademyMaster,RequestPledgeSetMemberPowerGrade,RequestPledgeWarList,RequestPledgeCrest,RequestSetPledgeCrest,RequestExPledgeCrestLarge,RequestExSetPledgeCrestLarge,RequestGiveNickName,RequestClanAskJoinByName,AllyDismiss,AllyLeave,RequestAllyCrest,RequestAllyInfo,RequestAnswerJoinAlly,RequestDismissAlly,RequestJoinAlly,RequestSetAllyCrest}.java`, `serverpackets/{PledgeInfo,PledgeCrest,PledgePowerGradeList,PledgeReceivePowerInfo,PledgeReceiveSubPledgeCreated,PledgeReceiveWarList,PledgeShowMemberListAll,PledgeShowMemberListAdd,PledgeShowMemberListDelete,PledgeShowMemberListDeleteAll,PledgeShowMemberListUpdate,PledgeReceiveMemberInfo,PledgeSkillList,PledgeSkillListAdd,ManagePledgePower,AllianceInfo,AllyCrest,AskJoinAlly,ExPledgeEmblem,SurrenderPledgeWar,PledgeShowInfoUpdate}.java`, with the parts of `model/clan/{Clan,ClanMember,ClanWar,ClanAccess}.java` (`checkClanJoinCondition`, `checkAllyJoinCondition`, `dissolveAlly`, `changeClanCrest`/`changeLargeCrest`/`changeAllyCrest`, `setRankPrivs`, `broadcastClanStatus`, `calculateWarProgress`, `getRemainingTime`), `data/sql/ClanTable.java` (`getClanRank`) and `model/actor/Player.java` (`setPowerGrade`, `setPledgeType`, `broadcastTitleInfo`) they lean on. Port = `crates/gameserver/src`: `network/server_packets/clan.rs`, `game_loop/clans/{mod,ranks,crests,alliance,academy,membership,wars}.rs`, `model/clan.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers are not quoted; the port side is as it stood before this pass. The pass was built and passed clippy (`-D warnings`); the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round14_clan_admin_tests.rs`.

Every server packet of the batch was compared field by field against its `writeImpl`; the ones not named below match byte for byte (`PledgeInfo`, `PledgeCrest`, `AllyCrest`, `ExPledgeEmblem`, `PledgePowerGradeList`, `PledgeReceivePowerInfo`, `PledgeReceiveMemberInfo`, `PledgeShowMemberListAdd`/`Delete`/`DeleteAll`/`Update`, `PledgeSkillListAdd`, `ManagePledgePower`, `AllianceInfo`, `SurrenderPledgeWar`).

## 1. Pledge windows (roster, info, rank)

Java `PledgeShowMemberListAll`, `PledgeShowInfoUpdate`, `ClanTable.getClanRank`, `RequestPledgeInfo`, `RequestPledgeMemberList` vs `server_packets/clan.rs`, `clans::pledge_standing`.

1. **V: the clan rank was always 0.** Both `PledgeShowInfoUpdate` and `PledgeShowMemberListAll` write `_clan.getRank()` after the fort id: 0 below clan level 3, otherwise 1 plus every clan of a higher level or of the same level with at least as much reputation (`ClanTable.getClanRank`, cached by `updateClanRanks` every 20 minutes and on a level change). The port wrote a hard 0. **F** `PledgeStanding.rank` from the new `clans::clan_rank`, read live when the window is built (the value Java's cache converges to). Test `the_clan_windows_carry_the_clan_rank`.
2. **M: an offline shop showed online in the roster.** `ClanMember.isOnline` is false for a detached client, so the roster writes 0 for an offline trader; the port asked only whether a `Player` existed. **F** `pledge_show_member_list_all`/`_send_all` take the client table and ask `client_of_player` (the same test `online_members` uses).
3. Compared and matching: `RequestPledgeInfo` (silent for an unknown clan), `RequestPledgeMemberList` (`sendAllTo`: the roster plus an update per non-main member, nothing for a clanless player), `PledgeShowMemberListAll`'s zeroed sub-pledge/sex/race fields, `broadcastClanStatus`.

## 2. Ranks and members

Java `RequestPledgePower`, `RequestPledgePowerGradeList`, `RequestPledgeSetMemberPowerGrade`, `RequestPledgeMemberPowerInfo`, `RequestPledgeMemberInfo`, `RequestPledgeReorganizeMember`, `Clan.setRankPrivs` vs `game_loop/clans/ranks.rs`.

1. **J: a re-ranked member kept the old rank's privileges.** `Player.setPowerGrade` changes only the number; the privilege mask is read from the rank only at login, so a member promoted to a rank with warehouse or invite rights had none of them (and a demoted one kept his) until a relog. The port mirrored that. **F** (J, fixed) the online member takes `getRankPrivs(newGrade)` at once, with a UserInfo, as `setRankPrivs` does for a rank edit. Test `a_rerank_applies_the_new_ranks_privileges`.
2. **J: any rank number was stored.** `RequestPledgePower` with `action == 2` passes the client's rank to `setRankPrivs`, whose else-branch creates a new `RankPrivs` row, so the next `PledgePowerGradeList` grows a tenth rank. **F** (J, fixed) ranks 1–9 only are stored; the request is still answered with `ManagePledgePower`. Test `a_rank_outside_one_to_nine_is_not_stored`.
3. **J (already in the port): the leader's mask.** `setRankPrivs` pushes the new mask onto every online member of that grade, the leader (grade 1) included, which strips the leader's all-privileges mask until a relog. The port skips the leader; kept.
4. **M: `ManagePledgePower` is built before `setRankPrivs`.** Java constructs the packet first but writes the mask at send time; the port sends the stored mask. Same bytes.
5. Compared and matching: the rank-9 academy clamp (`ACCESS_WAREHOUSE | HALL_OPEN_DOOR | CASTLE_OPEN_DOOR`, bits 3/11/16), the nine-row grade list with party 0, the member panes' live title/grade and the apprentice-or-sponsor name (with Java's literal "Error"), the leader and academy refusals of a re-rank, `PledgeShowMemberListUpdate` + SM 1761 + `broadcastClanStatus`, `RequestPledgeReorganizeMember`'s ignored selected-flag/second-name, the `ClanLevelData` cap with "Common Members"/"Elite Members", `createSubPledge` for an online member only.

## 3. Sponsors (`RequestPledgeSetAcademyMaster`)

Java `RequestPledgeSetAcademyMaster`, `ClanMember.getApprentice/getSponsor/getName` vs `game_loop/clans/academy.rs`.

1. **M: an offline member's links read as empty.** The "Remove previous connections first." refusal asks `ClanMember.getSponsor()` etc., which read the roster for an offline member; the port read the live player only, so an offline apprentice who already had a sponsor could be paired again. **F** the roster's links for an offline member. Test `an_offline_members_sponsor_link_blocks_a_new_pairing`.
2. **M: the messages used the typed names.** Java's SMs carry `ClanMember.getName()`; the port used the names as the client typed them (the lookup ignores case). **F** the roster spelling.
3. **J: unpairing left a third partner pointing back.** `_set == 0` writes (0, 0) to both rows whether or not the two named members are each other's partners, so a real partner of either keeps a dangling link. **F** (J, fixed) every link of the two is broken, on both ends.
4. **J (already in the port): the actor's copy.** Java sends the actor the message when `sponsor != player && sponsor != apprentice`, comparing *online* players: with both parties offline (both null) the managing officer hears nothing. The port tests the actor against the two members; kept.
5. Compared and matching: the `DISMISS_MENTEE` gate and its SM 1762, both rows written at once, the removed/designated SMs and their parameters (sponsor, apprentice), Salvation's removed academy (no pledge type is −1, so the target is the apprentice).

## 4. Crests

Java `RequestSetPledgeCrest`, `RequestExSetPledgeCrestLarge`, `RequestSetAllyCrest`, `RequestPledgeCrest`, `RequestExPledgeCrestLarge`, `RequestAllyCrest`, `Clan.change*Crest` vs `game_loop/clans/crests.rs`.

1. **M: a replaced crest stayed in the table.** `changeClanCrest`, `changeLargeCrest` and `changeAllyCrest(id, false)` call `CrestTable.removeCrest` on the crest they replace; the port removed it only on a delete, so every re-upload left a `crests` row behind. **F** all three. Test `replacing_a_crest_drops_the_old_one`.
2. **M: a negative length deleted the crest.** `readBytes(new byte[length])` throws in `readImpl` for a negative length, so Java drops the packet; the port read it as an empty crest, which is the delete path. **F** a negative length is dropped in all three setters. Test `a_negative_crest_length_deletes_nothing`.
3. **M: an oversized crest went unanswered.** `RequestSetPledgeCrest` (over 256 bytes) and `RequestSetAllyCrest` (over 192) skip the bytes in `readImpl` and answer in `runImpl` (SM 209, SM 476); the port returned silently. **F** both answered (the large crest's oversized request stays silent, as Java's `_data == null` return). Test `an_oversized_crest_is_answered`.
4. **M: crest queries answered a client not in game.** The three query packets return on `getPlayer() == null`. **F** the same guard.
5. Compared and matching: the dissolution, `CHANGE_CREST` and level-3 gates in Java's order (SM 272 under its other name), the delete SMs (none for the ally crest), the 14336-byte `ExPledgeEmblem` chunking with `TOTAL_SIZE` 65664, the member UserInfo refreshes, the leader-clan check of the ally crest.

## 5. Alliances

Java `RequestJoinAlly`, `RequestAnswerJoinAlly`, `AllyLeave`, `AllyDismiss`, `RequestDismissAlly`, `RequestAllyInfo`, `AskJoinAlly`, `Clan.checkAllyJoinCondition`/`dissolveAlly` vs `game_loop/clans/alliance.rs`.

1. **V: the invite dialog had no alliance name.** `AskJoinAlly` writes the requestor's ally name as its second string (only the third is null); the port wrote an empty string. **F**. Test `an_alliance_invite_names_the_alliance`.
2. **V: the ally window's message run.** `RequestAllyInfo` sends "Clan Information" once, then, because its loop sends the message built at the end of the previous pass, an `EMPTY_4` rule *between* clans, and closes with `EMPTY_5`; the port sent the header and a rule per clan and no closing line. **F** Java's sequence. Outside an alliance Java answers SM 465 ("You are not currently allied with any clans"); the port sent SM 4203. **F**. Test `the_ally_window_lists_clans_between_rules`.
3. **J: the inviter was told a friend was added.** On acceptance Java sends the requestor "That person has been successfully added to your Friend List" (`// TODO: Need correct message id`). **F** (J, fixed) SM 510 "You have invited someone to your alliance." Test `a_joining_clan_stores_its_ally_crest_and_the_inviter_hears_the_alliance_line`.
4. **M: ally-crest changes on one clan's row were not stored.** `changeAllyCrest(id, true)` writes `ally_crest_id` for the joining clan (the leader's crest) and for a clan that leaves or is expelled (0); the port changed memory only, so after a restart a joined clan lost the crest and a departed one regained it. **F** `UpdateClanAllyCrestSelf` on join, leave and expel. Tests `a_joining_clan_stores_…`, `leaving_an_alliance_clears_the_stored_ally_crest`.
5. **J: dissolution left the crest on the former members.** `dissolveAlly` calls `changeAllyCrest(0, false)` *after* `setAllyId(0)`, so its `WHERE ally_id = ?` and `getClanAllies` see ally 0: the former members keep the dead crest id in memory (and their characters keep showing it), and the port additionally never removed the crest from the table. **F** (J, fixed) the crest is removed, the alliance's rows cleared, and every former member's `ally_crest_id` is 0. Test `dissolving_an_alliance_drops_its_crest_everywhere`.
6. **M: `RequestJoinAlly` resolves the target with `World.getPlayer`,** which finds an offline shop; the port needs a client, so inviting an offline trader answers "wrong target". Left: inviting a detached trader cannot get an answer either way.
7. Compared and matching: `checkAllyJoinCondition`'s guard order and messages (penalty types 1–3, the both-in-siege test, at-war, the clan cap), the decline messages, `AllyLeave`/`AllyDismiss` guards and the per-type penalty days, `dissolveAlly`'s siege and leader gates, `AllianceInfo` totals and per-clan rows (`ClanInfo` online = `isOnline` members).

## 6. Wars tab, nickname, invite by name

Java `RequestPledgeWarList`, `PledgeReceiveWarList`, `ClanWar`, `RequestGiveNickName`, `RequestClanAskJoinByName` vs `game_loop/clans/{wars,ranks,membership}.rs`, `model/clan.rs`.

1. **V: the war tab's progress was always 0.** `PledgeReceiveWarList`'s fifth int is `calculateWarProgress(clan).ordinal()` — the kill difference banded at −50/−20/19/49 into `VERY_LOW`…`VERY_HIGH`; the port wrote 0. **F** `ClanWar::war_progress`. Tests `a_war_reports_its_progress_band_and_seconds_left`, `the_war_tab_writes_progress_and_a_countdown`.
2. **V: the war timer was an end stamp.** `getRemainingTime` is `(start + 7 days − now) / 1000`, the seconds left; the port wrote `(start + 7 days) / 1000`. **F** `ClanWar::remaining_time(now)`.
3. **J (already in the port): the row count.** Java writes the war count, then skips the rows whose opposing clan is gone; the port counts the rows it writes.
4. **M: the state column.** Java writes `getState()`, which never reads `WIN`/`LOSS` (only `getClanWarState(clan)` does, and the comment lists 3 = Victory, 4 = Defeat); the port writes the side's view, so a surrendered war shows its outcome for the 5 s before deletion. Kept (J, what the packet's codes mean).
5. Compared and matching: `RequestGiveNickName` (the noble self-title first, `ASSIGN_TITLE`, level 3, the roster-then-online checks and their SMs, the 20-of-21 title cut, `broadcastTitleInfo` = UserInfo + `NicknameChanged`); `RequestClanAskJoinByName` (`checkClanJoinCondition` with a possibly-offline target, then `setRequest` and `AskJoinPledge`); `SurrenderPledgeWar`.

## 7. Packets Java never sends

1. `PledgeReceiveSubPledgeCreated`: `Clan.createSubPledge`'s broadcast is commented out; the port's builder has no caller either. Layout matches for the record.
2. `PledgeSkillList`'s squad section: `getAllSubSkills` is always empty on Salvation (no `subPledgeSkillTree` in the datapack), as the port's hard 0.

## Left

- **M** `GMViewPledgeInfo` still writes rank 0; `clans::clan_rank` now supplies it (network batch 13's packet).
- **M** `RequestJoinAlly`: an offline shop as target answers "wrong target" where Java sends an invite no one can answer (§5.6).
- **M** `PledgeReceiveWarList` shows `WIN`/`LOSS` for a surrendered war's last 5 s where Java's raw state does not (§6.4, kept on purpose).
- **M** Clan rank is computed live rather than from a 20-minute cache (§1.1): a pledge window can show a rank change up to 20 minutes before Java would.
