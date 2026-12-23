# Parity audit 11: world data: spawns, zones, doors, walkers, instances (core-managers-data batch 2)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/` (`data/xml/SpawnData`, `data/SpawnTable`, `managers/DatabaseSpawnManager`, `managers/ZoneManager`, `data/xml/DoorData`, `managers/WalkingManager`, `model/holders/NpcRoutesHolder`, `data/xml/StaticObjectData`, `data/xml/FenceData`, `model/holders/SpawnHolder`, `model/holders/StringStringHolder`, `managers/InstanceManager`), with the parts of `model/spawns/{SpawnTemplate,SpawnGroup,NpcSpawnTemplate}`, `model/zone/form/{ZoneNPoly,ZoneCuboid,ZoneCylinder}`, `model/Spawn`, `model/actor/Npc` (`doDie`, `onDecay`), `model/WalkInfo` and `geoengine/GeoEngine` they call, against the datapack in `dist/game/data` (`spawns/`, `zones/`, `DoorData.xml`, `Routes.xml`, `StaticObjects.xml`, `FenceData.xml`, `instances/`). Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `SpawnData`, `SpawnTable`, `DatabaseSpawnManager`, `ZoneManager`, `DoorData`, `WalkingManager`, `NpcRoutesHolder`, `StaticObjectData`, `FenceData`, `SpawnHolder`, `StringStringHolder`, `InstanceManager`.

## 1. Where a territory spawn stands (`NpcSpawnTemplate.getSpawnLocation`, `ZoneNPoly`)

Java `NpcSpawnTemplate.java:288-500` (`getSpawnLocation`, the group and template territory branches), `ZoneNPoly.java:48-90` (centre), `:152-170` (`getRandomPoint`) vs `game_loop/npc/mod.rs:774` `random_territory_point`, `data/spawn_data.rs` `Territory`.

1. **V: territory spawns ignored geodata.** With geodata present Java rejects a random point whose ground lies above the territory's `maxZ` or which cannot see the territory's centre (`canSeeTarget(point, centerPoint)`), up to 100 tries, so monsters do not appear on ledges, roofs or behind walls of their area. With banned territories it runs three passes: 100 tries that pass the banned check and both geodata checks, 100 that pass only the banned check, then the plain 100-try geodata pass, and last whatever the next roll gives. The port only had the banned pass, and took the next roll when there were no banned territories. **F** `random_territory_point` runs Java's passes; `Territory::center_point` gives the centre (NPoly area centroid, cuboid middle, cylinder centre, z = the territory's middle). Without geodata every point passes, so the number of rolls is unchanged. Test `npoly_center_is_the_area_centroid`, `rect_territory_*` (centre of a square).
2. **J: the polygon centroid overflows.** `ZoneNPoly` computes `xpoints[i] * ypoints[next]` in `int`; at world coordinates (|x|, |y| up to ~300 000) the product overflows, so Java's "centre" lands far from the territory for almost every spawn area and the line-of-sight check sees from a meaningless point. **F** the port computes the centroid Java means, with 64-bit products. Same test.

## 2. Respawn timing (`Spawn.setRespawnDelay`, `DatabaseSpawnManager.updateStatus`, `Npc.doDie`/`onDecay`)

Java `Spawn.java:509-529`, `:252` (`decreaseCount`), `DatabaseSpawnManager.java:211-260`, `:591` (`isDefined`), `Npc.java` `doDie` (last line `updateStatus(this, true)`) and `onDecay` vs `game_loop/npc/mod.rs:1236` `on_decay`, `game_loop/npc/bosses/boss_respawn.rs`.

1. **V: a `dbSave` raid boss's respawn counted from its corpse's decay.** Java rolls and schedules a database boss's respawn in `Npc.doDie` (`updateStatus(npc, true)`), and `Npc.onDecay` calls `decreaseCount` only for an NPC `DatabaseSpawnManager` does not define. The port did both in `on_decay`, so every raid boss came back one corpse time (minutes) late, and the banked `respawnTime` was off by as much. **F** `boss_respawn::on_boss_death`, called at the end of `npc_do_die`, schedules the respawn and banks the time with the raid multipliers; `on_decay` schedules nothing for a `dbSave` line. Tests `killing_a_boss_banks_its_absolute_respawn_time` (now kills through `npc_do_die`), `a_db_boss_respawn_runs_from_its_death_and_once`.
2. **M: a `dbSave` boss removed alive came back.** Same `isDefined` guard: a script or GM `deleteMe` of a living database boss leaves it gone until the next restart. The port scheduled a respawn. **F** with 1. Same test.
3. **M: the respawn window could start at 0.** `setRespawnDelay` floors both ends at 1 s (`Math.max(1, delay ∓ random)`); the port floored the low end at 0. Only a line whose random spread reaches its delay is affected. **F** `respawn_window_secs`, shared by both respawn paths.

## 3. Doors (`DoorData.parseDoor`, `applyCollisions`, `Door.checkCollision`)

Java `DoorData.java:74-130`, `GeoEngine.checkIfDoorsBetween` vs `data/door_data.rs` `build_door`, `geo/doors.rs`, `game_loop/combat/mod.rs:128` `DOOR_COLLISION_RADIUS`, `game_loop/skills/cast/target.rs:665-684`.

1. **V: attack and cast reach measured doors with a radius of 80.** `applyCollisions` sets `collision_radius = max(20, min(|x0 − x1|, |y0 − y1|))` of the first two nodes; 1 196 of the dist's doors come out at 20, the rest larger (a castle gate wider). The port used a fixed 80, so a melee swing or a nuke landed on an ordinary door from 60 units further than Java allows. **F** `DoorTemplate::collision_radius`, read by `combatant` and the cast-range gate through `combat::door_collision_radius`. Test `loads_real_dist_doors` (door 13250001: 288).
2. **M: doors with `isCheckCollision="false"` blocked.** Eight Steel Citadel doors (20250004–9, 20250777–8) carry it; `checkIfDoorsBetween` skips such a door even closed. **F** `DoorTemplate::check_collision`, registered into the door grid (`DoorGrid::ignore_collision`) at boot and in the test spawner. Tests `loads_real_dist_doors`, `a_door_without_collision_never_blocks`.

## 4. Which zone files load (`ZoneManager.load`/`parseDocument`)

Java `ZoneManager.java:164` (`parseDatapackDirectory("data/zones", false)`), `:185-195` (`<list enabled>`) vs `data/zone_data.rs:342` `load_from` (a file list), `:793` `parse_file`.

1. **V: `custom_no_store.xml`'s 18 no-store zones were in force.** The file is `<list enabled="false">`, which Java skips whole; the port loaded it, so private stores were refused in 18 corners of Giran. **F** `parse_file` honours `enabled="false"`. Test `loads_real_dist_files` (NoStore 0).
2. **V: Krateis Cube's, the CTF event's and the Seven Signs event's zones were missing.** Java loads every file of `data/zones`; the port's list left out `krateis_cube.xml` (3 peace, 3 arena, 3 no-restart), `ctf_event_zone.xml` (2 arenas) and `ssq.xml` (30 no-restart, 6 peace, 10 mother trees; its `SSQZone`s are commented out). Java has them whether or not the events run. **F** the three files are loaded, each zone by its own `type=`. Test `loads_real_dist_files` (2723 → 2762 zones; Peace 117, NoRestart 81, Pvp 17, MotherTree 16).
3. **M: `territory_war_hq.xml`'s 19 `HqZone`s (with `territoryId`) are not loaded.** Java's `HqZone` only sets `ZoneId.HQ`; the port's `hq_residence_at` returns a castle id and `siege/battlefield.rs:112` compares it with the sieged castle, so loading them would need that check widened to "any HQ zone". Left: the flag-planting path belongs to the siege audit.

## 5. Walking routes (`WalkingManager.startMoving`, `onArrived`, `WalkInfo.calculateNextNode`)

Java `WalkingManager.java:279-340` (`startMoving`), `:439-480` (`onArrived`), `WalkInfo.calculateNextNode` vs `game_loop/npc/walkers.rs`.

1. **V: a walker spawned off its first node skipped it.** `startMoving` sends a new walker to node 0 (to node 1 only when it already stands on node 0's x, y) and teleports it there first when it is more than 3000 away. 190 of the dist's 227 route targets spawn away from node 0; the port marked them as standing at node 0 and sent them straight to node 1. **F** one `begin` for `on_npc_spawn` and `start_route`, as Java: next node, 3000 teleport, and off at once. Tests `a_route_is_attached_on_spawn`, `a_walker_spawned_off_the_first_node_walks_to_it_first`.
2. **M: `conveyor` routes walked back.** `REPEAT_TELE_FIRST` teleports the NPC to its spawn location when it passes the last node, then walks from node 0. Four routes (`YeS_1`–`YeS_4`) use it; the port comment said none did, and the code walked back as `cycle`. **F** relocate to `Npc.spawn_loc` on that arrival. Test `a_conveyor_route_teleports_back_to_the_spawn_point`.
3. **M: `ON_NPC_MOVE_ROUTE_FINISHED` fired only at the end of a non-repeating route.** `calculateNextNode` fires it each time the cursor passes the last node, repeating or not, before the repeat style is applied. **F** fired on that arrival. The two scripts listening (Crystal Caverns coral garden, Kartia's Labyrinth) use non-repeating routes, so nothing they do changes.
4. **V: a node's `string` was never said.** `onArrived` broadcasts the node's chat text (`NPC_GENERAL`) on arrival. **F** `npc_say_text` on arrival when the text is non-empty.

## 6. Instance templates (`InstanceManager.parseInstanceTemplate`)

Java `InstanceManager.java` (template parser), `DoorData.parseDoor` vs `data/instance_data.rs`, `game_loop/space/instances.rs` `create_from_template`.

1. **J: instance doors are created with 1 HP.** The instance `<doorlist>` entry is run through `DoorData.parseDoor`, which puts `baseHpMax = 1` into the entry's set before merging it over the template, so every instance door has 1 HP whatever its template says. Left: the port keeps the template's HP, which is what the default is for ("avoid doors created dead").

## Compared and found matching

- `SpawnData`: the `spawn`/`group`/`npc` attributes and defaults (`count`, `respawnTime`, `respawnRandom`, `chaseRange`, `dbSave`, `dbName`, `spawnAnimation`, parameters), `territories`/`banned_territory` (all NPoly on this dist, 4 banned), `locations` with chances (8 lines), minions (Andreas 29062), `ai=`, `spawnByDefault` on groups. Template-level `spawnByDefault` (12, all "true") is inert.
- `SpawnTable`: add/remove by npc id; the `removeSpawn` notify of the remaining spawns is inert (no script implements `onSpawnDespawnNpc`).
- `DatabaseSpawnManager`: the boot restore (alive with stored HP/MP, dead with a future respawn time, due), the save on shutdown, `isDefined`, the multipliers' place before the roll. `MinionHolder.getRespawnTime` is never read in Java; the port does not read it either.
- `DoorData`: the attribute flattening, defaults (height 150, HP, defences, targetable, show HP, open method/time/random time), `masterClose` (inert: no door has a `childId`), `isWall`, `stealth` (Java reads `stealth`, the XML says `isStealth`, so it never takes).
- `NpcRoutesHolder` and the route loader (`Routes.xml`: `repeat`, `repeatStyle`, node `delay`, `run`, `string`; targets only for known npc templates).
- `ZoneManager`: zone ids, shapes and node counts, `minZ`/`maxZ` order, no duplicate ids; `respawn.xml` (in `data/map_region.rs`) and `olympiad_stadium.xml` (in `game_loop/olympiad/stadium.rs`).
- `StaticObjectData`, `FenceData` (F267), `SpawnHolder`, `StringStringHolder`.
- `InstanceManager` template parser: `id`/`maxWorlds`/`name`, `time` (`duration`, empty, …), `misc` (`isPvP` on 7), enter `FIXED`/`RANDOM`/`NONE`, exit `FIXED`/`ORIGIN`, `removeBuffs` `ALL`, `reenter` apply `NONE`/`ON_ENTER`/`ON_FINISH` with day/hour/minute or time, `doorlist` (id + `openStatus`), `spawnlist` groups, `conditions`. The runtime was audited in round 1.

## Not reached

- `WalkingManager.onArrived`'s 10-unit "really arrived" check and the 10 s retry of `startMoving` for a busy NPC: the port's arrival is the end of its own `Movement`, which cannot stop short.
- `spawnAnimation` (13 instance npcs): visual only.
- `SpawnData.addNewSpawn`/`deleteSpawn` (the admin permanent spawn, which writes XML): the admin batch (documented deviation in `game_loop/admin/spawn.rs`).
- Java's parse-time skip of a spawn line with an unknown npc id: the port skips it at spawn time, same effect.
- Zone ids for id-less zones (Java's dynamic 300000+): nothing addresses them by id.
- `territory_war_hq.xml` (section 4.3).
