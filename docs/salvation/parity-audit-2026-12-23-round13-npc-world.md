# Parity audit 13: the NPC world (core-model batch 11)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `spawns/{Spawn,NpcSpawnTemplate,SpawnGroup,SpawnTemplate}.java`, `actor/templates/{NpcTemplate,CreatureTemplate,PlayerTemplate}.java`, `actor/holders/npc/{AggroInfo,MinionList,WalkInfo}.java`, `actor/instance/{Monster,Guard,GrandBoss,RaidBoss,FriendlyNpc,FriendlyMob,TerrainObject,FlyTerrainObject,EventMonster,Chest}.java`, `actor/tasks/npc/MpRewardTask.java`, `actor/tasks/npc/walker/ArrivedTask.java`, `actor/tasks/creature/NotifyAITask.java`, `actor/tasks/attackable/CommandChannelTimer.java`, `actor/stat/NpcStat.java`, with the parts of `Npc.java` (`onSpawn`, `onDecay`, `deleteMe`, `doDie`'s MP reward), `Attackable.java` (`reduceCurrentHp`'s loot block, `doDie`'s minion calls), `ai/AttackableAI.java` (`autoAttackCondition`, the random-walk branch) and `managers/WalkingManager.java` they lean on. Port = `crates/gameserver/src`: `game_loop/npc/{mod,minions,walkers,mp_reward,cast}.rs`, `game_loop/npc/ai/{think,perception}.rs`, `game_loop/combat/{damage,target,intent}.rs`, `game_loop/party/command_channel.rs`, `game_loop/space/instances.rs`, `data/{npc_data,spawn_data,player_template}.rs`, `model/npc.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round13_npc_world_tests.rs`.

The template loaders were audited in round 8 (`parity-audit-2026-12-23-round8-templates.md`: NpcData, PlayerTemplateData); this pass read the template classes for behaviour (`isClan`, the defaults that decide runtime state) rather than the parse again.

## 1. Guard

Java `Guard.java` vs `game_loop/combat/damage.rs` `npc_receive_damage`, `game_loop/combat/target.rs` `interact_with_npc`, `game_loop/npc/ai/perception.rs`.

1. **V: a struck guard did not call the post.** `Guard.addDamage` runs `super.addDamage`, then `startFollow(attacker)` and `addDamageHate(attacker, 0, 10)` on itself and on every other `Guard` within 500. The port gave the struck guard its blow's hate only, so hitting one guard (a monster, or a player forcing it) left its neighbours watching. **F** the +10 on the guard and the guards in range (`perception::guards_in_range`, now `pub(crate)`, through `minions::add_hate`). Test `a_struck_guard_brings_the_guards_around_it`.
2. **M: a guard that hates the clicker still talked.** `Guard.onAction`: on the second click a player in the guard's aggro list is attacked (`setIntention(ATTACK)`), not shown the chat. **F** in `interact_with_npc`, through `attack_intent(…, forced = true)` (Java does not ask `isAutoAttackable` there); `attack_intent` is now `pub(crate)` in `combat`'s list instead of a second wrapper.
3. **M: the faction-guard branches of `isAutoAttackable`/`onAction`.** Left: the faction system is off on the dist.
4. Compared and matching: `onSpawn`'s template random walk (Guard defaults `randomWalk` false), `getHtmlPath` (`data/html/guard/`), the `autoAttackCondition` assist (round 7), the monster-attacker rule.

## 2. Monster, RaidBoss, GrandBoss, Chest

Java `Monster.java`, `RaidBoss.java`, `GrandBoss.java`, `Chest.java`, `Npc.onSpawn` vs `game_loop/npc/{mod,cast}.rs`, `game_loop/npc/ai/think.rs`, `game_loop/npc/bosses/raid_curse.rs`.

1. **V: raid bosses wandered.** `Npc.onSpawn` sets `_isRandomWalkingEnabled` from the template; `RaidBoss.onSpawn` then turns it off. The port read the template flag only (all 630 raid templates default true), so every raid boss random-walked and offered its idle buffs on the walk roll. **F** `think_active` treats a raid as not random-walking (a script's `setRandomWalking` still wins).
2. **J: grand bosses wander in Java.** `GrandBoss.onSpawn` calls `setRandomWalking(false)` *before* `super.onSpawn()`, which sets it back from the template. **F** (J, fixed) grand bosses do not wander either. (The same ordering undoes `Monster.onSpawn`'s minion line and `Chest`'s constructor; the port's minion path never random-walks and a chest cannot move, so neither shows.)
3. **V: no raid spawn music.** `RaidBoss.onSpawn` broadcasts `PlaySound(1, RaidSpawnMusic, 0…)` — the parameter, `Rm01_A` by default; 239 raids name their own. **F** `npc::on_spawn_announce` (the boss announcement plus the music) at every spawn entry; minions spawn as plain `Monster`s in Java and play nothing. Test `a_raid_boss_spawns_to_its_music`.
4. **M: instance spawns announced before they were in their instance.** The two instance spawn paths tagged `InstanceId` after `spawn_npc_at` had already run the announcement, so the music (and an instanced boss's announcement gate) read instance 0. **F** they spawn silently (`spawn_minion_npc_at`) and call `on_spawn_announce` once tagged.
5. **M: a monster aimed at a player could cast a buff.** `Monster.doCast`: a skill without a negative effect, with the monster's target a player, aborts. The port refused only *continuous* good skills in `checkSkillTarget`. **F** the gate in `npc::cast::start_cast`. `block_actions.rs`'s mid-cast monster now casts its self-buff on itself. Test `a_monster_aimed_at_a_player_casts_no_buff`.
6. **J: that gate also stops real debuffs.** `hasNegativeEffect()` is `effectPoint < 0`; Mark of Despair 5894, Absolute Curse 4694/4695 and the Stun rows 14936–14938 (no point at all) carry `isDebuff` with a positive or missing point, so a monster could never cast them at a player. **F** (J, fixed) `isDebuff` counts as negative, as `checkSkillTarget` already does in the port.
7. **M: a chest could chase and idle-animate.** `Chest.isMovementDisabled()` is always true and `hasRandomAnimation()` false. **F** a spawned chest carries `Immobilized`; its `random_animation` is false. Test `a_chest_never_moves`.
8. **M: `Monster.deleteMe`.** A deleted leader runs `onMasterDie(true)` — its live escort is unlinked and deleted, raid or not — and a deleted minion leaves its roster with no respawn. The port's script `deleteMe` (`ctx.delete_npc_of`, the boss scripts) went straight to `on_decay`, so a deleted ordinary leader left its minions standing. **F** `npc::delete_me`; `ctx_npc`, `kelbim`, `trasken`, `helios`, `queen_shyeed`, `energy_seeds`, `beleth`, `ramona`, `lindvior`, `anakim_and_lilith` call it (the last no longer calls `on_master_die` by hand). A corpse decaying stays `on_decay` alone. Test `a_deleted_leader_takes_its_escort_but_a_corpse_does_not`.
9. **M: `Monster.isAutoAttackable`'s `GUARD_ATTACK_AGGRO_MOB` and fake-player arms.** Left: the config is off and the port has no fake players.
10. **M: `setUseRaidCurse`.** Left: never called; `gives_raid_curse` answers as Java's default.
11. Compared and matching: `isAggressive` with `PASSIVE`, `onTeleported`'s minion teleport (`relocate_npc`), `giveRaidCurse` through the master, `RaidBoss`/`GrandBoss` vitality points and `useVitalityRate`, the `Chest` drop remap and `setSpecialDrop`.

## 3. MinionList

Java `MinionList.java`, `Attackable.doDie`'s minion calls vs `game_loop/npc/minions.rs`.

1. **M: a respawned minion did not join its leader's fight.** `MinionRespawnTask.run`: a leader with a non-empty aggro list puts all of it on the returning minion and sets it attacking. **F** `handle_minion_respawn` copies the leader's list onto the minions it brought back and sets them to attack. Test `a_respawned_minion_takes_up_its_leaders_fight`.
2. **M: `onAssist`'s leader test is `!_master.isInCombat()`** (the attack stance); the port asks for an attack intention. Left: the two agree but for the 15 s stance tail after a fight, which only decides whether the leader takes 1 more hate.
3. **M: `MinionRespawnTask` revives the same object; the port spawns a fresh one through the top-up.** Left: same template, position rule and count.
4. Compared and matching: `spawnMinions`' per-id count, `onMasterDie` for raids and `ForceDeleteMinions`, `onMinionDie`'s respawn ladder (`CustomMinionsRespawnTime`, raid only by default), `onAssist`'s 1/10/×10 amounts, `initializeNpc`'s placement and instance, `onMasterTeleported`.

## 4. Spawns

Java `Spawn.java`, `NpcSpawnTemplate.java`, `SpawnGroup.java`, `SpawnTemplate.java` vs `game_loop/npc/mod.rs` (`spawn_all`, `spawn_one`, `spawn_npc_entity`, `resolve_location`, `random_territory_point`, `randomize_spawn_point`, `on_decay`), `data/spawn_data.rs`.

1. **M: fliers and water spawns were snapped to the ground.** `initializeNpc` corrects a monster's Z only when `!isFlying() && water == null`. **F** both terms.
2. **J: Java's Z correction compares a squared distance with 300.** `calculateDistance(…, true, true) < 300` — under ~17 units — against its own "Do not correct Z distances greater than 300". The port keeps the linear 300 (J, fixed, unchanged).
3. **M: `getHighZ` for a zone spawn.** Left: no dist spawn uses `zone=`, the port's location resolution skips it.
4. Compared and matching: `setRespawnDelay`'s window (each end ≥ 1 s), `decreaseCount` (respawn only with `respawnMinDelay > 0`, DB-defined spawns excluded), `doSpawn`'s Pet/Decoy/Trap skip, `NpcSpawnTemplate.spawn`'s Defender skip, the location by chance and the three territory passes (banned, `maxZ`, line of sight), the `RandomSpawns` jitter's guard chain, `spawnByDefault`, `dbSave` hand-off, the spawn-line minions, heading −1 → random.

## 5. Templates

Java `NpcTemplate.java`, `CreatureTemplate.java`, `PlayerTemplate.java`, `NpcStat.java` vs `data/npc_data.rs`, `data/player_template.rs`.

1. **M: `isClan` was symmetric.** Java `isClan(Set)` is asked of one template: only *its own* generic `ALL` id matches everything, then the sets must overlap. The port also let the other side's `ALL` match, so an `ALL` neighbour answered every faction's call. **F** `NpcTemplate::shares_clan_with`. `guard_aggro_tests.rs`'s `all_clan_matches_any_faction` (which asserted the symmetric reading) is replaced by `all_clan_caller_pulls_any_faction` and `all_clan_neighbour_ignores_another_factions_call`.
2. **M: `NpcStat.getPhysicalAttackAngle` (`width`).** Left: read only by the multi-target auto-attack, which needs `ATTACK_COUNT_MAX > 1` on an NPC (round 8, not reached).
3. Compared and matching: `NpcStat.getLevel`, `PlayerTemplate`'s per-level tables, slot defences, female collision, safe fall and creation points (round 8), `CreatureTemplate`'s base defaults; `noSleepMode`, `passableDoor`, `hasSummoner` and `isChaos` have no reader in Java.

## 6. Terrain objects, FriendlyNpc, FriendlyMob, EventMonster

1. **M: a terrain object could be selected and talked to.** `TerrainObject.onAction` and `FlyTerrainObject.onAction` send `ActionFailed` and nothing else; only a GM's shift-click reaches `onActionShift`. The six templates are targetable and talkable by default, so the port selected them and opened `data/html/default/`. **F** in `handle_action`. Test `a_terrain_object_cannot_be_selected`.
2. **M: `FriendlyMob` runs no AI in the port.** Java's 5 quest pixies run `AttackableAI` (`isAggressive` true, but `Player.isAutoAttackable` refuses a FriendlyMob, so they only answer blows). Left: no script relies on them fighting back, and their attack think on a lawful player is not reached.
3. Compared and matching: `FriendlyNpc.addDamage`/`addDamageHate` (playable and friendly attackers ignored), `isAutoAttackable`, `getHtmlPath`; `EventMonster`'s flags have no setter call on the dist; `FlyTerrainObject.setFlying`.

## 7. Tasks and holders

1. **M: a `DIFF` MP reward paid fractions.** `MpRewardTask.calculateBaseValue` divides `int` by `int`: 53 over 10 ticks pays 5 a tick. The port paid 5.3. **F** `mp_reward::start`. Test `a_diff_mp_reward_pays_whole_points_a_tick`.
2. **J: `MpRewardTask.run` pays one tick short.** `if (--_count <= 0) cancel` counts down before paying, so N ticks pay N − 1. The port pays all N (J, fixed, unchanged; now documented).
3. **M: `CommandChannelTimer` expires the claim on a 10 s poll**, i.e. between the interval and the interval + 10 s; the port expires it at the interval. Left: the poll is a timer artifact. A script-set raid minion with no master counts for the loot claim in Java (`_isRaid && !isMinion()`); not on the dist.
4. **M: `ArrivedTask.broadcastInfo`.** Left: a client refresh with no state change.
5. **M: a route with `repeat` and no repeat style.** Java leaves the cursor past the end (the walker stands at its last node); the port ends the route. Left: no dist route has it.
6. Compared and matching: `WalkInfo.calculateNextNode` (random, go back, go first, teleport first, the `NO_REPEAT` turn), `ON_NPC_MOVE_ROUTE_FINISHED` at the arrival, `AggroInfo`'s sums and `checkHate`, `NotifyAITask` (the AI timings live in the think loop), the MP reward's receivers (killer, servitors, party in `AltPartyRange`).

## Behaviour changes other tests may see

- A raid or grand boss no longer random-walks; tests that waited for one to drift will not see it.
- A raid spawn near a player now sends a `PlaySound`; packet-count assertions around raid spawns gain one.
- A monster's good skill aimed at a player is refused at `start_cast`.
- `shares_clan_with` is one-sided.
- Script `deleteMe` on a leader removes its escort.
