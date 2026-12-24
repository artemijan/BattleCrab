# Parity audit 17: vehicles, doors, minigames, misc (core-model batch 21)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `actor/instance/{Door,Boat,AirShip,ControllableAirShip,Shuttle,KrateisCubeManager,KrateisMatchManager,UCHelper,UCManager,UCTower,RaceManager,Block,Fence,StaticObject,BroadcastingTower}.java`, `actor/Vehicle.java`, `actor/stat/{DoorStat,ControllableAirShipStat}.java`, `actor/tasks/player/{DismountTask,FlyMoveStartTask,IllegalPlayerActionTask,RecoGiveTask,TeleportTask,TeleportWatchdogTask,WarnUserTakeBreakTask,WaterTask}.java`, `krateisCube/{KrateiArena,KrateiCubePlayer}.java`, `shuttle/{ShuttleEngine,ShuttleStop}.java`, `undergroundColiseum/{UCArena,UCPoint,UCRunningTask,UCTeam,UCWaiting}.java`, `zone/type/NoLandingZone.java`; with `data/xml/DoorData.java`, `DoorTemplate`, `siege/{Castle,Fort}.spawnDoor/resetDoors`, `serverpackets/{DoorStatusUpdate,StaticObjectInfo,MyTargetSelected}`, the `vehicles/Boat*` scripts' `getNewBoat`. Port = `crates/gameserver/src`: `game_loop/npc/doors.rs`, `game_loop/siege/{doors,treasury}.rs`, `game_loop/fort/npcs.rs`, `geo/doors.rs`, `data/door_data.rs`, `network/server_packets/door.rs`, `game_loop/combat/{intent,target,attack}.rs`, `game_loop/skills/cast/target.rs`, `game_loop/helpers/vitals.rs`, `game_loop/admin/shift_click.rs`, `game_loop/space/{boats,airships,clan_airships,shuttles,observation,fences,sayune,water}.rs`, `game_loop/events/{krateis_cube,underground_coliseum,block_checker,arena}.rs`, `game_loop/activities/monster_race.rs`, `game_loop/moderation/punishment.rs`, `game_loop/character/{take_break,reco}.rs`, `game_loop/admin/mounts.rs`, `model/static_object.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round17_vehicles_doors_misc_tests.rs` (the Krateis' and Coliseum fixtures of `arena_event_tests.rs` are now `pub(super)` for them). Round 15 audited the vehicle engines and the minigame managers (`-round15-lifecycle-vehicles.md` §3–5, `-round15-residences-minigames-seasonal.md` §3, §6–8), round 16 their packets (`-round16-vehicle-minigame-packets.md`); this pass compared the model classes and did not walk those again.

The batch summary listed `DismountTask`, `WarnUserTakeBreakTask` and `NoLandingZone` as not ported. That is stale: round 7 ported the two tasks and round 14 audited the zone (§7 below); their rows already said so.

## 1. Door and DoorStat

Java `Door.java`, `DoorStat.java`, `DoorTemplate`, `DoorData.spawnDoor/checkIfDoorsBetween` vs `game_loop/npc/doors.rs`, `game_loop/siege/doors.rs`, `geo/doors.rs`, `network/server_packets/door.rs`.

1. **M: the castle door upgrade was missing from the door's maximum HP** (backlog, round16-castles-forts §2.4). `DoorStat.getMaxHp` is the template's times `_upgradeHpRatio`, and every reader goes through it: `DoorStatusUpdate`, `StaticObjectInfo`, `getDamage`'s crack grade, the HP percentage, the target window's `StatusUpdate`, the GM shift-click gauge. Only the spawn and revive used the ratio. **F** `doors::door_max_hp` (an instance copy keeps ratio 1, as its own object would), used by the packets, `apply_door_damage`'s `StatusUpdate`, `target_info`, `current_hp_percent`, `shift_click`, `spawn_castle_doors`, `is_damaged`. Regeneration needs nothing: no door on the dist has `baseHpReg`, so Java regenerates 0. Test `an_upgraded_gate_shows_its_upgraded_maximum`.
2. **V: any door of a siege zone could be broken, and by its owners** (backlog, round12-geodata §5.5). `isAutoAttackable`: never by an NPC; a `setIsAttackableDoor` door by anyone; else only a door with `showHp`, in a castle or fortress whose siege zone is active, and not by the owning clan. The port's `attackable_door` asked only the active siege, so the 1,261 `showHp="false"` doors inside castles were breakable and defenders could hit their own gates. **F** `siege::attackable_door(world, attacker, door)` is Java's method; `ARTILLERY` targeting now uses it with `isEnemy` instead of its own copy. **J, fixed:** Java reads `attacker.asPlayer().getClan()`, which throws for a servitor; the port asks the owner. Test `only_a_gate_that_shows_its_hp_and_not_its_owners`.
3. **V: a gate broken in a siege swung open, silently.** `doDie` during a castle or fortress siege broadcasts system message 288 "The castle gate has been destroyed." and does **not** open the door: it stays closed and dead (the client draws it broken, crack grade 6), and `checkIfDoorsBetween` skips dead doors, so everyone walks through. Outside a siege a dying door opens. **F** `damage_door` marks the door dead in the collision grid (`DoorGrid::set_dead`), broadcasts the status and message 288; `spawn_castle_doors` and `Fort.resetDoors` (`doRevive`) clear it and show the raised gate. Test `a_gate_broken_in_a_siege_stays_shut_and_lets_everyone_through`.
4. **V: players broke castle walls by hand.** `reduceCurrentHp`: a wall (`isWall`, 20 doors) outside an instance takes damage only from a servitor of the `SIEGE_WEAPON` race. `isWall` was not parsed. **F** `DoorTemplate::is_wall`; `apply_door_damage` drops any other hit before the events and the HP change (the damage message still goes to the attacker, as Java's attack path sends it). Test `a_player_cannot_break_a_wall`.
5. **M: `MyTargetSelected` for a door was always colour 0** (backlog, round10-combat-packets §1.13). Java sends `player.getLevel() - door.getLevel()` when the door is auto-attackable; no door sets `level` (0). **F** in `target_info`.
6. Left (M): `Creature.doDie` also broadcasts `Die` for a broken gate; the port sends none (the client's gate rubble comes from the crack grade). Group and child cascades (`group`, `childId`, `masterOpen`) are not ported: no door of the dist declares a group or a child (123 carry `masterClose`, which only acts through a child). `emmiterId` and `isInverted` (`OnEventTrigger`) likewise have no data.
7. Compared and matching: the open/close/auto-close/BY_TIME cycle (including Java's open/close delay inversion between `startTimerOpen` and `TimerOpen`), `broadcastStatusUpdate`'s targetable copy for a GM or a residence door, `sendInfo`, `getDamage`, `isEnemy`, `checkCollision`, the collision radius, the spawn z clamp.

## 2. Vehicles

Java `Vehicle.java`, `Boat.java`, `AirShip.java`, `ControllableAirShip.java`, `ControllableAirShipStat.java`, `Shuttle.java`, `ShuttleEngine.java`, `ShuttleStop.java`, the `vehicles/Boat*` scripts vs `game_loop/space/{boats,airships,clan_airships,shuttles}.rs`, `data/shuttle_data.rs`.

1. **M: ferries spawned facing east** (backlog, round15-lifecycle-vehicles). `getNewBoat(..., heading)`: 16723 Gludin–Rune, 32768 Innadril, 40785 Rune–Primeval. **F** `spawn_boat` takes the heading; `spawn_boats` passes Java's. Test `the_ferries_spawn_facing_their_headings`.
2. Compared and matching: `ControllableAirShip` — `isOwner` (clan or player id), the captain checks in Java's order with their messages (helm reach 2500 from (0x16e, 0, 0x6b), combat, sitting, petrified, cursed weapon, fishing, dead, casting, transformed, flag, duel), `setFuel` clamping and its two passenger lines (`LOW_FUEL` 40), the 60 s / 10 s check task (despawn when empty away from a dock), the 60 s fuel task (−10), `oustPlayer` freeing the captain, `deleteMe` removing the helm; `ControllableAirShipStat.getMoveSpeed` (5 % on an empty tank away from a dock); `Vehicle`, `Boat`, `AirShip`, `Shuttle`, `ShuttleEngine`, `ShuttleStop` (round 15 §3–5, round 16 §2–4 stand).
3. Left (M): the airship helm click (backlog) — no controllable airship spawns on this dist.

## 3. Krateis' Cube

Java `KrateiArena.java`, `KrateiCubePlayer.java`, `KrateisCubeManager.java` (NPC), `KrateisMatchManager.java` vs `game_loop/events/krateis_cube.rs`, `model/event.rs`.

1. **M: the end countdown ran a second late.** `schedule(this::timeLeftInfo, time - 11000)`: "10" at 1189 s, "1" at 1198 s. The port started at 1190 s. **F**.
2. **M: the fallen got up a second late.** `RespawnTask.run` sends the count, decrements, and raises in the same run that said "1"; the port waited for a run at 0. **F**. Test `the_cube_raises_the_fallen_with_its_last_count`.
3. **M: the living were healed at the end.** `endEvent` strips and teleports; the port's `raise` filled HP/MP/CP for everyone. **F** only the dead are raised (F263). Left (M): a respawn in the waiting room heals fully where Java's `doRevive(100)` restores the config ratios — `TeleToArena`'s `addEffects` heals fully on the way back in either way.
4. **M: the registration inventory check.** `(getInventoryLimit() * 0.8) <= getInventory().getSize()`: every item, quest items too, refused at exactly 80 %. The port used `isInventoryUnder80(false)` (non-quest items, allowed at 80 %). **F**.
5. **J, fixed (unchanged):** Java's board goes out as UPDATE at the start and INITIALIZE at the end; the port sends INITIALIZE and FINISH, what the states mean (now noted in the code). Java's `getKrateiArena()` respawn for a player only registered, `TeleFromArena` never restoring `setCanRevive`, and the summon loop stopping the NPC's own effects are not copied either.
6. Compared and matching: the watchers and their rotation, the door turns, the start order and `addEffects`, the points (player and the 22 cube monsters), the respawn message, the end teleport and retire, the reward formula, the entrance and match-manager bypasses, the pre-match countdown.

## 4. Underground Coliseum

Java `UCArena.java`, `UCPoint.java`, `UCRunningTask.java`, `UCTeam.java`, `UCWaiting.java`, `UCHelper.java`, `UCManager.java`, `UCTower.java` vs `game_loop/events/underground_coliseum.rs`, `model/event.rs`.

1. **M: every death counted.** `UCTeam.onKill` returns unless a player of another party made the kill; only then the death count and the room's opening (`UCPoint.checkPlayer`). The port counted a death and opened the room for a fall, a monster or a team-mate. **F** both in the enemy-kill branch; the tower resurrection and the wipe check stay for every death (F264). Test `coliseum_towers_wear_their_team_and_a_fall_is_no_kill`.
2. **M: the towers wore no team circle.** `UCTower.getTeam()` (blue for index 1 in Java's numbering, the port's team colours by F264). **F** the tower's `Npc.team` and a fresh `NpcInfo`. Same test.
3. **M: the start asked more than Java.** `prepareStart` checks party size and range from the manager only; the port also asked class, level, other events and cursed weapons and cancelled with the "too far" line. **F** Java's checks (registration keeps the rest).
4. **M: two teleports had no scatter.** The tower resurrection (`teleToLocation(x + Rnd(2,50), y + Rnd(10,100), z, heading, true)`) and `removeTeams` both scatter. **F**.
5. **J, fixed (unchanged):** `onKill` during the countdown, `switchStatus(false)` declaring a tie winner of a match that never started, the stale win streak after a cancelled start, `bestTeam` for an unknown arena, and re-registering a party already fighting elsewhere.
6. Compared and matching: the timers, the countdown NpcStrings, the running task's winner-stays rule, the winner decision, the victory lines, the end order, the win-streak reward table and `_lastParty`, the record and user-die packets, the rooms, the tower's attackability, `UCManager`/`UCHelper` bypasses and pages.

## 5. RaceManager

Java `RaceManager.onBypassFeedback` vs `game_loop/activities/monster_race.rs`, `game_loop/client/bypass.rs`.

1. **V: buying and cashing were silent.** The purchase is `reduceAdena(FEE, …, true)` ("$s1 adena disappeared."); `CalculateWin` is `destroyItem(…, true)` ("$s1 disappeared.") and `addAdena(…, true)` ("You have earned $s1 adena.", 0 too, capped at `MaxAdena`), then `Chat 0` on every path. The port sent none of these and showed no page after cashing. **F** `inventory::reduce_adena`, `cash_ticket`. Test `cashing_a_ticket_speaks_and_a_running_races_ticket_is_kept`.
2. **J: a ticket of the race still running could be cashed for 1 %.** The running race has a history row with no result; `ShowTickets` hides such tickets, `ShowTicket`/`CalculateWin` do not. **F** both refuse it. Same test.
3. **J: lanes 9, 0 or negative and price 19.** Java stores any `val < 10` as the lane and indexes the price table with `val − 11` up to 19 (an overrun; the port panicked and dropped the client). **F** those values start over. Test `a_ticket_names_a_real_lane_at_the_race_manager_only`.
4. **M: the verbs worked at any NPC.** They are `RaceManager.onBypassFeedback`'s only. **F** the type gate. Same test.
5. Left (M): the history row stores lanes 1–8 where Java stores indexes (round 15 §8.6); Java's `val == 20` restart condition with `&&` (only both picks empty) where the port restarts on either; `addAdena`'s "You have failed to earn" line when the cap leaves nothing (a 99.9 billion cap).
6. Compared and matching: the page flow (2/3/4, tax 0), the ticket fields, `ACQUIRED_S1_S2`, `ShowOdds`, `ShowInfo`, `ShowTickets`, `ShowTicket`, `ViewHistory`; history by race id rather than `get(raceId − 1)` (J, fixed earlier).

## 6. Block, Fence, StaticObject, BroadcastingTower

Java `Block.java`, `Fence.java`, `StaticObject.java`, `BroadcastingTower.java` vs `game_loop/events/block_checker.rs`, `game_loop/space/{fences,observation}.rs`, `model/static_object.rs`, `game_loop/combat/target.rs`.

1. **V: the Broadcasting Tower showed the generic page.** `showChatWindow` reads `data/html/observation/<id>[-<value>].htm`, or the `-Oracle` set for a tower within 50 of one of four Oracle spots. The port looked in `default/` (missing) and fell back to `npcdefault.htm`, so the `observe`/`observeSiege`/`observeOracle` links were out of reach. **F** `observation::tower_page`, called from `show_chat_window`. Test `a_broadcasting_tower_shows_its_observation_pages`.
2. Compared and matching: `Block` (select-only click, `isAutoAttackable`, never dies, the colour toggle and broadcast, points and the 30 % drop); `Fence` (ids per layer, the rectangle, `ExColosseumFenceInfo`, state changes, delete); `StaticObject` (target then the town map or signboard within 250, `StaticObjectInfo`, the GM page); the tower's observation bypass.

## 7. Player tasks and NoLandingZone

Java `actor/tasks/player/*` (the eight of the batch), `Player.{enteredNoLanding,exitedNoLanding,startWarnUserTakeBreak}`, `NoLandingZone.java` vs `game_loop/admin/mounts.rs`, `game_loop/space/{zones,sayune,water}.rs`, `game_loop/character/{take_break,reco}.rs`, `game_loop/combat/death/restart.rs`, `game_loop/moderation/punishment.rs`.

1. **M: a GM who logged out within five seconds of an illegal action was punished.** `IllegalPlayerActionTask` holds the `Player`, so `isGM()` and the names hold after logout; the port re-read the component and saw a non-GM with no name. **F** the task carries name, account and GM standing from the moment of the action. Test `a_gm_who_logs_out_is_not_punished_for_an_illegal_action`.
2. Compared and matching: `DismountTask` with `NoLandingZone` (the GM line, the wyvern warning, 5 s — no zone sets `dismountDelay` — cancelled on leaving; round 14 §5.9 stands), `WarnUserTakeBreakTask` (1 h then hourly, `(uptime + 1 min)` in hours as a long, stale sessions ignored), `FlyMoveStartTask`, `RecoGiveTask`, `TeleportWatchdogTask`, `WaterTask`, `TeleportTask` from the jail handler.
3. Left (M): `JailZone.onExit` (zone unit, not this batch) sends a jailed player back through a 2 s `TeleportTask` with scatter and exempts no GM; the port teleports at once, exactly, and lets a jailed GM out. Delaying it needs a guard against re-arming on every revalidation while outside.

## Performance

- `DoorGrid::check_doors_between` reads one more atomic per nearby closed door (`dead`).
- `door_max_hp` reads one global variable per call (door packets, HP percentage, target window); a `HashMap` lookup.
- `attackable_door` adds a playable check, a template lookup and the owner lookup (a scan of the clans for the castle owner, as `owner_clan_id_opt` already did for artillery) on each door attack check.

## Behaviour changes other tests may see

- A castle or fortress gate broken during a siege no longer opens (`world.geo.doors.is_open` stays false); it is passable through the dead flag. Tests that assert a breach opens a siege gate change.
- `siege::attackable_door` takes the attacker; a `showHp="false"` door or the owner's own gate is not attackable. The shared `test_door` fixture now shows its HP (Java's default), and `combat_tests/siege_defence.rs`'s three breach tests expect the broken gate shut and passable.
- `boats::spawn_boat` takes a heading.
- `RaceManager` verbs need an NPC of type `RaceManager`; `CalculateWin` sends two messages and the first page.
- Krateis' respawn comes a second earlier; the Coliseum's self/monster deaths no longer open rooms or count deaths.

## Left

- §1.6 M: no `Die` broadcast for a broken gate; door group/child cascades and emitters (no data).
- §2.3 M: airship helm click (no controllable airship spawns).
- §3.3 M: a Krateis' respawn heals fully, not by the revive ratios.
- §5.5 M: `mdt_history` lanes vs indexes; the `val == 20` restart condition; the "failed to earn" line at the adena cap.
- §7.3 M: `JailZone.onExit`'s delayed, scattered keep-in teleport and no GM exemption.
