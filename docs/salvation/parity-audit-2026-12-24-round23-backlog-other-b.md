# Parity audit 2026-12-24, round 23: backlog "Other", second half (other-b)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (read with `git show`). Java files: `model/actor/Player.java` (`storeCharBase`, `setObserving`, `setTeam`, `startFeed`/`stopFeed`/`storePetFood`, `stopAllTasks`, `doRevive`), `model/olympiad/AbstractOlympiadGame.java`, `communitybbs/` (`ForumsBBSManager`, `DropSearchBoard`, `CommunityBoardHandler`), `geoengine/pathfinding/PathFinding.java`, `geoengine/GeoEngine.java` (`canSeeTarget`), `data/xml/DoorData.java`, `data/xml/FenceData.java`, `instancemanager/MailManager.java` (`MessageDeletionTaskManager`), `taskmanagers/PlayerAutoSaveTaskManager.java`, `config/PlayerConfig.java`, `network/GameClient.java`/`FloodProtector*`, `cache/HtmCache.java`, `model/zone/type/{JailZone,PeaceZone}.java`, `actor/tasks/player/TeleportTask.java`, `java.awt.Polygon.contains`, `network/clientpackets/{EnterWorld,MoveToLocation,RequestMoveToLocationInVehicle,RequestRestartPoint}.java`, `handlers/chat/commands/admin/AdminEditChar.java`, `security/SecondaryPasswordAuth.java`, `commons/time/TimeUtil.java`, `managers/{CastleManager,FortManager,SiegeManager}.java`, `model/clan/Clan.java`, `handlers/actions/click/{NpcClick,PetClick,SummonClick}.java`, `model/actor/holders/player/SubClassHolder.java`, `model/script/LongTimeEvent.java`.

Port = `crates/gameserver/src`: `game_loop/olympiad/matches.rs`, `game_loop/net/{persistence,session,db_events}.rs`, `game_loop/skills/abnormal.rs`, `game_loop/servitor/mod.rs`, `game_loop/admin/{mounts,moderation,effects,world_cmds}.rs`, `game_loop/events/{tvt,arena,block_checker}.rs`, `game_loop/combat/{duel,damage,target}.rs`, `game_loop/combat/death/{player_death,resurrect,restart}.rs`, `world.rs`, `scheduler.rs`, `game_loop/tasks.rs`, `game_loop/skills/effects/{mod,souls}.rs`, `data/{npc_data,htm_cache,spawn_data,zone_data,siege_data,residence_function_data}.rs`, `game_loop/community_board/{mod,drop_search}.rs`, `geo/{path,doors}.rs`, `game_loop/space/{position,zones,boats}.rs`, the `can_see_object` callers, `game_loop/mail/expiry.rs`, `config/character.rs`, `game_loop/client/{flood,lobby}.rs`, `game_loop/moderation/punishment.rs`, `game_loop/commerce/{private_store,offline_trade}.rs`, `game_loop/clans/mod.rs`, `game_loop/character/subclass.rs`.

Legend: **F** fixed, **C** compared and matching, **Left:** not done, with the reason. V/M/J as in the backlog.

## Entries

1. **M** In-game clock anchored to UTC midnight. **Left:** the port runs on UTC throughout (no timezone or DST support). Matching Java's local midnight needs timezone support across the whole port, which the user has to decide on.

2. **M** Olympiad `_lastLoc` during a match. Java's `storeCharBase` writes the pre-arena spot while the fighter is in a match. The port saved the arena position. **F** `olympiad::matches::saved_position` (the live match's `return_pos`, disconnected fighters skipped) feeds `build_save_data`'s last-location chain. Java also saves the spot for a jailed fighter, which the port now does too (J, fixed comment).

3. **M** Forums `getMail`/`getMemo`. **C:** nothing calls them at 368d1d560b0. The only side effect is `Clan.setLevel` creating a clan forum row while the community board is on, and nothing reads that row (see Left).

4. **M** Observer `setBlockActions(true)`. **F** `is_blocked_from_actions` is also true while `Observing` is set (Broadcasting Tower spectator), so the general action gate applies.

5. **M** `isBlocking`/`isBlocked`/refusals, `setTeam`, `startWarnUserTakeBreak`. **C** for the block list and its callers. `setTeam`'s summon broadcast: **F** `servitor::broadcast_team_to_summons` (pet first, then servitors: `PetInfo` plus `SummonInfo`), called from TvT, arena, `//setteam`/clearteams, duel teams and Block Checker. **C** for the take-break warning: uptime is counted from load instead of enter, which the +1 min pad covers.

6. **M** Mount feeding. **F**:
   - The feed tick stops on death and restarts on revive only for a mount that eats food (J, fixed: Java restarts it for no-food mounts too).
   - A due token (`mount_feed_due`) stops a second chain from starting (J, fixed: Java can start two chains).
   - `storePetFood` now runs at logout (`store_and_remove_player`).

   **C** for the collision branch, `enteredNoLanding`/`exitedNoLanding` (the token covers Java's re-arm) and `isHungry`, which has no effect.

7. **M** `stopAllTasks`, prime points, `getPlayerSide`. **F** charge and soul decay tokens came from a per-player counter, so a new session could reuse the old session's token. They now come from the world-wide `World::next_decay_task_seq`. **C** for the other tasks (tokens or despawn already cover them), prime points (per-account variables, as in Java) and `getPlayerSide` (`is_on_dark_side`, `Cond::IsOnSide`). **Left:** the SiegeFame chain keeps the old session's phase after a quick relog.

8. **M** Dismount rented-pet arm. **C:** nothing calls `startRentPet`, so the branch is dead code in Java too.

9. **M** DropSearchBoard. `MasterHandler` does register it, so it is reachable, and the port has it. **F**:
   - Amounts are printed like Java's `Double.toString` (`1.0`, `2.5`, `1.0E7`).
   - `drop_index` follows Java's insertion order (templates by id, then groups, death drops, spoils), so ties order the same.

   The port's page-handling fixes were already J fixes.

10. **M** PathFindBuffers. **F**:
    - Sizes stay in file order.
    - Java's `split` semantics are used.
    - A malformed entry logs a warning and leaves no buffer, so every search finds no path, as after Java's constructor `Error`.

11. **M** Object form of `canSeeTarget`. **F** `can_see_object` now checks the instance after the door/artefact shortcut. These callers now use it: physical damage, the skill target check, `far_enough_and_visible`, channeling, autoplay (engage and next-target scan), NPC think (two sites), faction, perception (movement-disabled branch), friendly AI, quest `can_see` and `//geo can_see`. **Left:** the two aggro scans (`players_in_range_los`, `summons_in_range_los`) still use the coordinate form. Frintezza and Plains of Dion also keep it, but there it changes nothing.

12. **M** `checkIfDoorsBetween`/`checkIfFenceBetween`. **F** doors: doors whose `getX(0) == 0` are skipped, products use `int` wrapping, multipliers are `float`, and rounding is `Math.round(float)`. **C** fences, except two points below. Java's F267 quirk is kept. **Left:**
    - Instance door copies carry no dead flag.
    - Java looks up fences in the start region only, while the port checks every fence.

13. **M** MessageDeletion. The backlog line had it backwards: Java sweeps every 10 s (`MessageDeletionTaskManager`), and the port armed one exact timer per mail. **F** `schedule_expiry` arms at the first 10 s sweep boundary (counted from boot) strictly past the expiry, and `handle_expiry` re-arms while `now <= expiration`.

14. **M** PlayerAutoSave order. **C (no fixed order to match):** Java walks an identity-hash map, so its order is unspecified. The lowest-object-id order is as valid as any.

15. **M** Teleport half-price window in UTC. **Left:** same UTC policy as entry 1.

16. **M** OffsetOnTeleport. **F** `teleport_offset` returns `MaxOffsetOnTeleport` whether or not `OffsetOnTeleportEnabled` is set. Java's switch changes nothing a player can see. Existing test updated (`disabling_the_teleport_offset_keeps_the_asked_for_radius`). **Left:** Java's explicit no-offset teleports snap z through `getValidLocation`, while the port keeps the requested z.

17. **J** `calculateKarmaGain` summon value. **C:** already settled. The port keeps the summon value, and `pvp::calculate_summon_karma_gain` carries the J fix. The `Npc.java` caller serves fake players, which are off.

18. **J** `_bbstopics`. **F** it opens the memo board (J, fixed). The old `_bbstopics => {}` arm is gone.

19. **M** Flood. **F** the log lines match Java's text and subject: `Name(oid)` in game, account in the lobby, IP while connecting; "called command … ms after previous command", "issued N extra requests within ~N ms", kick/ban/jail wording. **Left:** the hoisted gates charge the counter before each handler's own early returns. Fixing that means moving the gate into about 41 handlers.

20. **M** HtmCache. **F** a dangling `<!--` is kept, as in Java. The unit test is renamed `keeps_unterminated_comment`. **C** the `data/lang` skip was already ported.

21. **M** Jail 2 s return and PeaceZoneMode 1. **F** both:
    - The jail keep-in now fires only when the player crosses out of the prison. It sends the message at once and teleports them back, scattered, 2 s later (`ScheduledTask::JailReturn`). It fires on the crossing only, so revalidating while outside does not re-arm it.
    - Under `PeaceZoneMode = 1`, a peace zone's NO_STORE (`allowStore = false`) skips siege participants (`private_store::in_no_store_zone`). The unused `ZoneData::in_no_store_zone` was folded into it.

    Existing test `keep_in_teleports_a_wanderer_back_but_leaves_an_inmate` updated.

22. **M** `java.awt.Polygon.contains` edge rules. **F** `spawn_data::polygon_contains` follows Java step by step. The bounding box keeps its left and top edges and drops its right and bottom ones, and each edge's crossing test is half-open in y. Test `polygon_edges_follow_java_awt`.

23. **M** Login link. **F** `setClientTracert`: `EnterWorld`'s five addresses are kept per connection (`World::client_tracerts`) and cleared with the hardware info:
    - `//tracert` prints the five hops.
    - `//strict_find_dualbox` groups by IP plus trace (`IpPack`).

    **Left:**
    - `sendTempBan`/`sendMail`: their only caller is `SecondaryPasswordAuth`, which is not ported and is off on the dist (`SecondaryAuth.xml`).
    - `sendChangePassword`: its caller is the `.changepassword` voiced command, off on the dist (`AllowChangePassword = False`).

24. **M** Cron and LongTimeEvent. **C** broken config: Java assigns the dates before it throws and still starts the event with empty lists, and the port does the same. **Left:** dates run in UTC (same policy as entry 1).

25. **M** TimeUtil, `residence_function_data`, boot order. **F** the residence function `duration` reader now uses `commons::util::parse_duration_ms` (Java `TimeUtil.parseDuration`: every unit, 0 where Java throws) instead of `days` only. **C** for the rest of TimeUtil:
    - `parseDuration` and `formatDuration` (`commons::util`).
    - The date formatters (`dd/MM/yyyy[ HH:mm:ss]`, UTC).
    - `getNextTime` (06:30 daily reset, UTC).

    **Left:** boot order not compared manager by manager. That needs its own audit of every loader.

26. **M** `findNearestCastle` and `AttackerRespawn`. **F** both:
    - `nearest_siege_zone` walks residences by id and keeps the best distance truncated to an integer (Java's `long`) for castles and forts.
    - `Siege.ini`'s `AttackerRespawn` is read (`SiegeSettings::attacker_respawn`). When it is above 0, an attacker on a running siege is told "You will be re-spawned in N seconds" and moved by `ScheduledTask::AttackerRespawn` (Java `DeathTask`). At 0 (the dist value) the restart happens at once, as before.

27. **M** Clans:
    - **F** expired penalties: `clans::clear_expired_penalties` runs at clan load. It zeroes an ally penalty already past, and a character penalty more than `DaysBeforeJoinAClan` past its stamp. Java multiplies the days as `int` milliseconds, which overflows past 24 days (J, fixed: 64-bit).
    - **Left** sub-pledge skills: this needs a per-sub-unit skill model. Nothing on the dist writes such rows.
    - **Left** alliance names: Java's `isLetterOrDigit` needs a Unicode general-category table, which means a dependency decision. Same open item as pet names.

28. **M** `NpcTalkBlockingTime`. **F** `Player._notMoveUntil` is ported as the `NotMoveUntil` component:
    - Set by an NPC talk (only when the key is above 0), by the owner's click on their own pet or summon, and by a click on someone else's non-attackable pet or servitor within 150, as in `PetClick`/`SummonClick`.
    - `MoveToLocation` and `RequestMoveToLocationInVehicle` refuse a non-GM with SM 3226 plus `ActionFailed`.

    The key is 0 on the dist. Test `a_talk_blocks_the_next_walk_while_the_key_is_set`.

29. **M** SubClassHolder clamp. **F** `subclass::clamp_restored` runs on the stored rows before `from_char`, at character select and at offline-trader restore. It applies `setLevel`'s floor (`BaseSubclassLevel`) and, for a non-dual slot, the `MAX_LEVEL` ceiling and the exp cap. Test `restored_subclass_rows_are_clamped`.

30. **M** `JailZone.onExit` delay, scatter, no GM exemption. **F** with entry 21: 2 s delay, scattered landing, GMs not exempt.

31. **M** Teleporter half-price window in UTC. **Left:** UTC policy (entry 1).

## Left

- UTC-only time (entries 1, 15, 24, 31): the in-game clock's midnight, the teleport half-price windows, cron, and LongTimeEvent dates. Needs port-wide timezone support.
- SiegeFame chain: keeps the old session's phase after a quick relog (entry 7).
- `canSeeTarget` object form: not used by the NPC AI aggro scans, so they see across instances (entry 11).
- Doors and fences: instance door copies carry no dead flag; Java looks up fences in the start region only (entry 12).
- OffsetOnTeleport: Java snaps z through `getValidLocation` on explicit no-offset teleports (entry 16).
- Flood gates: the counter is charged before each handler's own early returns (entry 19).
- Login link: `sendTempBan`/`sendMail`/`sendChangePassword` callers belong to features that are off on the dist and not ported (entry 23).
- GameServer boot order: not compared manager by manager (entry 25).
- Clans: sub-pledge skills and alliance-name character classes (entry 27).
- New finding: `Clan.setLevel` creates a clan forum DB row (`ForumsBBSManager`, ClanRoot) when the community board is on. The port does not, and nothing reads the row (entry 3).
