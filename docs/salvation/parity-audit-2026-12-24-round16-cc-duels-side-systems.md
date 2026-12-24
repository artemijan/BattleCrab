# Parity audit 16: command channel, duels, alchemy, monster book, factions, raid info (core-network batch 11)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestExAskJoinMPCC,RequestExAcceptJoinMPCC,RequestExOustFromMPCC,RequestExMPCCShowPartyMembersInfo,RequestExListMpccWaiting,RequestExManageMpccRoom,RequestExJoinMpccRoom,RequestExOustFromMpccRoom,RequestExDismissMpccRoom,RequestExWithdrawMpccRoom,RequestExMpccPartymasterList,RequestPVPMatchRecord,RequestDuelStart,RequestDuelAnswerStart,RequestDuelSurrender,RequestAlchemySkillList}.java`, `clientpackets/{alchemy,monsterbook,faction,raidbossinfo}/*`, `serverpackets/{ExOpenMPCC,ExCloseMPCC,ExAskJoinMPCC,ExMPCCPartyInfoUpdate,ExMPCCPartymasterList,ExMPCCRoomInfo,ExMPCCRoomMember,ExMPCCShowPartyMemberInfo,ExListMpccWaiting,ExManageMpccRoomMember,ExDissmissMPCCRoom,ExMultiPartyCommandChannelInfo,ExPVPMatchCCMyRecord,ExPVPMatchCCRecord,ExPVPMatchCCRetire,ExPVPMatchRecord,ExPVPMatchUserDie,ExDuelAskStart,ExDuelEnd,ExDuelReady,ExDuelStart,ExDuelUpdateUserInfo,ExAlchemySkillList}.java`, `serverpackets/{alchemy,monsterbook,faction,raidbossinfo}/*`, `enums/{TryMixCubeType,TryMixCubeResultType}.java`, `holders/AlchemyResult.java`, `ServerPackets.java`/`ExClientPackets.java` ids; read alongside: `model/groups/matching/{MatchingRoom,CommandChannelMatchingRoom}.java`, `model/groups/CommandChannel.java` (constructor, `addParty`, `removeParty`), `model/actor/holders/player/Duel.java` (`doSurrender`, `startDuel`, `endDuel`), `Player.java` (`broadcastStatusUpdate`, faction and monster-book methods), `model/script/Faction.java`, `dist/.../ai/others/MonsterBook.java`.
Port = `crates/gameserver/src`: `network/server_packets/{command_channel,alchemy,faction,monster_book,combat,effect,npc,skill,opcodes}.rs`, `network/client_packets/{party,combat,ex_opcodes}.rs`, `game_loop/party/command_channel.rs`, `game_loop/combat/duel.rs`, `game_loop/items/alchemy.rs`, `game_loop/character/{faction,monster_book}.rs`, `game_loop/npc/bosses/boss_respawn.rs`, `game_loop/client/{dispatch,user_commands}.rs`, `game_loop/skills/acquire.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_cc_duels_side_systems_tests.rs`.

## 1. Wire layouts and ids

Every server packet of the batch was compared field by field (type, order, count prefix) with its `writeImpl`, and every opcode with `ServerPackets`/`ExClientPackets`.

1. Matching, byte for byte: `ExOpenMPCC`, `ExCloseMPCC`, `ExAskJoinMPCC` (name + the unknown 0), `ExMPCCPartyInfoUpdate`, `ExMPCCShowPartyMemberInfo`, `ExListMpccWaiting`, `ExMPCCRoomInfo`, `ExMPCCRoomMember` (level before class), `ExManageMpccRoomMember` (class before level, on `EX_MANAGE_PARTY_ROOM_MEMBER` 0x0A as Java), `ExDissmissMPCCRoom`, `ExMPCCPartymasterList`, `ExMultiPartyCommandChannelInfo` (loot 0); `ExPVPMatchCCRecord` (25 cap), `ExPVPMatchCCMyRecord`, `ExPVPMatchCCRetire`, `ExPVPMatchRecord` (the winner/loser int), `ExPVPMatchUserDie` (Java names the fields red/blue the wrong way round, but writes `teams[0]` then `teams[1]`, as the port does); `ExDuelAskStart`, `ExDuelReady`, `ExDuelStart`, `ExDuelEnd` (int flag), `ExDuelUpdateUserInfo` (level after class); `ExAlchemySkillList` (cube appended, the visible byte), `ExAlchemyConversion`, `ExTryMixCube` (byte outcome, byte share, long count), the `TryMixCubeType`/`TryMixCubeResultType` ordinals; `ExFactionInfo` (byte id, short level, float progress); `ExMonsterBook` (short count, short card, byte reward level, int kills), `ExMonsterBookOpenResult`, `ExMonsterBookCloseForce`, `ExMonsterBookRewardIcon`; `ExRaidBossSpawnInfo`.
2. Client reads match: `RequestExManageMpccRoom` skips the loot int, `RequestDuelAnswerStart` skips the middle int, `RequestAlchemyConversion` skips the short, `RequestMonsterBookReward` reads a short, `RequestUserFactionInfo` an int then the open byte.
3. Backlog item "ExAlchemySkillList contents": compared. The list is the known skills that are in the alchemy tree, plus the cube at level 1 with the visible byte 0, as `ExAlchemySkillList(Player)`.

## 2. Command channel requests

Java `RequestExAskJoinMPCC`, `RequestExAcceptJoinMPCC`, `RequestExOustFromMPCC`, `RequestExMPCCShowPartyMembersInfo` vs `game_loop/party/command_channel.rs`.

1. **M: the third forming right read the clan's table.** `askJoinMPCC` asks `requestor.getPledgeClass() >= 5` (the player's own rank field, which needs no clan) with Clan Imperium known; the port recomputed the rank from the clan and refused a clanless requestor. **F** reads `Player.pledge_class`. Test `a_baron_with_clan_imperium_may_form_a_channel_without_a_clan`.
2. **J (V): forming and joining said so twice.** The accept handler sends the requestor "The Command Channel has been formed" after the `CommandChannel` constructor already told the requestor's party, and, when joining a standing channel, the answerer "You have joined" after `addParty` already told the party. **F** (J, fixed) the broadcasts alone; each side sees the line once. Test `forming_and_joining_a_channel_say_so_once`.
3. **J: the leader could oust his own party.** `RequestExOustFromMPCC` stops only when the leader names himself; naming a member of his own party removed the leader's party from the channel (a two-party channel disbanded; a larger one kept a leader outside it). **F** (J, fixed) a target in the leader's own party is ignored like the leader himself. Test `the_leader_cannot_oust_his_own_party`.
4. Compared and matching: the ask's guard ladder (own party, party leader, channel leader, target party, target already channelled, the three forming rights, the target party's leader as the one asked, the busy check, the two texts); the accept's decline text and request clean-up (plus the port's re-validation of both parties where Java throws); the oust's single guard and its two messages; the roster query for any party.

## 3. Command channel matching rooms

Java `RequestExListMpccWaiting`, `RequestExManageMpccRoom`, `RequestExJoinMpccRoom`, `RequestExOustFromMpccRoom`, `RequestExDismissMpccRoom`, `RequestExWithdrawMpccRoom`, `RequestExMpccPartymasterList` with `CommandChannelMatchingRoom` vs `command_channel.rs` (room half).

1. Compared and matching: the list filter (leader's region and the packet's level, 64 a page, total before paging; a page below 1 is clamped where Java throws), the leader-only edit with no range checks and SM 3001, the join gate (not already in a room, a CC room by id, level band and capacity with SM 2996), the leader-only dismiss and its four steps per member, the withdraw, the distinct party-leader names, `getMemberType`.
2. Deviations already in the port and kept: `notifyNewMember` sends the joiner's row to the others (Java sends each member their own row, J); `notifyRemovedMember` sends each member their own type (Java the removed player's, J); the oust requires the target to be in the room (Java's `deleteMember` on a stranger drops them out of whatever room they are in, J).
3. **M: the leader ousting himself.** Java's `RequestExOustFromMpccRoom` with the leader's own id runs `deleteMember(leader)`, a leave with handover. Left: the client offers no such button; the withdraw does the same.

## 4. Duel requests and packets

Java `RequestDuelStart`, `RequestDuelAnswerStart`, `RequestDuelSurrender`, `DuelManager.doSurrender`, `Player.broadcastStatusUpdate` vs `game_loop/combat/duel.rs`, `game_loop/party/mod.rs`.

1. **M: a surrender during the countdown ended the duel.** `DuelManager.doSurrender` returns unless `isInDuel()`, which `startDuel` sets after the countdown. **F** the handler asks the live duel. Test `no_surrender_before_the_duel_begins`.
2. **M: the duel panel followed MP-only changes** (backlog, round14 §11.2). `broadcastStatusUpdate` sends `ExDuelUpdateUserInfo` only when CP or HP needs an update ("In duel MP updated only with CP or HP"). **F** the duel keeps the CP/HP each duellist's panel last showed (set at `startDuel`'s opening panels) and sends only when one of them moved. This touches the `Duel` struct (one field, `panel_sent`) for the packet's send rule; model batch 19 owns the rest of it. Test `the_duel_panel_ignores_an_mp_only_change`; `round14_pets_clans_daily_tests::a_duellists_bars_reach_the_opponent` now moves HP before asking for the panel. Java's bar-pixel hysteresis stays with the party-window backlog line (round10-player-b §3.3).
3. Compared and matching: the start's guard order (no target / self, own `canDuel`, the target's reason with its name, the 250 2D range), the 1v1 and party branches (leader-only, the target's party, own member, every member ready, the ask on the other party's leader, the message on the clicked player), the answer's three responses and their messages, the request clean-up. The fake-player branch is not ported (no fake players).
4. **M: an accept while the challenger is already duelling returns before the request clean-up**, as in Java. Left: the request times out on its own.

## 5. Alchemy

Java `RequestAlchemySkillList`, `alchemy/RequestAlchemyConversion`, `alchemy/RequestAlchemyTryMixCube` vs `game_loop/items/alchemy.rs`.

1. **M: an item not in the bag got a `FAIL_ITEM_WRONG`.** Java's first loop returns with no packet when `getItemByObjectId` is null (a short stack still gets `FAIL_ITEM_WRONG`). **F** no answer. Test `the_cube_does_not_answer_for_an_item_not_held`.
2. **M: a malformed cube request** (item count outside 1–4: Java runs on with an empty list and answers `FAIL_ITEM_WRONG` after the busy checks; a line count outside 1–10000: Java throws). Left: the port drops the packet; only a forged client sends either.
3. **M: the Air Stone count past `Integer.MAX_VALUE`.** Java's `(int)` cast saturates and the bonus multiply can wrap. Left: needs a stack worth over 2·10¹⁰ adena.
4. Compared and matching: the Ertheia gate, the four busy messages in order, the conversion's grade chances and custom chance, the slot count (one per stackable product whether or not it comes out), weight and capacity, the destroy and the products, the cube's skill/GM gate, price and enchant/augment refusals, the fourth slot reserved for Elcyum, the 0.3/0.5 share (Java's float product floors the same as the port's for every count below 2²⁴), the Tempest Stone roll and flash, the bonus roll. Kept: F261's known-recipe check and the duplicate-slot refusal.

## 6. Monster book, factions, raid info, PvP match record

Java `monsterbook/*`, `Player.{updateMonsterBook,rewardMonsterBook,getFaction*,addFactionPoints}`, `ai/others/MonsterBook`, `faction/RequestUserFactionInfo`, `Faction`, `raidbossinfo/*`, `RequestPVPMatchRecord` vs `game_loop/character/{monster_book,faction}.rs`, `boss_respawn.rs`, `dispatch.rs`.

1. Compared and matching: the kill share (party or channel members within 2500 of the killer, level 99+), the count cap at the last reward, the close-force and reward icon, the open (result then book, cards in data order with kills > 0), the reward (level 99 message, the four-step ladder, exp/sp, faction points, the book again); the faction tables and ids, level by threshold, `addFactionPoints`' cap and two messages, the info reply; `RequestRaidBossSpawnInfo` (DB-spawned raid alive, or grand boss status 0); `RequestRaidServerInfo` and `RequestPVPMatchRecord` have empty bodies in Java and are read and dropped.
2. Kept from earlier rounds: F211's faction progress measured within the current level (J), F261's monster-book reward on a card with no reward left.

## Left

- **M** RequestExOustFromMpccRoom: the leader naming himself (a leave with handover in Java) is ignored — §3.3.
- **M** RequestDuelAnswerStart: the accept refused for a challenger already duelling keeps the request pending until it times out (Java) — §4.4.
- **M** RequestAlchemyTryMixCube: malformed item counts are dropped where Java answers `FAIL_ITEM_WRONG` or throws; the Air Stone count is not saturated to `int` — §5.2, §5.3.
- For model batch 19 (`Duel`), seen while reading the packet senders and not changed: Java's countdown is silent above 3 ("begins in 3/2/1 sec"), while the port also says "4 sec" for a 1v1; Java's 1v1 waits 3 s, then 20 s at count 4 (the teleport pause runs for both kinds), then 3 s; the port counts from 1 s and pauses for party duels only; `endDuel` sends the result message before `ExDuelEnd` (the port sends `ExDuelEnd` first); a surrender is applied on the next condition check (up to 1 s later), not at once; the party `startDuel` sends the opponents' panels before `ExDuelReady`/`ExDuelStart`.
