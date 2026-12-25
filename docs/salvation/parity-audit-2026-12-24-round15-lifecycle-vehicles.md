# Parity audit 15: server lifecycle, login link, vehicles, schedules (core-ai batch B5)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`: `java/org/l2jmobius/gameserver/{GameServer,Shutdown,LoginServerThread}.java`, `gameserver/ai/{BoatAI,AirShipAI,ShuttleAI}.java` (with the parts of `model/actor/Vehicle.java`, `actor/instance/{Boat,AirShip,Shuttle}.java`, `shuttle/ShuttleEngine.java` and the three `data/scripts/vehicles/Boat*.java` they drive), `commons/time/{SchedulingPattern,TimeUtil}.java`, `gameserver/util/{PolygonTerritory,DDSConverter}.java`. Port = `crates/gameserver/src`: `main.rs`, `game_loop/{boot,tasks}.rs`, `game_loop/admin/world_cmds.rs`, `game_loop/upkeep/restart.rs`, `loginlink/{mod,packets}.rs`, `game_loop/net/session.rs`, `config/hexid.rs`, `db/queries/character_store.rs`, `game_loop/space/{boats,airships,shuttles}.rs`, `model/boat.rs`, `game_loop/npc/mod.rs`, `scripts/ai/bosses/tiat/seed_of_destruction.rs`, `game_loop/moderation/captcha/image.rs`; `crates/commons/src/{cron,util,config}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round15_lifecycle_vehicles_tests.rs`; the cron tests are `commons/src/cron.rs`'s own.

## 1. Shutdown

Java `Shutdown.java` (`startShutdown`, `countdown`, `abort`, `run`, `startShutdownActions`, `saveData`) vs `game_loop/admin/world_cmds.rs` (`begin_shutdown`, `server_shutdown_tick`, `admin_server_abort`), `game_loop/boot.rs` `shutdown_flush`, `game_loop/upkeep/restart.rs`.

1. **V: the countdown spoke in an English S1_2 line.** `sendServerQuit` is system message 1, "The server will be coming down in $s1 sec. Please find a safe place to log out.", with the seconds as an int, so each client shows it in its own language. **F** `send_server_quit` (sm id 1 added to `sm_ids`). Test `the_countdown_speaks_in_system_message_1_and_is_silent_at_zero`.
2. **M: an extra "The server is shutting down now." at 0.** Java's countdown ends with the 1-second warning. **F** removed. Same test.
3. **V (production): logins stayed open to the end.** `countdown`: with 60 s or less to go, `setServerStatus(STATUS_DOWN)` on the login server, so the server list shows it down and nobody new comes in. The port never touched the status. **F** `close_logins_near_the_end` at the start and at each beat; `STATUS_DOWN` (4) added to `loginlink::status`. Test `the_last_minute_lists_the_server_down_and_an_abort_restores_it`.
4. **J: an abort opened a GM-only server.** The countdown restores `STATUS_GM_ONLY` or `STATUS_AUTO` by `ServerGMOnly` when it was down; then `run()`'s `ABORT` case sets `STATUS_AUTO` unconditionally, even for an abort long before the last minute. **F** (J, fixed) only the restore. `//server_gm_only` / `//server_all` now also set `server_gm_only` (Java assigns `GeneralConfig.SERVER_GMONLY` there), so the restore reads the runtime value. Same test.
5. **M: the abort message.** Java: `Broadcast.toAllOnlinePlayers("Server aborts shutting down|restarting and continues normal operation!", false)`, an announcement naming the mode. The port sent a mode-less S1_2 line. **F**. Same test. (The port's "No shutdown is in progress." to the GM with nothing to abort is kept; Java says nothing.)
6. **M: a countdown started over a running one kept the old one's beats.** Java aborts the old counter thread; the port's old `ServerShutdownTick`s stayed queued and fired against the new countdown — extra lines and a second beat chain. **F** the task carries its countdown's deadline and a beat of another deadline does nothing; a second start in the same tick for the same length keeps its single chain. Test `a_replaced_countdown_does_not_keep_beating`.
7. **M: clients were not sent `ServerClose`.** `disconnectAllCharacters` → `Disconnection.storeAndDeleteWith(ServerClose)` for every player in the world. **F** `shutdown_flush` sends it to every in-game client before the saves (the store half was already `save_all_players`). No test (the game-loop exit path).
8. **M: `startShutdown(0)`** says "0 sec" (0 is not a mark) and never lists the server down (the countdown loop does not run). **F** kept that way.
9. Left: GM restart vs shutdown exit codes (2 / 0) — the port's stop is the same either way and the service manager restarts it (documented at `admin_server_shutdown`); `PrecautionaryRestartManager` and `BACKUP_DATABASE` (not ported, off on the dist); `saveData`'s `ItemAuctionManager`/`Hero`/`ClanTable`/`ScriptManager`/`GlobalVariablesManager`/`PartyMatchingHistoryTable`/`SchemeBufferTable` saves were not checked one by one against the port's realtime writes; the 5 s sleep.
10. Compared and matching: the mark list, one start message whether or not the count is a mark, the scheduled restart arming `countdown` seconds early (`restart.rs`), the save order the port has (`shutdown_flush`), `_countdownFinished` (no abort after the stop is requested: the process is going down).

## 2. LoginServerThread (game-server side of the login link)

Java `LoginServerThread.java` vs `loginlink/{mod,packets}.rs`, `game_loop/net/session.rs` (`handle_login_link_event`, `handle_player_auth_response`, `handle_kick`), `config/hexid.rs`, `db/queries/character_store.rs` `count_characters`.

1. **V (production): after the login server restarted, a second login onto a playing account went through.** `AuthResponse` sends `PlayerInGame` for every player in the world not in offline mode, so a login server that lost its state learns who is in game. The port sent nothing. **F** on `Registered`, every in-game session's account (unattended shops hold no session, as Java's `!isInOfflineMode()`). Test `registration_reports_the_players_in_game`.
2. **M: the accepted server id was never saved.** `AuthResponse` → `ServerConfig.saveHexid(serverID, hexid)`. `HexId::save` existed with no caller, so a server without `hexid.txt` generated a new id every boot. **F** the link writes `hexid.txt` (`config::hexid::save_hexid`, its path now kept on `Config::hexid_path`); `LoginLinkConfig::hexid_path` is `None` in the e2e test so it never rewrites the repo's file.
3. **M: `PlayerTracert` was never sent.** `EnterWorld` reads five 4-byte addresses and calls `sendClientTracert` (opcode 0x07: account, the client's address, four hops), which the login server stores on the account row (the Rust login server handles it). **F** `net::send_client_tracert` from the `EnterWorld` dispatch, for a client in the entering state only; `LoginLinkCommand::PlayerTracert`. Test `entering_the_world_sends_the_clients_tracert`. Left: `client.setClientTracert` (the dualbox "strict" grouping reads it; noted at `admin/mod.rs`).
4. **M: a kick for an account not in game dropped its waiting client.** `doKickPlayer` with no in-game client only sends `PlayerLogout`; Java leaves `_waitingClients` alone, so a client of that account still waiting on its auth gets its answer. The port removed the waiting entry, leaving that client on the loading screen. **F**. Test `a_kick_for_an_account_not_in_game_leaves_its_waiting_client`.
5. **M: `RequestCharacters` purged characters.** `getCharsOnServer` counts every row and lists every non-zero `deletetime`; the port deleted expired characters as a side effect of the login server asking and left them out of the count. **F** count and list only (the purge stays with the character list, `restoreChar`). **Reverted at merge (J, fixed):** the purge is a deliberate earlier fix (`char_persistence::login_char_count_excludes_expired_deletions`): without it the login screen counts a character the list will no longer show. The port keeps purging and excluding expired rows.
6. **M: revision mismatch.** Java `break`s the switch and keeps reading (no `BlowFishKey` goes out, so the link hangs until the login server drops it); the port closes and reconnects in 5 s. Left as the port does it (J: a hang).
7. **M: `LoginServerFail`.** Java logs and waits for the login server to close; the port closes at once. Left: same outcome.
8. Left: `sendTempBan`/`sendMail` (from `SecondaryPasswordAuth`, off on the dist) and `sendChangePassword` (the `.changepassword` voiced command; not ported here); `sendServerType` (`//server_list_type` pushes the bitmask itself, see `admin_server_status`).
9. Compared and matching: the handshake (`InitLS` → `BlowFishKey` with the session key → `AuthRequest`), the static/session Blowfish switch, the checksum failure closing the link, the registration `ServerStatus` (bracket, type, GM-only/auto, age), `PlayerAuthResponse` (`PlayerInGame`, `LOGIN_SUCCESS`, the character list; on failure `LoginFail(SYSTEM_ERROR_LOGIN_LATER)` and `PlayerLogout`), `KickPlayer` (the "logged in to two places" message, store and delete, `PlayerLogout`), `sendLogout`, `sendAccessLevel`, `setMaxPlayer`/`setServerStatus` remembered for `//server_login`, commands dropped while not authed (`sendPacket` on a closed socket), the 5 s reconnect.

## 3. Ferries (BoatAI, Boat, Vehicle)

Java `BoatAI.java`, `Boat.java`, `Vehicle.java` (`executePath`, `moveToNextRoutePoint`, `updatePosition`, `payForRide`), `CreatureAI.onIntentionMoveTo`/`onActionArrived` vs `game_loop/space/boats.rs`, `model/boat.rs`.

1. **V: ferries and their riders jumped waypoint to waypoint.** `Vehicle.updatePosition` moves the ferry continuously and sets every passenger's position (and zones) with it. The port moved the ferry only on arrival, and riders' `set_position` never re-derived their region, so a rider kept the region they boarded in: on a long leg they stopped seeing the world they sailed through, and players at the far harbor did not see them arrive until they walked. **F** a `BoatStep` every second along the leg (the lifts' step) moves the ferry and its riders; `move_passengers`, `board` and `disembark` re-derive the region (`update_region`) and riders revalidate zones. The ferry's `VehicleInfo` now carries where it is. Test `a_ferry_and_its_rider_move_along_the_leg`.
2. **M: no `VehicleStarted`.** `executePath` sets the `MOVE_TO` intention and `BoatAI.moveTo` broadcasts `VehicleStarted(1)` when the ferry is not moving — at the first point of each of the script's paths (`GLUDIN_TO_RUNE`, `RUNE_DOCK`, `RUNE_TO_GLUDIN`, `GLUDIN_DOCK`, `TOUR`, `RUNE_TO_PRIMEVAL`, `PRIMEVAL_TO_RUNE`, `RUNE_DOCK`), since the end of a path stops the ferry for the script's next step. **F** `VehiclePathPoint::starts_path` marks those points; `sp::vehicle_started`. (core-network's "no path reaches them" for `VehicleStarted` was wrong; the row is updated.) Test `a_ferry_announces_vehicle_started_where_a_path_begins`.
3. **M: the heading was one unit off for some angles** (backlog, round10-player-ai). `moveToNextRoutePoint` faces the point by `calculateHeadingFrom` (+360° for negative angles, × 182.044444444, truncated) and only when it is more than 1 away. **F** `boats::heading_toward` removed; ferries, airships and the Saving Santa spawn use `model::movement::calculate_heading`. Test `a_ferry_faces_by_javas_heading_formula`.
4. **M: `BoatAI.clientStopMoving` / `Boat.stopMove` (`VehicleStarted(0)` + `VehicleInfo`).** Left: nothing stops a ferry mid-route (a path's end goes through the empty `clientStoppedMoving`).
5. Left (other owners this round): the boot heading of each ferry (`getNewBoat(..., heading)` — 16723 Gludin, 32768 Innadril, 40785 Rune; the port spawns at 0, so a docked ferry faces east until it first sails) is `BoatManager`, managers batch 5; the scripts' `PlaySound("itemsound.ship_arrival_departure")` on departure and arrival are the boat scripts (F166, scripts coverage).
6. Compared and matching: `describeStateToPlayer` (`VehicleDeparture` only while moving) after `VehicleInfo`, `VehicleDeparture` at each route point, the intention handlers that do nothing, `payForRide` (ticket, message, put ashore), boarding and leaving only while anchored.

## 4. Airships (AirShipAI, AirShip)

Java `AirShipAI.java`, `AirShip.java`, `Vehicle.teleToLocation` vs `game_loop/space/airships.rs`.

1. **J: a moving airship told to stop sends `ExStopMoveAirShip` twice** (`AirShip.stopMove` and then `AirShipAI.clientStopMoving`). The port sends it once (J, kept fixed; the captain's stop is `clan_airships`).
2. **M: `Player.onTeleported`'s `getAirShip().sendInfo(this)`** (backlog, round11-player-c §5.5). Covered: the only teleport aboard is the route's jump, after which the rider's `Appearing` runs `on_enter_world`, which sends the ship's `ExAirShipInfo` (Java's `spawnMe` sends it too, so Java's copy is a second one). Backlog line removed.
3. Compared and matching: `moveTo`/`moveToNextRoutePoint` broadcasting `ExMoveToLocationAirShip` at every point, `describeStateToPlayer`, `addPassenger` (`ExGetOnAirShip`, stop the rider), `oustPlayer` (`ExGetOffAirShip`, then the oust point), the speed-0 point as a teleport of ship and riders, `sendInfo` and `updateAbnormalVisualEffects`.

## 5. Shuttles (ShuttleAI, Shuttle, ShuttleEngine)

Java `ShuttleAI.java`, `Shuttle.java`, `ShuttleEngine.java` vs `game_loop/space/shuttles.rs`.

1. Compared and matching: `moveTo` broadcasting `ExShuttleMove(x, y, z)` at the path's speed (350/4000, `new VehiclePathPoint(loc)`), the six-step engine (15 s open, 1 s closed, go), every `ShuttleData` route being one point, riders stepped along. `describeStateToPlayer` is `AbstractAI`'s generic `MoveToLocation` in Java (a lift coming into view stands still): already F266.

## 6. SchedulingPattern

Java `commons/time/SchedulingPattern.java` vs `crates/commons/src/cron.rs`. Users: the events' `config.xml` schedules and `UndergroundColiseum`'s `BattleStartTime` (the dist ships both commented out or at their default; `respawnPattern` has no user).

1. **M: most of Java's syntax was refused.** Month and day names (`jan`–`dec`, `sun`–`sat`), ranges that wrap (`22-2`, `fri-mon`), `L` (last day of month), several expressions joined by `|`, a sixth `+N` week shift, and the `~N:` (random minutes/hours) and `+N:` (hours/days shift) field modifiers. **F** all of them. Tests in `cron.rs`: `parses_and_rejects`, `a_range_past_the_end_wraps`, `l_is_the_last_day_of_the_month`, `alternatives_fire_on_the_earliest`, `random_modifiers_add_up_to_their_bound`.
2. **J: the shifts were applied twice.** `getNextMatch` finds the first minute whose shifted-back time matches — already the shifted firing — and shifts it forward again: `0 0 1-7 * mon +1` (first Monday plus a week) fired on the third Monday, `0 +2:20 * * *` at midnight. **F** (J, fixed) once. Test `a_week_shift_is_applied_once`.
3. **J: `7` never matched** (Java's days of week are 0-6; Unix cron and the configs' comments use 7 for Sunday). **F** (J, fixed) 7 is Sunday, unchanged.
4. **J: a `/0` step loops forever at parse.** Refused, unchanged. Values out of a field's range (Java: accepted, never match) and `L` outside the day field (Java: matches any minute of the last day) are refused, so a typo is logged instead of silently never firing.
5. Left: times are UTC, where Java uses the server's zone (the port's wall-clock convention).

## 7. TimeUtil

Java `commons/time/TimeUtil.java` vs `commons/src/util.rs`, `commons/src/config.rs`, `data/{spawn_data,appearance_data}.rs`.

1. **M: `week(s)`, `month(s)`, `year(s)` were refused in `.ini` durations.** At this revision `parseDuration` builds them with `Duration.ofDays` (7, 30, 365 days); the port's note was written against an older Java whose `Duration.of` rejected them. **F** `commons::util::parse_duration_ms`, the one port of `parseDuration`, used by `get_duration_secs`, `spawn_data::parse_duration_secs` and `appearance_data`. Test `durations_parse_every_unit_java_names`. A space between number and unit, which the old config reader accepted, is refused as Java refuses it.
2. Left: `residence_function_data`'s own `<n>days` reader (managers batch 5's file this round; the data only uses days). `getDateString`/`getDateTimeString` (33 call sites, each with its own port formatter) and `getNextTime` (`DailyResetManager`) were not compared here.
3. Compared and matching: `formatDuration`.

## 8. PolygonTerritory

Java `util/PolygonTerritory.java` and `Tiat/Stage1.spawnFlaggedNPCs` vs `game_loop/npc/mod.rs`, `scripts/ai/bosses/tiat/seed_of_destruction.rs`.

1. **M: Tiat's zone spawns used the spawn-territory sampler.** `PolygonTerritory.getRandomPoint` (all points weigh 0): up to 100 points uniform in the bounding box, the first inside by its own crossing test, the height rolled between the zone's `minZ` and `maxZ`; none in 100 → no spawn. Stage1 then takes `getHeight` at that height. The port used `random_territory_point` (spawn territories: a line-of-sight check to the centre and a height cap, 1000 tries, the height from the middle of the band). **F** `npc::polygon_territory_point`, Java's test and roll; Stage1 uses it. Test `a_polygon_territory_point_is_inside_and_in_the_band`.
2. Left: the weighted-point branch (`_procMax > 0`) has no user.

## 9. DDSConverter

Java `util/DDSConverter.convertToDxt1NoTransparency` vs `game_loop/moderation/captcha/image.rs` (the captcha picture; captcha is off on the dist).

1. **M: block colours were measured in 8-bit units.** `getColor565` keeps the 5-6-5-bit parts as they are and `computeBitMask` mixes the two middle palette entries as `(2·c0 + c1 + 1) / 3`; the port widened to 8 bits and mixed without the `+ 1`, so a pixel near the middle could pick another index. **F** `parts565`, the `+ 1`. No new test (the existing `a_block_keeps_its_two_colours` still holds).
2. Compared and matching: the 128-byte header (`0xa1007`, height then width, linear size, `DXT1`, caps 4096), the extreme pair (first pair wins ties), the larger 565 value first, an all-equal block giving mask 0.

## 10. GameServer (boot)

Java `GameServer.java` vs `main.rs`, `game_loop/boot.rs`, `game_loop/mod.rs`.

1. Compared and matching: the login link started last, after the clans are loaded (`ready`); the shutdown hook as a SIGINT/SIGTERM watcher; `SpawnData.init` before boats, airships, shuttles, fences, events; `ServerRestartManager` armed at boot; the deadlock watcher deliberately not ported (`upkeep/restart.rs`).
2. Left: the boot section order was not compared one manager at a time (the port loads data on one thread and has no lazy singletons); the GUI, `MultilingualSupport` and `OnServerStart` listeners have no port.

## Performance

- Ferries under way now take a `BoatStep` a second each (three ferries): a lerp, a position write, one `(Player, InVehicle)` query for riders, and a region/zone check per rider. Negligible.
- `SchedulingPattern.next_after` searches minute by minute up to four years per `|` expression, as Java does; only an impossible pattern walks the whole span (≈2.1 M minute checks, once when its schedule is armed).

## Behaviour changes other tests may see

- A ferry and its riders move mid-leg; positions read between waypoints are no longer the last waypoint.
- `VehicleStarted(1)` precedes the `VehicleDeparture` at the first point of each Salvation ferry path (test routes built with `starts_path: false` see no change).
- Shutdown lines are system message 1 with an int, no line at 0; the last minute pushes `ServerStatus(STATUS_DOWN)` over the link; the abort is a `CreatureSay` announcement.
- `Registered` pushes `PlayerInGame`; `EnterWorld` pushes `PlayerTracert`.
- `ReplyCharacters`: change reverted at merge; expired characters are still purged and excluded (J, fixed).

## Left

- Shutdown: restart/shutdown exit codes, `PrecautionaryRestartManager`, database backup, the per-manager save list not checked one by one.
- Login link: revision mismatch closes instead of hanging (J), `setClientTracert` (dualbox strict), `sendTempBan`/`sendMail`/`sendChangePassword` callers not ported.
- Ferries: boot heading per ferry (BoatManager, managers batch 5), the boat scripts' `PlaySound` on departure/arrival (scripts F166), `clientStopMoving`/`stopMove` unreachable.
- Airships: none new (the double `ExStopMoveAirShip` is not copied, J).
- SchedulingPattern: UTC instead of the server's zone.
- TimeUtil: `residence_function_data`'s days-only reader; date formatters and `getNextTime` not compared.
- PolygonTerritory: weighted points (no user).
- GameServer: boot order not compared manager by manager.
