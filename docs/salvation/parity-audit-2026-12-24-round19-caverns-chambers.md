# Parity audit 19: Crystal Caverns, chambers, dimensions (scripts batch 8)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `ai/areas/Parnassus/EntrancePortalToCrystalCaverns/EntrancePortalToCrystalCaverns.java`, `instances/CrystalCaverns/{CrystalCavernsCoralGarden,CrystalCavernsEmeraldSquare,CrystalCavernsSteamCorridor}.java`, `instances/AltarOfShilen/AltarOfShilen.java`, `instances/DarkCloudMansion/DarkCloudMansion.java`, `instances/ChambersOfDelusion/ChamberOfDelusion.java`, `instances/AshenShadowRevolutionaries/AshenShadowRevolutionaries.java`, `instances/CommandPost/CommandPost.java`, `instances/DimensionMakkum/DimensionMakkum.java`, `instances/DimensionalWrap/{DimensionalWrap,DimensionalTrap,DimensionalArchon}.java`, `instances/TaintedDimension/TaintedDimension.java`. Datapack: `instances/{CrystalCavernsCoralGarden,CrystalCavernsEmeraldSquare,CrystalCavernsSteamCorridor,AltarOfShilen,DarkCloudMansion,AshenShadowRevolutionaries,CommandPost,DimensionMakkum,DimensionalWrap,TaintedDimension}.xml`, `instances/ChamberOfDelusion/ChamberOfDelusion{East,West,South,North,Square,Tower}.xml`, the `24_24_fire_telezone_0n` zones, `NpcStringId`/`SystemMessageId` for every line and banner. Java core consulted: `Quest.addSpawn`'s random offset, `Quest.startQuestTimer`'s keep-the-pending rule.
Port = `crates/gameserver/src/scripts/`: `crystal_caverns.rs`, `crystal_caverns_{coral_garden,emerald_square,steam_corridor}.rs`, `altar_of_shilen.rs`, `dark_cloud_mansion.rs`, `chamber_of_delusion.rs`, `ashen_shadow_revolutionaries.rs`, `command_post.rs`, `dimension_makkum.rs`, `dimensional_wrap.rs` (with `DimensionalTrap`, `DimensionalArchon`), `tainted_dimension.rs`, and `nightmare_kamaloka.rs`'s shared `may_enter`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_caverns_chambers_tests.rs`. All fourteen units are ported; the earlier ports had already fixed the Java bugs listed under F247–F250 in `PLAN_SALVATION.md`, which this pass re-read against Java and keeps. Every NpcString and SystemMessage id the port hard-codes was checked against `NpcStringId.java`; all match (the Altar's twelve shouts and the Archon's six lines are contiguous id ranges with the same members as Java's arrays, drawn uniformly as `getRandomEntry` does).

## 1. Entrance portal (`EntrancePortalToCrystalCaverns`)

1. Compared and matching: the week table (Monday–Sunday, before and after 18:00), the page `EntrancePortal_<template>.html`, `enterInstance` handed to the open cavern's script, display effect 1, the two prison triggers on sight, the three cavern triggers (all off, then the open one on). Kept: F248 (the 10 s sweep lights the portal for those within 500; Java passed it a null player).
2. Note: the day and hour are read in UTC, as everywhere else in the port (the server runs on UTC); Java's `Calendar` reads the host's zone.

## 2. Crystal Caverns: Coral Garden

1. **M: a golem left behind walked off instead of running, and stayed at a run once home.** Java's `LOOP_TIMER` gives the golem `setRunning()` with its move aside, and `FAIL_TIMER` `setWalking()` before the teleport home. The port did neither. **F** both. Test `a_lost_golem_runs_off_and_walks_home`.
2. Compared and matching: first talk (script value, escort, name `TRAITOR_CRYSTALLINE_GOLEM`, title `GIVEN_TO_S1` with the name, the two routes, 500 ms loop), 250 distance, the ±100/±150 step aside, the 5 s fail, the route's end (banner, delete, both gone: door 24240026, boss roll 55/25/15/5 at the fixed spot, the 5 s success banner), the door shut on the first blow, the finish on the boss's death, the elapsed-time bar on entry and leave. `CAN_CALL_MONSTERS` has no reader. Kept: F248 (a golem can be lost again).

## 3. Crystal Caverns: Emerald Square

1. **M: the water jet stood anywhere within 50 of its cannon.** Java spawns it with `addSpawn(…, randomOffset = true, …)`: 50 to 100 off on each axis, each with its own sign. **F** through `QuestCtx::add_spawn`'s random offset (`npc::random_spawn_offset`).
2. Compared and matching: the cannons' setup (only base 1 targetable, 10 s regen at base × 1000 with 6 as 5, support waves at base minutes then each minute until the previous base falls, `SupportMaker1..3`), the loop attack (above 30% HP, 2 in 10 or after the fragment), the display effects 1/2/3/4, the 60 s suicide, the garrison of 400 killed with a cannon, the next bases (1→2→3→4→5,6→7→8,9), the two main targets opening both raid doors and the Veridan roll at both spots, the finish or re-entry time on a Veridan's death. Kept: F248 (the fragment counted from `onSkillSee`, the suicide's chain, the plain Veridan shuts the door).

## 4. Crystal Caverns: Steam Corridor

1. **M: the traps stood anywhere within 50 of their detector.** As §3.1: `addSpawn`'s random offset. **F**. Test `steam_corridor_traps_fall_50_to_100_away`.
2. **M: the fire regions could idle-animate.** Java's `onSpawn` sets `setRandomAnimation(false)` and `setRandomWalking(false)` on them; the port disabled the core AI only. **F** a `SpawnActivity` with both off. Test `the_steam_corridors_fire_stands_still`.
3. Compared and matching: the six portals shut at creation (zones 01–06), the hidden, AI-less crowd, `Terri_ID` waking a room through the detector, the `getRandom(5)` re-rolled per trap, `TIMER_VAL` 4 and the countdown lines, the trap skills (8 in 10 its own, else 14372), the fire timers (`Limit_Time` × 3 s, 10 s, 10 s, then every second), the kill targets 5/12/3/18/5/20 of the `last_checker` mobs, the portal banner and `innadril23_mb2422_pt<n>m1`, Kechi's roll, the finish. Kept: F248 (portal 06; the last room opens portal 06, not 05 again); the port's status 7 after Kechi also stops Java's second Kechi after twenty more kills (J, already so).

## 5. Altar of Shilen

1. **M: the Etina of the third floor's hidden spots stood anywhere within 50.** As §3.1. **F**. Test `altar_etina_come_50_to_100_away`.
2. Compared and matching: the template's conditions, the creation spawns and the captain's invulnerability, Logart's three doors and pages by status, the altars' teleport of the living within 1000 and their floor groups spawned once, Dinford's final door, the three Executor Captains / Etina Bladesmen lifting the guardians' invulnerability, the guardian's death and banner, the sacrifice clock (180 s per offering, five offerings, the quake and banner, the two "four lives" banners, the 3 s finish after the last), the third floor's doors opened 5 s by the Gospel, Protector and Punisher, the altar (5 s start, the 10 s and 5 s banners, the cast of 14496 and half HP back to the monsters within 8000, 15 s rest), Maliss's rise and the win at her death, the 3-in-30 shouts. Kept: F248 throughout (per-instance state, offerings removed, the altars' teleport after the door, one Etina call per spot, one Maliss).

## 6. Dark Cloud Mansion

1. Compared and matching: the stage machine 0–10 with its groups and doors, Parme's door shut by a blow from below y 179986, the six monoliths in a shuffled order (a wrong touch calls a private; the right one casts Incarnation; six end the room), the columns (two of five invulnerable per row, 12% a subordinate from an invulnerable one), the second wave of room C by its script value, the samples (three real, `found`, the block, `CHAT` at 4 s and `DELETE` at 4.5 s, the clear group), the Contaminated Crystal once, Truth's exit, every NpcString. Kept: F247 (the struck fake goes with the others).

## 7. Chambers of Delusion

1. **M, J (already so in the port): the Square and the Tower never changed rooms.** In Java's `changeRoom` the big-chamber branch only handles the raid room and the last ten minutes; with more time left it falls past the `else` that picks another room, so the party is put back where it stands every eight to ten minutes. The comments ("otherwise teleport to another room") and the scheduling say they should move; the port moves them. Recorded; no change.
2. Compared and matching: the six templates and their entry, the start room (any but the first; small chambers 10% the raid room), the 480 + 0–120 s change with the 5 s quake, the raid room's +20 minutes and line for the big ones, Aenkinel's death (big: re-entry time and finish; small: a change in 60 s), the chests (below 10% once, 25% lucky with 33/50/50/16 drops, the success or fail skill, death on its end), the Delusion Mark (taken on entry, one to the leader), `next_room`/`go_out`/`look_party`, the banish of a player out of party. Kept: F247 (six scripts for the buttons, the party checks the right way round, the failing chest blows up too, the boxes replaced rather than piled up).
3. Left, M: the chests' call reaches every chest of the instance; Java's `broadcastEvent` reaches 2000. The `boxes` group stands in one room in every template (the Square's is empty), so the two agree.

## 8. Ashen Shadow Revolutionaries

1. **M: the soldiers' idle animation was forced on.** Java's `onSpawn` turns off the walk only; the port's `SpawnActivity` also set `random_animation: true`, overriding a template that has it off. **F** the template's flag is kept. Test `spawn_overrides_touch_only_what_java_sets`.
2. Compared and matching: the entry checks (leader, no command channel, 1000, "must come closer.", `C1_MAY_NOT_RE_ENTER_YET`, the GM alone, "not in a party"), the chest's line every 10 s until opened, `openBox` (wave 1, one of five townsfolk with Kluto's goods, Yuyuria's altars, Adonius's petrified captives, otherwise 3 in 10 a spy at one of three shops), the signalman's commander at the status's spot, the second commander freeing the captives and ending it, the altar 34103 held, the spy's lines, every NpcString. Kept: F249 (a member who left comes back by themselves).
3. Left, M: leaving Gludin's zone sends a living player back to the entrance a second later (the shared `send_back`); Java teleports at once and also teleports the dead.

## 9. Command Post

1. **M: the post spoke Nightmare Kamaloka's words.** Java's `CommandPost` tells the leader "Player <name> must go closer to Gatekeeper Spirit." and the others `YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON` (2105) for one not due yet; the shared `may_enter` always said "must come closer." and `C1_MAY_NOT_RE_ENTER_YET`. **F** `may_enter` takes both texts; Nightmare Kamaloka and Ashen Shadow pass their own (unchanged). Tests `the_command_post_speaks_its_own_words`, `ashen_shadow_keeps_its_words`.
2. Compared and matching: Geork held and moved to the second floor, the four cells' groups held, the gates of 25901/25902 by zone, the four cell doors from the template, the walk out to the four spots and the attack on the nearest player at the end of the walk, the two banners, Burnstein's group and the finish with its banner. Kept: F249 (cells by their own group, gates for latecomers, the watch on whoever is present, the freed vanguard where they fell, the hate seeded once).

## 10. Makkum in the Dimension

1. Compared and matching: the template (level 100, 10 minutes), Makkum spawned on creation with the summon animation and gone after 430 s, Piore 4 s after his death for 5 minutes, quest 10658 to step 2, the finish, `exitInstance`, Piore's page. Kept: F250 (the bypass asks for the quest's step 1). The quest is advanced for the instance's one player rather than only the killer (a summon's kill counts the same).

## 11. Dimensional Warp (`DimensionalWrap`, `DimensionalTrap`, `DimensionalArchon`)

1. Compared and matching: the sixth-class gate, the leader's entry, the template's 3 crystals, the three prices and their chances, floors 1–35 with three waves at 1.5/40/40 s, the dark forces every 10 s at levels 1–4 by floor, the traps' move at 60 − floor × 1.3 s then 60 − floor × 1.43 s, the salamanders (floor/2 in 100, every 25 s and 20 s, the two kinds by floor 17, attacking all in 2500), the imps by floor 9 and 20, the third wave's fragment, the cleared floor (banner, quake, door from the template, 7 s, +3 minutes, 10 s to the next), Einster's pages and the five ways up, the abyss jump, Abyssal Makkum's 3-minute finish; the traps' ranges 50/100/150, display effects 1–7 and skills; the archons' summon animation and line 2 s after. Kept: F250 throughout.
2. Note: Java's `startQuestTimer` keeps a pending `CHANGE_LOCATION` when a generator spawns, where the port's timer re-arms. That would differ only for a second generator before the first move; every floor has one generator, in its first wave, so the two agree.

## 12. Tainted Dimension

1. **M: the dead were allowed to wander.** Java's `onSpawn` sets only `setRandomAnimation(false)` on the five corpses; the port's `SpawnActivity` forced `random_walk: true`, over the template. **F** the template's walk is kept. Test `spawn_overrides_touch_only_what_java_sets`.
2. Compared and matching: the leader's 10 s start and the five-step ceremony (Revive, the three lines, the rumble to the priests and the six wards, social 1, the kill skill and the victims' deaths, the priests' answer), the wards' action ids (the first: big boom at 7 s and the dead at 20 s; the others a boom at n s), the four and three risen at ±200, the humans' lines at 10–14/6–10/6–11/5–9 s, the finish 6 s after the risen, the waterfall (quest 10301 step 3 into the scene, otherwise Arcan). Kept: F250 (the risen cry out within the six seconds).

## Left

- Chambers of Delusion: the chests' call reaches the whole instance rather than 2000 (§7.3; every `boxes` group is in one room).
- Ashen Shadow: the town-exit teleport is a second late and skips the dead (§8.3, the shared `send_back`).
