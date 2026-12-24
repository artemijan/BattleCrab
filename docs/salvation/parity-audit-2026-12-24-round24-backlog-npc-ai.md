# Parity audit 24: backlog, NPC/AI

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `ai/{AbstractAI,CreatureAI,AttackableAI}.java`, `model/actor/{Creature,Npc,Attackable}.java`, `model/actor/instance/{Monster,Defender,Doppelganger,Decoy,Pet}.java`, `model/actor/stat/{CreatureStat,NpcStat}.java`, `model/actor/holders/npc/MinionList.java`, `model/World.java`, `model/zone/type/{TeleportZone,WaterZone}.java`, `model/script/{Quest,QuestTimer}.java`, `taskmanagers/CreatureSeeTaskManager.java`, `handlers/skill/conditions/{OpCheckSkill,OpCheckSkillList,OpSkillAcquire}SkillCondition.java`, `scripts/ai/areas/DragonValley/LairOfAntharas.java`, `scripts/ai/areas/SelMahumTrainingGrounds/SelMahumSquad.java`, `scripts/instances/KartiasLabyrinth/KartiasLabyrinth.java`, `scripts/quests/{Q00192,Q00457,Q00500,Q10537}*.java`, `scripts/ai/others/{ArenaManager,TrainingCamp}.java`, `zones/teleportzones.xml`.
Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/combat/{damage,attack,mod}.rs`, `game_loop/npc/ai/{mod,think,movement}.rs`, `game_loop/npc/{minions,doppelganger,decoy}.rs`, `game_loop/helpers/send.rs`, `game_loop/siege/battlefield.rs`, `game_loop/space/{zones,visibility}.rs`, `game_loop/skills/conditions.rs`, `game_loop/quests/{ctx_ai,ctx_npc,dispatch}.rs`, `game_loop/clans/hall_auction.rs`, `model/{npc,components/space,components/social}.rs`, `network/server_packets/npc.rs`, `scripts/{area_monsters,sel_mahum,primeval_isle,kamaloka,kartias_labyrinth,q00500_brothers_bound_in_chains}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

The pass was built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round24_backlog_npc_ai_tests.rs`.

## Entries

1. **M** Being attacked should make an NPC think at once. **F** `npc_receive_damage` and `npc_wake_on_attacked` now set ATTACK only when the core AI is on (`if (!me.isCoreAIDisabled())`), and when the intention was not ATTACK they think inside the blow (`npc::ai::on_npc_attacked_think`, with `onActionThink`'s region gate). The run flip's ChangeMoveType goes out first, as `setRunning` does in Java. Java also re-thinks when the most-hated is not the AI's target; the monster AI here keeps no target (it reads the most-hated every think), so that half is not repeated. Test `a_struck_mob_thinks_at_once_and_draws`.
2. **M** NPC `isInCombat`. **F** The attack stance was already modelled (`AttackState.auto_attacking`, `has_attack_stance`). What was missing was its start on being struck: `CreatureAI.onActionAttacked` → `clientStartAutoAttack` now runs at the end of the attacked reflex (after the minion call, as in Java). `random_animation_think` reads the stance in place of the ATTACK intention.
3. **M** CreatureSeeTaskManager active regions. **F** `handle_creature_see_sweep` skips a watcher whose region is not active (`updateSeenCreatures`' `areNeighborsActive`), using `npc::ai::region_active` (now `pub(crate)`), unless `GridsAlwaysOn`. Seeing a player already needed the player in the 3×3 block, so only NPC-sees-NPC with no player around changes.
4. **M** CoreAiDisabled. **F** `think` no longer returns early for the monster AI. `thinkActive` runs as in Java (scan, forgetting, returnHome, minion follow, random walk) and only the attack order is skipped (`hated != null && !isCoreAIDisabled()`). `thinkAttack` runs the leash and then returns. The friendly and summon AIs keep the early return. Tests `a_struck_mob_with_its_core_ai_off_does_not_attack`, `a_mob_with_its_core_ai_off_still_walks_home`.
5. **M** `[A]` title and PASSIVE. **F** `NpcView.pacified` (the PASSIVE effect flag read off `Buffs` in `NpcView::of`); `npc_title` takes it and drops `[A]` as `Monster.isAggressive()` does. Test `a_pacified_monster_loses_its_aggressive_mark`.
6. **M** NPC `setRunning`. **F** `npc::ai::set_running`/`set_walking` share `set_gait`, which is `Creature.setRunning(boolean)` for an NPC: on a change, ChangeMoveType only when the run speed is not 0, then each viewer gets its NpcInfo again (`introduce_npc`, which sends ServerObjectInfo for a speedless NPC). A summon's `broadcastStatusUpdate` is not repeated. The direct flips in `damage.rs` (both reflexes), `think.rs` (the scan's attack order) and `primeval_isle.rs` now go through it.
7. **M** NPC no-path fallbacks. Left: the 500-unit grid search, the straight move, dangerousFall, the control-blocked gate and the water clip all sit in the geodata move pipeline (`Creature.moveToLocation`). Porting them is a move-pipeline change of its own, with a path search per failed move.
8. **M** Regen task phase. Left: the port has no single `setCurrentHp`. Starting a per-NPC regen task on the first HP loss needs a hook at every HP/MP write, and a per-NPC task (or a per-tick sweep) in place of the one 3 s pass. That is a performance trade-off.
9. **M** `Npc.getClanHall` for 33360. **C** Already ported: `clans::hall_auction::hall_of_npc` looks up the ClanHallZone around the Provisional Hall Manager, then falls back to `getClanHallByNpcId`.
10. **M** setReputation guard wake. **C** Java wakes IDLE guards around a player who turns PK. The port has no IDLE intention. Guards around that player are in an active region (the player is in it), so they think and scan anyway.
11. **M** `MinionList.onAssist` `isInCombat`. **F** `minions::on_assist` reads `has_attack_stance` for the leader and for each minion.
12. **M** MinionRespawnTask reuses the minion object. Left: dead minions would have to be kept as revivable objects past their decay. The object id is the only visible difference. The aggro hand-over is already ported.
13. **M** `NpcStat.getPhysicalAttackAngle` and the multi-target sweep. **C** Already ported (round 23): `combat::attack::sweep_targets` runs for any attacker with `ATTACK_COUNT_MAX > 1`, and `sweep_radius_angle` gives an NPC 40 and its template's attack width (0 for a summon, as `CreatureStat`).
14. **M** `Decoy.sendPacket`. **F** `helpers::send_to_player`: a packet sent to a decoy goes to its owner's client. The cost is one component probe, on the no-client path only.
15. **M** Doppelganger team. **F** `NpcView.team` is the summoner's team for a doppelganger, read live (NONE without a summoner), and the stored team elsewhere. The clone no longer copies it at the summon. Test `a_clone_shows_its_summoners_current_team`.
16. **M** Player chase pathfinding. Left: geodata pathfinding for the player chase, with its 2 s re-aim, costs a path search per re-aim. That is a move-pipeline change.
17. **M** `Pet.getSkillLevel`. **F** `skills::conditions::knows_skill` (used by OpCheckSkill, OpCheckSkillList and OpSkillAcquire): a pet under level 10 answers 0 for a known skill (`level > 70 ? 7 + (level − 70) / 5 : level / 10`).
18. **M** TeleportZone and WaterZone for NPCs. **C** TeleportZone: every one of the 36 zones on the dist has `targetClass="Player"`, so no NPC is ever affected. **F** WaterZone: new `space::zones::revalidate_npc_zone` with an `NpcZoneCheck` component (`_lastZoneValidateLocation` + the water state). It runs for each moving NPC past `MaxDriftRange` of movement out of combat (100 in it), and forced on arrival. Entering or leaving water resends the NpcInfo. The first check after a spawn only records the state.
19. **M** 2D regions; IDLE→ACTIVE wake. **C** for the wake: the port has no IDLE intention, and a region a player enters is active at once. Left: the z layers (`Z_REGION_SIZE` 2000). That is a world-model change that reaches every visibility query (line rewritten).
20. **M** QuestTimer on NPC decay; player-less and repeating timers. **F** for the decay: `QuestTimerSeqs` keeps `(seq, npc)`. A timer whose NPC is gone does not fire, and its name is free again (`Npc.onDecay` → `stopQuestTimers`). The default-NPC call sites were checked against Java. Q00500's buff timer passes `null` in Java and now passes 0. Q00192, Q00457, ArenaManager and TrainingCamp's first timer pass the NPC, as they do in Java. Left: player-less and repeating QuestTimers (line rewritten). Test `a_quest_timer_dies_with_its_npc`.
21. **M** Quest timers keyed per player `(quest, name)`, not `(name, npc, player)`. Left: re-keying changes what `cancel_quest_timer` means at each call site, so every caller needs a check against Java. That belongs with the quests slice.
22. **M** Siege Defender `addDamageHate` and `useMagic`. **F** New `siege::defender_refuses_hate`: from a defender of the field during the siege, a zero-damage touch of at most 1 hate is refused (`siegeState == 2 && isRegisteredOnThisSiegeField`). `npc_wake_on_attacked`'s `(0, 1)` is gated by it. **C** for `useMagic` (the J item): `Defender.useMagic` is unreachable at this revision. Only the Queen Ant nurses call `useMagic`, so nothing to port.
23. **M** Kamaloka and Kartia. **F** Kamaloka: the first-room respawn moved from `onKill` to `on_creature_death` on the eight first-room minion ids, so a minion killed by no player comes back too. The shaman check stays in `onKill`. **F** Kartia: `on_route_finished` now also sets `setRandomWalking(true)`. With no one in sight, the idle think walks the monster back to its spawn, as Java's does.
24. **M** AttackableAI leash teleports home. Left: this is the operator-requested snap-back (documented in `npc_leash_return_home`). Moving to Java's MOVE_TO walk needs the user's decision.
25. **M** `Defender.addDamageHate` ignores every hit from another Defender. **F** `defender_refuses_hate` refuses a Defender attacker outright. `npc_receive_damage` treats such a hit like a friendly's ignored blow (no hate, no damage tally, no reflex), and `npc_wake_on_attacked` adds no hate. Test `a_defender_takes_no_hate_from_a_defender`.
26. **M** LairOfAntharas and SelMahumSquad `returnHome`. **F** New `QuestCtx::npc_return_home` (`clearAggroList` + MOVE_TO the spawn, gait unchanged). LairOfAntharas' CHECK_HOME uses it. The port's added `setWalking` is gone, because `returnHome` doesn't walk. SelMahum's GOES_HOME (`return_from_fire`) uses it with Java's dead check.

## Behaviour changes other tests may see

- A struck mob (and one woken by a bad skill) thinks inside the blow. It may swing, chase or cast at once, which can use up forced rolls earlier than before.
- A struck attackable broadcasts AutoAttackStart on the first blow and is `isInCombat` from then on. The minion assist's "already fighting" test reads that stance. The leader's first-blow 1 hate is now skipped while the leader's stance stands, including after the fight (up to 15 s).
- Every NPC gait change also broadcasts an NpcInfo (ServerObjectInfo per viewer for a speedless NPC). A speedless NPC sends no ChangeMoveType.
- A CoreAiDisabled mob no longer takes the ATTACK intention from a hit. Its idle think now runs: it scans (and raises `onAggroRangeEnter`), walks home past `MaxDriftRange`, follows its leader and random-walks.
- `npc_wake_on_attacked` runs the minion assist after the intention change, not before.
- The creature-see sweep skips watchers with no player in their 3×3 block (unless `GridsAlwaysOn`).
- A moving NPC that enters or leaves water re-broadcasts its NpcInfo.
- LairOfAntharas mobs returning home keep their gait.
- A pet under level 10 fails OpCheckSkill/OpCheckSkillList/OpSkillAcquire for its skills.
- Quest timers bound to an NPC that has decayed don't fire.

## Left

- 7: NPC no-path fallbacks (geodata move pipeline).
- 8: regen task phase (no single HP write hook; performance).
- 12: MinionRespawnTask reusing the object.
- 16: player chase pathfinding.
- 19: the 2000-unit z layers of the world regions.
- 20: player-less and repeating QuestTimers.
- 21: QuestTimer keying `(name, npc, player)`.
- 24: the leash's MOVE_TO walk (operator-requested snap-back; user decision).
- New: Java's re-think when a struck mob's most-hated is not its AI target. The monster AI keeps no target, so this needs `AbstractAI._target` for monsters (entry 1).
- New: `bosses::common::in_combat` and `npc::area::npc_in_combat` still treat a non-empty hate list as `isInCombat`, and their comments say an NPC enters stance only when it swings. Now that a blow starts the stance, they could read `has_attack_stance` (bosses and area slices).
- New: `npc_wake_on_attacked` adds the `(0, 1)` hate on every wake. Java adds it only when the attacker is not already in the aggro list (`if (!me.isInAggroList(attacker))`).
- New: a Defender struck by another Defender skips the whole reflex. In Java the ATTACK intention, the run and the stance still happen, though with no hate the next think goes back to ACTIVE.
