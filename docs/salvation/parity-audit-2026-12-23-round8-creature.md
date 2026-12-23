# Parity audit 8: `model/actor/Creature.java` (core-model batch 2)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/Creature.java` (6,119 lines). Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Slices: 317-1104 (constructor, zones, transform entry, onDecay/onSpawn/onTeleported, broadcast helpers, teleToLocation), the attack path (`doAutoAttack`, `generateAttackTargetData`, `generateHit`, the `onHit*` timers, `onHitTarget`, `breakAttack`/`breakCast`, `onForcedAttack`, `doAttack`), 1506-2130 (doCast, reuse, doDie, decayMe, doRevive) with 5082-5300 (reduceCurrentHp, the pool setters), 2130-3280 (state flags, run/walk, title, fake death, paralyze, effect stops, transformation, visuals, broadcastModifiedStats, aborts), 3281-4196 (movement and targeting), 4497-4956 and 5300-6119 (peace zone, skills, triggers, summoned NPCs, load).

## 1. Peace zone (`isInsidePeaceZone`, `isInsideZone(PVP)`)

Java `Creature.java:4504-4534`, `419-438` vs `game_loop/space/zones.rs:522`, `servitor/ai.rs:433`, `skills/affect.rs:1288`, `combat/pvp.rs:65`.

1. **M: `isInsidePeaceZone(attacker, target)` covered player against player only.** Java gates on both sides being playable (summons count), lets a PK in under `AltKarmaPlayerCanBeKilledInPeaceZone`, lets an `allowPeaceAttack` access level through (a summon's `asPlayer()` is its owner), then tests either side's PEACE. The port wanted a `Player` on both sides and had neither leg, so a hostile skill on a pet in town was not refused and a GM with `allowPeaceAttack` was. **F** `zones::is_inside_peace_zone` is the whole method; the servitor AI's private copy is gone and calls it. Test `peace_zone_covers_summons_and_yields_to_allow_peace_attack`.
2. **M: the NotFriend peace leg tested only a player candidate's own zone.** Java's `target.isInsidePeaceZone(player)` also tests the caster's zone and covers summons. **F** `affect::protected_by_peace` removed; `not_friend` calls the shared helper.
3. **M: an arena overlapping a peace zone read as PvP.** `isInsideZone(PVP)` is `PVP > 0 && PEACE == 0`. **F** `pvp::in_pvp_zone`.

## 2. Teleport, relocation and revival (`teleToLocation`, `decayMe`, `onTeleported`, `doRevive`)

Java `Creature.java:880-1048`, `1969-1983`, `2023-2061`, `Player.onTeleported` vs `combat/death/restart.rs`, `combat/death/resurrect.rs`, `npc/mod.rs` `relocate_npc`.

1. **V: an NPC teleport kept its aggro.** Java's `teleToLocation` runs `decayMe`, which for an attackable clears the attack-by and aggro lists and drops the intention. The visible case was the attack-timeout return home: the mob landed at its spawn still hating the player and ran straight back out, every timeout. **F** `relocate_npc` clears an attackable's aggro and sets it active. Test `an_attack_timeout_teleport_home_forgets_the_attacker`.
2. **M: a teleported master left its minions behind** (`Monster.onTeleported` → `MinionList.onMasterTeleported`). **F** `relocate_npc` moves each live, movable pack member to `minions::minion_spot`, now shared with `spawn_one_minion`.
3. **M: z was snapped to geodata for a flying player.** Java keeps a flying creature's z (`_isFlying ? z : getHeight`). **F** Test `a_flying_rider_keeps_its_height_on_a_teleport`.
4. **M: a pending revive happened after the landing.** Java revives the corpse first, where it lay (`if (_isPendingRevive) doRevive()`), then teleports. **F** `teleport_player` revives first; the `on_teleported` check stays as the fallback Java means. Test `player_death_penalty_and_revive_to_village` (updated: Revive before TeleportToLocation).
5. **M: the scattering teleport rolled once with no geodata.** Java re-rolls up to 100 times while inside `min(collision*2, offset)`, out of sight or unreachable, then takes `getValidLocation` unless flying. **F** `restart::scattered_spot`, also used by `servitor::on_owner_revived` (the copy there is gone). The fold of `OffsetOnTeleportEnabled` into the offset was left: the tests use that flag as their switch, and the dist ships it on with 50.
6. **M: `doRevive` ignored `_isTeleporting` and could lower a pool.** Java defers a revive during a teleport and raises each restore pool only when it is below the floor. **F** `do_revive` returns false and sets `pending_revive` while teleporting; pools go up only. Test `a_revive_during_a_teleport_waits_for_the_landing`.
7. **M: tamed beasts survived a teleport.** `Player.onTeleported`: "Trained beast is lost after teleport". **F** `tamed_beast::despawn_owned_beasts` from `on_teleported`. Test `a_teleport_loses_the_tamed_beast`.
8. **M, left (no visible effect):** DeleteObject/TeleportToLocation order, the StopMove broadcast before the teleport, zone revalidation before Appearing, the heading sent for heading 0, and `needHpUpdate`'s party-window throttle.

## 3. Boss announcements (`onSpawn`, `doDie`)

Java `Creature.java:1923-1946` and the spawn branch vs `npc/mod.rs:880`.

1. **M: boss defeats were not announced.** **F** `announce_boss_spawn` became `announce_boss(world, oid, defeat)`, called from `npc_do_die` too; minions are skipped. Test `a_boss_defeat_is_announced_server_wide`. All the flags are off on this dist.
2. **M: the screen message lasted 5 s; Java's `toAllOnlinePlayersOnScreen` uses 10 s.** **F**

## 4. Death and damage (`doDie`, `reduceCurrentHp`)

Java `Creature.java:1869-1878`, `5082-5200`, `PlayerStatus.reduceHp`, `SiegeFlagStatus` vs `npc/mod.rs` `npc_do_die`, `combat/damage.rs`.

1. **M: a dying NPC kept its effects.** Java stops an attackable's active effects (all of them without a respawn) and any other NPC's effects except those that last through death. A stunned mob kept the stun visual on its corpse. **F** in `npc_do_die`. Test `a_dying_monster_drops_its_effects`.
2. **M: a script's `DamageReturn(terminate)` became a 0-damage hit.** The attacker saw "0 damage", the stun and real-target rolls ran and a StatusUpdate went out. **F** a `quests::DamageReturn { Terminate, Override }` carries Java's class through `on_damage_received`, `notify_damage_received` and `fire_damage_events`; terminate ends the hit after the hate part, with quest `onAttack` still fired (Java's is async). Test `only_a_skill_breaks_the_yoke_of_the_gem_dragons` (asserts nothing landed).
3. **M: an Advanced Headquarters reported half the damage,** and an event override skipped the halving. **F** the halving moved to the HP cut. Test `an_advanced_headquarters_reports_the_whole_hit`.
4. **M: a player's stun and real-target breaks ran before PlayerStatus's early returns** (dead, offline shop, Duelist's Fury without Face Off). **F** gated. Test `an_unfaced_duelist_fury_keeps_its_real_target_mark`.
5. **Outside the slice, noted only:** duel interruption (`DUELSTATE_INTERRUPTED`) is not ported.

## 5. Auto-attack (`doAutoAttack`, `generateAttackTargetData`, `generateHit`)

Java `Creature.java:1105-1420` vs `combat/attack.rs`, `combat/ranged.rs`, `combat/intent.rs`.

1. **V: `stopEffectsOnAction` was not ported.** About 20 dist buffs carry `<removedOnAnyActionExceptMove>` (Hide 922, Celestial Shield 1418, Flames of Invincibility 1427, the barriers 442/443/1496/8593, Painkiller 837 …); their holders attacked and cast with them still on. **F** the tag is parsed into `Skill::removed_on_any_action_except_move`; `control::stop_effects_on_action` runs in `do_auto_attack` after the refusals, at the player cast start and the NPC cast start unless the skill is `without_action`. Tests `a_swing_breaks_hide`, `starting_a_cast_breaks_hide`.
2. **V: polearm sweep targets copied the main hit.** Java rolls a `generateHit` per target. **F** the per-hit body became `roll_hit`, called for the main hit(s) and each swept target against its own defences. Test `each_swept_target_rolls_its_own_hit`. Left (M): the sweep still takes only template-auto-attackable NPCs (Java: every visible creature `isAutoAttackable`) and NPC attackers never sweep.
3. **V: the NPC weapon was ignored.** NPCs have no inventory, so they swung unarmed: archers on the 77 weapon mod, no ranged shield bonus, dual wielders striking once. **F** `active_weapon_id` (player right hand, NPC template `rhand`) feeds the ranged gate and the damage's weapon mod; `ranged::attack_type` feeds the dual check and the shield. `roll_landed_hit` takes the attack type and the ranged-weapon flag apart, as Java does.
4. **V: NPC archers had no reload.** **F** `prepare_ranged_shot` checks and arms the reload for any creature holding a bow; ammunition, MP, the gauge and the crossbow line stay player-only. Test `an_npc_archer_waits_out_its_reload`.
5. **V: NOT_ENOUGH_MP was sent every tick** (and ActionFailed every tick while reloading). Java re-thinks after 1000 ms / 300 ms. **F** `AttackThinkHold`, set by `report_refusal`, read by `player_attack_think`. Test `not_enough_mp_is_not_repeated_every_tick`.
6. **V: transforms that cannot attack still swung.** 73 of 174 templates set `normal_attackable="0"` (every riding form among them). **F** `Transform::can_attack` (serde default true), refused with ActionFailed.
7. **V: no peace-zone check per swing.** A player who ran into town while in reach kept being hit. **F** in `refuses_swing`, with the intent dropped and ActionFailed.
8. **M: no siege-ally refusal for players.** **F** FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE.
9. **M: small gates.** An untargetable target and an NPC swinging at a fake-dead target. **F** both in `refuses_swing`. The observer refusal is already on the click path.
10. **M: the flag and stance ignored the attacker's PvP zone.** Java flags only an attacker outside `ZoneId.PVP` (arena or running siege) and not targeting itself. **F**
11. **M: a miss put the target in combat stance.** Java's miss is only `notifyAttackAvoid`. **F** Test `a_miss_leaves_the_target_out_of_combat_stance`.
12. **M: no line-of-sight check when an arrow lands.** **F** `arrow_blocked`: YOU_HAVE_AVOIDED_C1_S_ATTACK to the target, YOU_HAVE_MISSED to the shooter. Test `an_arrow_into_a_wall_misses`.
13. **M: no cursed-weapon CP wipe** (`onHitTarget`). **F** `wipe_cp_on_cursed_hit`. Test `a_cursed_weapon_hit_wipes_the_targets_cp`.
14. **M, left: time-to-hit by weapon type** (bows at 0.95, dual hits at 0.2726/0.6). It is `Formulas.calculateTimeToHit`, the stats/formulas agent's area.
15. **M, left: the Attack packet's BLOCKED flag and per-hit shot grade.** Cosmetic; needs a field on `AttackHit` and every builder.
16. **M, left: a confused player may force-attack.** `CONFUSED` is never set on this dist (`Confuse` is instant), so the gate cannot fire.
17. **J1:** Java exempts every playable from the attack-disabled check, so a physically muted player keeps swinging; the port refuses players, as Java means. Kept. **J2:** Java's sweep angle test does not wrap round; the port wraps. Kept.

## 6. `doAttack` (absorb, reflect, cast break)

Java `Creature.java:5000-5080`, `4406`, `Formulas.calcAtkBreak` vs `combat/damage.rs`.

1. **V: a damage-broken cast showed an extra "distance too far" line.** **F** Test `incoming_magic_damage_can_break_precast`.
2. **V: the damage break ignored Mana Burst (DC_MOD) and channeling.** **F** Test `a_dc_mod_caster_is_not_interrupted`.
3. **V: HP vampirism was refused for bows** (the gate came from an older Java). **F** Test `a_ranged_weapon_absorbs_hp_too` (was `a_ranged_weapon_absorbs_nothing`).
4. **M: an HP-blocked target reflected damage.** **F** Test `an_hp_blocked_target_reflects_nothing`.
5. **M: absorb treated summons as non-playable for the PvP test.** **F** `helpers::is_playable`. Left: DoT ticks feeding absorb, and reflected damage not going back through `doAttack` (both effect-handler paths).
6. **M, left: the cast break sits in `player_receive_damage_ex`, not at the end of `doAttack`.** Falling and drowning can break a cast and NPC casts are never broken. Moving it touches every damage source; left for a pass that can build.

## 7. State, effects and broadcasts (2130-3280)

Java vs `character/sit_stand.rs`, `skills/effects/{control,damage,ticks}.rs`, `skills/abnormal.rs`, `admin/{effects,transforms}.rs`, `combat/attack.rs`, `network/server_packets/npc.rs`.

1. **V: the sit/stand action did not end Fake Death** — only the pose; the server still treated the player as alike-dead. **F** `stopEffects(FAKE_DEATH)`. Test `the_sit_stand_toggle_ends_fake_death`.
2. **V: the NPC branch of `broadcastModifiedStats` was missing** — a slowed or hasted mob rubber-banded. **F** `recompute_npc_buffed_stats` reports whether a shown stat moved; `broadcast_npc_modified_stats` stops a creature that can no longer move and re-sends `introduce_npc` (NpcInfo / ServerObjectInfo / the summon packets). Test `a_slowed_mob_is_shown_again`.
3. **M: no StopMove when a stat change leaves the move speed at 0.** **F** for NPCs (above) and players (`recalculate_player_stats`).
4. **M: `stopTransformation(true)` was a plain untransform**, leaving the TRANSFORM buff running. **F** `admin::transforms::stop_transformation` at the four Java callers (water entry, Olympiad, the cursed-weapon re-transform, `//untransform`). Test `admin_untransform_stops_the_transform_buff`.
5. **M: `//para` did not run `startParalyze`.** **F** abort attack and cast, StopMove; `//para_all` passes over GMs and always draws PARALYZE. Test `admin_para_blocks_actions_until_unpara` (StopMove asserted).
6. **M: `isDebuffBlocked` / `isMpBlocked` left out `isInvul()`.** **F** Test `an_invulnerable_target_is_debuff_blocked`.
7. **M: `abortAttack` sent no ActionFailed.** **F** only mid-swing, as Java. Test `a_stun_mid_swing_drops_the_hit_that_was_already_in_flight` (ActionFailed asserted).
8. **M: `startFakeDeath`'s stopMove was silent.** **F** `stop_move_at`.
9. **M: a movie did not disable movement** (`Player.isMovementDisabled` ORs `_movieHolder`). **F** Test `admin_event_trigger_and_playmovie_send_their_packets` (asserted).
10. **M: a per-instance title replaced the decorated monster title.** **F** `npc_title` takes the base title (override, else template). Left: `[A]` still ignores PASSIVE (`npc_info` has no world to read effects from).
11. **M: `setTitle`'s 21→20 truncation was missing** at `//settitle`, the clan-rank title and the PvP rank title. **F** `model::player_title`. Test `admin_editchar_field_setters` (asserted).
12. **M, left (low value): NPC `setRunning`** has no run-speed guard and no NpcInfo resend.

## 8. Movement (3281-4196)

Java vs `space/position.rs`, `npc/ai/movement.rs`, `space/visibility.rs`, `model/movement.rs`, `data/npc_data.rs`.

1. **V: a click with no path found did not move the player.** Java (retail-tested 2024) clamps the walk to the last reachable point. **F** in `handle_path_result`. Test `no_path_walks_up_to_the_obstacle`.
2. **M: re-clicking the cell being pathed to sent no ActionFailed.** **F** Test `a_reclick_on_the_pathed_cell_is_answered_with_action_failed`.
3. **M: the NPC pathfinding threshold was 30; Java's is 15 for non-players.** **F**
4. **M: the template `flying` attribute was not parsed** (55 templates). Flying mobs were clamped to the ground. **F** `NpcTemplate::flying`; `npc_geo_move` skips the clamp and the path worker and times the move in 3D. Test `status_flags_parse` (22602 asserted).
5. **M: arrival did not force a zone revalidation** (`onActionArrived`). **F** for arrivals and route points. Test `arriving_revalidates_the_zone`.
6. **V/M, left: a speed change mid-walk does not reach the leg in progress.** The port interpolates over a tick count fixed at the start; Java recomputes each tick. The narrow fix adds a speed to `MoveData` and rebases on a change, which touches every constructor and nine test files' literals; left for a pass that can build and run the movement suite.
7. **M, left: a player's walk keeps the client's z** (Java takes the geodata floor from the verify block). Many movement tests pin the current z; left.
8. **M, left: NPC no-path fallbacks** (the Attackable 500-unit grid search, the straight move), `dangerousFall`, the control-blocked gate, the NPC water clip.
9. **M, left: no MoveToLocation sync on arrival; arrival timing (3D, minus collision); the Attackable layer-jump guard; route points ignore movement-disabled; destination rounding.** Small or unreachable with the port's geodata clamp.

## Compared and found matching

- Constructor (template skills via the NPC spawn), `isInsideZone`/`setInsideZone` instance-PvP half, `onDecay`, `onSpawn` boss-spawn branches, `onTeleported` (watchdog, spawnMe, last server position, revalidate, item restriction, teleport protection, summons, auto play), the `teleToLocation` prologue, `broadcastPacket`/`broadcastSocialAction`.
- `doCast`'s moving-attackable gate, item and skill reuse/disable, `isAllSkillsDisabled`, `doDie` for NPCs (dead-once, events, rewards, clan help, StopMove, StatusUpdate), decay/delete, the `reduceCurrentHp` pipeline (fake-death stand, events, DAMAGE_LIMIT, PvP/PvE taken, champion divisor, HP block, GM gate, undying, death), the pet revive floors.
- `doAutoAttack`'s dead/casting gates, line of sight, ammunition by grade, MP and CHEAPSHOT, the gauge, reuse `900000 / pAtkSpd`, attack period with its floor, heading, soulshot recharge, the Attack broadcast, acting-player flagging, the NPC mid-swing refusal; dual hits at half damage with the shot carried; the sweep radius/angle/cap/Focus Attack; the `onHit*` order; `abortAttack`/`breakCast`; `onForcedAttack`'s Olympiad, `canBeAttacked`, Artefact, Block Checker and peace legs; `doAttack`'s rear gate, absorb caps and reflect.
- State flags (`hasBlockActions`, mute/confuse/control/buff-block, `isAlikeDead`, `isInvul`, `isUndying`, `isHpBlocked`), the player run/walk leg, fake death start/stop/damage break, abnormal visuals, `stopEffectsOnDamage`, abort cast, the summon and player legs of `broadcastModifiedStats`.
- `updatePosition`'s player obstacle check, `revalidateZone`, `stopMove`, `moveToLocation` (gates, flying vertical, water clip, the first clamp, the 30-unit player threshold, path start, the < 1 cancel, timing, heading, broadcast), the pawn offset branch, `moveToNextRoutePoint`.
- Skills (`addSkill` sub-level, `getSkillLevel`, `isIgnoringSkillEffects`, trigger skills), `isTargetable`, `isBlockedActionsAllowedSkill`, summoned NPCs, `getMaxLoad`/weight, charged shots.

## Not reached

- `broadcastMoveToLocation` (MoveToPawn vs MoveToLocation, the once-a-second resend), `broadcastStatusUpdate` for NPCs (MP in the HP bar update), `Summon/Doppelganger/Cubic.onTeleported`.
- DOUBLE_CAST, the AI wiring (`getAI`/`initAI`), `calculateRewards`' body, ZoneRegion death/revive, PlayerStatus beyond the break ordering, Player.doRevive extras, `fullRestore` callers.
- The attacker-side ON_CREATURE_ATTACK listeners, fake players, the event-team check, the surrounding-region check, counter-attack/vengeance (round 7), immobile-damage stats, Doppelganger/Trap `doAttack`, `canAbortCast`.
- Template/stat plumbing and the `get*` stat accessors (stats/formulas agent), `isInCombat`, `refreshExpertisePenalty`, `stopStunning`, the summon run/walk leg, `computeStatusUpdate`, `setXYZ`, `getMoveType`, `getAttackType`'s transform base type.

## Added at merge

- **J, Memory of Disaster.** With `doAutoAttack`'s `!target.isTargetable()`
  refusal now ported, the scripted chase stopped: Java's script sends the
  Teredor at Wirphy (19195) and Wirphy's attacker on at Silvera (19194), but
  both templates say `targetable="false"`, so Java refuses every swing and the
  scene never ends. Fixed as Java means: the script makes both targetable when
  it spawns them. `npc_set_targetable(true)` could not override a template
  flag; it now can (`AdminFlags::targetable_forced`), as Java's per-instance
  `setTargetable` does.
- Tests updated for Java behaviour this round ported: a revive after a teleport
  waits for the client's Appearing (TvT, Krateis Cube, Underground Coliseum);
  an invulnerable player is debuff-blocked (Garden of Genesis trap, Bomona,
  Istina's mark, Trasken's poison, the Mystic Tavern scenes now use undying);
  an NPC teleport's `decayMe` clears its aggro list.
