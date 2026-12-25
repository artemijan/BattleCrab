# Parity audit 21: admin — residences and clans (admin batch A4, part)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/admin/`: `AdminCastle`, `AdminClanHall`, `AdminFortSiege`, `AdminClan`, `AdminPledge` (5 files), with the parts of `Castle` (`setOwner`, `removeOwner`, `updateOwnerInDB`), `Siege` (`registerAttacker/Defender`, `removeSiegeClan`, `saveSiegeClan`, `midVictory`, `listRegisterClan`), `SiegeManager.checkIsRegistered`, `ClanHall.setOwner`, `Fort`, `FortSiege.addAttacker`, `PageBuilder` and `config/AdminCommands.xml` they call. Port = `crates/gameserver/src/game_loop/admin/{castle,clan_hall,fort_siege,pledge,mod,gm_util,world_cmds,guard}.rs`, `game_loop/siege/{capture,registration,mod}.rs`, `model/clan_hall.rs`, `scripts/ai/others/clan_hall_auctioneer.rs`, `network/server_packets/system_message.rs`.
Severity: V = visible in ordinary GM use, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round21_admin_residences_clans_tests.rs`; `admin_tests/castle.rs` was updated (see §4.1, §5.3).

Kept deviations: none of the A2 kept deviations (vitality lines, ride refresh, premium fallback) are in this batch. Rights and confirm dialogs: every command of the five handlers is in `AdminCommands.xml` (`clan_changeleader` and `clan_force_pending` confirm); the port had no port-only command in this batch.

## 1. AdminCastle

1. **V: `setOwner` was a hand copy of half of `Castle.setOwner`.** It set the clan flag, the crest and skills, but sent no `PledgeShowInfoUpdate` / `Siege_Victory` fanfare to the new owner's members (`updateOwnerInDB`) and never ran `Siege.midVictory` when a siege was running. **F**: `siege::capture::set_castle_owner` is now Java's `setOwner` (old-owner half, DB + pledge window + fanfare, crest reset, fortress given up, `midVictory` while in progress, residential skills), shared by the artifact capture (`capture`) and the admin command. Test `castle_set_owner_tells_the_clan`.
2. **J: `setOwner` with an unknown side** (`Enum.valueOf` throws): the GM got nothing. **F** (J, fixed): "Invalid parameters!!" and the page, like a missing side.
3. **V: `takeCastle` was a hand copy of `Castle.removeOwner`** that reset the crest display (only `setOwner` does), sent no pledge window, and kept the castle's rented functions. **F**: `siege::capture::remove_castle_owner` (circlets, residential skills, castle flag + `PledgeShowInfoUpdate`, NEUTRAL side, `updateOwnerInDB(null)` → manor reset, every castle function removed). Java's `midVictory` call here finds owner 0: with defenders or several attackers it does nothing, and its lone-attacker branch dereferences `getAttackerClan(0)` (J, fixed: not called). Test `castle_take_removes_functions_but_not_the_crest_flag`.
4. **V: `showRegWindow`** is `listRegisterClan` = the `SiegeInfo` window; the port added a "Siege registration for …" text line. **F** (via `siege::list_register_clan`).
5. **V: `addAttacker` / `addDeffender` (`register*(target, force=true)`).** Java's refusals go to the target player (`player.sendPacket`): the NPC-castle line and `YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE`, which `checkIsRegistered` also answers for a clan owning *any* castle (the port was silent there); `saveSiegeClan` silently refuses a full side (the port had no cap). **F**. Test `castle_siege_roster_actions`.
6. **J: `removeAttacker`** passes the GM to `removeSiegeClan`, so it struck the GM's own clan (or nothing) while checking the target. **F** (J, fixed): both remove buttons remove the target's clan. `removeSiegeClan(Clan)`'s guards (the castle's own owner, not registered) and its `loadSiegeClan` now apply through `siege::remove_registration`. Test `castle_siege_roster_actions`.
7. Compared and matching: the roster / castle page (`castlemanage_selected.htm`), `switchSide`, `startSiege` / `stopSiege` messages, name/id resolution (`isNumeric`, `equalsIgnoreCase`).

## 2. AdminFortSiege

1. **V: no-target refusals** of `//add_fortattacker` and `//setfort` are `THAT_IS_AN_INCORRECT_TARGET` (144); the port sent `INVALID_TARGET` (109). **F**. Test `fort_siege_incorrect_target_and_list_rows`.
2. **M: the fort list** writes its row break after every third cell (a list of a multiple of three ends on an empty `<tr>`); the port broke before. **F**. Same test.
3. **J: a non-numeric fort token** throws in `Integer.parseInt` (no page). **F** (J, fixed): the fort list, as for an unknown id.
4. Compared and matching: `clear_fortsiege_list`, `endfortsiege`, `startfortsiege`, `spawn_fortdoors`, `removefort` ("Unable to remove fort"), `list_fortsiege_clans` ("Not implemented yet."), the fort page.

## 3. AdminClanHall

The port's `//clanhall` was its own panel (a text table, `give|take` words, "No such clan hall.", "Clan hall N given to clan N."). It is rewritten in `admin/clan_hall.rs` on Java's handler (closes backlog "Not compared: AdminClanHall").

1. **V: parameters** are Java's `name=value` regex over the whole command (`page=`, `id=`, `action=`, `actionVal=`; a bad number is the default). **F**.
2. **V: the list** is `clanhall_list.htm`: halls by id, four a page, each with `&%id;`, Free/Owned, `&^id;` and a "Show me!" button; the `NextPrevPageHandler` strip past one page, the `%pages%` table whenever there is a page. **F**. Test `clan_hall_list_and_detail_pages`.
3. **V: the hall page** is `clanhall_detail.htm`: owner (green Free / orange clan name), `<GRADE> Grade` (`NONE Grade` for none), size = grade value, and the function table (id, type, level, `dd/MM HH:mm` end, Remove button) or "This Clan Hall doesn't have any Function yet.". **F**. `ClanHallGrade::value` / `letter` now live on the model (the auctioneer's private `grade_value` copy moved there).
4. **V: actions** `openCloseDoors` (`Boolean.parseBoolean`), `teleport inside|outside|<other>` (owner point, banish point, on the spot), `give`, `take` ("You cannot take Clan Hall which don't have any owner."), `cancelFunc`, each ending on the hall page. **F**. Test `clan_hall_give_take_and_teleport`.
5. **J: `give`** sends `THAT_IS_AN_INCORRECT_TARGET` for a clanless target or a clan that already has a hall and then calls `setOwner` anyway, so the first took the hall away and the second gave a clan two halls. **F** (J, fixed): the refusal stops there.
6. **J: `cancelFunc`** throws on a missing/bad `actionVal`, and on success sends the page twice. **F** (J, fixed): no such function; the page once.
7. **J: an action on an unknown id** says "Clan Hall with id N does not exist!" twice (action, then the page it re-opens). **F** (J, fixed): once, then the list.

## 4. AdminPledge

The port followed an older `AdminPledge` (target must be a player, "Missing parameters!", "Target player has no clan!", an "exception" path for `setlevel`). Salvation's handler is different; rewritten.

1. **V: target and checks.** A non-player target means the GM (Java's fallback, kept); no action is "Not allowed Action on Clan"; every action but `create` needs the player to lead a clan (`S1_IS_NOT_A_CLAN_LEADER`), an unknown action is "Clan action not allowed.". **F**. Test `pledge_targets_checks_and_panel`; `admin_tests/castle.rs`'s `pledge_setlevel_…` test now expects Salvation's catch ("Level incorrect." + usage + panel for a bad number, as for an out-of-range one).
2. **V: per action.** `create` needs a name ("Please, enter clan name.") and has no "has clan" pre-check (`createClan` refuses); `info [clanName]` reads a clan by name (case-insensitive) or the player's; `setlevel` / `rep` answer "Usage: //pledge <setlevel|rep> <number>", "Level incorrect." / "Points incorrect.". **F**.
3. **V: the Game panel** comes back after every refusal and after `rep`, not after a done `create`, `dismiss`, `info` or `setlevel`. **F**.
4. **J: `info` with an unknown clan name** hands null to `GMViewPledgeInfo` (throws). **F** (J, fixed): nothing is sent.
5. The `Reject::Abort` / `or_abort` / `SmWith` guard pieces only the old `setlevel` path used are removed from `admin/guard.rs`.

## 5. AdminClan

1. **V: `getPlayer`.** A numeric token is an online object id (`THAT_PLAYER_IS_NOT_ONLINE`), another token a name (`INCORRECT_NAME_PLEASE_TRY_AGAIN`, id 204, added to `sm_ids`), none the player target (`INVALID_TARGET`). `//clan_info` read the target only; `//clan_changeleader` fell back to the target on an unknown name. **F**. Test `clan_info_player_lookup_and_fields`.
2. **V: `//clan_info`** sent `INVALID_TARGET` for a clanless player (Java `THE_TARGET_MUST_BE_A_CLAN_MEMBER`) and left the castle, reputation and alliance at "No" / 0 / "Not in ally". **F** (moved from `world_cmds.rs` to `pledge.rs`). Same test.
3. **V: `//clan_changeleader`** printed "Clan leader changed." / "That player already leads the clan." (port-only) and skipped Java's checks: the player must be on the clan roster, and an academy member is refused with `THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER` sent to that player. **F**. Test `clan_changeleader_by_name_and_academy`; `admin_tests/castle.rs`'s `clan_changeleader_swaps_leader` now puts both players on the roster.
4. **M: `//clan_force_pending`** takes digits only (`isNumeric`; the port's parse took `+700`). **F**. Test `clan_force_pending_needs_digits`.
5. Compared and matching: `//clan_show_pending` (`clanchanges.htm` rows).

## Left

- **M** AdminFortSiege `//add_fortattacker`: `fort::register` refuses a full attacker side or an already registered clan, so the GM's target reads "During registering error occurred!"; Java's `saveSiegeClan` skips the full side silently and `addAttacker` still answers "registered" (J, port kept). Already-registered with `checkConditions=false` not compared row by row.
- **M** AdminClanHall `teleport` ignores the XML location heading (the port's hall points carry none).
- **M** AdminCastle `setOwner` mid-siege for a clan not on the roster: Java's `midVictory` dereferences the missing attacker entry; the port's `promote_to_owner` adds the clan as owner (J, port kept).
