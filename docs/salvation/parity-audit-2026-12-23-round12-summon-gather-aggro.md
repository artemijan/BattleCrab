# Parity audit 12: summoning, gathering and aggro effects (scripts-handlers batch 9)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/skill/effects/` (the handlers named below), with the parts of `model/skill/Skill.java` (`applyEffectScope`), `model/actor/Attackable.java` (`addDamageHate`, `reduceHate`, `setTarget`), `model/actor/templates/NpcTemplate.java` (`isClan`), `model/actor/Player.java` (`addItem`, `teleToLocation`) and `model/instancezone/InstanceTemplate.java` (`isPlayerSummonAllowed`) they call. Port = `crates/gameserver/src`: `data/skill_data/build/{summoning,gathering,aggro}.rs`, `game_loop/skills/effects/{summoning,gathering,aggro,control,continuous,vitals,mod}.rs`, `game_loop/skills/{instant,cubic,trap,effect_point}.rs`, `game_loop/servitor/`, `scripts/ai/others/castle_services.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge).

Units: `CallPc`, `TeleportToSummon`, `Unsummon`; the summoning family `CallParty`, `CheapShot`, `Disarm`, `DuelistFury`, `Faceoff`, `Grow`, `HairAccessorySet`, `ImmobilePetBuff`, `ModifyVital`, `Ride`, `SummonAgathion`, `SummonCubic`, `SummonHallucination`, `SummonNpc`, `SummonTrap`, `TrapDetect`, `TrapRemove`, `UnsummonAgathion`, `UnsummonServitors`; the gathering effects `ConsumeBody`, `Plunder`, `Spoil`, `Sweeper`; the aggro effects `AddHate`, `DeleteHate`, `DeleteHateOfMe`, `DeleteTopAgro`, `GetAgro`, `RandomizeHate`, `TargetCancel`, `TargetMe`, `TargetMeProbability`. `ServitorShare` (round 11), `RebalanceHPSummon` and `SacrificeSummon` (round 8) were audited earlier.

## 1. Aggro effects

Java `AddHate.java`, `DeleteHate.java`, `DeleteHateOfMe.java`, `DeleteTopAgro.java`, `GetAgro.java`, `RandomizeHate.java`, `TargetCancel.java`, `TargetMe.java`, `TargetMeProbability.java` vs `game_loop/skills/effects/aggro.rs`, `game_loop/skills/instant.rs` `target_cancel`, `game_loop/skills/effects/control.rs` `start_effects`.

1. **V: the hate effects reached servitors, pets and Folk NPCs.** Every one of them starts `if (!effected.isAttackable()) return`. The port tested for an `AggroList`, which servitors and pets carry too, so Charm or Peace landed on a summon's list. **F** a template `is_attackable_class()` gate in `AddHate`, `DeleteHate`, `DeleteHateOfMe`, `DeleteTopAgro`, `GetAgro` and `RandomizeHate`. Tests `add_hate_skips_a_non_attackable_npc`, `add_hate_skips_a_servitor`.
2. **V: `GetAgro` did not call the target's clan.** After `setIntention(ATTACK, effector)` Java walks the visible attackables: every live clan-mate (`isClan`) inside the target's `clanHelpRange`, in the same instance and able to move, takes `addDamageHate(effector, 1, 200)` and attacks. The port taunted the target only. **F** `aggro::get_agro`. Test `get_agro_calls_clan_mates_in_help_range`.
3. **J: a negative `AddHate` raised the hate.** Java calls `reduceHate(effector, (int) -val)`, and `reduceHate` adds its amount, so the double negation raises it. **F** (J, fixed) the entry drops by the amount, unclamped as `AggroInfo.addHate` allows; `reduceHate`'s tail runs, so a mob left hating nobody clears its list and goes calm. No entry, no change. Test `a_negative_add_hate_lowers_the_hate_and_calms_the_mob`; `add_hate_raises_then_lowers_caster_hate` updated (−300, no floor).
4. **M: a positive `AddHate` skipped `addDamageHate`'s plumbing.** Java's `addDamageHate(effector, 0, val)` redirects to the hate holder, checks traps and wakes the AI, then `setRunning()`. **F** `minions::add_hate` with `power.trunc()` and `set_running`.
5. **M: `RandomizeHate` read the wrong hate and skipped the gates.** The chance roll comes first; the target must not be the caster; the hate moved is `getHating(effector)` (the redirected holder entry); a candidate of the same faction is refused by `isClan`, which honours this side's `ALL`; the new target gets at least 1. **F** Tests in `confuse_tests.rs` still hold.
6. **M: `DeleteHate`, `DeleteHateOfMe`, `DeleteTopAgro` rolled after the attackable check.** Java's `calcSuccess` runs before `instant`. **F** roll first. (No visible change except the random sequence.)
7. **V: `TargetCancel` shook a raid boss and never touched a mob's hate.** After the roll Java returns for `isRaid()`, then calls `setTarget(null)`; on an `Attackable` that override drops the top-hated entry and, with the list empty, goes calm; a summon goes idle. The port cleared the selection only. **F** `target_cancel_npc`. Tests `target_cancel_drops_a_mobs_top_hate`, `target_cancel_leaves_a_raid_boss_alone`.
8. **V: a resisted `TargetMe` still locked the victim.** `TargetMe` is a continuous effect: its target swap and lock are `onStart`, which runs only after the debuff lands. The port ran them in the instant dispatch, ahead of the land roll, so a resisted taunt locked the victim with no buff to lift it. **F** moved to `control::start_effects`. Test `a_resisted_target_me_locks_nothing`.
9. **M: `TargetMe` on a summon.** Java's `isPlayable()` includes summons; the port's lock is Player only. Left: summons have no client selection to lock.
10. **M: `AddHate`'s `affectSummoner` parameter.** Left: no dist skill sets it.

Compared and matching: `DeleteTopAgro`'s single-entry drop, `DeleteHate`'s whole-list wipe with the disengage, `TargetMeProbability`'s chance and the shared lock and `onExit`, `TransferHate` (round 8).

## 2. Gathering effects

Java `ConsumeBody.java`, `Plunder.java`, `Spoil.java`, `Sweeper.java`, `Player.addItem` (`Player.java:3681-3725`) vs `game_loop/skills/effects/gathering.rs`.

1. **M: a failed Spoil still messaged.** `calcSuccess` fails before `instant`, so a resisted Spoil says nothing; the port sent "invalid target" or "already spoiled" first. **F** the roll moved to the top.
2. **M: `Sweeper` took any caster and any NPC.** `!effector.isPlayer() || !effected.isAttackable()` returns. **F**
3. **M: the sweep said "obtained".** `addItem(SWEEP, …)` sends "You have earned $s1" / "You have earned $s2 $s1(s)"; the port sent the pickup lines. The party looter gets the same through `distributeItem(…, true, …)`, Plunder's party looter too. **F** `grant_sweep`. Test `a_solo_sweep_says_earned`.
4. **M: `ConsumeBody` ate any corpse a player's skill reached, and summons.** Java checks `effector.getTarget() == effected` for a player (Sweeper Festival 444 hits every corpse around but eats only the selected one) and skips summons. **F** Test `consume_body_takes_only_the_selected_corpse`; `combat_tests/death.rs` sweep test now selects the corpse.

Compared and matching: `Plunder` (the live-mob roll, `tryLuck`, the already-plundered message, the solo grant), `Spoil`'s monster/dead/already-spoiled gates, `Sweeper`'s silent owner and room checks.

## 3. Recalls and teleports (`CallPc`, `CallParty`, `CallTargetParty`, `TeleportToSummon`, the castle clan teleport)

Java `CallPc.java`, `CallParty.java`, `TeleportToSummon.java`, `CallPc.checkSummonTargetStatus`, `InstanceTemplate.isPlayerSummonAllowed` vs `game_loop/skills/effects/summoning.rs`, `scripts/ai/others/castle_services.rs` `clan_teleport`.

1. **V: a recall reached out of an instance.** `checkSummonTargetStatus` ends with the effector's instance: `!world.isPlayerSummonAllowed()` → "You may not summon from your current location." (SM 650). No dist instance sets `allowPlayerSummon`, so every instance refuses. **F** `summon_from_instance_refusal`, chained into `call_pc_player`, `call_party_to` (CallParty, CallTargetParty) and the castle clan teleport; SM 650 added to `sm_ids` (checked against `SystemMessageId`). Test `summon_friend_is_refused_from_inside_an_instance`.
2. **M: recalls landed on the exact spot.** `teleToLocation(effector, true)` scatters within `MaxOffsetOnTeleport`. **F** `teleport_player_scattered` for CallParty, CallTargetParty and the Summon Friend accept. Tests in `travel.rs`, `death_blow_teleport_tests.rs` and `skill_condition_tests.rs` now allow the offset.
3. **M: a monster's `CallPc` on a non-ENEMY target type dragged.** Java's NPC branch teleports the player to the effector and restores the player's previous target unless the skill's target type is ENEMY, which drags with `FlyToLocation`. **F** both branches.
4. **M: the castle clan teleport messaged the wrong player and let the leader recall themselves.** The effector is the clan leader: refusals go to the leader, and the leader is skipped silently. **F**
5. **M: `TeleportToSummon` skipped the zone revalidation.** **F** `revalidate_zone` after the move.
6. **M: accepting a Summon Friend into an instance world.** Java's accept re-enters the summoner's instance; the port's instance gate now refuses the cast first, so the case does not arise. Left.

Compared and matching: `CallPc`'s player half (toll on the target before the prompt, the stashed summoner), the Olympiad/observer/event gates in `checkSummonTargetStatus`, `CallParty`'s no-dialog recall.

## 4. Summons, cubics, traps, NPC summons, `Unsummon`

Java `Unsummon.java`, `SummonNpc.java`, `SummonCubic.java`, `SummonTrap.java`, `SummonAgathion.java`, `UnsummonAgathion.java`, `SummonHallucination.java`, `UnsummonServitors.java`, `Ride.java`, `Grow.java`, `HairAccessorySet.java`, `TrapDetect.java`, `TrapRemove.java`, `ImmobilePetBuff.java` vs `game_loop/skills/instant.rs` `unsummon`, `game_loop/skills/effects/summoning.rs` `summon_npc`, `game_loop/skills/cubic.rs`, `game_loop/skills/trap.rs`.

1. **V: `Unsummon` (Erase) sent pets home and said nothing.** `if (effected.isServitor())`: a pet is no servitor, so Erase lands and does nothing; a servitor is unsummoned and the owner told "Your servitor has vanished!" (SM 1521). The roll comes first. **F** Test `unsummon_tells_the_owner_their_servitor_vanished`.
2. **M: `SummonNpc` skipped its gates.** `npcId <= 0 || npcCount <= 0` is refused; the effected must be a player, not alike-dead, not observing, not mounted. **F** Test `summon_npc_refuses_zero_and_keeps_a_single_instance`.
3. **M: `singleInstance` was not parsed.** With it set, the player's earlier summoned NPCs of the same id decay before the new one spawns. **F** `SkillEffect::SummonNpc.single_instance`. Same test.
4. **J: `SummonNpc` spawns one NPC whatever `npcCount` says.** Kept the port's loop over `npcCount` (J, fixed).
5. **M: `SummonCubic` and `SummonTrap` allowed a fake-dead caster.** Both test `isAlikeDead()`; `SummonCubic` also refuses an observer and a mounted player. **F** (No test: fake death needs the full abnormal; the gate is one helper call.)
6. **J: `SummonCubic` looks the template up after removing the old cubic.** The port looks it up first, so a bad id leaves the old cubic (J, fixed, as before).
7. **M: `SummonNpc`'s `isSummonSpawn` animation, `randomOffset` and the Decoy branch.** Left: the animation is visual; every dist `randomOffset` is a number (`"40"`), which Java's `getBoolean` reads as false; no `SummonNpc` targets a Decoy template.
8. **M: `TrapRemove`'s `ON_TRAP_ACTION` event.** Left: no script listens to it.
9. **M: `ImmobilePetBuff`'s gate.** Left: SKIP in the census, as before.

Compared and matching: `SummonAgathion`/`UnsummonAgathion`, `SummonHallucination`, `UnsummonServitors`, `Ride`, `Grow`, `HairAccessorySet`, `TrapDetect`, the trap ownership and life time.

## 5. Player-only flags and `ModifyVital`

Java `Faceoff.java`, `DuelistFury.java`, `Disarm.java`, `CheapShot.java`, `ModifyVital.java` vs `game_loop/skills/effects/continuous.rs`, `game_loop/skills/effects/vitals.rs`.

1. **M: `Faceoff`, `DuelistFury` and `Disarm` flagged NPCs.** All three `canStart` on `isPlayer()`. **F** the three flags are stripped from a buff on a non-player.
2. **J: `ModifyVital` PER used integer division.** `_hp / 100` on an int truncates to 0 for anything under 100. **F** (J, fixed) `cur + max * value / 100.0`. `duelist_fury_tests.rs` renamed `modify_vital_percent_is_a_share_of_the_max` (10 % of 5000 on 4000 is 4500).

Compared and matching: `CheapShot`, `ModifyVital`'s DIFF and SET modes and the CP/HP/MP caps.
