# Parity audit 20: monster behaviours, servitors, spawns, vehicles (scripts batch 16)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/`: `ai/others/{AltarOfEvil,CrimsonHatuOtis,DivineBeast,FairyTrees,FleeMonsters,Gordon,MonsterBook,NonLethalableNpcs,PolymorphingOnAttack,PrisonGuards,Scarecrow,SummonPc,TimakOrcTroopLeader,WarriorFishingBlock}.java`, `ai/others/Servitors/{ClanFlag,GateOfUnlimitedSummoning,SinEater,TreeOfLife}.java`, `ai/others/Spawns/{DayNightSpawns,NoRandomActivity}.java`, `vehicles/{AirShipController,BoatGludinRune,BoatInnadrilTour,BoatRunePrimeval}.java`, `vehicles/AirShipGludioGracia/AirShipGludioGracia.java`, `vehicles/{KeucereusNorthController,KeucereusSouthController,SoDController,SoIController}/*.java`, with the parts of `Player.updateMonsterBook`, `AttackableAI` (`onEvtAttacked`, `thinkActive`'s `canReturnToSpawnPoint`), `Quest.addAttackPlayerDesire`, `PlaySound` and `VehiclePathPoint` they call. Port = `crates/gameserver/src`: `scripts/{mob_behaviours,combat_npcs,servitor_npcs,sin_eater,warrior_fishing_block,air_ship_controller,air_ship_gludio_gracia}.rs`, `game_loop/npc/spawn_scripts.rs`, `game_loop/character/monster_book.rs`, `game_loop/space/{boats,airships,clan_airships}.rs`, `model/boat.rs`, `game_loop/servitor/death.rs`.

Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_monsters_servitors_vehicles_tests.rs`.

## 1. Small monster behaviours (`scripts/ai/others/mob_behaviours.rs`)

1. **V: `FleeMonsters` listed the wrong mobs.** Java's list is the eight Victims 18150–18157, the Rabbit 20002, the Grey Elpy 22228 and the Mutated Elpy 25604. The port listed 20002 and Interlude's Elpy 20432, which is not on Java's list. So the Grey Elpy, the only one of them with spawns here (30), stood and fought. **F**: Java's list. Tests `a_grey_elpy_switches_its_ai_off_and_runs_away`, `interludes_elpy_does_not_flee`.
2. **M: `FleeMonsters` neither turned the core AI off nor ran.** Java calls `disableCoreAI(true)` and `setRunning()` before the `MOVE_TO`. A struck mob never fights back or thinks for itself again; every later hit sends it off once more. **F**: both calls (`CoreAiDisabled` stops `think`). Same test.
3. **V: `Scarecrow` was not ported.** The port's note said its two NPCs had no spawns. In fact the Training Dummy 19546 has 10 spawns and the Scarecrow 27457 has 17 (the Ertheia and Talking Island training grounds). Java's `onSpawn` calls `disableCoreAI(true)` and `setImmobilized(true)`, so the dummies stand still and never hit back. **F**: new `Scarecrow` script. Test `the_training_dummies_stand_still_and_never_fight_back`.
4. **M: `PolymorphingOnAttack` spawned the new form 10 units up; Java uses `z + 20`.** **F**.
5. **M: the new form's hate was a lock.** Java calls `setRunning()`, `addDamageHate(originalAttacker, 0, 500)` and then `ATTACK`. The port's `seed_attack` set 1,000,000 hate and no attack timeout, so nobody else could pull the new form. **F**: 500 hate through `minions::add_hate` (hate, run, ATTACK). Test `a_polymorph_rises_twenty_up_with_five_hundred_hate`.
6. **M: `FairyTrees` measured the revenge range from the summon.** Java measures `npc.calculateDistance3D(killer)` from the killing player. The guardians still go for the summon when it struck. The port measured both from the summon. **F**.
7. **M: `FairyTrees`' guardians used `seed_attack` (a lock).** Java uses `addAttackPlayerDesire`: 999 hate, run, ATTACK. **F**: `minions::add_hate(…, 999)`. Test `fairy_tree_guardians_take_attack_player_desire`.
8. **M: `PolymorphingAngel` was an Interlude script.** It is not in Salvation's tree, and its five angels have no spawns here. **F**: removed. The test `killing_an_angel_raises_its_twin` was removed with it.
9. Matching: the `MOBSPAWNS` table and the three bark groups (1000406–1000414 in Java's order). `TimakOrcTroopLeader`'s `getRandom(1, 100) <= SummonPrivateRate`, its count below three, the first missing `Privates` entry and its barks (1000294, 1000403, 1000405, 1000404). `NonLethalableNpcs` (Headquarters 35062).

## 2. Combat scripts (`scripts/ai/others/combat_npcs.rs`)

1. **V: `Gordon` was not ported.** The walking raid boss (29095, a `RaidbossSpawns` entry on a 67-node route) has two hooks in Java. `onCreatureSee` gives a player with a cursed weapon equipped `addAttackPlayerDesire`. `onSpawn` calls `setCanReturnToSpawnPoint(false)`. The port moved him along his route but did neither. **F**: new `Gordon` script, using `npc_stay_put` and 999 hate, run, ATTACK. Tests `gordon_does_not_return_to_his_spawn_point`, `gordon_goes_for_a_cursed_weapon_wielder`.
2. `AltarOfEvil` matches: the pull happens once, beyond 200, from both `onAttack` and `onNpcHate`, and `onNpcHate` returns `true`. Then the screen message 1811218 (TOP_CENTER, 5 s) and the teleport to the Rifter.
3. `SummonPc` matches. Java's far branch calls `doCast` twice and marks the NPC on the second call. That comes to one cast that marks it, as the port's comment explains. The near branch's most-hated check matches. `onSpellFinished` checks `!isDead` and `attacked`.
4. `CrimsonHatuOtis` matches: Spinning Slasher 5 s after the first blow and then every 60 s, Haste and the shout below 30 %, timers cancelled on kill.
5. `PrisonGuards` matches: the stamp chance with the ≤ 3 stamps and range-100 gates, petrify or silence on anyone without the Event Timer, the aggro list cleared after either lands, `onNpcHate` = racing, the head guard immobile and invulnerable, and the walkers' 30 s home check. See Left for the home check's in-combat test.

## 3. Servitor NPCs (`scripts/ai/others/servitors/servitor_npcs.rs`, `scripts/ai/others/servitors/sin_eater.rs`)

1. **M: the Sin Eater's death bark only came when the pet's death cost exp.** Java's `ON_CREATURE_DEATH` listener fires on every death. The port called it inside `pet_do_die`'s penalty gate, so a death in a duel or an arena (outside a siege) was silent. **F**: the bark comes before the gate. Test `a_sin_eater_dying_in_a_duel_still_complains`.
2. **J, kept as fixed:** Java's `TALK` timer is keyed on the owner and speaks through `player.getPet()`. After a swap to another pet, that pet would voice the Sin Eater's lines under its own npc id. The port's beat is tied to the Sin Eater's object and ends with it.
3. Matching:
   - Every Sin Eater string id: spawn 42231/42232, attacked 42233–42235, death 42236–42238, talk 42239–42242, chatter 42243–42247.
   - Every chance split: 50/50, 30 % then 35/35/30, 30/40/30, 10 % then 25 each, 30 % then 20 each.
   - `ClanFlag`: 30-minute life; first cast at 1 s, then every 3 s on players within 2000 who are alive and in sight. Own clan gets Clan Rising, a clan at war gets Clan Curse. No summoner clan means end of life at 100 ms.
   - `GateOfUnlimitedSummoning`: player-summoned gates only; Gate Root at the gate's level every 3 s, Vortex every 2 s, 30 s life.
   - `TreeOfLife`: the five trees; `s_tree_heal` at 3 s, then every 8 s while the first servitor is a tree.
   - `DivineBeast`: a 2 s check, unsummoning every servitor when the owner is no longer transformation 258 or has none.

## 4. Spawn scripts (`game_loop/npc/spawn_scripts.rs`)

1. `DayNightSpawns` matches. `dayTime`/`nightTime` groups spawn and despawn on the phase change, and other groups are left alone. Java compares the names case-insensitively; the dist spells all 236 groups exactly as the port compares them. F20 (the doubled boot spawn) stays as fixed.
2. `NoRandomActivity` matches: `disableRandomAnimation` and `disableRandomWalk` from the template parameters, on the spawned NPC.

## 5. Monster Book (`game_loop/character/monster_book.rs`)

1. Matches. `onKill`: the killer's command channel, else party, else the killer alone; members within 2D 2500 of the killer and level ≥ 99. `Player.updateMonsterBook`: counted up to the last reward's kills, `ExMonsterBookCloseForce`, and the reward icon when the next reward is due. F261 stays as fixed.

## 6. WarriorFishingBlock (`scripts/ai/others/warrior_fishing_block.rs`)

1. **M: the caught monster waited for its next aggro scan.** Java's `SPAWN` timer runs `addDamageHate(target, 0, 2000)` and then `notifyAction(ATTACKED, target)`, which runs the monster and sets ATTACK at once. The port only added hate. **F**: `minions::add_hate(…, 2000)`. No spawn on the dist uses these monsters (round 4 "Not reached"). The script is now compared line by line: the string ids 1010400–1010408, the 33 % attack shout, the 2 s and 50 s timers, and the decay without a target.

## 7. Ferries (`game_loop/space/boats.rs`, `model/boat.rs`)

1. **V: two ferries could anchor on top of each other at Rune.** Rune Harbor is shared by `BoatGludinRune` and `BoatRunePrimeval`, which both dock at (34381, -37680). Java's `dockShip` and `dockBusy` keep the second ferry at the last point before the harbor. It shouts "delayed" (1619 for the Gludin ferry, 1993 for the Primeval one; 1618 at Gludin) on the first poll and every 36th, and looks again every 5 s. The port's note called the branch unreachable ("one boat per route"). **F**: `DockSchedule.busy` and `wait_off_busy_harbor`. A harbor counts as busy while another ferry is anchored at its coordinates, which is the span Java flags, arrival to departure. Test `a_ferry_waits_off_a_harbor_another_ferry_is_anchored_at`.
2. **M: no `itemsound.ship_arrival_departure`** (backlog, round 15 §Left). Every script plays `PlaySound(0, "itemsound.ship_arrival_departure", 1, boatId, dockX, dockY, dockZ)` when the ferry anchors and when it leaves. `BoatGludinRune` sends it to the ferry's watchers (`_boat.broadcastPacket`); the other two send it around both harbors. **F**: `DockSchedule.sound`, `server_packets::play_ship_sound`. Test `a_ferry_plays_its_sound_on_arrival_and_departure`.
3. **M: the boot schedule.** Each script's `main` calls `runEngine(180000)`, and `case 0` is the harbor's second stage: the 5-minute warning, or Rune↔Primeval's "now departing". The port began with the "arrived" stage at once. So the Gludin and Innadril ferries left 2 minutes late on their first run, and an "arrived" line went out at boot. **F**: `spawn_boats` runs stage 1 after 180 s. Test `the_gludin_ferry_starts_with_the_five_minute_warning_three_minutes_after_boot`.
4. Matching:
   - The three routes' points, speeds and rotation speeds.
   - The dwell cadences (300/240/40/20 s and 180 s).
   - The in-transit shouts and their delays (250/550/850/1090 s, 60/360/660/900 s, 650/950/1250/1550/1790 s).
   - The system message ids (F166 stays as fixed).
   - The fares and oust points; spawn headings.

## 8. AirShipGludioGracia (`scripts/vehicles/air_ship_gludio_gracia.rs`, `game_loop/space/airships.rs`)

1. **V: the scheduled airship flew at 280 instead of 350.** `getNewAirShip` spawns it at 280 / 2000. But every point of its four paths is `new VehiclePathPoint(x, y, z)`, which defaults to 350 / 4000, and `executePath` / `moveToNextRoutePoint` take up both whenever they are above 0. The port's points carried 280 and no rotation, so each leg took 25 % longer. `ExAirShipInfo` also always reported 2000. **F**: the points are 350 / 4000. `AirShip.rotation` (2000 at spawn) is taken up by `execute_path` and `next_route_point` through `take_point_speeds`, and `ExAirShipInfo` reports it. A jump point's `rotationSpeed` stays its heading. Clan airships benefit too: their paths' 280 / 2000 now set the rotation, and Keucereus South's arrival points are 350 / 4000. Tests `the_scheduled_airship_flies_at_its_path_points_speed`, `a_clan_airships_arrival_takes_its_points_speeds`.
2. Matching:
   - Spawn point and heading 33837, the Gludio oust point, dock 10, engine start after 60 s.
   - The eight-step cycle: 5 s warp-gate pauses, 60 s dwells, oust on arrival, oust point switched at the gate.
   - The four path tables and both jump points.
   - The shouts 1800220–1800223 from the Flight Device within 600 (F54 stays as fixed).
   - The boarding refusals in Java's order, and `onFirstTalk`.

## 9. AirShipController and its four docks (`scripts/vehicles/air_ship_controller.rs`, `game_loop/space/clan_airships.rs`)

1. Per-dock data matches Java for SoI, SoD, Keucereus North and South:
   - Zone ids 50600–50603 and location ids 101, 102, 100, 100.
   - Controller NPCs, spawn and oust points, arrival / depart / teleport paths.
   - Fuel tables and landing movies 1002, 1003, 1001, 1000.

   Java's `validityCheck` geometry was run against the dist zones: every arrival path ends inside its zone and every depart path outside it. North's spawn point is inside its zone, so that ship docks the moment it spawns, as in Java.
2. Matching:
   - `summon`: refusal order, 5 Energy Star Stones, busy flag, arrival path, shout 1800219.
   - `register` (F56 stays as fixed); `board`'s refusals.
   - `onEnterZone`: an empty ship departs after 5 min; with riders, the shared movie and decay after 1 s.
   - `onExitZone`; the depart and decay tasks.

## Left

- **M** `PrisonGuards` `CHECK_HOME` tests `isInCombat()` (the attack stance). The port tests the ATTACK intention, because it raises an NPC's stance only when the NPC swings, and the guards mostly cast. A guard just out of a fight can therefore be sent home up to 15 s sooner.
- **M** `TimakOrcTroopLeader` skips the call while `monster.isTeleporting()`. The port has no NPC teleport state; nothing teleports this mob.
- **M** A ferry waiting off a busy harbor stays "under way" in the port. Java's ferry has stopped at that point, so `RequestGetOffVehicle` would let a rider step off at sea onto a point within 1000. Kept: nobody can step off.
- **M** `DayNightSpawns`: a respawn that is still pending when its phase ends, and that falls due in the *next* matching phase, is placed on top of that phase's fresh `spawnAll`. Java's `despawnAll` cancels it. This needs a respawn delay longer than half a game day.
- **M** `QuestCtx::npc_stay_put` and `npc_set_random_walking` fall back to "random animation on", not the template flag, when the NPC has no `SpawnActivity` yet. That affects Gordon and the walking Prison Guards' idle animation only. It is a shared helper outside this batch.
- **M** The `isFlyingMounted` boarding refusal of the airship controllers: unreachable in Java (`isMounted()` and `isTransformed()` refuse first), not ported.
- **M** Not compared line by line: the airship helm, `MoveToLocationAirShip`, `AirshipAction` and the fuel packets, which belong to the core/packet audits.
