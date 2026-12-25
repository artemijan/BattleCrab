# Parity audit 2026-12-24: round 48 backlog, Attackable tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `ai/AttackableAI.java` (`thinkActive`, `thinkAttack`, `setTarget`), `ai/AbstractAI.java`, `ai/CreatureAI.java` (`onActionForgetObject`, `onIntentionActive`), `ai/DistrustAI.java`, `ai/FriendlyNpcAI.java`, `model/actor/Attackable.java` (`setTarget`, `returnHome`, `getHating`), `model/actor/Creature.java` (`teleToLocation`, `doDie`, `startFakeDeath`, `isInsideRadius2D`), `model/actor/Npc.java` (`isAutoAttackable`, `isInMyClan`), `model/actor/instance/Monster.java`, `Guard.java`, `Defender.java`, `FortCommander.java`, `FriendlyMob.java`, `Merchant.java`, `Teleporter.java`, `VillageMaster.java` (`isAutoAttackable`), `model/actor/templates/NpcTemplate.java` (`isChaos`, `isClan`), `model/World.java` (`removeVisibleObject`, `switchRegion`), `model/WorldObject.java` (`setTargetable`), `model/WorldRegion.java` (`switchAI`), `config/PlayerConfig.java` (`FAKE_DEATH_UNTARGET`), `dist/.../handlers/skill/effects/{BlockTarget,DisableTargeting,Distrust,Hide,Passive,TargetCancel,Untargetable}.java`, every `setTarget(null)` under `java/` and `dist/game/data/scripts/`.

Port files (under `crates/gameserver/src/`): `game_loop/npc/ai/hate.rs` (`on_forget_object`, new `clear_target`, `release_npc_target_holders`, `npcs_forget_object`; `get_hating` split into `weigh_hate` / `hating`), `game_loop/npc/ai/think.rs` (`think_active`'s walk home, `random_walk_move`), `game_loop/npc/ai/mod.rs` (`switch_ai_off`), `game_loop/npc/ai/perception.rs` (`guard_mob_scan`), `game_loop/npc/cast.rs` (`try_idle_buff`), `game_loop/npc/mod.rs` (`withdraw_npc`, `relocate_npc`), `game_loop/space/visibility.rs` (`update_npc_region`), `game_loop/combat/target.rs` (`is_auto_attackable`, new `in_my_clan`), `game_loop/skills/effects/control.rs` (`passive_start`, `disable_targeting_start`, `untargetable_start`, `distrust_exit`, `hide_start`, `fake_death`), `game_loop/skills/instant.rs` (`target_cancel_npc`), `game_loop/quests/ctx_ai.rs` (`npc_set_targetable`), `game_loop/admin/effects.rs` (`admin_settargetable`), `config/character.rs` (field note).

Tests: `game_loop/tests/round48_backlog_ai_tests.rs`; adjusted `global_aggro_tests.rs`, `round12_summon_effect_tests.rs`, `hide_tests.rs`, `round47_backlog_tail_tests.rs` (see entry 1). Built with `cargo clippy --all-targets`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** Attackable tail: the living-target leg of the walk-home skip (Java skips the return for a live, visible `_target`) needs `NpcAi.target` cleared wherever Java clears `_target` (forget-object, idle buffs) first; `is_auto_attackable` answers open for any monster a guard or other non-monster Attackable asks about (Java: `!isInMyClan && (chaos || hating>0)`); `isInMyClan` not modelled in `guard_mob_scan` — round47-backlog-tail §Left.
   **F.**

   **Where Java clears an `Attackable`'s `_target`.** `AttackableAI.setTarget` writes the actor's own `_target`, so every `setTarget(null)` on the NPC is `Attackable.setTarget(null)`: nothing while `isDead()`; else the target's aggro entry is removed; if the list is then empty, `setGlobalAggro(-25)`, `setWalking()` (not for a fake player), `clearAggroList()`; and in every case `setIntention(ACTIVE)`. That is now one function, `hate::clear_target` (other NPCs just let go). The sites:
   - `World.removeVisibleObject` / `switchRegion`, both legs (`FORGET_OBJECT` → `CreatureAI.onActionForgetObject`'s `if (target == object) setTarget(null)`, then the world's own `getTarget() == wo` check). `on_forget_object` now compares `NpcAi.target`, not the most hated (the stand-in from before round 47). New legs: an NPC mover leaving its target's block and NPCs losing sight of an NPC mover (`update_npc_region`); NPCs around an NPC that leaves the world (`withdraw_npc`, so corpse decay and despawn) or teleports (`relocate_npc`'s `decayMe`). The player legs (`update_region`, `on_leave_world`, which a player teleport goes through) already called it.
   - `Creature.teleToLocation`: the teleported NPC's own `setTarget(null)` (`relocate_npc`, before its `decayMe` aggro clear). This includes the attack-timeout teleport home, so such a mob now also starts the −25 calm, as in Java.
   - `WorldRegion.switchAI(false)`: `switch_ai_off` uses `clear_target`.
   - `WorldObject.setTargetable(false)`: the NPC holders are now released too (`npc_set_targetable`, and `//settargetable`, which released no one before), each with `abortAttack` / `abortCast`.
   - `Creature.startFakeDeath`'s `FAKE_DEATH_UNTARGET` sweep (players and NPCs around). It is behind the key, which reads False on the dist (`True ` with a trailing space), so it is inert there.
   - Skill effects: `Untargetable` (NPC holders: aggro entry now removed too), `DisableTargeting` and `Passive` on an NPC, `Distrust.onExit`, `TargetCancel` (now the AI target's entry, not the most hated's). `Hide` already ran `clearAggroList` then `setTarget(null)`. Its watcher filter loses the most-hated stand-in and keeps `target == player`. `BlockTarget` is used by no dist skill and is not ported.
   - `CreatureAI.onActionFakeDeath` and `Creature.doDie`: for an `Attackable` the first never runs (`startFakeDeath` is players only). The second is a no-op, because `setDead(true)` comes first and `Attackable.setTarget` returns while dead. The port leaves the dead NPC's target alone, which matches.
   - `DistrustAI.thinkAttack` with a dead forced target, `FriendlyNpcAI.thinkCast`'s lost cast target, and the script `setTarget(null)`s (Beleth, Queen Ant, Balthus, Tauti, Q457, Minigame): no port path keeps a target there to clear, so there is nothing to do. `onIntentionActive` / `IDLE` and `returnHome` do not clear `_target` in Java (C).

   **Idle buffs.** `thinkActive`'s random-walk branch runs `setTarget(target)` ahead of `npc.doCast(sk)` whether the cast starts or not. `try_idle_buff` now sets `NpcAi.target` there; before, only a cast that started set it.

   **The walk-home leg.** The walk home now needs `getTarget() == null || getTarget().isInvisible() || (player && !ATTACKABLES_CAMP_PLAYER_CORPSES && alikeDead)`. Any other target keeps the mob past its drift radius. An id no longer in the world counts as no target (Java's forget would have cleared it). Such a mob still reaches the random-walk roll. Java's random walk from outside the drift circle (`isInsideRadius2D`, strict) heads for the spawn point itself, not an offset around it. `random_walk_move` was never reached from out there before, and now does the same.

   **`Npc.isAutoAttackable` for an `Attackable` asker.** `Monster.isAutoAttackable` runs its fake-player arm, then the `GuardAttackAggroMob` arm, then `if (attacker.isMonster()) return attacker.isFakePlayer()`, then the bystander refusal, then `super`. `Npc.isAutoAttackable` for an `Attackable` attacker: `!isTargetable()` → false, `isInMyClan(attacker)` → false, `isChaos()` → true, else `getHating(this) > 0`. The template's `_isAutoAttackable` is never read there. `is_auto_attackable`'s tail now does exactly this:
   - The monster-attacker and bystander arms apply only to a monster target, as in `Monster`. Before, a monster asking about any NPC without an override was refused.
   - An `Attackable` attacker (template `is_attackable_class`, not a summon) gets the clan/hate rule for every NPC target that falls through to `Npc`.
   - `isInMyClan` is the new `target::in_my_clan` (the target's template `is_clan` of the attacker's clans).
   - `isChaos` is set by no template on the dist, so the port does not parse it.
   - The hate read is `hate::hating`, `getHating`'s value without its write-back.
   `guard_mob_scan` now asks `is_auto_attackable` (guard arm, clan, hate) instead of its own copy. So a hated, non-aggressive monster sharing the guard's NPC clan is not taken. The key is off on the dist.

   **Gameplay changes on the dist:**
   - A mob past its drift radius whose AI target is a living, visible creature no longer walks home. Typical cases: the player it gave up on at the attack timeout when it did not teleport home (players about, its stance over), or the creature it last buffed. On a random-walk roll it heads back to its spawn point instead.
   - A guard, a friendly NPC or another non-monster `Attackable` no longer takes a monster it does not hate, or one in its own NPC clan, as an auto-attack target: its offensive skills, `checkTarget` / `targetReconsider`, area hits.
   - A monster may now take a non-monster NPC with no override (`Folk`, `FriendlyMob`, …) that it hates.
   - An NPC that walks out of its target's block, or whose target NPC walks out, decays or teleports away, drops that target: aggro entry removed, and the −25 calm if the list empties.
   - A teleported mob (including the attack-timeout teleport home) drops its target the same way, so it now also starts the −25 calm when the target was its only aggro entry.
   - A mob whose target walks out of its block forgets only if that is its AI target. A hated player it has not turned on keeps the grudge (before, the most hated was dropped).
   - `TargetCancel` on a mob drops the AI target's entry rather than the most hated's. `Untargetable`, `DisableTargeting`, `Passive` and `Distrust`'s end now also remove the target's aggro entry, with the calm on an emptied list.
   - `npc.setTargetable(false)` and `//settargetable` now release NPC holders too, and `//settargetable` releases players as well.
   - A region going dark sets the calm on its attackables whose list was empty after the target's removal (`switch_ai_off`).

   **Existing tests adjusted:**
   - These seeded aggro without an AI target and expected a forget or `TargetCancel` to act on the most hated: `global_aggro_tests::{a_mob_whose_only_target_leaves_the_block_stands_down_for_25s, a_logout_mid_fight_also_stands_the_mob_down, a_second_attacker_on_the_list_keeps_the_mob_engaged}`, `round12_summon_effect_tests::target_cancel_drops_a_mobs_top_hate`, `hide_tests::hide_makes_the_player_invisible_and_shakes_off_watchers`. Each now sets `NpcAi.target`.
   - `round47_backlog_tail_tests::a_guard_hunts_aggressive_monsters_only_with_the_key` asserted the unhated monster open to the guard with the key off. It now expects `on`.

   New tests: `a_living_visible_target_keeps_a_drifted_mob_from_walking_home`, `a_target_gone_from_the_world_does_not_hold_the_mob`, `a_hated_player_who_is_not_the_target_is_no_forget`, `a_mob_walking_out_of_its_targets_block_forgets_it`, `a_despawned_target_is_forgotten_by_the_npc_holding_it`, `a_teleported_mob_drops_its_target_and_calms`, `a_guard_may_attack_only_a_monster_it_hates_outside_its_clan`, `a_guards_scan_spares_a_hated_monster_of_its_clan`.

## Left

- `CreatureAI.onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)` is not run at an NPC's AI. Its `canAbortCast` gate needs `getTarget() == null`, so it fires only for an NPC with no AI target whose cast aims at the leaver. That is rare, and the port's NPC cast keeps the target.
- `thinkActive`'s minion branch casts every idle buff that finds a target (no `return` in that loop), each with its `setTarget`. The port's `follow_leader` → `try_idle_buff` stops at the first.
- Java's `Spawn.respawnNpc` reuses the dead object, and `Attackable.setTarget` returns while dead, so a respawned mob still holds its old `_target`. The port's respawn starts from a fresh `NpcAi`. This is not observable except through the walk-home leg of a mob that drifts out without first fighting, which cannot happen.
- `Npc.isAutoAttackable`'s `attacker.isSummon()` → true for a summon asking about any NPC. The port still answers the template's flag there (outside this line).
- `getHating`'s write-back (striking a hidden / unspawned target off the list) does not run when the question comes through `is_auto_attackable`, which holds only `&World`. The next `getHating` in the think does it.
