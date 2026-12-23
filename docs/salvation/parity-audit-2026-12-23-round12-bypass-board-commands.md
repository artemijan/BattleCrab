# Parity audit 12: NPC bypass, boards, user commands, missions, punishments (handler-scripts batch 8)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/handlers/`: `bypasshandlers/` (ChatLink, Link, ScriptLink, NpcViewMod, Observation, PlayerHelp, TerritoryStatus, TutorialClose, EnsoulWindow, Wear, ReleaseAttribute), `communityboard/` (FriendsBoard, MailBoard, MemoBoard, HomepageBoard), `usercommandhandlers/` (the 12), `dailymissionhandlers/` (the 10), `punishmenthandlers/` (Ban, ChatBan, Jail), with the parts of `RequestBypassToServer`, `RequestTutorialPassCmdToServer`/`RequestTutorialLinkHtml`, `BypassHandler`, `CommunityBoardHandler.getHandler`/`isCommunityBoardCommand`, `MapRegionManager.getRestartRegion`, `TimeUtil.formatDuration`, `CommandChannel.removeParty`, `Player.reduceAdena`, `NpcHtmlMessage.setFile` and `Quest.showQuestChooseWindow`-equivalent (`Npc.showQuestWindow`) they rely on. Port = `crates/gameserver/src`: `game_loop/client/bypass.rs`, `game_loop/quests/dispatch.rs`, `game_loop/npc/view.rs`, `game_loop/space/observation.rs`, `game_loop/community_board/`, `game_loop/client/user_commands.rs`, `game_loop/clans/mission.rs` and the mission call sites, `game_loop/moderation/punishment.rs`, `data/map_region.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was type-checked and linted, not run; the main agent tests after the merge. New tests are in `game_loop/tests/round12_bypass_tests.rs` unless named otherwise.

Units (40): bypass ChatLink, EnsoulWindow, Link, NpcViewMod, Observation, PlayerHelp, ReleaseAttribute, ScriptLink, TerritoryStatus, TutorialClose, Wear; boards Friends, Homepage, Mail, Memo; user commands ChannelDelete, ChannelInfo, ChannelLeave, ClanPenalty, ClanWarsList, Dismount, InstanceZone, Loc, MyBirthday, PartyInfo, Time, Unstuck; daily missions Boss, CeremonyOfChaos, Fishing, JoinClan, Level, LoginMonth, LoginWeekend, Olympiad, Quest, Siege; punishments Ban, ChatBan, Jail.

## 1. User commands

1. **V: `/unstuck` let a jailed player escape.** `Unstuck.java:64` answers a jailed player "You cannot use this function while you are jailed." and stops; the port cast Escape. **F** Test `unstuck_refuses_jailed_players_and_observers`.
2. **M: `/unstuck` skipped five silent refusals.** Java returns without a word while casting, movement-disabled, muted, alike-dead, observing (tower or Olympiad) or holding a combat flag (`Unstuck.java:77-80`); the port checked casting and a few of the others. **F** all of them, through `abnormal::is_movement_disabled`, `abnormal::is_muted`, `helpers::is_alike_dead`, both `is_observing`s and `teleporter::has_combat_flag`. Same test.
3. **M: the Olympiad refusal had no message.** `YOU_CANNOT_USE_THAT_SKILL_IN_A_OLYMPIAD_MATCH` (`Unstuck.java:68`). **F**
4. **V: the stock 300 s interval sent no line and did not stop the player.** At `UnstuckInterval == 300` Java sends `YOU_ARE_STUCK_YOU_WILL_BE_TRANSPORTED_TO_THE_NEAREST_VILLAGE_IN_FIVE_MIN` (809), then `stopMove`, `abortCast` and casts the unmodified skill 2099 (`Unstuck.java:94-101`). **F** sm_id 809 added (checked against `SystemMessageId`). Test `unstuck_at_the_stock_interval_sends_the_retail_line`.
5. **M: `/loc` ignored respawn zones.** `Loc.java:53` reads `MapRegionManager.getRestartRegion(player, zone.getAllRespawnPoints().get(Race.HUMAN)).getLocId()` inside a `RespawnZone`, else the map region; the port always read the map tile. **F** `MapRegionData::loc_id_at` (the zone's Human point, through the banned-race redirect, default region when unknown). Test `loc_inside_a_respawn_zone_names_the_restart_region`.
6. **M: `/channelleave` told the leaving party its own departure.** Java removes the party first (`CommandChannel.removeParty`), then tells the leader `YOU_HAVE_QUIT_THE_COMMAND_CHANNEL` and broadcasts `C1_S_PARTY_HAS_LEFT_THE_COMMAND_CHANNEL` to what is left (`ChannelLeave.java:58-63`); the port broadcast before removing. **F** Test `channel_leave_tells_only_the_parties_that_stay`.

## 2. Punishments

1. **V: a jail moved the player at once and said it in plain text.** `JailHandler.applyToPlayer` sets the flag, leaves the instance and the Olympiad, schedules `TeleportTask` to a scattered jail point after 2 s, shows `data/html/jail_in.htm` with `%reason%` and `%punishedBy%`, and, with a task, "You've been jailed for " + `TimeUtil.formatDuration` + "!" or "You've been jailed forever."; the release shows `jail_out.htm` and teleports out after 2 s (`JailHandler.java:156-201`). The port teleported on the spot and sent text lines. **F** `ScheduledTask::JailTeleport`, `run_jail_teleport` (skips an offline player), `commons::util::format_duration`. Tests `jail_shows_the_reason_page_and_the_length`, `punishment_tests` (four tests now advance 2 s before asserting the position).
2. **M: a returning inmate was told the length again.** On login Java re-applies the jail through `onEnter` with no task (`JailHandler.java:84-93`), and inside the zone with a character jail sends "Jail time remaining: X." or "You are jailed forever."; the port re-sent the apply text. **F**
3. **V: chat-ban messages.** `ChatBanHandler.applyToPlayer` sends `CHAT_DISABLED` (346) and "You've been chat banned for N hours and M minutes." or "You've been chat banned forever."; the lift sends `CHAT_ENABLED` (345) (`ChatBanHandler.java:120-148`). The port sent text only. **F** sm_ids 345/346 added. **J, fixed:** Java's string reads "hour's"; the port writes "hours". Test `chat_ban_messages_follow_the_handler`.
4. **M: an account ban missed a session at character select.** `BanHandler.applyToPlayer` for ACCOUNT disconnects every client of the account, `GameClient` without a player included (`BanHandler.java:74-82`); the port kicked in-game players only. **F** authenticated/lobby/entering sessions are kicked too. Test `an_account_ban_drops_a_lobby_session`.
5. Left: HWID bans re-check on the next HWID packet as before; unchanged.

## 3. Community board

1. **V: the mail and friends tabs never reached the board.** `RequestBypassToServer` sends a command to the board when `CommunityBoardHandler.isCommunityBoardCommand` finds a handler whose command is a case-insensitive prefix (`_maillist`, `_friendlist`, `_friendblocklist`, `bbs_add_fav`, every `_bbs*`); the port tested `_bbs` only. **F** `community_board::is_board_command`. Test `the_mail_and_friends_tabs_reach_the_board`.
2. **M: `_friendblocklist` served the friends page, and every shell tab remembered "Home" for favourites.** `FriendsBoard` serves `friends_list.html` ("Friends List") and `friends_block_list.html` ("Ignore list") on the exact command; `MailBoard` and `MemoBoard` store "Mail Command" and "Memo Command" (`MailBoard.java:47`, `MemoBoard.java:47`). **F** `home::show_shell` takes the title. Same test.
3. **J kept: `_bbstopics` is HomeBoard's.** `getHandler` walks a `HashMap` and takes the first prefix match; HomeBoard's `_bbshome` hashes before MemoBoard's `_bbstopics`, so `_bbstopics` goes to HomeBoard, which matches none of its arms and does nothing. The port now does nothing too (an explicit arm with the reason).
4. HomepageBoard (`_bbslink`) matches.

## 4. NPC bypasses

1. **V: the tutorial window could not run the plain handlers.** `RequestTutorialPassCmdToServer` and `RequestTutorialLinkHtml` look up `BypassHandler` by the first word and run it with a null target (`player_help`, `Link`, `TutorialClose`, `Script` …); the port ran quest events only. **F** `bypass::run_targetless_handler`, also the last route of a bare `RequestBypassToServer`. Test `tutorial_buttons_reach_the_targetless_handlers`.
2. **M: a bare `tutorial_close` bypass did nothing.** `TutorialClose` sends `TutorialCloseHtml`. **F** Same test.
3. **M: `PlayerHelp` edge cases.** Java splits on `#` (dropping trailing empties), returns when the item id does not parse (`Integer.parseInt` inside the `try`), and a missing file shows `setFile`'s "My Text is missing:<br>data/html/help/…"; the port panicked on a short command, sent a page with a bad item id and sent nothing for a missing page. **F** Test `a_help_link_with_a_bad_item_id_sends_nothing`.
4. **V: `NpcViewMod dropList` read the scope loosely.** Java's `DropType.valueOf` takes `DROP`, `SPOIL` or `LUCKY` exactly (an unknown or lower-case scope throws and nothing is shown); `LUCKY` reads the death list (`NpcViewMod.java:148-170`); an empty list returns without a page; a page that does not parse returns; the page arithmetic clamps `page` to `pages - 1`. The port lower-cased the scope, had no LUCKY, drew an empty page and defaulted a bad page to 0. **F** Test `the_drop_list_scope_is_the_drop_type_name`.
5. **M: `NpcViewMod view|skills|aggroList <id>` with a bad id fell back to the target.** Java parses the id and returns on a failure; the target is used only with no argument. **F** Test `npc_view_with_a_bad_id_does_not_fall_back_to_the_target`. The missing-page text is `setFile`'s.
6. **V: the tower fee was taken silently, and the event refusal used another line.** `Observation.java` charges with `player.reduceAdena("Broadcast", cost, npc, true)` (`S1_ADENA_DISAPPEARED`, or `YOU_DO_NOT_HAVE_ENOUGH_ADENA`), and refuses a player `isRegisteredOnEvent()` with "Cannot use while registered on an event."; the port had its own `reduce_adena` with no message and read only `on_event`. **F** through `character::inventory::reduce_adena`; the local copy is gone. Test `a_tower_seat_is_charged_with_its_message`.
7. **M: `ScriptLink`'s quest chooser hid a restartable completed quest.** Java offers a completed quest again when it is repeatable and `isNowAvailable()`; the port treated every completed quest as done. **F** `show_quest_choose_window` reads `is_now_available(now)`.
8. Compared and found matching: ChatLink (the `Chat N` page, the `_N` suffix rules), Link (path guard, `%objectId%`), TerritoryStatus (owner, tax, the no-owner page), EnsoulWindow (`ExShowEnsoulWindow`/`ExShowEnsoulExtractionWindow`), ReleaseAttribute (the window; prices R2), Wear (the `WearList` buy list).

## 5. Daily missions

All ten compared against their call sites (`quests/ctx.rs`, `clans/mod.rs`, `membership.rs`, `progression.rs`, `olympiad/verdict.rs`, `fishing.rs`, `siege/mod.rs`, `ceremony_of_chaos.rs`, `npc/mod.rs`, `lobby.rs`): the event each listens to, `checkLevel`/`getStatus`, the progress counters, the reset. They match; the earlier fixes F14 (Level), F117, F118 (LoginWeekend) and F119 (JoinClan) are kept.

## Left

- Dismount: the rented-pet arm (`Player.isRentedPet`) has no counterpart; the port has no pet rental.
- Time: `DisplayServerTime` is not ported (False on this dist).
- Loc: Java's `getParamCount` check on the message is not needed (the port builds the message with the right count).
- Unstuck: the faction check (faction system off).
- NpcViewMod: `RAID_*_RESPAWN_MULTIPLIER` (1.0 on this dist) is not applied; Java's NPE on an item with no template is not copied.
- TerritoryStatus: Java's NPE on a castle owner clan missing from the table is not copied.
- `validateHtmlAction`/`clearHtmlActions`: the per-player html action registry is not ported, so a client can send any bypass, not only one on its last page.
- ScriptLink: Java answers a bare non-event `Script` form with `ActionFailed`; the port sends nothing.
- ScriptLink: `canStartQuest` for a quest with conditions but no html.
- The top-level bare routing for `Link`/`player_help` stays case-sensitive on a plain `RequestBypassToServer` (the tutorial route lower-cases, as `BypassHandler.getHandler` does).
- DropSearchBoard is not registered in `MasterHandler` (not in this batch).
