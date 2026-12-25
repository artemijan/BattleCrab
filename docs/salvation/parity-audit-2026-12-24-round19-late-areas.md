# Parity audit 19: late areas — Seed of Annihilation, Atelia, Fantasy Isle, the tombs (scripts batch 9)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `ai/areas/SeedOfAnnihilation/{SeedOfAnnihilation,Maguen}.java`, `ai/areas/SeedOfAnnihilation/{Nemo/Nemo,Klemis/Klemis,Seyo/Seyo}.java`, `ai/areas/AteliaFortress/AteliaManager/AteliaManager.java`, `ai/areas/HellboundIsland/BelethsMagicCircle/EnchantedMegaliths.java`, `ai/areas/FantasyIsle/{HandysBlockCheckerEvent,KrateisCube,Parade,TalentShow}.java`, `ai/areas/IsleOfPrayer/DarkWaterDragon.java`, `ai/areas/Rune/RuneCastle/Venom/Venom.java`, `ai/areas/ImperialTomb/{BloodySuccubus,FourSepulchers/FourSepulchers,Zenya/Zenya}.java` (with the `FourSepulchers` pages and `quests/Q00620_FourGoblets/319xx-E.htm`, which send its bypasses), `ai/areas/AncientCityArcan/AncientArcanCity.java`; for the backlog line, `java/.../model/krateisCube/KrateiArena.java` (`respawnEffects`). Port = `crates/gameserver/src`: `scripts/{seed_of_annihilation,area_npcs,atelia_manager,enchanted_megaliths,handys_block_checker,krateis_cube,fantasy_isle,dark_water_dragon,venom,succubi,four_sepulchers,zenya,arcan_city}.rs`, `game_loop/activities/four_sepulchers.rs`, `game_loop/events/{block_checker,krateis_cube}.rs`, `game_loop/combat/death/{resurrect,restart}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_late_areas_tests.rs` (the Four Sepulchers fixture of `area_scripts_tests.rs` is now `pub(super)` for them). Round 17 compared Krateis' Cube's model (`KrateiArena`, the managers) and rounds 15/16 the Block Checker and Cube managers and packets; this pass compared the two Fantasy Isle scripts on top of them and did not walk those again.

## 1. Four Sepulchers (`ai/areas/ImperialTomb/FourSepulchers/FourSepulchers.java` → `scripts/ai/areas/imperial_tomb/four_sepulchers.rs`, `game_loop/activities/four_sepulchers.rs`)

The port had been written after an older chronicle's sepulchers (a 60-minute run at any time of the hour, gated by a stored entry stamp `FourSepulchers<npcId>`, the first chest three minutes in). Salvation's runs by the clock.

1. **V: nobody could enter, and no gate opened.** The statues' pages (`Q00620_FourGoblets/3192x-E.htm`) send `ENTER` and the gatekeepers' pages `OPEN_GATE`; the port listened for `Enter` and `OpenGate`. **F** Java's names.
2. **V: the halls opened at any time, once an hour per hall.** `tryEnter` lets a party in only in minutes 55–59 of the hour (`(currentTimeMillis()/1000/60) % 60 >= 55`, else `-NE`), arms the first mysterious chest for `(60 − minute)` whole minutes (on the hour), and ousts everyone 50 minutes after the entry (`EVENT_TIME`) to the nearest town (`oustAllPlayers`). There is no stored stamp. The port's 60-minute stamp, its global variable and its boot restore are gone; the chest and the bell follow Java; the oust goes to town (it went back to the manager) and no longer sweeps the hall (the next entry does, as Java's). Test `the_sepulchers_let_people_in_at_five_to_the_hour`.
3. **V: the managers never called people in.** `ANNOUNCE` at `hh:55` every hour: each manager shouts "You may now enter the Sepulcher." and the stone-statue line (NpcStrings 1000500, 1000501). **F** `four_sepulchers::start` at boot and the hourly timer.
4. **J, fixed: each chapel gate opened once a server start.** `OPEN_GATE` sets the gatekeeper's script value to 1 and nothing resets it. The gatekeepers of the hall (31925–31944 inside its zone) are reset at each entry. Same test.
5. **M: the admission order and checks.** Java: no party `-SP`, not the leader `-NL`, hall taken `-FULL`, under four `-SP`, the clock `-NE`, then each member's quest `-NS`, pass `-SE` and weight (a weight penalty of 3 or more: system message 1118 to the member, no page). The port asked the hall first and had no weight check. **F** Java's order and the weight check. **J, fixed:** Java weighs the leader once per member; the port weighs each member. **J, fixed:** Java arms the chest timer before the member checks, so a refused party still had a chest on the hour; the port arms it on entry only.
6. **M: who was taken in.** Members within 700 of the leader with the height (`checkIfInRange(700, player, mem, true)`), set down 80 about the hall's start (`teleToLocation(loc, 80)`). The port measured flat and set everyone on the spot. **F**.
7. **V: the boss's goblets.** Each member within `ALT_PARTY_RANGE` (with the height) whose **own** Four Goblets is under way and who has neither the Antique Brooch nor this hall's goblet gets the goblet and `ItemSound.quest_middle`. The port asked the killer's quest for everyone (an older Java's line), counted 1500 flat, and paid the brooch holders and twice. **F**; the exit teleporter now stands at a random offset about the corpse (`addSpawn(TELEPORTER, npc, true, …)`). Test `a_hall_boss_pays_goblets_by_each_members_own_quest`.
8. **M: a cleared second room always paid a key chest.** `WAVE_DEFEATED_CHECK` at wave 2: `getRandomBoolean()` fills the room again (the same wave) or puts the key chest at the last corpse. **F**. Test `a_cleared_second_room_may_fill_again`.
9. **M: the statue guards were untouchable.** Room 5's guard casts Fake Petrification (4616, `BlockActions`, 6 min) on itself and cannot return to its spawn; Java has the untargetable and invulnerable lines commented out. `REMOVE_PETRIFY` at 5 min stops the effect. The port made the guard invulnerable and untargetable for 5 minutes and left the petrification on for the sixth. **F**.
10. **M: the victim of room 3.** `disableCoreAI(true)`, running, and every 3 s a cry and a run to the **spawn point** ± 400, only while within 600 of it. The port ran about wherever it stood, with its AI on. **F**.
11. **M: the second charm's line.** Charm 18197 says "The defence reduction device has been destroyed." (1010481); the port gave it the P. Atk. line. **F** (the fourth charm's duplicated poison line is Java's data, kept).
12. **M: `setRandomWalking(false)`** for every spawn hook (the victim, the charms, the statue guard, the reward chest, the four bosses). **F**.
13. **J, fixed:** `ENTER` with the quest not under way answers the event name as a chat line in Java; the port shows the no-quest page. `OPEN_GATE` on a used gate or without the quest under way shows the no-quest page, as Java (the port showed nothing).
14. Compared and matching: the doors per wave and their 15 s opening, the mysterious and key chests (first talk, script value, the next wave or the Chapel Key), the waves from `FourSepulchers.xml`, the wave-4 trap zones and their charms, the wave-5 roll into 6, the boss hall gate at wave 7, the reward chest's 300–1300 adena, the hall sweep on entry, the pass, key and used-pass toll.

## 2. Venom (`ai/areas/Rune/RuneCastle/Venom/Venom.java` → `scripts/ai/areas/rune/rune_castle/venom.rs`)

1. **M: his teleports were his own AI's at any time.** Venom's template lists 4995/4996; Java `disableSkill(…, -1)` on spawn and at the siege's end and `enableSkill` at its start. **F** `lock_teleports` (the `DisableSkill` lock). Test `venom_teleports_only_in_a_siege_and_goes_back_wounded`.
2. **M: after a siege a living Venom was replaced by a fresh one.** `changeLocation(PRISON)` teleports the living one back, wounds and all, and cancels his timers; only a dead one comes back new (F257). **F**. Same test.
3. **M: the mass teleport's company.** `onAggroRangeEnter` in a siege marks one in three who come into his sight (ten at most, kept until a mass teleport); `4996` sends the target and the marked within 250 of him. The port rolled one in three among those near at cast time. **F** the marks (Venom's NPC variables). **J, fixed:** Java measures after the target has gone, from where he lands, so nobody went along; the port measures from where he stood. Test `venoms_mass_teleport_takes_the_marked_along`.
4. J (not copied): Java's `onSpawn` also deletes the gatekeeper Massymore when Venom is down at boot, and nothing brings him back after the siege restores Venom; the gatekeeper stays.
5. Compared and matching: the gatekeeper's pages and the day before the siege (F257's 24 h), the cube's way to town and its 2 minutes, `tower_check` (one tower or none: to the throne, Massymore's shout, `raid_check` every 10 s back into the siege zone), the healing at the siege's start, `onAttack`'s four rolls in Java's order (the casting checks are `cast_checked`'s), the twelve places and their spread (F257's twelfth), the shouts at spawn and death, the status variable.

## 3. Seed of Annihilation (`SeedOfAnnihilation.java`, `Maguen.java`, `Nemo/Nemo.java`, `Klemis/Klemis.java`, `Seyo/Seyo.java` → `scripts/ai/areas/seed_of_annihilation.rs`, `scripts/ai/areas/area_npcs.rs`)

1. **M: Maguens appeared plainly.** Both `addSpawn(MAGUEN, …, true, 60000, true)` are summon spawns. **F** `show_summon_animation` before the info goes out. Test `a_maguen_appears_as_one_summoned`.
2. **M: Seyo's lines carried the player's name where they have none.** Java passes no parameter to "It's better than losing it all…", "You don't feel bad, right?…" and "A big piece is made up of little pieces…". **F** the exact parameters.
3. Compared and matching: the six energy orders and the Monday 13:00 change (UTC, as every weekly date of the port), the furnaces' display effect, the zone energies (`EffectZone.addSkill`), the elites' escorts, the four ways between the regions with Q454's soldier, Bomona's transformation and pages; Nemo's collector and its 80 % check, the trial Maguen (F257's per-player and per-Nemo counts), the Maguen's distance check, its three colours and timings, the collector's catch, the plasma levels, the three powers and the harmony (F257's mixtures), the collars' 1/10 000 and 1/20, the party Maguen on an elite's death (10 + 10 × members in 1000, both within 2000); Klemis's level 85; Seyo's three stakes, rolls, returns and the 5 s rest with its random line.
4. Left (M): the ways teleport only players (Java any creature entering, a summon too), and Q454's soldier is found by whom he follows rather than his target; Java's own Q454 sets both.

## 4. Atelia Fortress (`AteliaManager.java` → `scripts/ai/areas/atelia_fortress/atelia_manager.rs`)

1. **J (unchanged, now noted in the code):** Java shouts at `chance > 90` of 1000 (nine blows in ten) and always the first line (`ATELIA_MSG[getRandom(1)]`); the port, one in eleven and any of the four. F257 registered the raiders' blows (Java only registers the poisoners').
2. **J (unchanged):** the third floor's range (Java's "need correct!" −2212..−1477 overlaps the second floor and misses the stronghold level); the port's −2019..−1300. Geork's and Burnstein's return lift only their own floor's blow (F257). Java's 19th spy row duplicates the 18th; the port spawns 18. The alert squads go off after 30 minutes (Java leaves them for good).
3. Compared and matching: the twelve camp NPCs' pages and the four teleport devices, the strongholds and their 30 minutes (F257), the commanders' blows and their returns, the spies, Devianne for 3 h after Burnstein, the poison at 2 % (`!isCastingNow`), the alert at ≤ 6 %, the two captains and the doors for an hour.

## 5. Ancient Arcan City (`AncientArcanCity.java` → `scripts/ai/areas/ancient_city_arcan/arcan_city.rs`)

1. **M: the shaking ground's message had no effect.** `showOnScreenMsg(…, TOP_CENTER, 5000, true)`. **F** the effect flag.
2. Compared and matching: the half-hour ceremony, the two event triggers on change and on entry, the earthquake, the `ArcanCeremony` group and the cats' gesture every 4.5 s without random animation, the first-visit film.

## 6. Fantasy Isle (`HandysBlockCheckerEvent.java`, `KrateisCube.java`, `Parade.java`, `TalentShow.java`)

1. Handy's Block Checker: the managers' first talk (full at 12, arena in use, registration, the team list, `ExCubeGameRequestReady` and the 10 s countdown once both teams have the minimum; `updateEvent` only stores the holder). Matching. Left (M): with `EnableBlockCheckerEvent=false` Java never registers the script and the managers show their default chat window; the port's script answers nothing.
2. Krateis' Cube script: a point per cube monster for the killer in a match. Matching. Backlog (round 17 §3.3): **F** `respawnEffects`' `doRevive(100.)` gets the fallen up with the config respawn shares and all the XP back, not whole (`death::do_revive_power`, which the self-resurrection path now shares). Test `the_cube_raises_the_fallen_by_the_respawn_shares`.
3. Parade: the sixty rows three abreast on five routes every 5 s from game 08:00 every real hour, running, the 7-minute clean-up. Matching; the port deletes a marcher on arrival, Java within 100 of its destination on its 1 s check (the same second).
4. Talent Show: the evening at game 20:30 every four real hours (F257), the cues, lines and timings, Leyla Mira and the dancers, the circus and its nine rounds, the volunteers, the finale. Matching (F257's never-said "Now we're in for a real treat." stands).

## 7. The rest

1. Enchanted Megaliths: the 300 kills checked each minute, the three stages, the lights (F257: all eighteen), the guards and the third stage's monsters, the abnormal circle's title. Matching; the port arms the minute's check at a kill rather than on a fixed grid.
2. Dark Water Dragon: the two waves of shades (first blow, half HP), Fafurion Kindred, its detractors and their 40 s rounds, the poison every 3 s and the 2 minutes. Matching (NPC 18485's drop list is empty).
3. Bloody Succubus and its four sisters: the lines, every 3–7 s once struck, the death lines. Matching.
4. Zenya: level 80, the pages and the tomb. Matching.

## Left

- Four Sepulchers (§1.2): the minute of the hour is the UTC minute, as Java's `currentTimeMillis()` arithmetic; the announcement uses the same minute (Java's `Calendar` is local; they agree for whole-hour zones).
- Venom (§2.4): Massymore is not deleted when Venom is down at boot (J).
- Seed of Annihilation (§3.4): the ways teleport only players; Q454's soldier is matched by whom he follows.
- Atelia (§4.2): the alert squads' 30 minutes, the 18 spies, the third floor's range — kept as the port's fixes of Java's.
- Handy's Block Checker (§6.1): with the event disabled the managers answer nothing rather than their default window.
