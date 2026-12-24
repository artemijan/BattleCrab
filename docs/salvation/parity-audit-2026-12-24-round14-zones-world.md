# Parity audit 14: zones and the world grid (core-model batch 14)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `model/zone/{ZoneType,ZoneRegion,ZoneRespawn,ZoneForm}.java`, `model/zone/form/{ZoneCuboid,ZoneCylinder,ZoneNPoly}.java`, `model/zone/type/*.java` (Arena, BalthusKnight, Castle, Condition, Damage, DerbyTrack, Effect, Fort, Hq, Jail, Landing, MotherTree, NoLanding, NoRestart, NoStore, NoSummonFriend, Peace, ResidenceTeleport, Residence, Respawn, Sayune, Script, Siege, Swamp, Tax, Teleport, Water), `model/{World,WorldObject,WorldRegion}.java`, `managers/ZoneManager.java`, with the callers they lean on (`Player.deleteMe`, `EnterWorld`, `CallPc`, `Siege.teleportPlayer`, `Castle.banishForeigners`). Port = `crates/gameserver/src`: `data/{zone_data,spawn_data}.rs`, `game_loop/space/{zones,effect_zones,sayune}.rs`, `game_loop/admin/mounts.rs`, `game_loop/npc/ai/mod.rs`, `game_loop/skills/{conditions,effects/summoning,cast/target}.rs`, `game_loop/siege/{battlefield,doors,treasury}.rs`, `game_loop/fort/console.rs`, `game_loop/combat/death/restart.rs`, `game_loop/net/persistence.rs`, `game_loop/client/lobby.rs`, `game_loop/stats/regen.rs`, `game_loop/commerce/private_store.rs`, `world.rs`, `model/components/space.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`. The tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round14_zones_world_tests.rs`.

The port keeps no per-zone character lists. `revalidate_zone` diffs a membership mask plus per-kind fields in `ZoneFlags`, and most kinds are asked by geometry at the moment of use. That is equivalent to `ZoneType._characterList` wherever the list is only read for "is X inside". The items below are where the outcome differed.

## 1. ZoneType: parameters and `isAffected`

Java `ZoneType.setParameter`/`isAffected`/`isEnabled` vs `data/zone_data.rs` (parser), `game_loop/space/zones.rs`.

1. **M: `isAffected` was never asked.** Any stat a zone type does not swallow falls through to `ZoneType.setParameter`. That turns on `_checkAffected` and fills the base filters: `affectedLvlMin`/`Max`, `affectedRace`, `targetClass`, `allowStore`, `default_enabled`, `instanceId`. Effect and Damage zones turn it on in their constructors as well (`setTargetType(Playable)`). `isAffected` then refuses, in order: a creature in an instance the zone does not name, a disabled zone, a level outside the band, the wrong instance type, a race not listed. The port parsed none of the base filters and listed everyone inside. **F**: `Zone.rules` (`ZoneRules`) carries them, and `kind_handles_stat` mirrors each type's `setParameter` to decide which stats fall through. `zones::is_affected` filters the effect-zone occupants and the danger icon (`effect_zones::zone_occupants`, `altered_and_danger_at`), the swamp, and the script zones. Tests: `an_effect_zone_does_not_reach_into_an_instance`, `a_mother_tree_greets_and_heals_only_the_race_it_lists`.
2. **M: a disabled effect zone still lit the danger icon.** The icon is set from the character list, which `isAffected` keeps empty while the zone is off. **F** with 1.1.
3. Compared and matching: `ZoneType.revalidateInZone`'s enter/exit edges (the mask diff), `onEnter`/`onExit` event dispatch to scripts (`ON_CREATURE_ZONE_ENTER/EXIT`), `getSpawns`/`getChrSpawns` (round 11), `setEnabled` for the scripted toggles, `visualizeZone` (admin, round 7).

## 2. DamageZone, EffectZone, SwampZone, ConditionZone

Java `DamageZone.java`, `EffectZone.java`, `SwampZone.java`, `ConditionZone.java` vs `data/zone_data.rs`, `game_loop/space/effect_zones.rs`.

1. **V: two damage zones hit for the wrong amount.** `DamageZone.setParameter` reads `dmgHPSec` and `dmgMPSec`. The port read `damageHPPerSec`/`damageMPPerSec`, which no zone sets, so the Cruma boss room (18) and Tully's destruction room 200011 (2000) both hit for the default 200. **F** in the parser. Test: `a_damage_zone_reads_its_dmg_hp_sec`.
2. **V: castle traps and castle swamps ran outside sieges.** `DamageZone`/`SwampZone` gate a castle zone on `getCastle().getSiege().isInProgress()`. The port tested `world.sieges.contains_key`, which is always true because every castle keeps a `Siege` record from boot. Aden's two enabled trap zones therefore hurt passers-by all the time. **F**: `effect_zones::siege_in_progress`. Test: `a_castle_trap_waits_for_its_siege_to_start`. Two older tests in `damage_swamp_tests.rs` now start the siege they rely on.
3. **M: the swamp ignored `isAffected`.** **F** with 1.1.
4. **M: EffectZone's `skill.checkCondition` / `bypassSkillConditions` are not asked before the zone casts.** Left: no zone skill on the dist has a condition the zone's targets fail.
5. **M: EffectZone's `unitTick` and `maxDynamicSkillCount`.** Left: no dist zone sets either.
6. **M: SwampZone's `eventId` (`OnEventTrigger` on enter/exit).** Left: only the castle swamps set it, and it drives a client-side visual only.
7. **M: SwampZone also slows summons (`Playable`).** Left: the port's swamp speed applies to players only, and no summon shares the run-speed pipeline here.
8. Compared and matching: `DamageZone`'s initial delay and reuse, the castle defender exemption, `DAMAGE_ZONE_VULN`. `EffectZone`'s chance, initial delay, reuse, `removeEffectsOnExit` and `showDangerIcon`. `ConditionZone`'s `NoItemDrop`/`NoBookmark`. `DerbyTrackZone`'s MONSTER_TRACK flag.

## 3. ArenaZone, MotherTreeZone, JailZone, PeaceZone, NoStoreZone

1. **V: arenas were silent.** `ArenaZone.onEnter` sends `YOU_HAVE_ENTERED_A_COMBAT_ZONE` unless the player was already inside a PvP zone, and `onExit` sends `YOU_HAVE_LEFT_A_COMBAT_ZONE` once they no longer are. The port sent neither. **F**: `zones::combat_zone_messages` diffs the composite PvP state (Pvp bit and not Peace) across the revalidation. Test: `an_arena_tells_who_walks_in_and_out`.
2. **V: mother trees were silent.** `MotherTreeZone.onEnter`/`onExit` send the zone's `enterMsgId`/`leaveMsgId` (1054/1055 Elven Village, 114/115 elsewhere). **F** in `revalidate_zone`. Test as 1.1.
3. **M: mother trees healed every race.** `affectedRace` is a base `ZoneType` filter, so the Elven Village trees affect elves only. The port's doc comment claimed the stat was ignored. **F**: `zones::mother_tree_of` asks `isAffected`, and `mother_tree_regen_bonus` uses it.
4. **M: `JailIsPvp` messages.** With the config on, `JailZone.onEnter`/`onExit` send the combat-zone messages. **F** in `combat_zone_messages`.
5. **M: `JailDisableTransaction` did not set NO_STORE.** **F**: `private_store::in_no_store_zone` counts the jail zone while the config is on.
6. **M: leaving the jail while jailed.** Java teleports the player back 2 s later (`TeleportTask`) with a message. The port returns them at once. Left: it is the same outcome, only sooner.
7. **M: `PeaceZone` `allowStore = false` hands out NO_STORE.** The port ignored it. **F**: `ZoneRules.no_store`, read by `in_no_store_zone`. Test: `a_peace_zone_without_stores_refuses_a_shop`.
8. **M: under `PeaceZoneMode = 1`, PeaceZone skips its NO_STORE for siege participants.** Left: no dist peace zone sets `allowStore = false`.
9. Compared and matching: `PeaceZone`'s `PEACE` and `NO_PVP` flags and its mode 2 (off), `NoStoreZone`, the jail's NO_SUMMON_FRIEND.

## 4. NoRestartZone, TeleportZone, WaterZone, TaxZone, LandingZone, RespawnZone, Sayune, Script, BalthusKnight

1. **V: no login teleport out of no-restart zones.** `NoRestartZone.onPlayerLoginInside` sends a player to town when they have been away longer than `restartTime` and the server has been up longer than `restartAllowedTime`. The port never did, so a player logging back into a boss lair after a day stayed in it. **F**: the parser reads both stats (seconds to ms). `zones::on_player_login_inside` runs from `handle_enter_world` with the character's `lastAccess`, which is now kept on `Player`. Test: `a_long_absence_from_a_no_restart_zone_ends_in_town`.
2. **M: TeleportZone also teleports NPCs.** Left: no dist teleport zone has an NPC walking into it.
3. **M: WaterZone's NpcInfo refresh for NPCs that enter water.** Left: the port's water handling is player-side (round 4). A swimming NPC shows its run animation until the next info packet.
4. Compared and matching: `TaxZone`'s castle link, `LandingZone`, `RespawnZone`'s race points (`map_region.rs`), `SayuneZone` (round 7 and `sayune.rs`), `BannedSpawnTerritory`/`SpawnTerritory` (spawn-side only), `ScriptZone` (it now asks `isAffected`, which only matters for zones 12012, 12013, 60200), `BalthusKnightZone`'s login handling (script).

## 5. SiegeZone, ResidenceZone, ResidenceTeleportZone, HqZone, NoLandingZone

1. **V: wyvern riders were dropped at once on a siege field, and the castle's lord was not exempt.** `SiegeZone.onEnter` with `AllowRideMountsDuringSiege` off works like this. A GM gets a notice and nothing else. A wyvern rider who is not the castle's lord gets `enteredNoLanding(DISMOUNT_DELAY)`: the warning, then a dismount 5 s later unless they leave. Any other mount is dropped at once, except the lord's strider. `onExit` (and the zone going inactive) calls `exitedNoLanding`. The port dismounted everyone at once and sent no warning. **F**: `zones::dismount_for_siege` follows those rules, using the NoLandingZone machinery (`mounts::entered_no_landing`/`exited_no_landing`, split out of `on_no_landing_change`). Test: `a_wyvern_rider_entering_a_running_siege_is_warned_not_dropped`.
2. **J: `SiegeZone.onPlayerLogoutInside`.** Java compares the player's clan id with the castle id, which never match. It also has no active check, so anyone logging out in any siege zone at any time would be sent off. And it teleports after `storeMe`, so the move never reaches the database. **F (J, fixed)**: `zones::on_player_logout_inside` runs from `store_and_remove_player` before the save. During a running siege, anyone not of the owning clan is stored at their town point. Test: `a_stranger_logging_out_on_a_running_siege_field_is_stored_in_town`.
3. **V: the castle banished people from the wrong zone.** `Castle.banishForeigners` asks the castle's `CastleZone` (`ResidenceZone.banishForeigners`): everyone on the grounds who is not of the owning clan goes to the zone's banish points, scattered. The port asked the small `ResidenceTeleportZone` and dropped people on its owner-restart points, inside the castle. **F**: `zones::banish_foreigners`, used by `siege::treasury` and `fort::console`.
4. **M: a fort with no owner banished nobody.** `banishForeigners(0)` sends out everyone. **F** with 5.3.
5. **M: `ResidenceTeleportZone.oustAllPlayers`** picks a random spawn only with `RandomRespawnInTownEnabled` (else the first) and teleports with offset 200. **F** in `siege::doors::oust_all_players` (`restart::teleport_player_offset`).
6. **M: `territory_war_hq.xml`'s 19 HqZones were not loaded.** Java loads every zone file, so these also give `ZoneId.HQ`. **F**: they load as `ZoneKind::Hq`. `hq_residence_at` became `in_hq_zone` (any HQ zone), used by the flag gate, BuildCamp and the fortress flagpole target. The zone count rises from 2762 to 2781.
7. **M: siege fields and owner-restart patches did not block summoning.** `SiegeZone.onEnter` (while active) and `ResidenceTeleportZone` set NO_SUMMON_FRIEND, and `CallPc.checkSummonTargetStatus` refuses a target standing in one. The port had the caster side only, and its target-side check was unreachable. **F**: `zones::in_no_summon_friend`, asked by the Summon Friend caster gate and by `check_summon_target_status` (with the jail). Test: `a_target_in_a_no_summon_zone_cannot_be_summoned`.
8. **M: `SiegeZone.onDieInside`.** Verified ported: `player_death::battleground_death_syndrome` matches Java (the active check, `isRegisteredOnThisSiegeField`, the level up to 5).
9. **M: `NoLandingZone`.** It was listed as not ported. It is: round 7 ported it (`on_no_landing_change`). Rechecked and matching.
10. Compared and matching: `ClanHallZone`'s CLAN_HALL flag and its `getSpawnLoc`/banish through the hall, SiegeZone entry/exit messages, PvP flag on exit, fame (round 3), the fort flag return on exit (`fort::flags::leave_field`), `CastleZone`/`FortZone` residence ids, `HqZone`'s residence parameters.

## 6. ZoneRegion, ZoneRespawn, ZoneManager

1. **M: zones were revalidated mid-teleport.** `ZoneRegion.revalidateZones` returns at once for a teleporting player, so nothing fires at the half-way position. **F**: `revalidate_zone` records the position and returns. Test: `no_zone_changes_mid_teleport`.
2. **M: dynamic zone ids (300000+) for zones with no id.** Left: nothing addresses them by id (backlog).
3. Compared and matching: `ZoneRespawn`'s spawn lists (normal, other, chaotic, banish) and their fallbacks, `ZoneManager.getZones(x, y, z)`, `getZone`, the zone grid lookup (the port's index is spatial too).

## 7. Zone forms

1. **M: a cuboid's far edges counted as inside.** `ZoneCuboid` is a `java.awt.Rectangle`, and `contains` is half-open (`x >= x1 && x < x2`). The port was inclusive. **F** in `Territory::contains_2d`. It is shared with spawn territories, which are cuboid-checked the same way in Java. Test: `a_cuboids_far_edges_are_outside`.
2. **M: `ZoneNPoly` uses `java.awt.Polygon.contains`, whose edge rules (left and top edges in, right and bottom out) differ from the port's ray cast on points exactly on an edge.** Left: one-unit boundary case.
3. Compared and matching: a cuboid needs exactly 2 points and a cylinder 1 point with `rad > 0`, z bounds are inclusive, `getDistanceToZone`, and the high/low Z.

## 8. World, WorldObject, WorldRegion

1. **V: monsters in a region going dark kept their state.** `WorldRegion.setActive(false)` runs `switchAI(false)`. Every attackable in it drops its target, stops, loses its effects and aggro list, goes back to its spawn if it drifted past `MaxDriftRange`, goes idle, and aborts its attack. The port only stopped thinking, so a mob left behind kept its hate, its debuffs and its spot until a player came back. **F**: `npc::ai::switch_ai_off`, from `refresh_active_regions` for each cell that had been awake and expires. Test: `a_region_going_dark_sends_its_monsters_home`.
2. **M: Salvation's regions are 3D** (`Z_REGION_SIZE` 2000, 16 layers, neighbours ±1 on z). The port's are 2D, so a region is awake for players above or below it. Left: an architecture-wide change. The effect is that some NPCs in stacked areas (towers, the underground) think when Java's would not.
3. **M: `World.addVisibleObject` wakes a monster from IDLE to ACTIVE when a player appears beside it.** Left: the port's think loop runs every attackable in an active region, so the transition is already implicit.
4. Compared and matching: `World.getVisibleObjects` ranges and `forEachVisibleObjectInRange` (round 13), `WorldObject` position, heading and instance (`Position`, `InstanceId`), `WorldRegion` neighbour activation with the turn-on and turn-off delays, `GridsAlwaysOn`.

## Left

- 2.4–2.7: EffectZone skill conditions, unitTick and maxDynamicSkillCount. SwampZone eventId triggers and summon slowdown.
- 3.6: the jail's 2 s return delay. 3.8: PeaceZoneMode 1 NO_STORE skip.
- 4.2: TeleportZone for NPCs. 4.3: WaterZone NPC info refresh.
- 6.2: dynamic zone ids.
- 7.2: `Polygon.contains` edge rules.
- 8.2: 3D world regions. 8.3: the explicit IDLE to ACTIVE wake.

## Behaviour changes other tests may see

- The zone count is 2781 (territory HQ zones). `hq_residence_at` is gone, replaced by `in_hq_zone`.
- A castle trap or castle swamp needs a siege with `in_progress = true`, not just a record.
- Effect, damage, swamp and script zones ignore creatures in instances they do not name, and a disabled effect zone gives no danger icon.
- A wyvern rider entering an active siege field is warned and dismounted 5 s later, not at once.
- Mother trees with `affectedRace` (Elven Village) give non-elves no bonus.
- `revalidate_zone` does nothing while `Player.teleporting` is set.
- Cuboid territories exclude their x2/y2 edges, spawn territories included.
- Monsters in a region that goes dark are reset (hate, effects, position).
- Castle banishment lands on the CastleZone banish points.
