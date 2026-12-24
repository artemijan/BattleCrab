# Parity audit 16: vehicles, mini-games and events packets (core-network batch 12)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestGetOnVehicle,RequestGetOffVehicle,RequestMoveToLocationInVehicle,CannotMoveAnymoreInVehicle,ExGetOnAirShip,MoveToLocationAirShip,MoveToLocationInAirShip,RequestExCubeGameChangeTeam,RequestExCubeGameReadyAnswer,RequestCursedWeaponList,RequestCursedWeaponLocation}.java`, `clientpackets/shuttle/*` (4), `clientpackets/ceremonyofchaos/*` (4), `serverpackets/{GetOnVehicle,GetOffVehicle,MoveToLocationInVehicle,StopMoveInVehicle,VehicleInfo,VehicleDeparture,VehicleStarted,ExAirShipInfo,ExAirShipTeleportList,ExGetOnAirShip,ExGetOffAirShip,ExMoveToLocationAirShip,ExMoveToLocationInAirShip,ExStopMoveAirShip,ExCubeGame*(10),MonRaceInfo,Dice,ExColosseumFenceInfo,ExCursedWeaponList,ExCursedWeaponLocation}.java`, `serverpackets/shuttle/*` (6), `serverpackets/ceremonyofchaos/*` (7), `enums/CeremonyOfChaosResult.java`, `ServerPackets.java`/`ClientPackets.java`/`ExClientPackets.java` for the opcodes; with the callers they lean on (`Player.setVehicle`, `Vehicle.updatePosition/addPassenger/payForRide`, `AirShip.addPassenger`, `Shuttle.addPassenger/removePassenger`, `CursedWeapon.getWorldPosition`, `HandysBlockCheckerManager.changePlayerToTeam`, `RollingDice`, `CeremonyOfChaos` where it builds the packets). Port = `crates/gameserver/src`: `network/server_packets/{vehicle,games,door,combat,system_message}.rs`, `game_loop/space/{boats,airships,clan_airships,shuttles,position,zones}.rs`, `game_loop/events/{block_checker,ceremony_of_chaos}.rs`, `game_loop/items/{cursed_weapon,etc_item}.rs`, `game_loop/activities/monster_race.rs`, `game_loop/client/dispatch.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_vehicle_minigame_packets_tests.rs`. Round 15 audited the vehicle engines (`-round15-lifecycle-vehicles.md` §3–5) and the vehicle and minigame managers (`-round15-residences-minigames-seasonal.md` §3, §6, §8); this pass compared the packets and the client-packet handlers and did not walk those again.

## 1. Server packet layouts

Every server packet of the batch was diffed field by field against its `writeImpl` and its opcode against `ServerPackets.java`.

1. Compared and matching, byte for byte: `VehicleInfo` (0x60), `VehicleDeparture` (0x6C: speed and rotation before the point), `GetOnVehicle` (0x6E), `GetOffVehicle` (0x6F), `MoveToLocationInVehicle` (0x7E: destination, then origin), `StopMoveInVehicle` (0x7F), `VehicleStarted` (0xC0); `ExAirShipInfo` (FE 0x61, the helm/captain seat block hard-coded or six zeros, fuel and max fuel), `ExGetOnAirShip` (0x64), `ExGetOffAirShip` (0x65), `ExMoveToLocationAirShip` (0x66: destination, then current), `ExStopMoveAirShip` (0x67), `ExMoveToLocationInAirShip` (0x6E: seat and heading), `ExAirShipTeleportList` (0x9B: index from −1, fuel, the path's last point); `ExShuttleInfo` (0xCB: every stop with all its dimensions, door open, door changed), `ExShuttleGetOn`/`ExShuttleGetOff` (0xCC/0xCD), `ExShuttleMove` (0xCE), `ExMoveToLocationInShuttle` (0xCF), `ExStopMoveInShuttle` (0xD0).
2. Compared and matching: the Block Checker family on `EX_BLOCK_UP_SET_LIST` (FE 0x98: team list 0 with `room − 1` and −1, blue roster before red; add 1, remove 2, time to start 3, request ready 4, change team 5, close UI −1) and `EX_BLOCK_UP_SET_STATE` (FE 0x99: extended points 0, end 1 with its trailing 0, points 2).
3. Compared and matching: `MonRaceInfo` (0xE3: the eight lanes, display id + 1,000,000, the fixed track coordinates with `181875 + 58·(7 − i)`, collision height and radius as doubles, 120, twenty speed bytes only when the first code is 0), `Dice` (0xDA; the caller's 40-unit throw along the heading, geo-validated, matches `RollingDice`), `ExColosseumFenceInfo` (FE 0x03: object id, state, x, y, z, width, length), `ExCursedWeaponList` (FE 0x47), `ExCursedWeaponLocation` (FE 0x48: count, then id, activated, x, y, z).
4. Compared and matching: the Ceremony of Chaos packets — `ExCuriousHouseState` (FE 0x11F), `Enter`/`Leave` (0x120/0x121, empty), `MemberList` (0x122: id 0, max players, then id, position, max HP, max CP, HP, CP), `RemainTime` (0x124), `Result` (0x125: id 0, the result as a short, max players, then id, position, class, time, score), `ObserveMode` (0x127: a byte, 0 while watching). `CeremonyOfChaosResult` is folded into the result short (0 tie, 1 win, 2 lose: the enum's ordinals).
5. **J: `ExCuriousHouseResult` always says WIN.** The script sends `CeremonyOfChaosResult.WIN` to every challenger, winner or not, tie or not, so the enum's other two values are never used. The port sends each challenger their own result (unchanged; J, kept fixed). The max-players field is Java's literal 18; the port writes `CoCMaxPlayers`, which is 18 on the dist.

## 2. Ferries: RequestGetOnVehicle, RequestGetOffVehicle, RequestMoveToLocationInVehicle, CannotMoveAnymoreInVehicle

Java `RequestGetOnVehicle.java`, `RequestGetOffVehicle.java`, `RequestMoveToLocationInVehicle.java`, `CannotMoveAnymoreInVehicle.java`, `Vehicle.updatePosition` vs `game_loop/space/boats.rs` (`board`, `disembark`, `move_in_vehicle`, `move_passengers`), `space/position.rs` (`handle_cannot_move_anymore_in_vehicle`), `space/zones.rs`.

1. **V: a ferry's deck was not a peace zone.** `RequestGetOnVehicle` calls `setInsideZone(ZoneId.PEACE, true)` and `RequestGetOffVehicle` `false`, so riders can neither attack nor be attacked while aboard, and the compass reads "peace zone". The port never set it, and did not revalidate zones on boarding at all. **F** `zones::apply_zone_config` adds the peace bit to anyone whose `InVehicle` is a ferry (past `PeaceZoneMode`, as Java's direct `setInsideZone` is), and `board`/`disembark` revalidate with `force`. **J, fixed:** Java counts the flag by hand, so a rider put ashore by `payForRide` (no ticket) or any teleport keeps the extra count for the rest of the session; in the port it lasts exactly as long as the ride. Test `a_ferry_rider_is_in_a_peace_zone_until_they_step_off`.
2. **M: riders stood at boat + seat.** Java sets a rider's world position to the boat's own (`setXYZ(boat.getX(), …)` on boarding, `Vehicle.updatePosition` every step), and the deck walk changes only `_inVehiclePosition`; the seat is what `CharInfo`/`GetOnVehicle` carry. The port added the seat to the world position on boarding, on every step and on every deck walk (a rider 300 units aft was 300 units off for range checks and regions). **F** `board`, `move_passengers` and `move_in_vehicle` keep the rider at the boat's position. `boats_tests::walking_on_deck_moves_the_seat_and_broadcasts` now expects the boat's position. Test `a_rider_stands_where_the_ferry_is_not_at_the_seat`.
3. **M: boarding refusals were silent, and a rider could not re-board.** Java answers every refusal with `ActionFailed`; a player already in a boat who names it again is re-seated (`GetOnVehicle` again, no anchor or range check), and one who names another boat is refused. The port returned silently, and ignored any `RequestGetOnVehicle` from someone aboard. **F**. An airship or lift rider naming a ferry is refused (Java's `setVehicle` would leave them on both vehicles; J, fixed). Test `boarding_refusals_answer_action_failed_and_reboarding_reseats`.
4. **M: getting off had no range check and the wrong packets.** Java refuses a point more than 1000 from the player (`isInsideRadius3D(_x, _y, _z, 1000)`) with `ActionFailed`, and on success broadcasts `StopMoveInVehicle` (at the seat, before clearing it), sends `ActionFailed`, then broadcasts `GetOffVehicle`. The port let a rider step off anywhere and sent only `GetOffVehicle`. **F**. Test `stepping_off_checks_the_range_and_stops_on_deck_first`.
5. **M: the deck walk's stop and refusals.** Java's stop (target = origin) answers `StopMoveInVehicle` at the seat the server holds; the port echoed the client's point. Java then refuses a bow swing in flight, a seated or movement-disabled player (`ActionFailed`), a player with a pet or servitor out (system message 1523 "You should release your pet or servitor so that it does not fall off of the boat and drown!") and a transformed one (2182 "You cannot polymorph while riding a boat."); the port checked none of them. **F** all, with the two message ids added (checked against `SystemMessageId.java`). Tests `a_stop_on_deck_reports_the_held_seat`, `a_transformed_rider_cannot_walk_the_deck`, `a_rooted_rider_cannot_walk_the_deck`.
6. **J: the deck walk boards any boat.** A player not in a boat, or in another one, is put on whatever boat the packet names (`setVehicle(BoatManager.getBoat(_boatId))`) with no anchor, range or ticket check, and a wrong id throws a `NullPointerException` in `MoveToLocationInVehicle`. The port walks only a rider of that boat (unchanged; J, kept fixed): boarding is `RequestGetOnVehicle`'s.
7. Compared and matching: the readers (`boatId` + x, y, z; target then origin; `CannotMoveAnymoreInVehicle`'s boat id first), `CannotMoveAnymoreInVehicle` (seat and heading only for a rider of that ferry, broadcast to all, the mover included), boarding only while anchored and within 1000 (3D), `GetOnVehicle` broadcast to the boarder and those around.
8. Left: `PLAYER_MOVEMENT_BLOCK_TIME` (`NpcTalkBlockingTime`, 0 on the dist) is not ported in any movement handler (`MoveBackwardToLocation` neither), so the deck walk does not check it either.

## 3. Airships: ExGetOnAirShip, MoveToLocationAirShip, MoveToLocationInAirShip

Java `ExGetOnAirShip.java`, `MoveToLocationAirShip.java`, `MoveToLocationInAirShip.java` vs `game_loop/space/{airships,clan_airships}.rs`.

1. **M: the deck walk checked an action block only.** Java refuses a bow swing in flight and `isSitting() || isMovementDisabled()` (action block, root, overweight, immobilised, dead, teleporting, a movie, fishing); the port checked sitting and an action block. **F** `boats::deck_walk_refused`, shared by the three deck walks.
2. Compared and matching: the stop answering `StopMoveInVehicle` (the boat packet, with the airship's id) at the held seat; `!isInAirShip()` and a wrong ship id refused with `ActionFailed`; the seat set and `ExMoveToLocationInAirShip` broadcast with the heading. `MoveToLocationAirShip`: the captain-only gate, commands 0–3 behind `canBeControlled` (`GRACIA_MAX_X` for 0, 300-unit steps clamped to `GRACIA_MAX_Z`/`GRACIA_MIN_Z`), command 4 only docked and not moving, the −1-based teleport index, the fuel check with message 2491 and the fuel spent before `executePath`; the optional third int.
3. Compared: `ExGetOnAirShip` (client) has no opcode in `ExClientPackets` and its `runImpl` only logs; the port has no handler. Nothing to port.

## 4. Shuttles

Java `shuttle/{RequestShuttleGetOn,RequestShuttleGetOff,MoveToLocationInShuttle,CannotMoveAnymoreInShuttle}.java`, `Shuttle.addPassenger/removePassenger` vs `game_loop/space/shuttles.rs`.

1. **M: the walk checked an action block only.** As §3.1. **F**. Test `a_rooted_lift_rider_cannot_walk_about_the_lift`.
2. **J: `RequestShuttleGetOn` tells the world the rider is at the lift's centre.** `addPassenger` broadcasts `ExShuttleGetOn` with the seat `(0, 0, 0)` and only then does the handler store the client's `(x, y, z)` as the seat, so watchers and the rider's own client place them at the centre while the server holds the real spot. The port sends and stores the client's spot (unchanged; J, kept fixed).
3. **J: `RequestShuttleGetOff` has no range check.** Java lets a rider step off at any point the packet names (a teleport anywhere); the port refuses one 1000 or more from the lift and re-sends `ExShuttleGetOn` (unchanged; J, kept fixed).
4. Compared and matching: the readers (char id ignored), the first lift within 1000 (the port the nearest; the dist's three lifts are far apart), the rider set where the lift is with the zones revalidated, `CannotMoveAnymoreInShuttle` (seat and heading for a rider of that lift, broadcast), the stop answering `ExStopMoveInShuttle` at the held seat, `ExMoveToLocationInShuttle` with the client's origin.
5. Left (M): a rider who sends `RequestShuttleGetOn` again while aboard has their seat moved silently in Java (`addPassenger` refuses, the seat is still set); the port ignores it. Nothing is sent either way.

## 5. Handy's Block Checker: RequestExCubeGameChangeTeam, RequestExCubeGameReadyAnswer

Java `RequestExCubeGameChangeTeam.java`, `RequestExCubeGameReadyAnswer.java`, `HandysBlockCheckerManager.changePlayerToTeam` vs `game_loop/events/block_checker.rs`.

1. Compared and matching: the arena read as `readInt() + 1` (the client's −1…2), nothing moved once the arena is in use, teams 0/1 change side ("The team is full" at six on the other side, `ExCubeGameChangeTeam` to the arena), −1 leaves (sent twice by the client on exit, the second finding no team), other values ignored; the ready answer 1 votes and 0 does nothing.
2. **J (F50, stands):** Java counts any answer from anyone, any number of times, toward the start vote, and lets a player who never registered change side past every registration check. The port takes only rostered players, one vote each. These two rows were "partial" for this deliberate departure; they are now audited.
3. **J (F52, stands):** `ExCubeGameEnd` writes `_isRedWinner`, which a tie or an abandoned match never resets; the port resets it per match. The row was "partial" for this; now audited.

## 6. Cursed weapons: RequestCursedWeaponList, RequestCursedWeaponLocation

Java `RequestCursedWeaponList.java`, `RequestCursedWeaponLocation.java`, `CursedWeapon.getWorldPosition/isActive` vs `game_loop/items/cursed_weapon.rs`.

1. Compared and matching: the list of every cursed weapon id; the location list of the active ones (activated or dropped) at the wielder's position while activated and online (Java's `deleteMe` nulls the holder, so an offline wielder is skipped), the dropped item's otherwise; nothing sent at all when the list is empty.
2. Left (M): order. Java iterates a `HashMap<Integer, …>` (bucket order: Akamanah 8689 before Zariche 8190); the port lists the weapons in datapack order. The client's window shows both either way.

## 7. Ceremony of Chaos client packets

Java `ceremonyofchaos/{RequestJoinCuriousHouse,RequestCancelCuriousHouse,RequestLeaveCuriousHouse,RequestCuriousHouseHtml}.java` vs `game_loop/events/ceremony_of_chaos.rs`.

1. Compared and matching: the four packets have no body and only hand `RegisterPlayer`, `UnregisterPlayer`, `RequestQuit` and `RequestCuriousHouseHtml` to the `CeremonyOfChaos` script; the port's `handle_join`, `handle_cancel`, `handle_leave` and `handle_html` are those events.
2. Left: what the script does with them, and who it lists as winners in `ExCuriousHouseResult` (Java: every challenger with the top score, standing or not; the port: the last one standing, or the top scorer among those standing), is the script's (`instances/CeremonyOfChaos`, scripts batch 13).

## 8. Coverage

All 62 units of the batch were ported; the batch summary's "1 not ported" is stale (no row of the batch says so). The three "partial" rows (F50, F52) are deliberate J departures and are now audited.

## Performance

`zones::apply_zone_config` now looks up `InVehicle` (and, for a rider, the vehicle's `Boat`) on every zone revalidation: one component lookup per revalidate, which only runs after 100 units of movement or on a forced check. The deck-walk gate adds a few component reads per walk packet.

## Behaviour changes other tests may see

- Ferry riders are in the peace zone (attacks to and from them on deck are refused; the compass reads peace) and stand at the boat's position, not boat + seat (`boats_tests::walking_on_deck_moves_the_seat_and_broadcasts` updated).
- `boats::board` and `boats::disembark` send `ActionFailed` on refusal; `disembark` now also sends `StopMoveInVehicle` and `ActionFailed` before `GetOffVehicle`, and refuses an exit point more than 1000 away.
- Deck walks on ferries, airships and lifts are refused for rooted, overweight, immobilised, dead or teleporting riders and during a bow swing.

## Left

- §2.8 M: `NpcTalkBlockingTime` (0 on the dist) is not ported for any movement packet.
- §4.5 M: a second `RequestShuttleGetOn` while aboard does not move the seat (nothing is sent in either server).
- §6.2 M: cursed weapon list order follows the datapack, not Java's `HashMap` bucket order.
- §7.2: the Ceremony of Chaos script's winner list and event handling (scripts batch 13).
