# Parity audit 2026-12-24, round 27 backlog: world/network

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/World.java` (`getRegion`, `disposeOutOfBoundsObject`, the grid constants), `model/WorldObject.java` (`spawnMe(x, y, z)`, `setXYZInvisible`, `setXYZ`), `model/spawns/Spawn.java` (`initializeNpc`), `model/actor/holders/npc/MinionList.java`, `model/actor/Creature.java` (`teleToLocation`, `onTeleported`, `stopMove`, `broadcastModifiedStats`), `model/actor/stat/CreatureStat.java` (`recalculateStats`), `model/actor/Player.java` (`restore`, `addHenna`, `removeHenna`, `broadcastUserInfo(UserInfoType...)`, `broadcastCharInfo`), `model/actor/instance/Door.java` (`sendInfo`, `broadcastStatusUpdate`), `model/actor/transform/Transform.java` (`onTransform`, `onUntransform`).

Port files: `world.rs`, `game_loop/space/visibility.rs`, `game_loop/npc/mod.rs`, `game_loop/npc/minions.rs`, `game_loop/combat/death/restart.rs`, `model/player_load.rs`, `game_loop/character/henna.rs`, `game_loop/character/player_info.rs`, `game_loop/npc/doors.rs`, `game_loop/skills/effects/continuous.rs`, `game_loop/skills/effects/ticks.rs`.

Tests: `game_loop/tests/round27_backlog_world_net_tests.rs`.

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** World x/y bounds: Java disposes an object that falls off the region grid and pulls spawn points more than 5000 outside it back in; the port's x/y regions are unbounded.
   **F** `world.rs` now carries Java's `WORLD_X_MIN/MAX`, `WORLD_Y_MIN/MAX` (from the geodata tile range) and the region array's offsets and sizes. `on_region_grid(x, y)` is the index test Java's `ArrayIndexOutOfBoundsException` stands for: `(x >> 11) + OFFSET_X` in `0..=REGIONS_X`, the same for y, so the one column past `WORLD_X_MAX` / `WORLD_Y_MAX` is still on the grid as in Java. The z layer is always in range (`region_z` clamps).
   - Disposal (`disposeOutOfBoundsObject`): `update_region` (players) and `update_npc_region` (NPCs, summons) are the port's `setXYZ` → `getRegion` and check the grid first. Off it, `visibility::dispose_out_of_bounds` does what Java does: a player is `stopMove`d back at its last server position; a summon is unsummoned; any other NPC is deleted (`npc::delete_me`) with Java's two warning lines. The object keeps its old region cell until then, so the removals reach the players who could see it. **J, fixed**: a last server position that is itself off the grid makes Java's `stopMove` call `getRegion` again and recurse until the stack overflows; the port stops the player where it is.
   - Pull-in (`spawnMe(x, y, z)` / `setXYZInvisible`): `pull_inside_world` moves a point past an edge to 5000 units inside it, each axis alone. It runs where Java's does: `spawn_npc_entity` (`Spawn.initializeNpc` → `spawnMe`, after the geodata z snap, so every spawn line, quest, admin and minion spawn), the minion revival (`MinionList` → `spawnMe(newX, newY, master.getZ())`), an NPC teleport (`relocate_npc`, Java's `onTeleported` → `spawnMe(getX(), getY(), getZ())`), a player teleport's arrival (`on_teleported`, the same `spawnMe`; the `TeleportToLocation` / `ExTeleportToLocationActivate` packets keep the asked point as Java's do) and the player restore (`Player.restore` → `setXYZInvisible`, while `setLastServerPosition` keeps the stored point).
   Tests `the_region_grid_ends_at_the_map_edges`, `a_player_off_the_grid_goes_back_to_the_last_server_position`, `an_npc_off_the_grid_is_deleted`, `spawn_points_past_the_edge_are_pulled_inside`.
2. **M** Henna changes send UserInfo to the player only; onlookers get no CharInfo.
   **F** `apply_henna_change` sends the BASE_STATS + MAX_HPCPMP + STATS + SPEED `UserInfo` through `broadcast_user_info_of` (`broadcastUserInfo(types)`), which also schedules the coalesced `CharInfo` (`broadcastCharInfo`). At a class change (`setActiveClass`, which shares the function) the extra `CharInfo` merges with the full broadcast that follows, since one is pending at a time. `send_user_info_of` had no caller left and is gone. Test `a_dye_change_schedules_char_info_for_onlookers`.
3. **M** `send_door_info` never sends a GM the targetable `StaticObjectInfo` of a hidden door.
   **F** `doors::send_door_info` (`Door.sendInfo`) builds `new StaticObjectInfo(this, player.isGM())`: a GM gets the targetable form, any door, hidden or not. Unlike `broadcastStatusUpdate`, the residence does not count here, as in Java. Test `a_gm_gets_the_targetable_door_info`.
4. **M** UserInfo partial masks: `broadcastModifiedStats`' per-stat masks not ported.
   **F** in part. `player_info::stat_snapshot` copies a player's `StatModifiers` add/mul maps (`recalculateStats(true)`'s "copy old data"), and `broadcast_modified_stats(world, oid, before)` is `broadcastModifiedStats(changed)` for a player: the changed set is every stat whose add or mul moved; empty, nothing is sent; otherwise `UserInfo` with SLOTS + ENCHANTLEVEL and each changed stat's blocks (speeds → MULTIPLIER; attack speed → MULTIPLIER + STATS; the combat stats → STATS; max CP/HP/MP → MAX_HPCPMP; base stats → BASE_STATS; element resists → ELEMENTALS; element powers → ATK_ELEMENTAL), `refreshOverloaded` when a base or weight stat moved, `refreshExpertisePenalty`, and the `CharInfo` broadcast. The move-speed stop already runs in the port's recompute. Wired at a buff landing (`apply_continuous_effects`) and a buff leaving (`handle_buff_expire_inner`), the snapshot taken before either touches the stats. A transformation landing or leaving sends the full `UserInfo` instead, as Java's `onTransform` / `onUntransform` end in `broadcastUserInfo()`.
   **J, fixed**: Java's diff also counts every stat whose old add or old mul was at its reset value (`addsValue.equals(reset) || mulsValue.equals(reset) || …`), which is nearly every stat, so its mask is close to full and its empty-set return never fires. The port counts the stats that changed.
   Tests `a_stat_buff_sends_only_the_changed_blocks`, `a_speed_buff_sends_the_multiplier_block`, `a_buff_without_stats_sends_no_user_info`.
   Left: the other `recalculateStats(true)` paths (passive refreshes, night stats, options, clan and ability skills, equip) still end in the full `UserInfo`. Each is its own site; a full mask is a superset, so the client sees the same values.

## Behaviour changes other tests may see

- A buff with no stat modifier (a pure state or flag buff) no longer sends a `UserInfo` or schedules a `CharInfo` when it lands or leaves; a stat buff sends a masked `UserInfo`, not the full one. A test that looked for the full mask (`[0xFF, 0xFF, 0xFE]`) or any `UserInfo` after such a buff will see the change.
- A henna change now sets `char_info_pending` and sends `CharInfo` to onlookers 100 ms later.

## Left

- `broadcastModifiedStats`' masks on the `recalculateStats(true)` paths other than a buff landing and leaving (passive refreshes, night stats, options, clan and ability skills, equip): they still send the full `UserInfo`.
- New: Java's `World` constructor gives a region in the last column or row (`REGIONS_X` / `REGIONS_Y`) no surrounding region in that column or row (`sx < REGIONS_X`), so two objects there do not see each other. The port's `regions_adjacent` is ±1 on every axis there too, which is what the grid means; not ported as written.
- New: Java's teleport to a point off the grid disposes of the object inside `spawnMe` and then throws a `NullPointerException` there (`_worldRegion` is null). The port pulls the point inside first, as `spawnMe(x, y, z)` does, so it never gets there.
- New: `game_loop/admin/debug_draw.rs` and `game_loop/admin/spawn_file.rs` keep their own copies of `OFFSET_X/Y`, `REGIONS_X/Y` and `WORLD_X/Y_MIN`; they could read `world.rs`'s now (left this round to avoid a conflict with the admin slice).
