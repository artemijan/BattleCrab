# Parity audit 21: admin — bosses, events, quests (part of admin batch A4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/admin/`: `AdminGrandBoss`, `AdminGraciaSeeds`, `AdminOlympiad`, `AdminCursedWeapons`, `AdminEvents`, `AdminFightCalculator`, `AdminQuest`, `AdminShowQuests` (8 files), with the parts of `ai/bosses/Antharas`, `ai/bosses/Baium`, `GraciaSeedsManager`, `CursedWeaponsManager`, `CursedWeapon`, `Player.addItem`, `Quest`, `QuestState` and `config/AdminCommands.xml` they call. Port = `crates/gameserver/src/game_loop/admin/{grand_boss,gracia_seeds,olympiad,cursed_weapons,events,fight_calculator,gm_util,editchar,mod}.rs`, `game_loop/npc/bosses/{antharas,baium}.rs`, `game_loop/items/cursed_weapon.rs`, `game_loop/quests/{mod,ctx,registry}.rs`, `game_loop/tasks.rs`, `scheduler.rs`.
Severity: V = visible in ordinary GM use, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round21_admin_bosses_events_quests_tests.rs`.

General: every command of the batch is in Java's handlers; none was port-only. Rights and confirm dialogs come from `AdminCommands.xml` (`//cw_add` asks to confirm). `AdminOlympiad`'s four commands are not in the xml, so `AdminData.hasAccess` grants them to the highest access level only, which the port's gate already does. Java's `sendSysMessage` is a plain `sendMessage` on this dist (`S1_2`). None of the kept deviations (vitality lines, ride refresh, premium fallback) is in this batch.

## 1. AdminGrandBoss

1. **V: the Antharas and Baium buttons** (`//grandboss_skip|respawn|minions|abort 29068|29020`) answered a reproduced `NullPointerException`. The port's note said `antharasAi()` / `baiumAi()` return null; at the target they are `ScriptManager.getScript(...)`, and both scripts answer. **F** `antharas::admin_skip_waiting|admin_respawn|admin_despawn_minions|admin_abort`, `baium::admin_respawn|admin_despawn_minions|admin_abort`, with Java's lines (`Antharas: Skipping waiting time ...`, `Baium: Aborting fight!`, …; `RESPAWN_BAIUM` answers only its refusal). The page is redrawn after every button but `minions`, as Java. Tests `skip_waiting_starts_the_antharas_fight`, `abort_fight_empties_the_nest_but_the_gm`, `baium_abort_and_respawn`.
2. **V: `ABORT_FIGHT` for Antharas** spares the GMs in the nest (the idle reset does not); both now share `reset_fight`. **F**. **M:** both delete every NPC in the nest but Antharas, as Java (the sandstorm's callers included); the idle reset deleted the adds and bombers only. **F**.
3. **J: `RESPAWN_ANTHARAS` leaves the kill's `CLEAR_ZONE` armed**, which deletes every NPC in the nest a quarter of an hour after the kill — the respawned Antharas with them. **F** (J, fixed): the clear runs only while Antharas is dead. Test `a_respawned_antharas_survives_the_kills_zone_clear`. `RESPAWN_BAIUM` cancels its clear in Java; the port has no timer cancel, so its clear runs only while Baium is dead (`handle_clear_zone_timer`). **F**.
4. **M: Baium's `CHECK_ATTACK` beat** is cancelled by Java when the fight ends; the port's beat found "a live Baium" and so a fight woken within a minute of an abort ran two beats. **F**: the beat carries the Baium it watches (`ScheduledTask::BaiumCheckAttack { baium_oid }`). Test `a_stale_baium_check_attack_beat_stops`.
5. **V: players inside** for Core, Orfen, Queen Ant and Valakas read "Zone not found!"; Java names a zone for each (12007, 12013, 12012, 12010, all `ScriptZone` on the dist). **F** `boss_zone_id`, counted with `space::zones::players_in_zone` (the panel's own territory test, a copy of it, removed). A zone missing from the table is "Zone not found!", as Java's null zone. Test `the_grand_boss_pages_count_core_and_open_orfen`.
6. **J: the menu's Orfen button** sends Java's `ORFEN = 29325`, which no `grandboss_data` row carries, so Java's page throws; the port answered "Wrong ID!". **F** (J, fixed): 29325 opens Orfen's page with the 29014 row (the Orfen script's id).
7. Compared and matching: the status texts and colours per boss family, "Already respawned!", the usage lines, the `NumberFormatException` line for a non-numeric id.

## 2. AdminGraciaSeeds

1. **M: `//set_sodstate` without a number** throws in Java (exception line, no page); the port showed the menu. **F**. Test `set_sodstate_without_a_number_throws`.
2. **M: the next change time** is Java's `Date.toString()` (`Thu Dec 24 10:00:00 UTC 2026`), not `yyyy-MM-dd HH:mm:ss`. **F** `java_date_string` (UTC, like every port clock).
3. **J: a state outside 1–3** is stored by Java and is an "Unknown Seed of Destruction state" the seed never leaves. Kept (J, fixed): the port ignores it and shows the menu.

## 3. AdminOlympiad

Compared and matching, with round 3's F163 (a missing number prints the syntax line; a fighter counts as registered) and F164 (`//setolypoints N` stores N) in place. `Integer.decode` reads a leading `0` as octal; the port reads decimal (J, fixed, implicit). The backlog's "Not compared: AdminOlympiad (`//olympiad_game`)" is closed.

## 4. AdminCursedWeapons

1. **V: `//cw_add` to a target already cursed** was refused with a port line, on the belief that Java's `addItem` skips the manager. It does not: `Player.addItem` → `CursedWeaponsManager.activate`, whose "cannot own two" branch gives the held weapon its stage bonus and erases the new one. **F** `cursed_weapon::absorb_second_weapon`, shared with the pickup path (the copy there removed). Test `cw_add_to_a_cursed_target_feeds_the_held_weapon`. **J:** Java then `reActivate`s the erased weapon, flagging it activated with nobody holding it; fixed, nothing follows the erasure.
2. **M: `addItem(QUEST, …, true)`** tells the target "You have earned $s1." (`YOU_HAVE_EARNED_S1`, 54, checked) before the grant. **F**.
3. **M: a mounted target** is set down first (`CursedWeapon.activate`); the port equipped the weapon on a rider. **F**. Left: when the dismount is refused (a wyvern in the air) Java drops the item at the target's feet (and then mis-flags it activated); the port sends `YOU_HAVE_FAILED_TO_PICK_UP_S1` and grants nothing.
4. **M: the lookup lines.** No argument (or a number that overflows) is the usage line *and* "Unknown cursed weapon ID."; a name or id that matches nothing only the latter. The port printed the usage line for both. **F** `resolve`. Test `cursed_weapon_lookups_answer_like_java`.
5. **V: the panel redraw** after `//cw_add` and `//cw_remove` (recorded in August) stays: Java leaves the window alone with stale buttons, so after a give it cannot remove what it handed out (J, fixed). The agent's removal was reverted at merge. Test `cursed_weapon_panel_redraws_after_give_and_remove`.
6. Compared and matching: `//cw_info` and `//cw_info_menu` texts and rows, `//cw_goto` (holder, then the ground item, else "… isn't in the World."), `//cw_remove` (`endOfLife`), the GM fallback when no player is targeted.
7. Left: `//cw_reload` refreshes the config fields only; Java's `load()` also re-restores the state from the database (module note).

## 5. AdminEvents

Compared and matching for the registered event (TvT): the `_menu` page first, then start/stop with Java's lines, `//event_bypass` answered by TvT's `return false`. Left: Java's other `Event` scripts (CtF, Deathmatch, Elpies, Rabbits, Race) are not ported (coverage note, R14b). Left: a name that is a script but not an `Event` is a `ClassCastException` in Java ("Usage: //event_start <eventname>"); the port has no by-name registry of every script, so it does nothing.

## 6. AdminFightCalculator

Compared and matching, with F165 (both sides multiply by the random damage multiplier; an unknown template shows nothing) in place. **J:** an empty edit box (`lvl2 ` with nothing after it) throws `NoSuchElementException` in Java, which `onCommand` does not catch; the port reads it as 0 (kept, J, fixed). Left: a door target — Java simulates against it (doors regenerate on a 100× period); doors are not creatures in the port, so it answers `INVALID_TARGET`.

## 7. AdminQuest

1. **V: `//quest_info`.** Bare is nothing (Java's `startsWith("admin_quest_info ")`); the port listed every script. A name is the whole rest of the line; unknown is "Couldn't find quest or script with name NAME !" (port: its own line). Found, Java fills `npc-quests.htm` with ID, Name, Path (`getPath()`, the script's package path = the port's `html_dir`), Events (count + listener types), NPCs (count + ids) and Items (`count:ids`), with Java's one running counter cutting the lists, under the Reload / name / Unload links; the port sent its own page. **F**. Test `quest_info_is_javas_page`.
2. **M: `//show_quests`** listed scripts with a start/talk/first-talk/kill/attack hook only; Java walks every listener type on the NPC. **F** `quests::npc_listeners` (19 NPC hook lists with their `EventType` names), used by `scripts_for_npc` and `//quest_info`.
3. Left: the Events list is in a fixed hook order (Java: registration order) and the Timers rows are not shown (the port's `startQuestTimer` timers are not enumerable per script with their npc/player).
4. Left: `//quest_reload`, `//script_load`, `//script_unload`, `//script_dir` reload, load or list Java source files; the port's scripts are compiled in, so they stay "not implemented" (the Reload / Unload links on the page reach that line).

## 8. AdminShowQuests

1. **V: the target.** Java takes the named online player when a name is given, else the current target when it is a player, else `INVALID_TARGET`. The port fell back to the target when the name missed, and to the GM himself. **F** `quest_target`. Test `charquestmenu_targets_and_the_by_number_page`.
2. **V: the by-number page** (`//charquestmenu NAME N custom`, the menu's "Manual Edit by Quest number" box) did not exist; the port opened an editor for a quest named `N`. **F** `quest_by_number`: the editor when the player has the quest (buttons 100 wide), else "N/A" with Create Quest / Create & Complete; an unknown number "Quest with number N doesn't exist!"; a non-number "There was an error.". Same test.
3. **M: the editor's state** read "START" for a CREATED quest (the DB name upper-cased); Java's `_states` is CREATED/STARTED/COMPLETED. **F** `state_label`. A mode argument that is not 0–3 and has no `_` opens the menu, as Java (port: an editor).
4. **V: `//setcharquest`.** Too few arguments is silence (port: a usage line); an offline name `INVALID_TARGET` (port: its own line). `state COMPLETED 1|0` is `exitQuest(REPEATABLE|ONE_TIME)` (quest items taken, a repeatable quest forgotten); the port stored the state byte. `state DELETE` exits and forgets the quest; other `state` values do nothing (the port stored CREATED/STARTED). A var is set or unset through `QuestState.set` / `unset` (cond bookkeeping, log list). Every edit ends with Java's empty system message and the quest's editor. **F**. Test `setcharquest_exits_and_completes`.
5. **J: Create Quest and Create & Complete** never worked in Java: `setQuestVar` first reads the state of the quest *number* (`getQuestState("255")`), finds none and throws; and "Create & Complete" `exitQuest`s a CREATED state, which does nothing. **F** (J, fixed): CREATE starts the quest at cond 1, CC leaves it COMPLETED, each on a fresh state.
6. **M: an edit of a quest the player has no state for** throws in Java (`qs.setSimulated` on null); the port created the state. **F**: Java's exception line.
7. The lists and the editor read the live `Quests` component rather than `character_quests` (unsaved changes show), as before.

## Behaviour changes other tests may see

- `//grandboss_*` on Antharas/Baium run the scripts and redraw the page (no NPE line); the grand-boss pages need the zone table to count players.
- `BaiumCheckAttack` carries `baium_oid`; `baium::handle_check_attack(world, oid)`.
- `//cw_add` / `//cw_remove` still redraw `cwinfo.htm` (J, fixed); `//cw_add` to a cursed target erases the new weapon.
- `//setcharquest` on a quest the player lacks is an exception line; the old "state STARTED" form does nothing.
- Bare `//quest_info` does nothing; `//charquestmenu` without a player target is `INVALID_TARGET`.

## Left

- The scheduler has no cancel: after an Antharas abort the stale wave beat (5 minutes) can double the waves of a fight restarted inside that window (skip-waiting right after an abort).
- `//cw_add` to a rider whose dismount is refused grants nothing (Java drops the weapon at the target's feet).
- `//cw_reload` does not re-restore the weapons' state from the database.
- AdminEvents: CtF, Deathmatch, Elpies, Rabbits and Race are not ported; a non-`Event` script name does nothing.
- AdminFightCalculator: a door target answers `INVALID_TARGET`.
- `//quest_info`: listener types in a fixed order, no Timers rows.
- `//quest_reload`, `//script_load`, `//script_unload`, `//script_dir` (compiled-in scripts).
- Grand-boss respawn times and the Seed of Destruction date are UTC (Java: server time; see the backlog's UTC line).
