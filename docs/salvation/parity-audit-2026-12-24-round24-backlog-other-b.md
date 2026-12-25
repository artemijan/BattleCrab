# Parity audit 2026-12-24, round 24: backlog "Other", second half (other-b)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (read with `git show`). Java files: `data/xml/DoorData.java` (`checkIfDoorsBetween`), `data/xml/FenceData.java` (`checkIfFenceBetween`, `spawnFence`), `model/WorldRegion.java` (`addVisibleObject`), `model/World.java` (regions), `model/actor/instance/{Door,Fence}.java`, `model/actor/Creature.java` (`teleToLocation` overloads), `geoengine/GeoEngine.java` (`getValidLocation`, `getHeight`), the 42 `network/clientpackets` flood call sites (`RequestBypassToServer`, `RequestPackageSend`, `RequestPetUseItem`, `Request{,Reject,Cancel}PostAttachment` and the rest), `commons/util/StringUtil.java` (`isAlphaNumeric`), `data/sql/ClanTable.java`, `model/clan/Clan.java` (`createAlly`, `restoreSkills`, `setLevel`), `network/clientpackets/RequestAcquireSkill.java` (SUBPLEDGE), `communitybbs/Manager/ForumsBBSManager.java`, `communitybbs/BB/Forum.java`, `GameServer.java`, `dist/db_installer/sql/game/forums.sql`.

Port = `crates/gameserver/src`: `geo/{doors,fences}.rs`, `game_loop/siege/doors.rs`, `game_loop/combat/death/restart.rs`, `game_loop/client/{flood,dispatch,bypass}.rs`, `game_loop/commerce/warehouse.rs`, `game_loop/servitor/feeding.rs`, `game_loop/mail/attachments.rs`, `game_loop/clans/{mod,alliance}.rs`, `crates/commons/src/util.rs`, `scheduler.rs`, `world.rs`, `game_loop/npc/{mod,spawn_scripts}.rs`, `game_loop/tasks.rs`, `db/boot.rs`, `game_loop/net/db_events.rs`, `db/queries/clans.rs`.

Tests: `game_loop/tests/round24_backlog_other_b_tests.rs`.

Legend: **F** fixed, **C** compared and matching, **Left:** not done, with the reason. V/M/J as in the backlog.

## Entries

1. **M** `checkIfDoorsBetween`: instance door copies carry no dead flag; `checkIfFenceBetween` reads the start region's fences only. **F** both:
   - An instance copy now has its own dead flag (`DoorGrid::set_dead_in`). The instance branch skips a copy that is open or dead, as Java does for `instance.getDoors()`. A copy that dies is marked dead before it opens, so a later close does not make it block again.
   - A world door that dies outside a siege (`openMe`) is also marked dead now. Before, it blocked again once its auto-close shut it, while Java's `isDead()` skip kept it passable.
   - Fences: only a fence whose centre region is within one region of the way's start region counts. Java registers a fence into its own region and the 8 around it, then reads the start region's list. Java's regions also have a z axis, but the fence's ±100 z band keeps that from mattering.

   Tests `a_dead_instance_door_copy_no_longer_blocks`, `a_fence_counts_only_near_the_start_of_the_way`.

2. **M** Teleport half-price window in UTC. **Left:** same UTC-only policy as the timezone line (port-wide timezone support is a user decision).

3. **M** OffsetOnTeleport: explicit no-offset teleports snap z through `getValidLocation`. **C** for players:
   - With `OffsetOnTeleportEnabled` on and an offset of 0, Java's block rolls `Rnd.get(0, 0)` and lands on `getValidLocation(p, p)`. For the same point that is `getNearestZ(z)`, which equals `getHeight(x, y, z)`.
   - `Creature.teleToLocation` then applies `getHeight` anyway. The port's `teleport_player` grounds z through `geo.get_height` (non-flying) and adds 5, so every player teleport ends on the same z as Java's. The offset-0 path through `scattered_spot_by` also ends in `get_valid_location`.

   **Left (new finding):** NPC and summon teleports (`npc::relocate_npc`) never ground z and never add Java's `z += 5`, whatever the offset. That is outside this line and touches 23 callers (bosses, walkers, minions, summons).

4. **M** Flood: the hoisted gates charged before each handler's own early returns. Every hoisted Java call site was compared. Most open with only `player == null`, which the dispatcher's in-game check already covers, so hoisting them is exact. These return earlier on their own: `RequestBypassToServer` (empty bypass, plus the unported `validateHtmlAction` checks), `RequestPackageSend` (a character id from another account), `RequestPetUseItem` (no pet), and the three post-attachment packets (`AllowMail`/`AllowAttachments` off). The recipe packets' crafting switch was already handled. **F** those six:
   - They are out of the tables, and each handler calls `flood::gate` at Java's spot.
   - The freight refusal text moved into the handler with it.
   - `ServerBypass` joined the documented-unmapped list.

   The module doc now describes the rule. Existing tests updated: the `flood.rs` unit test `opcodes_map_to_the_java_call_sites`, and `flood_tests::the_ex_packet_path_is_gated_by_sub_opcode` (now spot-checks `RequestBidItemAuction`). New tests: `an_empty_bypass_does_not_charge_the_bypass_window`, `a_pet_item_request_without_a_pet_does_not_charge_the_item_window`, `a_freight_to_a_stranger_does_not_charge_the_transaction_window`, `a_post_attachment_with_mail_off_does_not_charge_the_transaction_window`.

5. **M** Login link `sendTempBan`/`sendMail`/`sendChangePassword` callers. **Left:** their only callers are `SecondaryPasswordAuth` (off on the dist, `SecondaryAuth.xml`, not ported) and the `.changepassword` voiced command (`AllowChangePassword = False`). Porting them means porting those features.

6. **M** Cron and LongTimeEvent dates in UTC. **Left:** UTC-only policy (timezone line).

7. **M** GameServer boot order not compared per manager. **F** in part. The DB boot stream was compared with `GameServer.main` for order-sensitive readers. It sent `OfflineTradersLoaded` before the olympiad, heroes, clans and forts. A hero who left an offline shop was therefore restored before the heroes were known, and `unwear_hero_items_at_restore` took their hero gear off. Java restores offline traders near the very end, after every manager. The event now goes last in `db/boot.rs`, and its handler releases the login link (`LoginServerThread.start()`), which `FortsLoaded` used to do. Test `the_offline_traders_release_the_login_link`. **C:** `Clan.restore` reads its castle id from `clan_data`, so the clans' place after castles in the stream does not matter. **Left:** the rest of the per-manager order (about 90 loaders, many of them merged into `GameData`) still needs its own audit.

8. **M** Sub-pledge clan skills and alliance names.
   - **F** alliance names: `commons::util::is_alpha_numeric` is Java's `StringUtil.isAlphaNumeric`. It takes the categories `L*` and `Nd` only, so no `Nl`/`No` such as `Ⅻ` or `²`. It also refuses characters outside the BMP, which Java sees as two surrogates, and neither counts as a letter or digit. `createAlly` uses it. So does `ClanTable.createClan`'s clan-name check, which calls the same Java function. Test `clan_and_alliance_names_take_letters_and_decimal_digits_only`.
   - **Left** sub-pledge skills: Java puts `sub_pledge_id = 0` rows in `_subPledgeSkills` (main squad only) and other ids on their sub-unit. The port reads -2 and 0 as main skills and ignores the rest. Doing it right needs a per-sub-unit skill model. Nothing on this dist writes such rows: the only writer is `RequestAcquireSkill` SUBPLEDGE, and there is no `subPledgeSkillTree` data.

9. **M** Teleporter half-price window in UTC. **Left:** UTC-only policy (timezone line).

10. **M** Performance: `Scheduler::cancel_where` rebuilds the timer heap. **F** for the frequent callers:
    - `despawn_group` and the DayNight phase change no longer touch the queue. Each spawn group has a respawn generation (`World::respawn_epochs`). `NpcRespawn` carries the generation it was armed in, `despawn_group` bumps it (O(1) per group), and a stale task does nothing when it fires.
    - **C (kept):** the TvT stop still uses `cancel_where`. It runs once per event stop, which happens at most once per event cycle (hours), so an O(queue) pass there costs nothing that matters. Giving nine TvT task kinds their own tokens would add complexity for no gain.

    Test `a_despawned_group_s_respawns_go_stale_without_a_queue_rebuild`.

11. **M** `Clan.setLevel` creates a clan forum row. **Left:** this needs a schema seed. Java's `setLevel` creates the forum only when `getForumByName("ClanRoot")` finds the root row, which Java's `forums.sql` seeds (rows 1-4). The port's migrations create an empty `forums` table, and with an empty table Java creates nothing either, so on the port's own database the two match. Matching a Java-installed database means seeding the four roots in a migration (a user decision) and porting the forum id allocation (`getANewID`). Nothing reads the row.

## Left

- UTC-only time (entries 2, 6, 9): needs port-wide timezone support, a user decision.
- New: NPC and summon teleports (`npc::relocate_npc`) do not ground z on the geodata or add Java's `z += 5` (entry 3).
- Login link callers: `SecondaryPasswordAuth` and `.changepassword` are off on the dist and not ported (entry 5).
- GameServer boot order: per-manager comparison beyond the offline-trader restore (entry 7).
- Sub-pledge clan skills: no per-sub-unit skill model (entry 8).
- New: character names (`client/lobby.rs` `CharacterCreate`/`RequestCharacterNameCreatable`), the name-change ticket (`scripts/ai/others/name_change_ticket.rs`) and pet names (`servitor/pet_name.rs`, which already uses the category regex but allows an empty or non-BMP name) still use their own letter-or-digit checks. Java uses `StringUtil.isAlphaNumeric` for all of them, now `commons::util::is_alpha_numeric` (entry 8). Left alone as other agents' areas.
- Clan forum row: needs the root forum seed in a migration (entry 11).
