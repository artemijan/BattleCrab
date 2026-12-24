# Parity audit 20: admin — world (admin batch A3)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/admin/`: `AdminSpawn`, `AdminDelete`, `AdminScan`, `AdminSummon`, `AdminTeleport`, `AdminGoto`, `AdminGeodata`, `AdminPathNode`, `AdminZone`, `AdminZoneBuild`, `AdminRegions`, `AdminFence`, `AdminDoorControl`, `AdminDebug`, `AdminInstance`, `AdminInstanceZone`, `AdminShop`, `AdminPForge`, `AdminAnnouncements` (19 files), with the parts of `MapRegionData`, `Spawn`, `SpawnTable` and `config/AdminCommands.xml` they call. Port = `crates/gameserver/src/game_loop/admin/{mod,spawn,teleport,geo_editor,world_cmds,zone_build,fences,debug_draw,gm_util,instance,pforge,announcements,guard}.rs`, `data/map_region.rs`, `db/{types/command,types/event,commands/mod,commands/characters}.rs`, `game_loop/net/db_events.rs`, `network/server_packets/system_message.rs`.
Severity: V = visible in ordinary GM use, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_admin_world_tests.rs`.

Kept deviations (user-requested or earlier rounds' decisions, unchanged): `//spawnnight` / `//spawnday` (GitHub #1, no Java handler); the empty quick box reading the targeted NPC for `//spawn` / `//spawn_monster` / `//list_spawns` (round 12); `//scan`'s pager helpers; `//respawnall` introducing the NPCs and resolving bosses (GitHub #2, #19); `//geosaveall` on a worker thread; `//gofence` going to any object and the fence list fixes (F267); `//instancelist id=N` opening the detail page (Java's handler ignores `id`, so its "Show me!" buttons never worked). None of the A2 kept deviations (vitality lines, ride refresh, premium fallback) are in this batch.

General: Java's `sendSysMessage` is a plain `sendMessage` on this dist, so every reply below is the port's `send_message` (`S1_2`). Rights and confirm dialogs come from `AdminCommands.xml`; the only port-only command in the batch was `//zones` (removed).

## 1. AdminSpawn

1. **V: `//spawn` / `//spawn_monster` / `//spawn_once` token walk.** Java appends words one by one and keeps the longest prefix `getTemplateByName` knows, then reads `count` and `respawn` after it; a bad number or an unknown npc is the catch (`spawns.htm`, no line). The port took one token, fell back to the target on a typo and printed "NPC … doesnt exist". **F** `resolve_spawn_tokens`. Tests `spawn_walks_a_multi_word_name_then_reads_the_count`, `spawn_failures_follow_java`.
2. **V: the spawn itself.** Java spawns on the target (or the GM), with the GM's heading, inside the GM's instance, with the escort `initializeNpc` brings, and answers "Created NAME on OBJECTID" (the anchor's id). A count of 0 throws on `getLastSpawn()` → `YOUR_TARGET_CANNOT_BE_FOUND`. The port spawned outside instances, without minions, and said "Spawned …". **F** `place_npc` (instance → `instances::spawn_npc`, else `spawn_npc_at` + `introduce_npc` + `spawn_minions`), `spawn_at_anchor`.
3. **V: `//spawnat`.** Any bad number or unknown id opens `spawns.htm`; success "Created NAME on OBJECTID". **F**. Test `spawnat_parse_failure_opens_the_menu`.
4. **M: `//spawn_index` / `//npc_index`** with a `from` that does not parse open the menu page (port: page 0). **F** `listing_from`.
5. **V: `//list_spawns` / `//list_positions`.** Java's line is `index - NAME (Spawn.toString()): x y z` (`Spawn ID: id X: … Heading: h`, `-1` for territory lines); no match is "The specified teleport target does not exist."; a teleport is scattered into the GM's instance and says "You have been teleported."; an index past the end is silent. The port had its own lines. **F** `spawn_heading`. Test `list_spawns_lines_and_teleport`. Java reads the npc from the *middle* words only, so a lone `//list_spawns 20001` looks up npc 0 (J, fixed: a lone token is the npc, as before).
6. **V: `//top_spawn_count [n]`.** "Top N spawn count." and "NAME (ID): COUNT"; a non-numeric `n` keeps 5, zero or less answers nothing. **F**. Test `top_spawn_count_lines`.
7. **V: `//spawn_debug_print[_menu] <type>`** writes SQL/XML/array to the server log (`LOGGER.info`), not to the GM; non-NPC target `INVALID_TARGET`; the `_menu` form re-serves `spawns_debug.htm`. **F**. Test `spawn_debug_print_logs_without_a_chat_line`.
8. **V: `//circlespawn`** was missing. **F** `admin_circlespawn` ("Spawn circle created: COUNTNAME", "NPC not found.", Java's "Us: //circlespawn …" usage). Test `circlespawn_rings_the_gm`.
9. **V: `//unspawnall`** broadcasts `THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME` (1278, checked against Java's `SystemMessageId`) and tells the GMs "NPC unspawn completed!"; `//respawnall` / `//spawn_reload` tell the GMs "NPC respawn completed!". The port answered the issuing GM with counts. **F**. Test `unspawnall_tells_everyone`.
10. Left: the `respawn` / `permanent` arguments are read but runtime spawns do not respawn (module note; the respawn path keys off a spawn-line index). Left: `//spawn_misc` / `//spawnmisc` (reloads Java's misc spawn tables, which the port loads with the static spawns).

## 2. AdminDelete

1. **V: `//delete [range]`.** Java takes a numeric range (every visible NPC in it), else the target, else "Incorrect target."; each NPC is "Deleted NAME from OBJECTID."; an NPC from a territory spawn takes its group. The port had no range and its own lines. **F** `admin_delete`, `delete_npc`, `territory_group_of`. Test `delete_by_target_and_by_range`.
2. **V: `//delete_group`** (confirm) was missing: "Deleted NAME group from OBJECTID." or "Incorrect target.". **F** `admin_delete_group` (via `spawn_scripts::despawn_group`).
3. **J: the range form's group hand-over** re-reads the GM's target, so every territory NPC in range deleted the target's group (or said "Incorrect target."). **F** (J, fixed): the NPC's own group.

## 3. AdminScan, AdminSummon

1. **V: `//deleteNpcByObjectId`.** An unset or bad id is "objectId is not set or invalid!"; success "NAME has been deleted."; Java does not redraw the list, and its links carry only `objectId=`. **F**. Test `delete_npc_by_object_id_lines`.
2. **M: `%pages%`** is filled only when there is more than one page (`getPages() > 1`). **F**.
3. **V: `//summon`.** "Usage: //summon <id> [count]", "Incorrect format for command 'summon'", the two-space temporary-spawn line, and items through `//create_item`. **F**. Test `summon_lines_and_temporary_spawn`.

## 4. AdminTeleport

1. **V: `//teleport <x> <y> [z]`** reads floats; a missing z is the geodata height; anything else "Wrong coordinates!". **F**. Test `teleport_reads_floats`.
2. **V: `//recall <name>`.** Bare is silent (misses `"admin_recall "`), more than one name the usage line, a jailed player "Sorry, player NAME is in Jail."; otherwise "You have recalled NAME" / "Admin is teleporting you.", scattered into the GM's instance. The port fell back to the target and said nothing. **F** `recall_to`. Test `recall_messages_and_jail`.
3. **V: `//recall` of an offline character** (`changeCharacterPosition`) was missing. **F** new `DbCommand::MoveOfflineCharacter` / `DbEvent::OfflineCharacterMoved`, answered "Player's [NAME] position is now set to (x,y,z)." or "Character not found or position unaltered.". Test `recall_of_an_offline_character_moves_the_stored_position`.
4. **V: bare `//teleto`** teleported the GM to the target; Java's arms are exact matches on the mode words, so it does nothing. **F**. (`bare_teleto_does_nothing` in `admin_tests/teleport.rs`.)
5. **V: `//teleport_to_character` / `//teleportto <name>`** (`teleportToCharacter`): `INVALID_TARGET`, `YOU_CANNOT_USE_THIS_ON_YOURSELF`, "You have teleported to character NAME.", scattered into the target's instance. **F**. Test `teleport_to_character_guards_and_line`.
6. **M: `//go*` with a bad offset** is the usage line (port: 150). **F**. Test `go_bad_offset_is_the_usage_line`.
7. **V: `//sendhome`.** Two or more names is "Usage: //sendhome <playername>"; the destination is the race's town region (`elf_town`, `darkelf_town`, `orc_town`, `dwarf_town`, `kamael_town`, else `talking_island_town`) via `getSpawnLocByRegionName`, out of any instance (port: the current region's restart point). **F** `teleport_home`, `MapRegionData::spawn_loc_by_region_name`. Test `sendhome_usage_and_offline`.
8. **V: `//teleport_character`.** No coordinates: "Wrong or no Coordinates given." and the character window; `INVALID_TARGET`; `YOU_CANNOT_USE_THIS_ON_YOURSELF`. **F**. **J:** Java then calls `teleportCharacter(player, loc, null)`, which dereferences the null GM; fixed to `//recall`'s path. Test `teleport_character_moves_the_targeted_player`.
9. **V: `//recall_npc`.** A minion or grand boss is `INVALID_TARGET`; the spawn is re-created at the GM ("Created NAME on OLDOBJECTID."); a raid boss keeps HP/MP and gets no line. **F**. Test `recall_npc_recreates_the_npc_at_the_gm`.
10. **V: `//show_teleport`** is Java's character-teleport form, and `//show_moves_other` opens `teleports/OtherLocations.htm` (port: `teleports.htm` / `tele/other.html`). **F** `show_teleport_char_window`.
11. Compared and matching: `//move_to`, `//teleport_to` mode latches, `//walk`, `AdminGoto`.

## 5. AdminDoorControl, AdminDebug

1. **V: `//open` / `//close` / `//openall` / `//closeall`** answer nothing (port: "All doors opened." and a target fallback on a bad id). **F**. Test `door_commands_are_silent`.
2. **V: `//showdoors [off]`** draws the doors in view (each "Found door ID") or erases them, as Java; the port printed a text list. **F** `debug_draw::admin_showdoors`.
3. **M: `//debug`** lower-cases its line and reads a value as `equals("on")` (anything else is off; the port toggled). **F**. Test `debug_value_is_on_or_off`.
4. **M: movement debugging** refuses to start while moving ("Cannot start debugging while moving."). **F**. Test `movement_debug_refuses_while_moving`.

## 6. AdminGeodata, AdminPathNode

1. **V: `//geo_can_move`** answers "Can move beeline." / "Can not move beeline!"; `//geo_can_see` "Can see target." or `CANNOT_SEE_TARGET` (port: one text pair for both). **F**. Test `geo_can_move_and_see_lines`.
2. **M: `//geo_spawn_pos`** reads `getHeight` like `//geo_pos` (port: spawn height). **F**.
3. **M: the long `//geoenable*` / `//geodisable*` forms** answer nothing (port: "Cell … disabled."); each coordinate falls back on its own; a bad number does nothing; `//ge` with a bad pair does nothing. **F** (`long_form_edits_own_cell_without_the_panel` updated).
4. **M: `//geosaveall`** no longer prints the port's "Saving N regions in the background..." line. **F**.
5. Compared and matching: `//geogrid`, `//geomap`, `//geocell`, `//geoedit`, `//geosave`, `//path_find`.

## 7. AdminZone, AdminZoneBuild, AdminRegions, AdminFence

1. **V: `//zone_check`** serves `zone.htm` (YES/NO per zone kind, the zone list) and then "MapRegion: x:X y:Y (LOCID)", "GeoRegion: X_Y", "Closest Town: TOWN" and the TeleToLocation lines. The port printed its own text. **F** `show_zone_html`, `admin_zone_check`, `MapRegionData::{tile_of, closest_town_name}` (region `town` attribute now loaded). Test `zone_check_serves_the_page_and_region_lines`.
2. **V: `//zones`** is port-only (not in `AdminCommands.xml`). **F** removed.
3. **M: `//zone_visual`** answers nothing for an unknown id and re-serves `zone.htm` after `all`; `//zone_visual_clear` re-serves it instead of counting. **F**.
4. **M: `//removefence` / `//gofence`** with an id that does not parse: "Invalid object ID or target was not found.". **F**.
5. Compared and matching: `AdminZoneBuild`, `AdminRegions`, the rest of `AdminFence`.

## 8. AdminShop

1. **M: `//buy`** with an unknown list id is a bare `ActionFailed` (port: "Buylist N not found."). **F**.
2. **V: `//multisell` / `//exc_multisell`** were missing (no NPC; `exc` inventory-only; "Please specify multisell list ID."). **F**. Test `buy_and_multisell_failures`.

## 9. AdminInstance, AdminInstanceZone

1. **M: `//instancecreate`** with a missing or bad id is "Wrong parameters! Please try again." (`parseNextInt(st, 0)`); `//instanceteleport` / `//instancedestroy` with a missing, bad or unknown id answer nothing. **F**. Test `instance_commands_follow_java`.
2. **M: `%pages%`** on the template list is wrapped whenever there is a page (`getPages() > 0`). **F**.
3. **M: `//instancezone`** with a non-player target shows nothing (port: the GM's page); the page has Java's `<title>Instances</title>`. **F**.
4. **M: `//instancezone_clear`** failures carry Java's exception text (`null`, `For input string: "x"`); the success line names the player as stored. **F**. Test `instancezone_target_and_clear_failures`.

## 10. AdminPForge, AdminAnnouncements

1. **M: bare `//forge_values` / `//forge_send`** miss Java's `"… "` arms and do nothing. **F**.
2. **M: a value that does not parse** is the usage line only; "Not enough values!" is kept for a missing value; no format opens the values page without one. **F** `BuildError`. Test `pforge_bare_forms_and_bad_values`.
3. **M: `cs`** ends in Java's catch (usage + main page) rather than a port line. **F**.
4. **M: `$tx`/`$ty`/`$tz`/`$theading` with no target** are `0`; `$ttitle` reads an NPC's title too. **F**.
5. AdminAnnouncements: matching.

## Behaviour changes other tests may see

- `//spawn` no longer falls back to the target on a typo, spawns minions and inside the GM's instance, and answers "Created NAME on OBJECTID"; unknown npcs open `spawns.htm` without a line.
- `//recall`, `//teleport_to_character`, `//teleportto`, `//sendhome`, `goSpawn` scatter (`OffsetOnTeleport`); tests reading exact spots switch the offset off.
- Bare `//teleto` does nothing; `//zones` is gone; `//respawnall` says "NPC respawn completed!" to the GMs.
- The long geo-edit forms, door commands, `//geosaveall` start and `//spawn_debug_print` print nothing.

## Left

- Runtime admin spawns do not respawn (`respawn` / `permanent` ignored).
- `//spawn_misc` / `//spawnmisc`.
- `//zone_check` leaves out the spawn territories covering the GM; the castle / clan hall / siege-flag TeleToLocation lines show the town point.
- `//instancezone_clear` for an offline name prints `null` where Java's helpful NPE text would name the null player.
- `//recall` of an offline character answers asynchronously (DB round trip).
- `$boid` / `$tboid` are `0` (a player's boat is not tracked).
- The fence lines keep the corrected spelling "successfully" (Java: "succesfully").
- `//geomap_reload` (backlog, round 12).
