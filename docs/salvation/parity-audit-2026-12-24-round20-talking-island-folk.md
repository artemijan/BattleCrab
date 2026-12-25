# Parity audit 20: the Talking Island folk and the walkers (scripts batch 15)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: the 44 small files of `ai/areas/TalkingIsland/` listed in the coverage census (`Apprentice/Apprentice`, `Banette`, `Bink`, `BoyAndGirl`, `Devno`, `DrillSergeant`, `Eleve`, `Gagabu`, `Galad`, `GiantSoldiers/GiantSoldiers`, `GuardSoldier`, `Hadel/Hadel`, `Handermonkey`, `Hera`, `Heymond`, `Holly`, `Karonf`, `Luderic`, `Lumi`, `Mahram`, `Mai`, `MarinSmith`, `Marsha`, `Milia`, `Morgan`, `Oris`, `Rubentis`, `Ruks`, `Sebion`, `Shannon`, `Sodian`, `Stiller`, `Theodore`, `TomaJunior`, `TrainingGolem`, `TrainningSoldier`, `Walkers/{Allada,Mei,Remons,Rinne,Rotina,Soros,WalkerAI}`, `YeSagiraGuards`), and `ai/areas/GainakUnderground/TavernEmployee/TavernEmployee`, `ai/areas/KeucereusAllianceBase/{El,Plenos}`, `ai/areas/RuinsOfAgony/RoAGuard`, `ai/areas/RuinsOfDespair/RoDGuard`, `ai/areas/WindmillHill/Commando`; with `java/.../model/actor/Npc.java` (`broadcastSay`, `setTalkable`, `showChatWindow`), `java/.../util/LocationUtil.java` (`getRandomLocation`, `convertHeadingToDegree`) and `java/.../network/NpcStringId.java` (every line id). Port = `crates/gameserver/src`: `scripts/ai/areas/talking_island/talking_island_folk.rs`, `game_loop/combat/target.rs` (`show_chat_window`), `game_loop/quests/ctx_ai.rs`, `model/npc.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_talking_island_folk_tests.rs`. F254 (port-time quirks: Heymond's lines said by Banette, Rinne's 83-minute parasol, the Ye Sagira guards' self-blow) was rechecked and stays.

## 1. The lines (all 50 files)

1. Compared and matching: every NpcString id of the 50 files against `NpcStringId.java` (130 references, all equal to the port's numbers); the dice (`getRandom(4)` over three lines and one silent face for Banette, Heymond and Devno; `getRandom(3)` over two lines and one silent face for Eleve, Karonf, Marsha, Morgan and Rubentis; `getRandomBoolean()` for Hera and Ruks; one line per walker and per child); the waits (`(10 + getRandom(5)) * 1000` re-armed after each line for the callers and walkers; the fixed repeating periods 6, 7, 8, 9, 10, 12, 15, 17, 16, 15, 18 and 180 s for the clockwork speakers and the tavern); the 1000 radius of `broadcastSay(…, 1000)` and the 1250 of plain `broadcastSay(NPC_GENERAL, …)`.
2. **V: El of the Keucereus base never spoke.** `El.java` (32556, "You can use the jump board to get straight to the 2nd floor", 1802461, every 10 s within 1000) had no port. **F** a row in the table. Test `el_points_out_the_jump_board`.
3. **M: the tavern employees' lines reached only those within 1250.** `TavernEmployee` sends `broadcastPacket(new NpcSay(…))`, every known player. **F** the table's `known` speakers go through `broadcast_from`. Test `the_tavern_employees_call_to_all_who_see_them`.
4. **M: the tavern employees could be talked to.** `onSpawn` calls `npc.setTalkable(false)` for all six (only 34203's template says so); `showChatWindow` then shows nothing. The port had no per-NPC talkable flag. **F** `Talkable` (`model/npc.rs`) set by the script and read by `show_chat_window` over the template's flag. Same test.
5. **M: the order of 34205's three lines** differed from Java's array (`ADVENTURER_THE_TAVERN_IS_THIS_WAY` first), which only matters for the die. **F** Java's order.
6. **M: the 1000-radius lines named the speaker by its id.** `NpcSay(npc, …)` names it by the template's display id. **F** `say_nearby` is `npc_say_within`.

## 2. Gestures and strolls (`DrillSergeant`, `GuardSoldier`, `Holly`, `Luderic`, `Oris`, `TomaJunior`, `Galad`, `Handermonkey`, `BoyAndGirl`, the five strollers)

1. Compared and matching: the drill (`{9, 10, 11, 1}` every 10 s, the guards 33018 within 500 echo it after 500–1500 ms, `setRandomAnimation(false)`); the gesture periods (Guard Soldier 2 every 15 s and 3 with each line, Holly 6 every 2 s, Luderic 1 every 3 s, Toma Junior 6 every 15 s and 3 with each line, Galad 3 with each line, Oris 6 every 6.5 s then 7 after 2.5 s; Holly and Oris without random animation); the monkey (every 5 s: 70 % a run to its spawn ± 100 at its own height, else gesture 9; running); the children (running, a new spot 200–600 about the spawn on each arrival, the parasol 15304 swapped every 15–19 s); the strollers (every 10–14 s, one time in two, a spot 0–500 about the spawn); `getRandomLocation`'s two radii and one angle in Java's draw order.

## 3. The walkers (`Walkers/*`, `WalkerAI`)

1. Compared and matching: who walks with whom (Rinne–Allada at 115°, Mei–Rotina at 115°, Soros–Remons at 240°), the parasols (Allada and Rotina 15304 in hand; Rinne's 15302 out and in every 5–9 s, F254), the companion's spot (`π + heading + angle`, at both collision radii plus 70), the run past 200 and the walk again inside 105, the 3D distance, the 1 s re-follow.
2. **M: Rotina and Remons were put down level with their leader.** `Mei` and `Soros` spawn them at `z + 20` (Rinne's Allada at `z`). **F**.
3. **M: a companion stood still for its first second.** Allada, Rotina and Remons `followNpc` in `onSpawn` before the repeating timer starts. **F** `keep_up` on spawn as well. Test `the_companions_start_out_at_once`.
4. Left (kept): Java's `followNpc` walks after every visible NPC with the leader's id in turn (the last one wins); the port follows the nearest. With one leader of each kind in the datapack the two agree.

## 4. The drill grounds and Ye Sagira (`TrainningSoldier`, `TrainingGolem`, `YeSagiraGuards`)

1. Compared and matching: the soldier (no random animation, after 5 s and every 10 s, not in combat: the first dummy 33023 within 150 is attacked); the golem (immobilized); the guards (invulnerable, after 5 s and every 10 s while not in combat).
2. **M: a Ye Sagira guard picked only among the free monsters.** Java takes one monster within 1000 by lot and does nothing this round if that one is dead or in combat. The port drew among the free ones only, so a guard went hunting more often. **F** Java's draw. (F254's attack desire in place of the 1-point self-blow stays.)

## 5. The pages (`Apprentice`, `GiantSoldiers`, `Hadel`, `Milia`)

1. Compared and matching: the Apprentice (first talk `33124.html`, `rideKukuru`: Kukuri 9204-1 from the NPC unless transformed, then "You can't ride a Kukuri now" to the 1250 around; the 12 s call); the giants' minions (first talk `<id>.html` for all but Cellphine, `33485-1.html`, `TELEPORT_OUT` to −114371, 260183, −1192; Laksian's and Beloa's dialogue from 1.5 s and 2.5 s with the 2/15/1.5/15 s and 1.5/15/2/15 s waits); Hadel (`33344.html`, `33344-01.html`, the Giants' Cave, Harnak only for the sixth class at 85 or more, else `33344-noClass.html`); Milia (`gludioAirship`, the 10 s call).
2. J, fixed (already in the port): every timer name of these scripts is also a bypass event in Java (`Quest GiantSoldiers CHAT_MESSAGE_1A` starts a second dialogue chain, `Quest Apprentice SPAM_TEXT` a line). The port's timers are not events.

## 6. The guards and the commando elsewhere (`RoAGuard`, `RoDGuard`, `Commando`, `Plenos`)

1. Compared and matching: the lines and the 10–14 s re-armed calls of the three shouters, Plenos's 10 s line within 1000.

## Left

- Walkers follow the nearest leader of their kind, Java every visible one in turn (§3.4); the same with the datapack's single leaders.
- Not compared here: the table's rows for Lailly (34181) and Theorn of Hellbound (33897), which come from other scripts outside this batch; and the leaders' own routes (`WalkingManager`, round 13).
