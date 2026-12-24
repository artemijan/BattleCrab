# Parity audit 18: admin — characters and moderation (admin batch A1)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/admin/`: `AdminEditChar`, `AdminPunishment`, `AdminChangeAccessLevel`, `AdminMenu`, `AdminKick`, `AdminDisconnect`, `AdminHwid`, `AdminRepairChar`, `AdminGm`, `AdminGmChat`, `AdminTarget`, `AdminTargetSay`, `AdminServerInfo`, `AdminOnline`, `AdminLogin`, `AdminShutdown`, `AdminMessages`, `AdminPetition`, `AdminAdmin`, `AdminHtml`, `AdminHelp`, `AdminTest`, `AdminMissingHtmls`, `AdminReload` (24 files, 5,757 lines), with the parts of `PetitionManager`, `ServerConfig.getServerTypeId`, `TimeUtil` and `config/AdminCommands.xml` they call. Port = `crates/gameserver/src/game_loop/admin/{mod,moderation,editchar,character,vitals,hero,menu,gm_util,world_cmds,teleport,missing_htmls}.rs`, `game_loop/moderation/{petition,punishment}.rs`, `db/commands/{characters,clans}.rs`, `enums.rs`.
Severity: V = visible in ordinary GM use, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

Line numbers are from before the pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round18_admin_characters_tests.rs`.

General: Java's `sendSysMessage` is a plain `sendMessage` on this dist (`GMStartupBuilderHide = False`), so every reply below is the port's `send_message` (`S1_2`). Where Java reads `command.substring(n)` the port now does the same on the full command line, so names and texts keep their spaces and a short command does what Java's `StringIndexOutOfBoundsException` path does.

## 1. AdminEditChar — info windows and search

1. **V: `//character_info` / `//current_player` read-out.** The port filled `charinfo.htm` with numeric class ids, the clan *name*, no load, no regen, `NONE` instance and "No" noblesse. Java fills the class and base class names (`ClassListData`), a clan link `admin_clan_info <oid>` (or `null`), current/max load and percent, the HP regen rate, the instance name with a "Go" button, and No/Noble/Exalted. **F** `gather_character_info` (shared by `charinfo.htm` and `charedit.htm`). A name not online falls back to the GM's player target silently (Java `showCharacterInfo(null)`); a named lookup also sets the GM's target, as Java's.
2. **V: `//show_characters <page>`.** Java reads `substring(22)` with `page=` stripped; bare is "Usage: //show_characters <page_number>"; rows are name link, class name, level (an offline shop greyed). The port took any token and printed class ids. **F** `admin_show_characters` / `admin_character_list` / `char_row`; offline shops are listed (`online_players` now includes them, Java `World.getPlayers()`). Test `show_characters_needs_a_page`.
3. **M: `//find_character`** (`substring(21)`): Java's 21-row cap and its four `%end%` texts ("s. Please try again.", " more than 20" + refine, ".", "s."). **F** `admin_find_character`; the quick-box target fallback (round 12) kept.
4. **V: `//find_account`.** Java shows `accountinfo.htm` (account, player, the account's characters joined by `<br1>`); an unknown name is the usage line and the character list. The port printed text lines. **F** `admin_find_account` (characters from the session's `account_chars`).
5. **M: `//edit_character [name]`.** Java takes a name, else the player target, else `INVALID_TARGET`, and fills `charedit.htm` with `%access%` "level (name)" and the class name. **F**.
6. **M: `//changename`** reads `substring(17)` and is silent without a player target. **F**.
7. **M: `//set_pvp_flag`** works on any playable (a summon flags its owner). **F**.
8. **V: `//partyinfo [name]`.** Java's page: loot type, the Lvl/Name/Class header, the leader icon, the recall button; a partyless player is "X is not in a party.". **F** `admin_partyinfo`. Test `partyinfo_reports_a_partyless_player`.
9. **M: `//setparam` / `//unsetparam`.** Java checks the creature target first (`INVALID_TARGET`), then "Syntax: //setparam <stat> <value>", "Couldn't find such stat!", "Non negative values are only allowed!", and reports "Fixed stat: X has been set to V" / "has been removed." with the enum name; `critRate` is the xml name of `CRITICAL_RATE` (the port had `rCrit`). **F**.
10. **J: `//remove_clan_penalty create` offline.** Java's `UPDATE characters SET clan_create_expiry_time WHERE …` has no value, so it is an SQL error and the GM is told it worked. **F** (J, fixed) `DbCommand::UpdateCharClanCreateExpiry` writes 0.
11. **M: pet commands.** `//summon_setlvl` is silent on a bad level; `//summon_info` links `//show_pet_inv` with the owner's id. **F**. Left: `petinfo.htm`'s `%race%` and `%ai%` (no template race enum, no AI intention read-out) show N/A.
12. Compared and matching: `//fullfood`, `//unsummon`, `//rec` (round 12 clamp), `//show_pet_inv`.

## 2. AdminEditChar — field setters

1. **V: `//setpk`, `//setpvp`, `//setfame` fell back to the GM.** Java needs a player target and answers "A GM changed your PK count to N" / "X's PK count changed to N" (PVP alike; fame "X's Fame changed to N", and the fame system must be on). `//setpk` with no target at all is the usage line (Java's unguarded `target.isPlayer()` throws into the catch); the others `INVALID_TARGET`. **F** `admin_set_counter`. Tests `setpk_reports_java_lines_and_needs_a_target`, `setpvp_without_a_player_target_is_invalid_target`.
2. **J: `//setfame` told the player "your Reputation points".** A copy of the reputation line. **F** (J, fixed) "A GM changed your Fame points to N".
3. **V: `//setreputation` / `//nokarma`.** Java clamps to `MaxReputation`, sends `YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1` and "Successfully Changed karma for X from (old) to (new)."; `//nokarma` needs a player ("You must target a player.") and only acts on a negative value. **F**. `Player.setReputation` already announces a change, so Java sends it twice; the port sends it once (J, fixed). Test `setreputation_clamps_and_reports_old_and_new`.
4. **V: `//setclass`.** Java's replies are "A GM changed your class to NAME." / "X is a NAME." / "Usage: //setclass <valid_new_classid>" (also for the class already held); bare opens the picker; no player target is silent. **F**. Left: Java removes every skill and re-runs `rewardSkills`; the port keeps the learned skills.
5. **M: `//settitle`, `//setcolor`, `//settcolor`, `//setsex`.** `substring(15/16)`, silent without a player target, Java's player lines ("Your title has been changed by a GM", …) and "You need to specify a valid new color.". **F**. Test `settitle_keeps_spaces_and_is_silent_without_target`.
6. **V: `//set_hp`, `//set_mp`, `//set_cp`.** Java needs a creature target (`INVALID_TARGET`, no self fallback) and answers "Usage: //set_hp 1000" for a bad value; an NPC's HP bar is broadcast. **F** `vitals::set_vital`. Test `set_hp_needs_a_target`.
7. **V: `//setnoble`.** Java cycles the target (else the GM) through none → Noble → Exalted → none with "A GM added you nobless status!", "… changed your nobless status to exalted!", "… removed your nobless status!", and tells the GM "You've changed nobless status of: X". The port toggled Noble only. **F** `hero::admin_setnoble`. Test `setnoble_cycles_through_the_three_levels`.
8. **M: `//settruehero` sent a port-only line.** Java answers nothing. **F**.

## 3. AdminPunishment

1. **V: the console.** `//punishment` (main page, `info <key> <affect>`, `player [name]`), `//punishment_add <key> <affect> <type> <minutes> <reason>`, `//punishment_remove <key> <affect> <type>`: the port parsed its own argument shapes with its own replies. **F** rewritten on Java's token rules with Java's messages ("Please fill all the fields!", "Incorrect value specified for expiration time!", "Incorrect value specified for affect/punishment type!", "Target is already affected by that punishment.", "Punishment X have been applied to: AFFECT name!", "… have been stopped to: …", "Target is not affected by that punishment!", "You must target player!", "Not enough data specified!"), the info page with `dd/MM/yyyy HH:mm:ss` expiries, a CHARACTER key resolved through the char-id table (`S1_DOES_NOT_EXIST`), the IP checks, and the GM audit record.
2. **V: the shortcuts.** Java's `//ban_char`, `//unban_char`, `//ban_acc`, `//unban_acc`, `//ban_hwid`, `//unban_hwid`, `//ban_chat`, `//unban_chat`, `//jail`, `//unjail` each re-enter `punishment_add`/`_remove` with a fixed affect, type and reason ("Banned by admin", "Chat banned by admin", "Jailed by admin"). The port had separate bodies with their own replies and no `ban_hwid`/`unban_hwid`. **F** `admin_punish_shortcut` / `admin_unpunish_shortcut`. Test `jail_shortcut_goes_through_punishment_add`.
3. **M: port-only aliases.** `//ban`, `//unban`, `//chatban`, `//chatunban`, `//ban_party`/`//partyban`, `//unban_party`/`//partyunban` are not Java commands. **F** removed (the voiced `.banchat`/`.unbanchat` keep their own handler). Test `ban_alias_is_not_a_command`.
4. Left: an IP key is not resolved through DNS, and the "You cannot ban your gameserver's address!" check is not made (the game thread does not hold ipconfig's host list). Java doubles `$` in the reason for its regex replace; the port's replace is literal.

## 4. AdminMenu

1. **V: `//char_manage` opened the character info.** Java opens `charmanage.htm`. **F**.
2. **V: the panel buttons.** `//teleport_character_to_menu <name> <x> <y> <z>` (five parts, "Admin is teleporting you.", random offset), `//recall_char_menu` (`substring(23)`, clears the GM's target), `//recall_party_menu` / `//recall_clan_menu` (usage under the length check, `INVALID_TARGET`, "Your party/clan is being teleported by an Admin.", "You have teleported the party of LEADER (N members)." / "… the clan \"NAME\" (N members)."), `//goto_char_menu` (`THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE`, `YOU_CANNOT_USE_THIS_ON_YOURSELF`), `//kill_menu` (bare only; `charmanage.htm` after a player, `main_menu.htm` otherwise), `//kick_menu` ("You kicked X from the game." / "Player X was not found in the game."), `//ban_menu` / `//unban_menu` (re-issued as `admin_ban_char`/`admin_unban_char` through the access check). The port routed them to other handlers (teleports page, `//recall`, `//kill`, `//kick`) with their replies. **F** in `menu.rs`; every path ends on `charmanage.htm` where Java's does. Test `kick_menu_reports_a_missing_player`.

## 5. AdminKick, AdminDisconnect, AdminGm, AdminGmChat, AdminTarget, AdminChangeAccessLevel

1. **M: `//kick`** takes a name only and is silent on a miss; the reply is "You kicked X from the game.". **F**. `//kick_non_gm` answers "Kicked N players.". **F**. Left: it does not log out offline shops (Java's `World.getPlayers()` does).
2. **M: `//character_disconnect`** is silent without a player target and refuses the GM himself ("You cannot logout your own character."). **F**.
3. **M: `//gmchat`** reads `substring(13)` (`//gmchat_menu` `substring(18)`, then `gm_menu.htm`) and speaks on ALLIANCE to the GMs. **F**.
4. **M: `//changelvl`** — Java's messages for the online, offline and banned paths, `INVALID_TARGET`, the offline write through `DbCommand::SetAccessLevel`. **F**. `//gm` — Java's long reply, the tier colours of the resolved level. **F**.
5. **M: `//target`** — `substring(13)`, "Please specify correct name." / "Player X not found". **F**.

## 6. AdminGmChat `//snoop`, AdminHwid, AdminRepairChar, AdminEditChar IP tools

1. **M: `//snoop`** — `SELECT_TARGET` / `INVALID_TARGET`, no reply on success. **F**.
2. **V: `//hwid`** shows `charhwinfo.htm`; its failures are silent. **F**.
3. **J: `//repair` moved every item.** Java's `UPDATE items SET loc="INVENTORY" WHERE owner_id=?` also pulls the warehouse, freight and mail items into the bag. **F** (J, fixed) only `PAPERDOLL` rows move. The command is silent except for the online refusal.
4. **V: `//find_ip`** shows `ipfind.htm` (IPv4 or "disconnected", 21 rows, Java's `%number%`/`%end%`); a bad address is the usage line and the character list. `//find_dualbox` / `//strict_find_dualbox` read `substring(19/26)`. `//tracert` prints "Hop0: ip". **F**. Left: Java's tracert hops and the strict pack (hardware trace) are not captured by the port's client.

## 7. AdminServerInfo, AdminOnline

1. **V: `//serverinfo`** sent three text lines. Java shows `serverinfo.htm` (server name, game time, day/night, geodata, uptime, player counts). **F**. Left: the JVM memory, thread and GC fields show N/A.
2. **V: `//online`** printed two lines. Java's ten-line report: total, online, offline shops, max connected, unique IPs, peace/not peace, in instances, in combat. **F** `admin_online`. Left: "Max connected" is the current count (no peak since boot is kept).

## 8. AdminLogin, AdminShutdown

1. **M: `//server_gm_only`, `//server_all`** ("Server is now GM only" / "Server is not GM only anymore"; only the bare command, Java's `equals`), `//server_max_player` ("maxPlayer set to N", "Max players must be a number.", "Format is server_max_player <max>"), `//server_list_type` (a number or `getServerTypeId` words, "Server Type changed to X" / "is already X", the format line), `//server_list_age` ("Server Age changed to N" / "is already", "Age must be a number", the format line). **F**; `config::server::parse_server_type` is now `pub(crate)`.
2. **J: `//server_list_age` wrote the list type.** Java compares against `SERVER_LIST_AGE` and stores into `SERVER_LIST_TYPE`. **F** (J, fixed). Test `server_list_age_sets_the_age_not_the_type`.
3. **M: `//server_shutdown`, `//server_restart`** — bare opens `shutdown.htm` (`%count%`, `%time%` `h:mm a`); a non-number is the usage line + the form. `//server_abort` is silent when nothing runs. **F**. Left: `%used%` (JVM heap) shows N/A.

## 9. AdminTargetSay, AdminMessages, AdminHtml, AdminTest

1. **M: `//targetsay`** reads `substring(16)` (spaces kept) and an NPC speaks on `NPC_GENERAL`; no target is the usage line, a non-creature `INVALID_TARGET`. **F** (`ChatType::NpcGeneral = 22`, server-sent only). Test `targetsay_npc_uses_npc_general`.
2. **M: `//msg`** reads `substring(10).trim()`; **`//msgx`** was not dispatched. **F** `admin_msgx` (item/skill/npc/zone/castle/`str:'…'` parameters, "Exception: …" per bad one). Test `msgx_needs_a_parameter`.
3. **M: `//loadhtml`** reads a path under the datapack root from disk (past the cache); a missing file is Java's "My text is missing" page. **F**.
4. **M: `//skill_test`** with an unknown skill does nothing. **F**. `//stats` (not a Java command) removed.

## 10. AdminPetition

1. **M: accept order.** Java answers `YOUR_PETITION_IS_BEING_PROCESSED` only for a petition in process; an unknown one or one with a responder is `NOT_UNDER_PETITION_CONSULTATION`. Missing ids are -1 (Java's one `split(" ")[1]`), so a bare accept/reject answers instead of doing nothing. **F**. Test `accept_petition_with_a_responder_is_not_under_consultation`.
2. **J: `//force_peti`** used `substring(15)`, which keeps "i " of "admin_force_peti " in the text and submits "i" for a bare command. **F** (J, fixed) the text after the command, usage when empty; the GMs hear "X has submitted a new petition." as for any submission. The port still refuses a second petition for the same player (Java would queue a duplicate). Test `force_peti_submits_the_text_after_the_command`.

## 11. AdminAdmin, AdminReload

1. **J: `//diet off` turned diet on.** Java reads a second token for the `off` test, which throws into the toggle. **F** (J, fixed). Anything else toggles; the overload is refreshed and `gm_menu.htm` follows. Test `diet_off_turns_it_off`.
2. **M: `//tradeoff`** — `substring(15)`, bare toggles, other words change nothing, "Trade refusal enabled." with the full stop, then `gm_menu.htm`. **F**. Test `tradeoff_toggles_bare_and_ignores_other_words`.
3. **M: `//worldchat`** sent a system line. Java speaks on `WORLD` to everyone not blocking the GM; `see` / `set` read and write the target's used count (`THAT_IS_AN_INCORRECT_TARGET`, the level gate, `ExWorldChatCnt`); anything else lists the three forms. **F**.
4. **M: `//checkolympiad`** was not dispatched. **F** Java's built-in page with the period end and weekly change. `//set`, `//set_mod` have no Java body: no-op arms. `//saveolymp` replies "olympiad system saved." (Java's lower case). **F**.
5. Compared and matching: `//admin[1-7]`, `//gmliston`/`//gmlistoff`, `//silence`, `//sethero`, `//givehero`, `//settruehero` (target rules), `//endolympiad`, `//config_server`, `//setconfig`, `//gmon`.
6. **M: `//reload`.** Bare is `reload.htm` + the usage line, an unknown section the usage line; each reload is announced to every GM ("Name: Reloaded X.") and ends with Java's warning line. The port answered the GM only and lacked walker, cw, enchant, transform, crystalizable, appearance, sayune, sets, options, clanshop, instance, combination and variation. **F** those sections; npc/skill/item honour `CustomNpcData`/`CustomSkillsLoad`/`CustomItemsLoad`. Left: quest/effect/handler (compiled in) and door, zone, crest, primeshop, attendance, fakeplayerchat, localisations (not held as reloadable data) say so instead.

## 12. AdminHelp, AdminMissingHtmls

1. AdminHelp: audited in R14b (F159); re-read, matching.
2. AdminMissingHtmls: matching. Left: the teleporter, pet manager and village master NPCs are reported when their default page is missing (Java's `getHtmlPath` override never reaches `npcdefault`); kept as Java.

## Behaviour changes other tests may see

- `//set_hp`/`//set_mp`/`//set_cp`, `//setpk`/`//setpvp`/`//setfame` no longer act on the GM without a target.
- `//serverinfo`, `//hwid`, `//find_ip`, `//find_account`, `//partyinfo` serve html instead of text lines.
- `//ban`, `//unban`, `//chatban`, `//chatunban`, `//ban_party`, `//unban_party`, `//stats` are gone; `//jail` etc. reply with the punishment console's lines.
- `//char_manage`, `//kick_menu`, `//kill_menu`, `//recall_*_menu`, `//teleport_character_to_menu` end on `charmanage.htm`.
- Reload replies go to every GM.

## Left

- `petinfo.htm` race and AI fields; `charinfo.htm` MP/CP regen and AI intention (N/A).
- `//setclass` keeps the learned skills (Java clears and re-rewards).
- IP punishment: no DNS resolution, no own-host refusal; `$` not doubled in reasons.
- `//kick_non_gm` leaves offline shops.
- `//tracert` hops and the strict dualbox hardware pack.
- `//serverinfo` JVM fields, `//server_shutdown` heap, `//online` peak count.
- `//reload` of compiled-in or unheld sections.
- `//force_peti` refuses a second petition for one player.
- Port-only `//login_ban` / `//login_unban` (login relay) kept.
