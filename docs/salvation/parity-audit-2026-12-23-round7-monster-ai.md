# Parity audit 7: monster AI (core-ai batch B1)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug.
Outcome: **F** = fixed in this pass (with a test); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units covered: `ai/AttackableAI`, `ai/CreatureAI` (the parts an NPC runs), `ai/AbstractAI`, `ai/Action`, `ai/Intention`, `ai/DistrustAI`, `ai/FriendlyNpcAI`, `taskmanagers/AttackableThinkTaskManager`, `taskmanagers/RandomAnimationTaskManager`, `taskmanagers/CreatureSeeTaskManager`. `ai/DoorAI` is left to another agent.

## 1. Faction call (`AttackableAI.onActionAttacked`)

Java `AttackableAI.java:1300-1400` vs `game_loop/npc/ai/faction.rs:33-110`, called from `think.rs:616`.

1. **V: the call ran on every attack think, not on the blow.** In this revision the clan call is in `onActionAttacked`, so it fires when the mob is struck. The port ran it from `thinkAttack` once a second for as long as the fight lasted, so clan mates kept being pulled in by a fight long after the last blow, and a mob that was struck but had not thought yet called nobody. **F** `faction::faction_call_on_attacked`, called from `combat::npc_receive_damage` (every blow), the negative-skill path in `skills/cast/consequences.rs` and the Spoil/Sweep notifies in `skills/effects/gathering.rs`; the think no longer calls it. Test `the_faction_is_called_on_a_blow_not_on_a_think`.
2. **V: the call named the most-hated, not the striker.** Java recruits against `attacker`; the port used the caller's current target. **F** Test `the_call_names_the_striker_not_the_most_hated`.
3. **M: the attack-by gate.** Java calls only once the attacker is on `getAttackByList()`; an auto hit adds it in `NpcStatus.reduceHp`, after the notify, so the first melee blow calls nobody, while a player's negative skill adds the caster in `SkillCaster.callSkill` before the notify. **F** the damage tally (`AggroInfo.damage > 0`) stands for the list, and the skill path passes `just_listed`. Test `the_first_blow_calls_nobody_the_second_does`.
4. **M: no line of sight test.** Java recruits a mate for a playable attacker only if `GeoEngine.canSeeTarget(called, attacker)`; the script event (`ON_ATTACKABLE_FACTION_CALL`) is sent either way. **F**
5. **M: a summon attacker counted as a non-player.** Java tests `attacker.isPlayable()`: the 1-hate recruit applies to servitors and pets too, and only a non-playable attacker passes the caller's hate. **F** `helpers::is_playable`. The same in `faction_call_on_kill` (pets now included). **F**
6. **M: a recruited minion did not bring its pack.** Java's recruit goes through `notifyAction(AGGRESSION)` → `onActionAggression`, which for a minion asks the leader and the other minions to help. **F** `recruit_to_attack` calls `minions::on_assist` for monster recruits, and only switches intention/run when the recruit is not already attacking (Java adds hate either way).

## 2. Parameterized skills (`allowsParameterizedCast`)

Java `AttackableAI.java:1516-1599` (used at 732, 906, 918, 930, 942, 954) vs `game_loop/npc/cast.rs` `try_cast`.

1. **V: the gate was missing.** 1705 templates on this dist name skills in `Skill01_ID` … `Skill06_ID` parameters. Java casts such a skill from the AI ladder only through its slot's rules: with no `Skill0N_Probablity` it needs `Check_Dist`, `HighHP` or an attack hint (`AttackSplash`, `MainAttack`, `Target`), else it is never an AI pick; with one, `Rnd.get(10000) < probability`; then the 2D distance band and the caster or target HP above `HighHP`. The port cast them like any other skill. **F** `cast::allows_parameterized_cast`, on every rung but heal and buff (as Java). Tests `a_slotted_skill_without_a_probability_is_never_cast`, `a_slot_probability_gates_the_cast`, `a_slot_distance_band_gates_the_cast`, `a_slot_high_hp_gate_reads_the_caster`.
2. **M: SUICIDE ran in the wrong place.** Java runs the suicide block straight after the geodata gate (728), ahead of the crowd shuffle, the archer kite, the raid chaos and the moving/mage gate. The port ran it inside `try_cast` after those. **F** `cast::try_suicide`, called from `think_attack` after the line-of-sight gate. Tests `a_crowded_bomber_detonates_before_it_shuffles`, `suicide_skill_detonates_only_below_thirty_percent` (moved to `try_suicide`).

## 3. `thinkActive`

Java `AttackableAI.java:300-575` vs `game_loop/npc/ai/think.rs:143-395`, `perception.rs`.

1. **V: minions did not follow their leader.** Java's "Minions following leader" (501-560) keeps a minion within 200 of its leader (500 for a raid's escort), mirroring its run/walk, and heads for Java's point near it when farther; a minion has no spawn (`MinionList.initializeNpc`), so it never random-walks or walks home. The port gave minions the ordinary drift-home/random-walk, anchored on where they were placed. **F** `think::follow_leader`; a minion whose leader is dead stands. Test `a_minion_follows_its_leader_and_never_walks_home`.
2. **V: minions were leashed and timeout-teleported to a spawn of their own.** The AggroDistanceCheck leash (618) and the attack-timeout teleport (708) both need `npc.getSpawn()`. **F** `movement::leash_home_point` and the timeout path skip `MinionOf`. Test `a_minion_is_not_leashed_to_a_spawn_of_its_own`.
3. **V: aggressive monsters never aggroed summons.** Java's scan takes every `Playable` in range; a servitor or pet whose owner is out of range is attacked on its own (`Summon.isAutoAttackable` is the owner's answer). The port scanned players only, and `is_auto_attackable` had no summon case for an NPC attacker, so a mob could not even chase a summon out of reach. **F** `perception::summons_in_range_los` in the scan; `combat::target::is_auto_attackable` answers for a summon with its owner when the attacker is not playable. Test `an_aggressive_monster_aggros_a_summon_in_range`.
4. **V: no idle buff.** Java's random-walk roll (565) and a minion's 1-in-30 beside its leader (551) first offer the BUFF skills to `skillTargetReconsider(skill, true)`; one that finds a target ends the think. **F** `cast::try_idle_buff`. Test `the_random_walk_roll_casts_a_buff_first`.
5. **M: "chance to forget attackers" missing.** At full HP and MP, a mob with a non-empty attack-by list drops it on `Rnd.get(500) == 0` (474). **F** Test `an_idle_mob_at_full_health_may_forget_its_attackers`.
6. **M: `canReturnToSpawnPoint` gated only the walk home.** Java returns before the walk home, the minion follow and the random walk (481). **F** Test `a_mob_that_may_not_return_home_does_not_wander_either`.
7. **M: walkers walked home.** Java's return-home has `!npc.isWalker()` (488). **F** a `WalkState` NPC (and a caster, which `onIntentionMoveTo` refuses) does not drift home.
8. **M: guard assist.** `isAggressiveTowards` (145-155): a guard is drawn (10 hate) onto any player another guard within 500 is swinging at; a PK a guard takes also puts 10 hate on every other guard within 500 (434). Both missing. **F** `perception::guard_aggro_scan`. Tests `a_guard_joins_a_guard_swinging_at_a_player`, `a_pk_puts_ten_hate_on_the_guards_around`.
9. **M: the guard scan ignored the calm window.** Java's whole scan, guards included, sits inside `if (_globalAggro >= 0)` (320, 393). The port's guard scan ran from the first think. **F** Test `a_freshly_spawned_guard_waits_out_its_calm`; the other guard tests now clear the calm first.
10. **J: `ON_NPC_HATE` is fired with a null player for a summon** (the scan's `t.getActingPlayer()` path for the event uses the target cast to `Player`). The port asks the hook about the owner, the player Java means.

## 4. `thinkAttack`

Java `AttackableAI.java:600-1000` vs `game_loop/npc/ai/think.rs:465-700`, `tactics.rs`.

1. **V: the archer kite was undone by the next think.** Java retreats with `setIntention(MOVE_TO, …)` (811); `onEvtThink` has no MOVE_TO case, so the archer finishes the step back. The port issued a plain move with the intention still ATTACK, so the next think chased again. **F** `tactics::archer_backs_off` uses `set_move_to_intention`. Test `a_backing_archer_holds_a_move_to_intention`.
2. **M: no doubled reach while moving.** `if (npc.isMoving()) range *= 2;` (965). **F** Test `a_moving_mob_engages_at_twice_its_reach`.
3. **M: unseen target walked to from any distance.** Java walks towards a target it cannot see only when `calculateDistance3D < 6000` (718). **F** Test `an_unseen_target_is_walked_to_only_from_within_6000`.
4. **M: think on being attacked.** Java's `onIntentionAttack` after a first blow thinks at once; the port waits for the next 1 s think. Left: a re-entrant think from the damage path touches every caller of `npc_receive_damage`, too risky to add without a build.
5. **M: "do not leave a dead player" / `ATTACKABLES_CAMP_PLAYER_CORPSES`.** The port keeps no persistent NPC target distinct from the most-hated, so the corpse-camping branch has nothing to hold. Left (config default off on this dist).

## 5. Random animation (`RandomAnimationTaskManager`)

Java `taskmanagers/RandomAnimationTaskManager.java:61` vs `game_loop/npc/ai/mod.rs:205-220`.

1. **M: stunned NPCs played idle animations.** Java skips `hasBlockActions()`. **F** Test `a_stunned_npc_plays_no_idle_animation`.
2. **M: `isInCombat()` is the attack stance.** The port keeps the stance for players only, so the ATTACK intention stays the stand-in. Left.
3. **M: `Npc.hasRandomAnimation` tests `MAX_NPC_ANIMATION > 0` for every NPC;** the port tests the monster bound for an attackable. They differ only when exactly one of the two config keys is 0 (both are positive on this dist). Left.

## 6. Other units

1. **`CreatureSeeTaskManager`, M:** Java sweeps only NPCs in an active region; `quests/dispatch.rs` `handle_creature_see_sweep` sweeps all registered creatures. Left: about 34 fixture call sites in 20 test files rely on the sweep without a nearby player; the result differs only for NPCs nobody can see.
2. **`CreatureSeeTaskManager`, J:** Java keeps sweeping a dead creature; the port skips it (a corpse "seeing" players fires scripts on corpses). Kept.
3. **`AttackableAI.onEvtThink` / `CoreAiDisabled`, M:** Java's disabled core AI still runs `thinkActive`'s scan bookkeeping and the leash; the port's early return skips both. Left: every script that disables the AI expects a statue, and none relies on the leash meanwhile.
4. **`set_active`, M:** the port sets walking speed where Java's `setIntention(ACTIVE)` leaves the gait to `thinkActive`. Left: no visible difference (the next think sets it).
5. **`GUARD_ATTACK_AGGRO_MOB`, M:** config-gated guard-vs-aggressive-monster branch (default off). Left.
6. **J: summon killer NPE in `Attackable.doDie`** when the killer is a summon without an acting player. Not copied.

## Compared and found matching

- `AttackableThinkTaskManager`: 1 s think period, active-region gating, re-activation when a region wakes.
- `_globalAggro`: −10 at spawn, −25 on an emptied list, one step per think towards 0, both the scan and the most-hated decision gated.
- `checkHate` liveness/region test; `targetReconsider`; `checkTarget` (dead target, immobilised mob).
- Aggro scan conditions: silent move, fake death, spawn protection, `ChampionPassive`, `PASSIVE` flag, hidden GMs, line of sight, `ON_NPC_HATE`, `onAggroRangeEnter`.
- Attack timeout (1200 ticks of no fighting) and the spawn teleport conditions (monster, not in an instance, in combat or no player visible).
- AggroDistanceCheck leash (the port teleports rather than walks: pre-existing deliberate deviation, recorded in its module doc).
- Crowd shuffle (3 %), raid/grand/minion target chaos tiers, cast ladder order (heal with `(100 − hp) × 1.5` chance, buff, immobilize, COT, short 150, long, general), `hasSkillChance`, `checkSkillTarget`, `skillTargetReconsider` (faction-scoped deliberate deviation).
- `DistrustAI`: forced target, no hate/leash/faction/cast, back to ACTIVE on a dead target.
- `FriendlyNpcAI`: whole unit.
- Random animation timing (5–60 s, 6 s social throttle, ids 2–3, moving/dead skip).
- `CreatureSeeTaskManager` range (aggro range or `AltPartyRange`, 3D) and once-per-entry notification.
- `Action` and `Intention` enums (the port models the values the NPC AI uses).
- `AbstractAI` intention switching for NPCs (`setIntention` → `onIntention*`), follow task offsets.

## Not reached

- `CreatureAI` player-side handlers (`thinkCast`, `thinkPickUp`, `thinkInteract`, `onEvtArrived` for players) — player AI, outside this batch.
- `AbstractAI.clientStartAutoAttack`/`clientStopAutoAttack` broadcast details for NPC attack stance (the port keeps no NPC stance).
- Fake-player branches of `AttackableAI` (`isFakePlayer`): no fake players on this dist.
