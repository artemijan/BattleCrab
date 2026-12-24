# Parity audit 14: network batch 6 (NPC dialogs, quests, html, messages and scenes)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/` (with the model methods the packets reach: `Player.playMovie`/`stopMovie`, `MovieHolder`, `Radar`, `Npc.broadcastSay`/`onBypassFeedback`, `Item.onBypassFeedback`, `QuestState.exitQuest`/`setCond`, `Quest.sendNpcLogList`/`playMovie`, `LocationUtil.isInsideRangeOfObjectId`, `BypassHandler.getHandler`, `Broadcast.toKnownPlayersInRadius`, and the script callers of the type-1 `ExShowScreenMessage` and `SystemMessage.addByte`). Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Units (network batch 6 of `coverage/core-network.md`, 32): `C:RequestBypassToServer`, `C:RequestLinkHtml`, `S:NpcHtmlMessage`, `S:NpcQuestHtmlMessage`, `S:AbstractHtmlPacket`, `C:RequestQuestList`, `C:RequestQuestAbort`, `S:QuestList`, `S:ExQuestNpcLogList`, `S:ExShowQuestInfo`, `S:ExShowQuestMark`, `C:RequestAddExpandQuestAlarm`, `C:ExSendSelectedQuestZoneID`, `S:RadarControl`, `S:ExShowScreenMessage`, `S:SystemMessage`, `S:ExSendUIEvent`, `S:PlaySound`, `S:Earthquake`, `S:SpecialCamera`, `S:ExStartScenePlayer`, `S:ExStopScenePlayer`, `C:EndScenePlayer`, `C:RequestExEscapeScene`, `S:OnEventTrigger`, `S:ExShowUsm`, `S:ExTutorialShowId`, `S:NpcSay`, `enums/Movie`, `enums/ChatType`, `ClientString`, `S:ExSpawnEmitter`.

Every server packet's `writeImpl` was compared byte for byte (opcodes against `ServerPackets.java`, including the hand-written ones: `QuestList` 0x86, `SpecialCamera` 0xD6, `OnEventTrigger` 0xCF, `ExStartScenePlayer` FE 9A, `ExStopScenePlayer` FE E7). The `MULTILANG_ENABLE` localisation branches of `NpcSay`, `ExShowScreenMessage` and `SystemMessage` are not ported (multilingual is off on this dist; backlog "setLang/getHtmlPrefix"). Line numbers on the port side are from before this pass. Nothing was run; the main agent builds and tests after the merge. The new tests are in `game_loop/tests/round14_npc_dialogs_messages_tests.rs`.

## 1. Html packets (`AbstractHtmlPacket`, `NpcHtmlMessage`, `NpcQuestHtmlMessage`)

1. **M: a bare html body went out unwrapped.** `AbstractHtmlPacket.setHtml` wraps any html of at most 17 200 chars that contains no `<html` and does not start with `..\L2` in `<html><body>…</body></html>`; the port's `clip_html` (`server_packets/npc.rs:530`) only clipped. Scripts and handlers that answer a plain sentence (`showResult` with a non-`.htm` string, error lines) reached the client without a document. **F** `set_html` (replaces `clip_html`) used by `NpcHtmlMessage`, `NpcQuestHtmlMessage` and `TutorialShowHtml`; the clip still skips the wrap, as in Java, and an empty string (the port's stand-in for Java's never-set null html, e.g. `Link` refusing a page) stays empty. Tests `set_html_wraps_a_bare_body`, `set_html_clips_without_wrapping`.
2. Compared and matching: `NpcHtmlMessage` (object id, html, item id, the trailing 0), `NpcQuestHtmlMessage` (FE 8E: object id, html, quest id), the 17 200-char clip counted in chars.
3. Left (M, cross-cutting): the html action cache. `AbstractHtmlPacket.runImpl` clears the player's actions for the packet's scope and records every `bypass`/`link` of the page with its origin object id (`HtmlUtil.buildHtmlActionCache`); `RequestBypassToServer`/`RequestLinkHtml` refuse an action that is not in the cache and take the origin from it. The port builds packets as bytes with no player context and resolves the origin through `LastFolkNpc`; porting the cache means hooking every html send and would refuse the bypasses many tests send without a page (backlog line kept).

## 2. `RequestBypassToServer`

1. **M: `link`/`script` in another case lost their NPC.** `BypassHandler.getHandler` keys on the first word lower-cased, and the bypass origin goes with it; the port matched `Link ` and `Script` case-sensitively (`client/bypass.rs:88`, `:117`), so `link <page>` fell to the targetless fallback with object id 0 and `script <Quest>` (chooser/talk form) did nothing. **F** both routes match the first word case-insensitively (`npc_bypass` already re-cases the verb). Test `lower_case_link_bypass_keeps_its_npc`. Removes backlog line "Bare `Link`/`player_help` routing … case-sensitive" (`player_help` and `NpcViewMod` already reached the same functions through the lower-cased fallback).
2. **M: `come_here` was missing.** A GM's `come_here` sets the targeted NPC moving to the GM (`comeHere`: `setTarget(player)` + `MOVE_TO` the GM's location). **F** `come_here` (GM only, NPC target, `set_move_to_intention`). The NPC's own `setTarget` has no counterpart: port NPCs keep no target outside their aggro list. Test `come_here_calls_the_targeted_npc_over`.
3. **M: `pccafe` was missing.** `pccafe_buy <listId>` (`data/html/pccafe.htm`) opens the multisell `substring(10)` when `PcCafeEnabled`. **F** routed to `multisell::separate_and_send` with no NPC. (The window that shows `pccafe.htm`, `ExPCCafeRequestOpenWindowWithoutNPC`, is not in this batch.)
4. Compared and matching: the `npc_<id>_<command>` parse (id between the two underscores, a command tail required, ActionFailed always; `Npc.onBypassFeedback`'s `canInteract`), `item_<id>_Script…` (`Item.onBypassFeedback`), `admin_`, the community-board prefixes, `_match`/`_diary`, `_olympiad?command` → `arenachange N-1`, `menu_select`/`manor_menu_select` (last folk NPC + `canInteract`), `pledgegame?command=apply`, `report`, the `BypassHandler` fallback keyed on the lower-cased first word, `ON_PLAYER_BYPASS` (no Salvation listener terminates).
5. J (port already right): `Item.onBypassFeedback` takes `questName = command.substring(6)`, which keeps the space after `Script`, so `indexOf(' ')` is always 0 and the event form is read as `ON_ITEM_TALK`. The port sends the event form nowhere (`ON_ITEM_BYPASS_EVENT`, which has no Salvation listener) and only the bare form talks.
6. Left (M, deliberate): an empty bypass is dropped and logged; Java disconnects (`storeAndDeleteWith(LeaveWorld)`). Kept from G11 (malformed-but-harmless input).
7. Left (M): the GM bypass-exception html page (Java catches any exception in the routing and shows the stack trace to a GM). Nothing in the port throws.

## 3. `RequestLinkHtml`

1. **M: the origin check was `canInteract`.** Java tests `LocationUtil.isInsideRangeOfObjectId(player, origin, 250)` — the origin exists and is within 250 in 3D, nothing more; the port used `can_interact` (`bypass.rs:943`), refusing a casting, dead, seated or shop-keeping player and one in another instance. **F** `within_3d(…, INTERACTION_DISTANCE)`. Test `link_html_checks_range_only`.
2. **M: a missing page sent nothing.** `NpcHtmlMessage.setFile` answers `<html><body>My Text is missing:<br>data/html/<link></body></html>` and logs; the port logged and dropped. **F**. Test `link_html_to_a_missing_page_says_so`.
3. J, kept: the port fills `%objectId%` in the served page; Java's `setFile` leaves it literal, breaking any `npc_%objectId%_…` button on a linked page.
4. Compared and matching: the empty-link and `..` refusals, the `data/html/` root, origin 0 skipping the range check.

## 4. Quest window packets

1. **M: `RequestQuestAbort` ignored a quest state that was not started.** Java acts for any quest state the player holds: `exitQuest(QuestType.REPEATABLE)` (which only forgets a started quest and then sends `QuestList`, and raises `ON_PLAYER_QUEST_COMPLETE`), then a second `QuestList`, then `onQuestAborted`; the port (`quests/dispatch.rs:1280`) did all of it only for a started quest, with `exit_quest(true)` (no quest-complete notification) and one `QuestList`. **F** `has_qs` gate, `exit_quest_type(Repeatable)`, the trailing `QuestList`.
2. Compared and matching: `QuestList` (started quests with `getCondBitSet`, the 128-byte one-time mask with Java's id ranges), `RequestQuestList`, `ExQuestNpcLogList` (count byte, npc id + 1 000 000 or the NpcString id, the flag byte, the count), `RequestAddExpandQuestAlarm` → `sendNpcLogList` (sent, even empty, while the quest state exists), `ExShowQuestInfo` (empty body), `ExShowQuestMark` (sent after `QuestList` on a cond change with `cond > 0`), `ExSendSelectedQuestZoneID` (`setQuestZoneId`).
3. Left (M): `QuestList` lists started quests in the port's map order; Java's is `getAllQuestStates()` order. The client sorts the journal itself.

## 5. `NpcSay` and `ChatType`

1. **V: an NPC's everyday line carried past 1250.** `Npc.broadcastSay(NPC_GENERAL, npcStringId, …)` — 507 of Salvation's NPC lines — sends to the known players within 1250 (3D, `toKnownPlayersInRadius`); every other chat type, and the literal-text overload, go to all known players. The port's `npc::say` helpers and `QuestCtx::npc_say_params` broadcast to the whole 3×3 region block (up to ~4000 away) for every type. **F** `say::broadcast_say` (1250 for `NPC_GENERAL`, the region block otherwise) under `npc_say`, `npc_say_param`, `npc_say_typed` and `npc_say_params`; `npc_say_text` stays region-wide. Test `npc_general_say_carries_1250`.
2. **M: the speaker went out by template id.** `NpcSay(Npc, …)` writes `1000000 + getTemplate().getDisplayId()`; the port wrote `npc_id`, so the 21 NPCs with a `displayId` (event NPCs, the Dragon Vortex/Lilith/Pailaka helpers, the Delevel and Nobless managers) were named after a template the client does not have. **F** `say::display_id` in the four helpers and `npc_say_to_player`/`npc_say_typed_to_player`. The script sites that build the packet with an explicit id copy Java's `new NpcSay(objectId, type, npc.getId(), …)` and keep it. Test `npc_say_uses_the_display_id`.
3. Left (M): the 77 Java sites that `npc.broadcastPacket(new NpcSay(…))` reach every known player; port scripts that map them onto `ctx.npc_say` now get the 1250 radius. They were not told apart site by site.
4. Compared and matching: the layout (object id, chat type client id, npc id + 1 000 000, NpcString id or -1 + text, the parameters), `ChatType`'s 26 client ids.

## 6. `ExShowScreenMessage`, `SystemMessage`, `ExSendUIEvent`, `RadarControl`

1. **M: the type-1 screen banner was missing.** `ExShowScreenMessage(text, position, time, size, fade, showEffect)` is type 1 with its own size, effect and fade; TvT (`sendScreenMessage`, `broadcastScreenMessage`, `broadcastScreenMessageWithEffect`, `broadcastScoreMessage`) and Happy Hours' Sibi coin line use it. The port sent all of them as the type-2 `(text, position, time)` form: no fade and no effect. **F** `ex_show_screen_message_styled`; TvT's `broadcast_screen` takes the effect flag (only the countdown is without it). Test `styled_screen_message_layout`.
2. **M: `addByte` was written as an int.** The Ceremony of Chaos countdowns (`YOU_WILL_BE_MOVED_TO_THE_ARENA_IN_S1_SEC`, `THE_MATCH_WILL_START_IN_S1_SEC`, `IN_S1_SEC_YOU_WILL_BE_MOVED_…`) use `addByte` — parameter type 20, one byte; the port wrote type 1 with four. **F** `SmParam::Byte` (commons) in `SystemMessage` and `ConfirmDlg`, used by the three countdowns. Test `byte_parameter_is_one_byte`.
3. Left (M, cross-cutting): `addSkillName(Skill)` writes the skill's sub-level and, for a skill whose display id differs, the name as text; `SmParam::SkillName` has no sub-level (always 0) and no display-id branch. 24 call sites across skills, items, pets and clans; changing the commons type touches files other agents are editing this round.
4. Left (M): `ExShowScreenMessage(SystemMessageId, …)` (no Salvation caller) and the 13-argument form (the port's Frintezza uses the NpcString+effect form with the same bytes) are not separate builders.
5. Left (J, not reproduced): Java writes `_params.length` (the message's declared count) and skips null parameters; the port writes the parameters it has.
6. Compared and matching: `SystemMessage`'s other parameter types and widths (text, int, npc +1 000 000, item, skill id/level/sub-level shorts, castle/system-string/instance/class shorts, long, zone xyz, element/faction bytes, popup), `ExShowScreenMessage`'s type-2 NpcString and text forms, `ExSendUIEvent` (object id, type, two zeros, five values as strings, NpcString id, params; the remove and timer constructors), `RadarControl` (show, type, xyz; `Radar.addMarker`'s (2,2) + (0,1) pair).
7. Left (M): `Radar.removeAllMarkers` sends `(2, 2, x, y, z)` per stored marker; the port keeps no marker set and its `clear_radar` (unused) sends one `(2, 2, 0, 0, 0)`.

## 7. Movies (`Movie`, `ExStartScenePlayer`, `ExStopScenePlayer`, `EndScenePlayer`, `RequestExEscapeScene`)

1. **M: seven movies were missing from the table.** `SC_RAMONA_TRANS_A/B` (119, 120), `SC_HELIOS_TRANS_A/B` (121, 122), `SI_INZONE_FIN` (128), `SC_ANTARAS_INTRO`/`TRANS` (138, 139), all escapable; the port's `MOVIES` (`admin/effects.rs:454`) stopped at 117, so these played as non-escapable and `//playmovie` refused them. **F**. Test `late_movies_are_escapable`.
2. **M: a movie shared by a raid ended per player.** `Quest.playMovie(List|Set<Player>, movie)` builds one `MovieHolder`: an Esc counts as a vote and the movie stops for every viewer once `votes * 100 / players >= 50`. The port gave each viewer a solo movie, so one Esc ended it for that player only and the others kept watching. **F** `effects::play_movie_group` (`InMovie` carries the viewer list and the votes) and `QuestCtx::play_movie_group`, used where Java passes a list: Lindvior's scene, Tiat's opening and ending, Freya's `manageMovie`, Kelbim's opening, Ramona's transformations, the clan airship's docking movie. Tests `shared_movie_ends_on_half_the_votes`, `solo_movie_escape`.
3. J, fixed: `_players.forEach(Player::stopMovie)` also reaches a viewer whose own movie already ended (null holder, NPE) or who was in another movie (that one is stopped); the port stops only the viewers still in this movie.
4. Compared and matching: `ExStartScenePlayer`/`ExStopScenePlayer` (the client id), `Player.playMovie` (refused while one plays, `abortAttack`, no `abortCast`, `stopMove`, no start packet while teleporting, re-sent after the teleport), `EndScenePlayer` (id 0 and a mismatching id ignored), `RequestExEscapeScene` (non-escapable and repeat votes ignored).
5. Left (M): Freya's group is the instance's players (Java: players within 8000 of the controller, which spans the hall).

## 8. Small packets

Compared and matching: `PlaySound` (the eight fields and the quest/music/voice/positioned/tutorial shapes), `Earthquake` (xyz, intensity, duration, 0), `SpecialCamera` (eleven ints, `range` not written; the 11-argument overload's swap is F232), `OnEventTrigger` (emitter id, enabled byte), `ExShowUsm`, `ExTutorialShowId`, `ExSpawnEmitter` (npc id before player id, then 0). `ClientString` is the annotation that carries the `SystemMessageId`/`NpcStringId` texts; the port's generated tables hold them (`wire_ids.rs`, `npc_string_ids.rs`).

## Performance

`NPC_GENERAL` lines now compute one 3D distance per player in the 3×3 block (the old path sent to all of them); one `Bytes` buffer is shared. `set_html` allocates a wrapped copy only for a body without `<html`. `InMovie` holds two small vectors per viewer.

## Left

- §1.3 M: the html action cache (`validateHtmlAction`) — needs a hook on every html send; backlog line kept.
- §2.6 M: an empty bypass is dropped, not a disconnect (deliberate, G11).
- §2.7 M: the GM bypass-exception page.
- §4.3 M: `QuestList` order of started quests.
- §5.3 M: the 77 `broadcastPacket(new NpcSay(…))` sites are not told apart from `broadcastSay` in the scripts that use `ctx.npc_say`.
- §6.3 M: `SmParam::SkillName` without sub-level and display-id text (24 sites, commons type).
- §6.4 M: no builders for the `SystemMessageId` and 13-argument `ExShowScreenMessage` forms (no caller needs them).
- §6.7 M: `Radar` marker set and `removeAllMarkers`.
- §7.5 M: Freya's movie group is the instance, not the 8000 range.
