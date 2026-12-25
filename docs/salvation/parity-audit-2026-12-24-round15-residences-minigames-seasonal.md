# Parity audit 15: residences, vehicles, minigames, seasonal systems (managers/data batch 5)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `managers/{CastleManager,FortManager,SiegeManager,AirShipManager,BoatManager,GraciaSeedsManager,BalthusKnightManager,HandysBlockCheckerManager}.java`, `managers/games/{BlockCheckerManager,KrateisCubeManager,UndergroundColiseumManager,MonsterRaceManager}.java`, `managers/events/{EventDropManager,EventShrineManager}.java`, `data/xml/{CastleData,ShuttleData,SayuneData,MonsterBookData,AlchemyData,BeautyShopData}.java`, `data/holders/{SayuneEntry,TrainingHolder,MonsterBookCardHolder,MonsterBookRewardHolder}.java`, with the callers they lean on (`Castle.getZone/getDistance`, `Clan.removeClanMember`, `Player.getRelation`/`deleteMe`, `ArenaParticipantsHolder`, `Block`, `FlipBlock`, `RaceManager`, `MonRaceInfo`, `BalthusKnightZone`, `Attackable.doItemDrop`, the `vehicles/Boat*` scripts, `SkillData.getSiegeSkills`, `AlchemyCraftData`, `RequestAlchemyConversion`). Port = `crates/gameserver/src`: `game_loop/siege/{treasury,capture}.rs`, `game_loop/clans/{clan_skills,membership,mod}.rs`, `data/{castle_siege_guards,siege_data,shuttle_data,sayune_data,monster_book,alchemy_data,beauty_shop,zone_data}.rs`, `game_loop/space/{clan_airships,airships,boats,shuttles}.rs`, `scripts/{energy_seeds,balthus_npcs}.rs`, `game_loop/events/{block_checker,krateis_cube,underground_coliseum,long_time_event,mod}.rs`, `game_loop/activities/monster_race.rs`, `game_loop/combat/death/rewards.rs`, `game_loop/character/{training_camp,monster_book}.rs`, `db/`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round15_residences_minigames_seasonal_tests.rs`. Vehicle movement and boarding (the boat, airship and shuttle engines) belong to core-ai batch 5 this round; this pass compared the managers and the data only, and changed the boat module only where `BoatManager.broadcastPackets` lives in it.

## 1. Castles and fortresses

Java `CastleManager.java`, `CastleData.java`, `FortManager.java`, `Castle.{checkIfInZone,getZone,getDistance}` vs `game_loop/siege/treasury.rs`, `data/castle_siege_guards.rs`, `data/zone_data.rs`.

1. **M: an offline member kept the castle circlet.** `removeCirclet(ClanMember, castleId)` destroys the circlet of an online member and, for an offline one, runs `DELETE FROM items WHERE owner_id = ? and item_id = ?`. The port had the online half only, so a member who was logged out when the clan lost its castle (or was expelled) kept the crown for good. **F** `remove_circlet` sends the new `DbCommand::DeleteOwnerItemsByItemId` for a member whose inventory is not loaded. Test `an_offline_members_circlet_is_deleted_from_the_database`.
2. Compared and matching: the circlet table (castle 1–9 → 6838, 6835, 6839, 6837, 6840, 6834, 6836, 8182, 8183; anything else none), `removeCirclet(Clan)` under `RemoveCastleCirclets` from `Castle.removeOwner`/`setOwner` and `Clan.removeClanMember`; `findNearestCastle` (the castle whose `SiegeZone` holds the point, else the nearest siege zone by `getDistanceToZone`, castles only) as `nearest_castle_at`; `getCastle(x, y, z)` as `siege_castle_at`; the fortress twins (`findNearestFort`, `getFort(x, y, z)`); `CastleData`'s `<spawns>` by side and `<siegeGuards>` (499 tickets, item ids unique across the nine castles, so the port's item-keyed map loses nothing).
3. **M: `findNearestCastle` keeps the distance as a `long`.** A later castle a fraction of a unit nearer than the truncated best is not taken. Left: below one unit, never decides between two castles on this map.
4. **M: `registerSiegeDate`/`getSiegeDates` (concurrent sieges per date).** Left: already on the backlog (`maxConcurrent` 5, never reached).

## 2. SiegeManager

Java `SiegeManager.java`, `SkillData.getSiegeSkills`, the `addSiegeSkills`/`removeSiegeSkills` callers in `Clan`, `ClanMember`, `Player` vs `data/siege_data.rs`, `game_loop/clans/clan_skills.rs`.

1. Compared and matching: `addSiegeSkills`/`removeSiegeSkills` — Imprint of Light, Imprint of Darkness, Build Headquarters at level 1, given to the leader of a level-5 clan at login, on reaching level 5, and to a new leader; taken from an ex-leader, on falling below level 5, and with the clan skills on leaving (round 3 left this "not compared"; the backlog line is removed). Build Advanced Headquarters (326) for a noble stays with the noble tree (F13, as before). `Siege.ini`'s `SiegeCycle`, `SiegeLength`, `MaxFlags`, `SiegeClanMinLevel`, `AttackerMaxClans`, `DefenderMaxClans`, `BloodAllianceReward` and the `<Castle>ControlTowerN`/`FlameTowerN` rows with the flame towers' zone lists; `getSiege(x, y, z)`; `loadTrapUpgrade` (round 3).
2. **M: `AttackerRespawn` is not read.** Left: 0 on this dist; `restart.rs` sends an attacker to camp at once, as 0 does.
3. **M: `checkIsRegistered` reads `siege_clans` per call; the port asks the in-memory rosters.** Left: same answer.

## 3. Vehicles

Java `AirShipManager.java`, `BoatManager.java`, `ShuttleData.java`, `vehicles/Boat*.java` vs `game_loop/space/{clan_airships,airships,boats,shuttles}.rs`, `data/shuttle_data.rs`.

1. **V: ferry announcements reached only the harbor's own regions.** `BoatManager.broadcastPacket(point1, point2, …)` sends to every player within `BoatBroadcastRadius` (20,000, 2D) of either harbor; the scripts call it for every dwell-stage line and every "arriving in N minutes" shout. The port broadcast to the 3×3 regions around each harbor (about 4,000 units), so a player in Gludin, Rune or Heine town never heard the ferry. `BoatBroadcastRadius` was parsed and never read. **F** `boats::broadcast_around` and `broadcast_to_route_docks` use the radius over all in-game players. Test `ferry_announcements_reach_the_broadcast_radius`.
2. **J: the Rune harbor never locks.** `_docksBusy` has three slots and `RUNE_HARBOR` is 3, so `dockShip(RUNE_HARBOR, …)` throws and is swallowed and `dockBusy(RUNE_HARBOR)` is always false; Gludin–Rune and Rune–Primeval, the two ferries that share Rune, never wait for each other. Left: fixing it means the busy-dock wait and its `BUSY_*` lines in the boat engine (core-ai's area this round); the port keeps Java's observable behaviour (no wait). The module comment's "one boat per route, unreachable" is the same conclusion.
3. Compared and matching: `AirShipManager` — the licence table (`registerLicense` at 600 fuel, `hasAirShipLicense`, `hasAirShip`), `getNewAirShip` (speed 280, rotation 2000, max fuel 600, fuel from the licence), `removeAirShip` (F55: Java stores the old fuel before copying the new), the teleport lists by dock with Java's −1-based index (Java's bound check lets `index == length − 1` through to an array overrun; the port's check stops it), `sendAirShipTeleportList`'s captain/docked/standing gates. `BoatManager.getNewBoat`'s `AllowBoat` gate. `ShuttleData` — three lifts, doors, stops with their doorways, two routes each; speed 300, engine after 1 s.

## 4. Sayune

Java `SayuneData.java`, `SayuneEntry.java` vs `data/sayune_data.rs`.

1. Compared and matching: the map tree (`<selector>`, `<choice>`, `<loc>`, each with nested points), the selector flag, the id and position per point, `getMap(id)`.

## 5. Gracia seeds and the Balthus Knights

Java `GraciaSeedsManager.java`, `BalthusKnightManager.java`, `BalthusKnightZone.java` vs `scripts/ai/others/energy_seeds.rs`, `scripts/ai/others/balthus_knights/balthus_npcs.rs`.

1. Compared and matching: the Seed of Destruction states (1 fortress, 2 open for `SoDStage2Length`, 3 falls back to 1), the global variables `SoDState`/`SoDTiatKilled`/`SoDLSCDate`, the boot path (an expired state 2 closes, a running one schedules its end), `increaseSoDTiatKilled` and the open at `SoDTiatKillCount` (F235 holds the rest); `checkSpawnLocation` (phase 1 → nest camp, 2 → barracks, anything else reset to 2) for an allowed class logging in inside the zone.
2. **M: `removeDragonWeapons` has no caller in Java.** Left: nothing to port.

## 6. Handy's Block Checker

Java `HandysBlockCheckerManager.java`, `BlockCheckerManager.java`, `ArenaParticipantsHolder.java`, `Block.java`, `FlipBlock.java`, `RequestExCubeGame*.java`, `HandysBlockCheckerEvent.java` vs `game_loop/events/block_checker.rs`.

1. Compared and matching (F49–F53 stand): registration (full at 12, arena in use, already listed, cursed weapon, other event or Olympiad, Olympiad unregistration, 10 s penalty, smaller side first and red on a tie), the ready vote (more than half, both sides non-empty, `HBCEFairPlay` shuffle), change of side (full at six, not once the arena is in use), leaving and the penalty; the match (16/20/14 blocks alternating red first, the girl in rounds 1–2 for 9 s, rounds at 1 and 2 minutes, end after 5), the points (the block counts, a flip moves one), the 30 % Bond/Land Mine drop (70–84 Bond, 85–99 Land Mine), the rewards (2 coins from ten flips, 8 and 5 to the two best of the winning side's qualified, none on a tie), `setPlayersBack`, `clearMe`'s block and drop clean-up, `onDisconnect`, the relation bits, `Block.isAutoAttackable`.
2. **M: the Block-Carrying Girl respawns.** Java spawns her through a `Spawn` with a 1 s respawn until her 9 s are up, so a girl killed early comes back; the port's girl is a one-off. Left: a second girl within the same nine seconds, never noticed in play.

## 7. Krateis' Cube and the Underground Coliseum

Java `KrateisCubeManager.java`, `UndergroundColiseumManager.java`, `Escape.java`/`Teleport.java` vs `game_loop/events/{krateis_cube,underground_coliseum,mod}.rs`.

1. Compared and matching (F263, F264 stand): Krateis' registration window to :27/:57, the 5/3/1-minute shouts, the close, the 3-minute preparation by the Entrance Manager (`AltPartyRange`), the start 11 s later, the reopening 3 minutes after; the Coliseum period from the `UCStartTime` pattern for `UCTimePeriod` hours kept in `UC_START_TIME`/`UC_STOP_TIME`, the boot cases, the start/stop announcements, the best team per arena.
2. **J: Krateis' first shout after :57 keeps the last half-hour flag and the clock's seconds.** `recalcEventTime`'s `MINUTE >= 57` branch neither sets `_isHalfAnHour` nor zeroes the seconds, and every shout names the clock's 27 or 57 rather than the minutes left. The port names the minutes left (F263).
3. **J: the Coliseum's best team update writes the arena id as the leader.** `saveBestTeam(team, false)` binds `team.getArenaId()` to `leader = ?`. The port stores the name (F264).
4. **M (backlog): `Escape`/`Teleport` and a Ceremony of Chaos challenger.** Java's two effects stop only an Underground Coliseum fighter and take one out of Krateis' Cube; a challenger in the Ceremony is let out mid-match, and no Java code then accounts for the empty seat. Decided: the port keeps the refusal (`events::may_teleport_away`); the backlog line is removed.

## 8. Monster Race

Java `MonsterRaceManager.java`, `RaceManager.java`, `MonRaceInfo.java` vs `game_loop/activities/monster_race.rs`.

1. **V: the winner was the mirrored lane.** Java reads monster index `i` as lane `i + 1` everywhere: the dialog's `MobN` is `getMonsters()[N − 1]`, the result is `getFirstPlace() + 1`, the odds are `getOdds().get(i)`. The port named the lanes in the dialog the same way but decided the winner as lane `8 − i`, so a ticket on the monster that visibly won lost, and the history named the wrong lanes. **F** `roll_speeds` uses `i + 1` (ties go to the later lane, as `>=` does in Java). `monster_race_tests.rs`'s `roll_speeds_picks_the_fastest_lane_as_the_winner` now reads the totals the same way. Test `the_winning_lane_is_the_fastest_monsters_index_plus_one`.
2. **V: the race was announced in English announcement chat.** Java sends the race's system messages 816–826 (`TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1`, `THEY_RE_OFF`, `FIRST_PRIZE_GOES_TO…`, …) with their numbers; the port sent free text as `ChatType.Announcement`. **F** the eleven ids (checked against `SystemMessageId.java`) and `announce` sends them to the track. Test `the_race_track_hears_system_messages_and_the_start_sounds`.
3. **M: at sales close only one line.** Java sends "tickets are now available" and "sales are closed, odds posted" together. **F** both.
4. **M: no start sounds.** Java sends `PlaySound(1, "S_Race")` and `PlaySound("ItemSound2.race_start")` with "They're off!", before the race packet. **F** both, in Java's order (message, sounds, packet).
5. **J: the odds list skips lanes nobody bet on.** `calculateOdds` lists the lanes `_betsPerLane` has a key for, so a lane missing from the map (never bet on, not in `mdt_bets`) shifts the later lanes' odds and the winner's `_odds.get(first)` reads another lane or throws (which ends the `scheduleAtFixedRate` task for good). The port lists all eight lanes (unchanged; marked in the code).
6. **M: the history stores the lane (1–8); Java stores the index (0–7) and adds one when it shows it.** The row of the race being run (no result yet) reads "0 Lane" in the port, "1 Lane" in Java. Left: the port's own `mdt_history` rows are 1-based; changing the stored meaning needs a data migration for a one-line display difference.
7. Compared and matching: the 1-second cycle and its reset after 1200, the race number from the history rows, the 24 racer templates and the eight drawn, the speed roll (65–124, a flat 100 last), the `MonRaceInfo` codes and lane positions, the bets (`setBetOnLane`, `mdt_bets`), the result row and the bet clearing, `DeleteObject` at 19 minutes.

## 9. The seasonal frame

Java `EventDropManager.java`, `EventShrineManager.java`, `Attackable.doItemDrop`'s call vs `game_loop/events/long_time_event.rs`, `game_loop/combat/death/rewards.rs`.

1. **M: a raid's event drops followed `AutoLootRaids`.** `doEventDrop` auto-loots on `AutoLootItemIds`, `AutoLoot` or a flying monster, whatever the monster; the port ran the event drops through `doItemDrop`'s test, which asks `AutoLootRaids` for a raid and `AutoLootHerbs` for a herb. **F** the event entries ask the id list and `AutoLoot` only. No test: the dist has both keys off, and the kill fixture would only show the config branch.
2. **M: Java gives the event drops to the last attacker, the ordinary drops to the top damage dealer.** `doEventDrop(lastAttacker, this)` (or the party leader) takes the level gap and the auto-loot from the last hit; the port uses the one looter for both. Left: the port keeps no last-attacker beside the damage list; they differ only when someone else lands the killing blow.
3. Compared and matching (F262 stands): the 9-level gap (`EventItemMaxLevelDifference`), the monster list, the level range, the chance as a percentage and the count, the drop periods; the shrines lit while any event that enables them runs.

## 10. Player data holders

Java `TrainingHolder.java`, `MonsterBookData.java`, `MonsterBookCardHolder.java`, `MonsterBookRewardHolder.java`, `AlchemyData.java` (`AlchemyCraftData`, `RequestAlchemyConversion`), `BeautyShopData.java` vs `game_loop/character/{training_camp,monster_book}.rs`, `data/{monster_book,alchemy_data,beauty_shop}.rs`.

1. Compared and matching: `TrainingHolder` (the five fields, `isTraining`, `isValid`, elapsed and training time in seconds and minutes, the exp divider; F121 stands); the Monster Book cards (item, monster, faction, four rewards of kills/exp/sp/points, by card and by monster; F261 stands); the alchemy crafts by skill and level with their ingredients, success and failure items and the grade chances 100/80/60/50 unless the XML names one; the Beauty Shop hairs with colours and faces per race and sex (F153: Java files every race into one shared map; the port keeps each race's own).
2. **M: `AlchemyCraftData.category` is not kept.** Left: nothing in Java reads it.

## Left

- §1.3 M: `findNearestCastle`'s truncated distance (below one unit).
- §1.4 M: concurrent siege dates (already on the backlog).
- §2.2 M: `AttackerRespawn` not read (0 on this dist).
- §3.2 J: the Rune harbor never locks in Java; the busy-dock wait is not ported (boat engine, core-ai's area).
- §5.2 M: `removeDragonWeapons` has no Java caller.
- §6.2 M: the Block-Carrying Girl does not respawn within her nine seconds.
- §8.6 M: `mdt_history` holds lanes, not Java's indexes; the running race's history row reads "0 Lane".
- §9.2 M: event drops go to the top damage dealer, not the last attacker.
- §10.2 M: alchemy `category` not kept (unread in Java).
