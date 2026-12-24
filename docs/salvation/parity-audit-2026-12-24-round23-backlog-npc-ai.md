# Parity audit 23: backlog, NPC/AI

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `ai/{PlayerAI,SummonAI,AttackableAI,CreatureAI,FriendlyNpcAI,DistrustAI}.java`, `taskmanagers/CreatureFollowTaskManager.java`, `handlers/actionhandlers/{PlayerAction,SummonAction,NpcAction,DecoyAction,SiegeFlagAction}.java`, `model/actor/{Npc,Attackable,Playable,Player,Summon}.java`, `model/actor/instance/{Doorman,Defender,Doppelganger,Decoy,FriendlyMob,Pet}.java`, `model/actor/status/PlayerStatus.java`, `model/actor/tasks/attackable/CommandChannelTimer.java`, `model/skill/SkillCaster.java`, `data/xml/NpcData.java` (the AI skill ladder), `managers/WalkingManager.java`, `managers/games/BlockCheckerManager.java`, `model/zone/type/{TeleportZone,WaterZone}.java`, `handlers/skill/effects/{Passive,Distrust,DeleteHate,DeleteHateOfMe,DeleteTopAgro}.java` and every effect handler's `getEffectType`, `scripts/ai/areas/HarnakUndergroundRuins/HurnakMobMsg.java`, `scripts/instances/KartiasLabyrinth/KartiaHelperElise.java`.
Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/combat/{intent,target,damage,duel,pvp,damage_message}.rs`, `game_loop/npc/ai/{mod,think,follow,friendly}.rs`, `game_loop/npc/{mod,walkers,doppelganger}.rs`, `game_loop/servitor/{ai,mod}.rs`, `game_loop/character/subclass.rs`, `game_loop/stats/regen.rs`, `game_loop/skills/{cast/consequences,effects/control}.rs`, `game_loop/quests/ctx_ai.rs`, `game_loop/party/command_channel.rs`, `game_loop/events/block_checker.rs`, `data/{npc_data,npc_ai_skills}.rs`, `model/{mod,npc}.rs`, `model/components/{summons,commerce}.rs`, `scheduler.rs`, `game_loop/tasks.rs`, `scripts/{harnak_ruins,kartia_helpers}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

The pass was built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round23_backlog_npc_ai_tests.rs`.

## Entries

1. **V** PlayerClick on a non-attackable player: Java sets FOLLOW. **F** New `PlayerIntent::Follow`. `combat::start_follow_intent` makes the same refusals as `PlayerAI.onIntentionFollow` (resting, all skills disabled, casting, movement disabled, no speed, dead, self), then `startFollow`. `player_follow_pass` runs on `CreatureFollowTaskManager`'s 1000 ms server grid: it does nothing within `rnd(50,100)` (3D), drops the intention past 3000 or when the target is gone, and re-aims otherwise. `target.rs` PlayerClick: the second click without shift on a non-attackable player sends ActionFailed and follows. Tests `a_second_click_on_a_peaceful_player_follows_him`, `a_follower_gives_up_past_three_thousand`.
2. **V** SummonClick on another player's summon: FOLLOW. **F** Same intention: ActionFailed, then follow (`target.rs`).
3. **V** NpcClick talk: `onRandomAnimation` on talk. **F** The note was stale: Folk do carry `NpcAi`. New `npc::ai::on_random_animation` (the 6 s `last_social_tick` throttle, then SocialAction) and `animate_on_talk` (`MaxNpcAnimation > 0` and the spawn's random-animation switch, `rnd(8)`) after the MoveToPawn of a talk. `random_animation_think` now uses the shared helper.
4. **M** Passive-stance sidestep timing. **F** `avoid_attack` now only marks the summon (`SummonAvoidPending`, Java's `_startAvoid`) and schedules `ScheduledTask::SummonAvoid` one tick (100 ms) later. `summon_avoid_run` repeats `SummonAI.run`'s guards: following, not attacking, no cast order, no pickup, not moving or dead or movement-disabled, has speed. It then rolls `rnd(-90,90)` and moves if geodata allows. The follow tick re-arms a pending flag. The "evaded blow" half is **C**: `Action.EVADED` is never notified anywhere in Java at this revision. The existing servitor tests were updated to advance one tick.
5. **M** Unsummon on a subclass change. **F** `Player.setActiveClass` unsummons the servitors (the pet is already handled) right after the class store; `subclass::set_active_class`.
6. **M** Think at once on being attacked. Left: an extra think right after the first blow uses up forced rolls in many combat fixtures. The change can't be checked here without running the suite; it is best done together with the fixtures.
7. **M** NPC `isInCombat` (attack stance). Left: it needs an NPC attack stance with AutoAttackStart/Stop and the NpcInfo flag. `NpcView.in_combat` reads `stance_until_tick > 0`, and the stance sweep is player-only. That is a network-writer change (`network/server_packets/npc.rs`) shared with the net slices.
8. **M** CreatureSeeTaskManager active regions. Left: the port has no region activity, and about 34 fixtures depend on the full sweep.
9. **M** CoreAiDisabled skips thinkActive. Left: Java still runs the scan, forgetting, returnHome, minion follow, random walk and the leash under `isCoreAIDisabled`. Porting that needs `think_active` split into its parts. Some of it (a script-driven mob wandering home) is arguably not intended in Java either.
10. **M** `set_active` sets walking. **F** Each caller was checked against Java. Two were `setIntention(ACTIVE)` with no `setWalking`, and now keep the gait (`set_active_intention`): `thinkAttack`'s "no most-hated" case, and `DistrustAI.thinkAttack`'s dead or missing target. The callers that match Java's `setWalking` + ACTIVE are unchanged: the attack timeout, `go_calm`, `DeleteHate`/`DeleteHateOfMe`/`DeleteTopAgro`, `Distrust.onExit`, `Passive.onStart` and `FriendlyNpcAI`'s lost target. The leash's walking is part of its documented teleport deviation (Java: MOVE_TO the spawn).
11. **M** `[A]` title ignores PASSIVE. Left: `ShowNpcAggression` is False on the dist, so it isn't visible. A fix needs an effect read in `NpcView`/the title writer, which is shared with the net slices.
12. **M** NPC setRunning: no run-speed guard and no NpcInfo resend. Left: there are 8 direct running flips and 6 ChangeMoveType sites, and every gait change would cost one extra NpcInfo broadcast. Best taken with the NpcInfo writer.
13. **M** NPC no-path fallbacks. Left: the Attackable 500-unit grid search, the straight move, dangerousFall and the water clip belong to the geodata move pipeline (`npc::ai::movement`). That is a change of its own, with a pathfinding cost per failed move.
14. **M** Not compared: `npc_ai_skills.rs`. **F** The ladder's order and scopes match `NpcData.parse`. The effect lists did not match: each `EffectType` was re-derived from the handlers' `getEffectType()`. DISPEL now covers DispelAll/DispelByCategory/DispelBySlotMyself. HEAL covers HealPercent and HpCpHeal, and drops HealOverTime (`NONE`). The attack group covers every PHYSICAL_ATTACK/HP_LINK/MAGICAL_ATTACK/DEATH_LINK/HP_DRAIN handler and drops VampiricAttack (`NONE`). MUTE is Mute only (PhysicalMute is `NONE`). DOT covers DamOverTimePercent and drops ManaDamOverTime (`NONE`).
15. **M** Duel defeat. **F** `duel_lethal_guard` adds `SkillsDisabled` to the loser (`disableAllSkills`). The regen tick skips a knocked-out duellist (`duel::knocked_out`, `stopHpMpRegeneration`). Both end at `setInDuel(0)` (`release_knocked_out` at the duel's end and when a party member leaves). `damage.rs`: the attacker of a defeated duellist gets ACTIVE. A player's intent is dropped, with ActionFailed; an NPC gets `set_active_intention`.
16. **M** Regen task phase. Left: a per-creature phase means sweeping every tick (or one scheduled task per creature) in place of the one 3 s pass. That is a performance trade-off, and regen tests are timed against the global tick.
17. **M** broadcastSay 1250. **C** The helpers mirror the Java overloads. The 3-arg callers with 1000 (TI folk, El, Plenos, Giant Soldiers through `say_nearby`) use `npc_say_within`. SelMahum's 1250 is the default. The custom FactionSystem isn't ported.
18. **M** Not audited: getCastle/getClanHall. **C** for `getCastle`/`getFort`: `zone_data::nearest_castle_at`/`nearest_fort_at` match, apart from a tie inside one unit (Java truncates to `long`). Left: `getClanHall`'s zone branch for 33360, because the port registers no ClanHallManager for it (line rewritten).
19. **M** Not audited: `Attackable.returnHome`. **F** The drift-home branch of `think_active` now does what `returnHome` does: walk, clear the aggro, MOVE_TO the spawn (an intention, where it used to be a plain move). The LairOfAntharas and SelMahumSquad scripts approximate it with `npc_move_to` and were not touched.
20. **M** Not audited: `Playable.checkIfPvP` and the rest of `doDie`. **C** `pvp::check_if_pvp` matches. Java returns true for `player == target`; the port returns false, but both callers bail out on a self-kill first, so it can't be reached. The `doDie` body (dead flag, target, abort, stop move, regen, Noblesse/ResurrectSpecial buff keep, Charm of Courage, buff strip, quest/instance death notices, `onPlayerKill`) maps onto `player_death::player_do_die`.
21. **M** DecoyClick. **F** A decoy passes the control-blocked gate, and clicking it (like a trap) only selects it.
22. **M** setReputation guard wake. Left: the port has no IDLE intention or region activity, so its guards always scan, which covers what the wake does. This goes with entries 8 and 40.
23. **M** SkillCaster ATTACKED notify for playables. **F** `consequences.rs`: a bad skill with no hate effect, aimed at a player or summon other than the caster, now reaches the owner-defence hooks. A player gets `servitor::defend_owner`. A summon in defend stance gets `all_servitors_defend`; otherwise it sidesteps.
24. **M** `Passive.onStart`. **F** New `SkillEffect::Passive` arm on start (not players, not raids, attackables only). It drops the target, sets walking and ACTIVE, and stops the NPC if it wasn't already ACTIVE.
25. **M** WalkingManager. **F** `onArrived`'s check: after the arrival notice, the walker goes on only if it is within 10 (2D) of the node. Otherwise it waits for the 10 s walk check, which sends it to the same node again. `startMoving` for an NPC whose intention isn't ACTIVE retries in 10 s (`ScheduledTask::WalkerStart`).
26. **M** NPC passive conditions. **C** Every NPC skill list on the dist was checked against the skill XML. No skill that an NPC template carries has `<passiveConditions>`, so the ungated fold gives Java's result.
27. **M** onAssist `isInCombat`. Left: same as 7.
28. **M** MinionRespawnTask revives the same object. Left: it needs dead minions kept as revivable objects past their decay. The object id is the only visible difference.
29. **M** `getPhysicalAttackAngle`. Left: the NPC multi-target auto-attack sweep it feeds isn't ported.
30. **M** FriendlyMob has no AI. **F** `NpcTemplate::runs_attackable_ai` (monster, guard or FriendlyMob) is what the spawn and the test path use for `attackable_ai`. Test `a_friendly_mob_runs_the_attackable_ai`.
31. **M** CommandChannelTimer's 10 s poll. **F** `RaidLootRights.claim_tick`. `loot_rights_cc` works out the poll (claim + 10 s × n) that first finds more than the interval since the last hit, and the claim stands until then. Test `the_loot_claim_lapses_on_the_ten_second_poll`.
32. **M** `Decoy.sendPacket`. Left: Java forwards whatever is sent to the decoy (a damage SM, mostly) to its owner. The port's send helpers address players only; forwarding needs a decoy hook in the shared send path.
33. **M** Doppelganger pvp flag and team. **F** for the flag: `pvp::update_pvp_flag` calls `doppelganger::sync_pvp_flag`, so the clones carry the summoner's flag live. Test `a_clone_carries_its_summoners_new_flag`. Left: the team (five team setters — duel, admin, block checker, arena, TvT — in other slices' files; line rewritten).
34. **M** Doppelganger 3-arg damage message. **C** Already ported (`damage_message::creature_received_damage`); the module note that said otherwise is corrected.
35. **M** NPC normal follow. **F** `follow.rs` re-aims at `next_follow_tick`, the next point of the server-wide 1000 ms grid, rather than start + 1 s.
36. **M** Player chase never pathfinds. Left: geodata pathfinding for the player chase, with its 2 s re-aim, costs a path search per re-aim. That is a move-pipeline change of its own.
37. **M** Summon `setImmobilized` follow memory. **F** `servitor::set_immobilized_follow` (with `SummonPreviousFollow`): immobilizing stores the follow state and stops following; releasing restores it. Called from `npc_set_immobilized` for a servitor.
38. **M** Pet `doRevive` `setRunning`; `Pet.getSkillLevel`. **C** for `setRunning`: the port's pets always run, and a dead pet is never walked. Left: `getSkillLevel`, which has no reader on the pet path and could only matter for OpCheckSkill on a pet under level 10 (line rewritten).
39. **M** TeleportZone and WaterZone for NPCs. Left: NPCs carry no `ZoneFlags`, and zone revalidation is player-only. Tracking it would cost a mask lookup per NPC move step.
40. **M** 2D regions; IDLE→ACTIVE wake. Left: a world-model change, with no IDLE in the port.
41. **M** QuestTimer on NPC decay, player-less and repeating. Left: re-keying `startQuestTimer` touches the quest runtime and every quest using it (the quests slice's files). The newer `ScriptTimers` already stop on decay.
42. **M** Quest timers keyed per player. Left: same as 41.
43. **M** Block-Carrying Girl respawn. **F** `block_checker::spawn_girl`/`on_girl_death`: a killed girl comes back at her spot 1 s later (`Spawn.setRespawnDelay(1)`) while her 9 s last. `CarryingGirlUnspawn` removes the living girl and leaves a corpse to its decay.
44. **M** Doorman auto-attackable to a monster; the SiegeFlag 100 height. **F** Doorman/FortDoorman join the merchant arm of `is_auto_attackable`. SiegeFlag shares TamedBeast's onAction (attack within 100 z if auto-attackable, else ActionFailed). Test `a_doorman_is_fair_game_for_a_monster`.
45. **M** Siege Defender `addDamageHate` and `useMagic` (J). Left: the port has no single `addDamageHate` entry to gate (hate is added at each source), and the zero-damage scan that the skip targets already leaves defenders out. The heal target is NPC cast targeting (`npc/cast.rs`).
46. **M** Kamaloka, Kartia, Elise. **F** Elise's heal list now takes `getCurrentHpPercent` as a whole number and skips a friend at 1% or less (`percent > 1`). **C** the Watchman's flight: `BOSS_CAN_ESCAPE` is never true in Java. Left: the Kamaloka minion killed by no player (the port's timer runs off `onKill`; nothing in the room fights the minions), and the Watchman's walk after a route's end (line rewritten).
47. **M** HurnakMobMsg's pending line. **F** The ATTACK timer says its line even when the Noctum/Krakia died meanwhile (Java's `onEvent` has no dead check). The timer still ends with the corpse's decay.

## Behaviour changes other tests may see

- Talk now broadcasts a SocialAction once the 6 s throttle allows it (world tick > 60).
- NPC follow re-aims sit on the 1 s grid, not start + 10 ticks.
- An NPC drifting home walks (ChangeMoveType), loses its aggro and holds a MoveTo intention.
- A defeated duellist holds `SkillsDisabled` until the duel ends, and regen skips them.
- A FriendlyMob gets `attackable_ai`, so it scans and hits back.
- A decoy click only selects.
- A subclass switch unsummons servitors.
- Walkers that stop short of a node wait 10 s before going on; an NPC whose route starts while it isn't ACTIVE starts 10 s later.
- `thinkAttack` with no target, and DistrustAI's lost target, keep their gait.
- NPC AI skill buckets changed for skills using the effects listed in 14.
- Raid loot claims last until the next 10 s poll past the interval.

## Left

- 6: think at once on being attacked (fixture rolls).
- 7, 27: NPC attack stance (`isInCombat`), with the NpcInfo/AutoAttack packets.
- 8, 22, 40: region activity, IDLE and the 2D regions.
- 9: CoreAiDisabled still running the thinkActive bookkeeping and the leash.
- 11: the `[A]` title against the PASSIVE effect.
- 12: NPC setRunning's speed guard and NpcInfo resend.
- 13: NPC no-path fallbacks.
- 16: regen task phase.
- 18: `getClanHall`'s 33360 branch.
- 28: MinionRespawnTask reusing the object.
- 29: `getPhysicalAttackAngle` and the multi-target sweep.
- 32: `Decoy.sendPacket` forwarding.
- 33: the Doppelganger's live team.
- 36: player chase pathfinding.
- 38: `Pet.getSkillLevel`.
- 39: TeleportZone/WaterZone for NPCs.
- 41, 42: QuestTimer decay, player-less and repeating timers, and keying.
- 45: Defender `addDamageHate` skip; `useMagic` heal target (J).
- 46: the Kamaloka minion with no killer; the Kartia Watchman's walk after the route.
- New: the AttackableAI leash sets MOVE_TO the spawn in Java; the port teleports (an existing documented deviation, seen again under 10).
- New: `Defender.addDamageHate` also ignores every hit from another `Defender` (`!(attacker instanceof Defender)`); part of 45.
- New: the LairOfAntharas and SelMahumSquad scripts send their mobs home with `npc_move_to`, not `returnHome` (no aggro clear, no walking).
