# Parity audit 9: session, character select and entering the world (core-network batch 1)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/` (client and server packets named below, `GameClient`, `Disconnection`, `GamePacketHandler`, `ConnectionState`, `holders/CharacterInfoHolder`, `holders/ClientHardwareInfoHolder`, `enums/CharacterDeleteFailType`), with the parts of `Player.java` (`canLogout`, `checkBirthDay`), `PlayerTemplate.getCreationPoint`, `PetitionManager.checkPetitionMessages` and `Clan` they call. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `C:EnterWorld`, `C:CharacterSelect`, `C:CharacterDelete`, `C:CharacterRestore`, `C:NewCharacter`, `C:CharacterCreate`, `C:AuthLogin`, `C:Logout`, `C:RequestRestart`, `C:RequestGotoLobby`, `C:RequestCharacterNameCreatable`, `GameClient`, `Disconnection`, `GamePacketHandler`, `ConnectionState`, `S:CharSelectionInfo`, `S:CharSelected`, `S:CharCreateOk`, `S:CharCreateFail`, `S:CharDeleteSuccess`, `S:CharDeleteFail`, `S:NewCharacterSuccess`, `S:ExIsCharNameCreatable`, `S:LeaveWorld`, `S:RestartResponse`, `S:ServerClose`, `S:LoginFail`, `S:KeyPacket`, `C:ProtocolVersion`, `holders/CharacterInfoHolder`, `holders/ClientHardwareInfoHolder`, `C:RequestHardWareInfo`, `enums/CharacterDeleteFailType`.

## 1. The character list (`CharSelectionInfo`, `CharacterInfoHolder`)

Java `CharSelectionInfo.java:170-300` (`write`, `loadCharacterSelectInfo`), `:340-360` (`loadCharacterSubclassInfo`), `:400-440` (`restoreChar`), `CharacterInfoHolder.java` vs `network/server_packets/lobby.rs:159` `char_selection_info`, `db/queries/character_load.rs` `load_characters`.

1. **V: a character on a subclass showed its base class's level, exp, SP and vitality.** `restoreChar` calls `loadCharacterSubclassInfo` when `classid != baseClass` and overwrites the four values with the active subclass's row; the port always wrote the `characters` row. The list showed level 85 for a character that enters at 40 on its subclass. **F** the builder takes the matching `subclasses` entry for those four fields (and the exp bar). Java's other fallback, a base class of 0 read as the active class, came with it. Test `subclass_beauty_look_and_augmentation`.
2. **V: the weapon's augmentation was written as 0, 0.** Java writes `getAugmentation().getOption1Id()/getOption2Id()` of the right-hand item (`CharSelectionInfo.java:271-272`), which the client draws as the weapon glow. **F** from the worn `RHand` row's `augment_option1/2`. Same test.
3. **V: the Beauty Shop look was missing in the list.** `CharacterInfoHolder.getHairStyle/getHairColor/getFace` return the `visualHairId`/`visualHairColorId`/`visualFaceId` variables when set; the port wrote the raw columns, so a restyled character showed its old hair at the lobby and its new one in game. **F** `variable_int(c, VISUAL_*, raw)`. Same test.
4. **M: the exp share was a double division.** Java casts the numerator to `float` before dividing (`:211`), so the bar is a float widened to double. **F** `exp_percent` divides in `f32`.
5. **V: characters marked for deletion were listed last.** Java reads `ORDER BY createDate` (`:296`) and keeps that order; the port sorted deleted characters to the end, so marking one for deletion moved every later character up a slot. **F** the sort is gone; the slot renumbering stays.
6. **V: the list after a delete or restore highlighted the last character played.** `CharacterDelete.java:87` and `CharacterRestore.java:54` build `CharSelectionInfo(account, playOkID1, 0)`: slot 0 is the active one. The port always passed -1 (most recently played). Both also send the list when the slot is empty; the port's restore returned silently and its delete sent only `CharDeleteFail(UNKNOWN)`. **F** `InLobby.next_active_id`, set to 0 by delete and restore and consumed by `on_characters_loaded`; an empty slot reloads the list. Test `delete_and_restore_resend_the_list_from_the_first_slot`.

## 2. Create, delete, restore (`CharacterCreate`, `CharacterDelete`, `CharacterRestore`, `NewCharacter`)

Java `CharacterCreate.java:160-180`, `:340-400` (`initNewChar`), `PlayerTemplate.java:96`, `CharacterDelete.java:50-90` vs `game_loop/client/lobby.rs:77-225`, `:360-415`, `db/queries/character_store.rs` `create_character`, `game_loop/client/flood.rs:199`.

1. **V: every new character started on the first creation point.** `getCreationPoint()` is `_creationPoints.get(Rnd.get(size))`; the dist has five per starting class, so new players spread out. **F** `creation_points[world.roll(len)]`. No new test: the test template has one point.
2. **V: the intro video never played.** `initNewChar` sets `INTRO_VIDEO` under `ShowIntroVideo` (dist True); the first `EnterWorld` removes it and, unless the class is a Balthus Knight, sends `ExShowUsm` 147 (Ertheia) or 148 (others). The port had neither the config key nor the variable. **F** `CharacterConfig.show_intro_video` (`ShowIntroVideo`), the variable at create, the video and removal at enter. Test `the_first_enter_world_plays_the_intro_video`.
3. **M: a taken name on a full account read "name exists".** Java checks the account's character count first (`:169`), then the name (`:172`); the port's DB step had them the other way round. **F** `create_character` order. Test `a_full_account_is_refused_before_the_name_check`. The race/class/appearance checks before the DB step were left in the port's order: they only differ for a forged packet.
4. **M: `CharacterDelete` was flood-gated.** Java's `canSelectCharacter` call is commented out there (`CharacterDelete.java:54`); restore and select keep it. **F** removed from the flood table.

## 3. Selecting a character (`CharacterSelect`)

Java `CharacterSelect.java:85-200` vs `game_loop/client/lobby.rs:428-548`.

1. **M: a character still in the world was spawned a second time.** Java's "Disconnect offline trader" block stores and deletes a `World` player with the selected id before loading the character from the database. The port built the player from the lobby's row, which predates that store, while the old one was still in the world (an offline shop, or a disconnect waiting out its combat time, below). **F** the old one is stored and removed (`offline_trade::remove_trader` for a shop), the list is reloaded behind the store, and `InLobby.pending_select` resumes the select from `on_characters_loaded` instead of sending the list. Test `selecting_a_character_still_in_the_world_takes_it_over`.
2. **M: a negative access level was let in, and a ban closed without `ServerClose`.** Java closes with `ServerClose` on a ban and on `getAccessLevel() < 0` (`:131`, `:136-138`); the port dropped the session silently and ignored the access level. **F** `server_packets::server_close` (opcode `SEVER_CLOSE` 0x20, Java's spelling) before the close. Test `a_banned_character_gets_server_close`.
3. **M: the per-IP dual-box limit applied to GMs.** Java runs it only below access level 100 (`:142`). **F**

## 4. Leaving (`Logout`, `RequestRestart`, `Disconnection`, `Player.canLogout`)

Java `Logout.java:50-100`, `Disconnection.java:155-176`, `Player.java:8808-8832` vs `game_loop/net/session.rs:118` `can_logout`, `:179` `handle_logout`, `:218` `on_disconnect`.

1. **M: `Logout` before authentication or while entering dropped the session.** `Logout` is registered for `AUTHENTICATED` and `IN_GAME` only. While `ENTERING` the character is already loaded and marked online, so dropping the session there lost the loaded bundle unsaved. **F** only `Authenticated`/`InLobby` disconnect; other states ignore it. Test `logout_while_entering_is_ignored`.
2. **M: `canLogout` missed `isRegisteredOnEvent()`.** **F** added. Test `logout_refused_while_registered_on_an_event`. Java's `isSubclassLocked` has no counterpart: a class change runs inside one packet here.
3. **M: a client that dropped mid-fight took its character out of the world at once.** `onDisconnection` stores and deletes only when `canLogout()`; otherwise the player stays, without a client, for `COMBAT_TIME` (15 s) and is stored then if still online. **F** `ScheduledTask::DisconnectedLogout` at `tick + COMBAT_STANCE_TICKS`; `finish_disconnected_logout` stores and removes unless the character left meanwhile or a new session drives it. The login server's kick (`storeAndDeleteWith`) still removes at once. Test `disconnect_in_combat_lingers_for_the_combat_time`.

## 5. Handshake and hardware info (`ProtocolVersion`, `AuthLogin`, `GamePacketHandler`, `RequestHardWareInfo`)

Java `ProtocolVersion.java`, `AuthLogin.java:54-56`, `GamePacketHandler.java:70-140`, `RequestHardWareInfo.java:50-80`, `ClientHardwareInfoHolder.java` vs `network/connection.rs:410-500`, `network/client_packets/session.rs` `HardwareInfo::read`.

1. **V: `RequestHardWareInfo` was read with the wrong layout, so it never parsed.** Java reads 16 unknown bytes after the DirectX revision, the CPU core count as a byte followed by an unknown int, an unknown byte before the video memory and an int after it, and the VGA version as a short. The port read none of the skips and read those fields as ints, so the read ran off the end, no hardware info was stored, and HWID bans never matched. **F** the reader follows Java field for field. `hwid_tests.rs` `hwinfo_body` now builds Java's layout; the existing HWID tests run on it.
2. **M: packets before a valid `ProtocolVersion` reached the game thread, and the version never did.** In `CONNECTED` Java handles only `ProtocolVersion` and `AuthLogin`, and `AuthLogin` closes when `!isProtocolOk()`. The transport forwarded everything, and `NetEvent::ProtocolVersion` (what `//editchar`'s protocol field reads) was defined and handled but never sent. **F** the transport sends `NetEvent::ProtocolVersion` on acceptance, closes on an `AuthLogin` before it and ignores other packets until then. Tests `accepts_protocol_and_sends_keypacket` (now expects the event), `auth_login_before_protocol_version_closes`.

## 6. Entering the world (`EnterWorld`)

Java `EnterWorld.java` (905 lines) vs `game_loop/client/lobby.rs:655-1101` `handle_enter_world`, `game_loop/clans/mod.rs:566` `on_enter_world`.

1. **V: `ExUISetting` went out in the enter-world burst, and `RequestKeyMapping` while entering answered an empty layout.** Java's `EnterWorld` sends no `ExUISetting`; the client asks with `RequestKeyMapping` while `ENTERING`, before `EnterWorld`. The port answered that request with an empty layout (it only read in-game players) and then sent the real one in the burst. **F** `stored_key_mapping` reads the entering bundle; the burst no longer carries it. Test `entering_client_gets_the_saved_key_layout` (was `enter_world_replays_the_saved_key_layout`).
2. **V: `ExPledgeWaitingListAlarm` went to clan members too.** Java sends it only in the `clan == null` branch (`:401-404`). **F**
3. **V: the clan was not told a member logged in, and the online count did not move.** `notifyClanMembers` sends "Clan member $s1 has logged into game." (SM 304) to the other online members, and the clan block broadcasts `ExPledgeCount(clan)`, the online-member count, to all of them (`:391`, `:870-880`). **F** both in `clans::on_enter_world`; `sm_ids::CLAN_MEMBER_S1_HAS_LOGGED_INTO_GAME` (304) added. Test `clan_roster_notifications_and_chat` (extended).
4. **V: no clan-penalty reminder.** `if (getClanJoinExpiryTime() > now)` → SM 199 (`:564-567`). **F** Test `enter_world_login_notices`.
5. **V: no birthday notice at login.** `checkBirthDay()`: SM 2448 on the day, SM 2449 with the days left in the five days before it, nothing in the creation year; a 29 February character has its birthday on the 28th. **F** `upkeep::birthday::on_enter_world` and the pure `days_until_birthday`; `sm_ids` 2448/2449 added. Tests `login_birthday_countdown`, `enter_world_login_notices`. **J** Java shifts the 29 February date by mutating `_createDate` in place; the port shifts a copy, which is what the comment means.
6. **V: `ExAcquireAPSkillList` and `ExWorldChatCnt` were not sent at login** (`:679-683`), so the ability window and the world-chat counter were empty until first used. **F** after the player is in the world (`ability::send_ap_skill_list`, and `ExWorldChatCnt` under `WorldChatEnabled`). `e2e_create.rs` skips the two as the tail of the burst, like `ExBeautyItemList`.
7. **M: a pending petition's consultation was not replayed.** `PetitionManager.checkPetitionMessages` under `PetitioningAllowed` (`:528-531`). **F** `petition::on_enter_world`. Test `enter_world_login_notices`.

## Compared and found matching

- `CharSelected`, `CharCreateOk`, `CharCreateFail` (reason codes as `db_events.rs` maps them), `CharDeleteSuccess`, `CharDeleteFail` and `CharacterDeleteFailType` (the `delete_refusal` order and codes: mentor 6, mentee 7, listing 5, mail 8, clan leader 3, clan member 2), `NewCharacterSuccess`, `ExIsCharNameCreatable`, `LeaveWorld`, `RestartResponse`, `LoginFail`, `KeyPacket`: wire layouts and when they are sent.
- `RequestCharacterNameCreatable`: the name checks and their order (exists, then length/template). `NewCharacter`: the template list. `RequestGotoLobby`: the cached list after a create, as Java.
- `CharacterCreate`'s name, face/hair, race and Balthus checks, the Ertheia-female rule, starting level, items, shortcuts and the script variables.
- `CharacterSelect`: the ban gate's three keys (the port adds HWID, which Java checks through `RequestHardWareInfo`), the dual-box HTML, the skill filter, reuse/buff restore, invalid quest states, `UpdateOnlineStatus`.
- `AuthLogin`: once-only, empty name closes, the login-server check. `ProtocolVersion`: -2 closes, a wrong version gets `KeyPacket(0)` and closes.
- `RequestRestart`: the `canLogout` refusal, the store, `RestartResponse`, the list.
- `ConnectionState` and the session typestates (`Authenticated`/`InLobby` = `AUTHENTICATED`, `Entering`, `InGame`).
- `Disconnection.defaultSequence`/`storeAndDeleteWith` for the kick and admin disconnect paths.
- `EnterWorld`'s burst otherwise: UserInfo, ExVitalityEffectInfo, macros, bookmarks, the two-phase item lists, ShortCutInit, ExBasicActionList, HennaInfo, SkillList, AcquireSkillList, EtcStatusUpdate, ExSubjobInfo, InvenWeight, AdenaInvenCount, ExStorageMaxCount, EquipSlot, QuestList, ExRotation, L2FriendList, SkillCoolTime, ExVoteSystemInfo, the soulshot resets, the welcome message, and the hooks after the spawn (instance restore, over-enchant, expertise, augments, henna, dual/ability/certification skills, clan notice, buffs, beauty list, GM startup, cursed weapons, siege, zones, friends, clan, academy, Olympiad, PvP colour, jail, mail, premium, missions, mentoring, premium items, offline shop rows, PC cafe, shadow and time-limited items, the death dialog). Differences without effect: Java's empty `SkillList` before the real one, the port's extra `MoveToLocation` and empty `AbnormalStatusUpdate`, and Java's `PledgeShowMemberListUpdate` to the member itself right before its own full list.
- `CharacterInfoHolder`'s other fields (paperdoll and visual ids, enchant, pet fields, vitality items, hair accessory).

## Not reached

- `EnterWorld` branches off on this dist: PC cafe points (`PcCafeEnabled` False), attendance (`AttendanceRewards` False), wedding (`AllowWedding` False), restart schedule, server news, the screen welcome message, the delayed HWID checks (`EnableHardwareInfo` False), fake players, `CnameTemplate` (`.*`), `StartingLevel`/`StartingSP` (inert at their defaults).
- Item display ids in the lobby (not modelled).
- `GameClient`: the outbound queue, encryption hand-off and the per-client IP/HWID bookkeeping fields.
- `GamePacketHandler`'s state sets for the other ~400 opcodes: each port handler checks its own session state.
- `ClientHardwareInfoHolder`'s fields the port does not store, used only by the off `HardwareInfo` limits.
- Outside this batch, noticed on the way: `clans/membership.rs` sends `ExPledgeCount` with the total member count where Java sends the online count; `Player::from_char` computes max HP for a subclass at the base class's level.
