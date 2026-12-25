# Parity audit 2026-12-24: round 51 backlog, UCTower and Door damage tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/actor/Creature.java` (`reduceCurrentHp`, `doAttack`, `doDie`, `onFirstHitTimeUp`, `isHpBlocked`, `isInvul`), `model/actor/Attackable.java` (`reduceCurrentHp`), `model/actor/Summon.java` (`reduceCurrentHp` 3-arg), `model/actor/status/CreatureStatus.java` (`reduceHp`, `setCurrentHp`), `NpcStatus.java`, `FolkStatus.java`, `DoorStatus.java`, `SiegeFlagStatus.java`, and every class under `model/actor/instance/` that overrides `reduceCurrentHp` or `initCharStatus`: `Artefact`, `Door`, `Doppelganger`, `SiegeFlag`, `UCTower`, `Folk`, `StaticObject`. Callers of the three-argument `reduceCurrentHp` (`git grep`): scripts, `AdminKill`, `AdminMenu`, `OpenChest`, `Summon`'s damage transfer.

Port files (under `crates/gameserver/src/`): `game_loop/combat/damage.rs` (`npc_receive_damage`, new `uc_tower_reduce_current_hp`, `apply_physical_damage`), `game_loop/combat/intent.rs` (`apply_door_damage`), `game_loop/combat/attack.rs` (`handle_attack_hit`'s door branch), `game_loop/siege/doors.rs` (`attackable_door`), `game_loop/siege/battlefield.rs` (`siege_flag_was_hit` doc), `game_loop/quests/ctx_ai.rs` (`npc_reduce_current_hp`).

Tests: `game_loop/tests/round51_backlog_ai_tests.rs`; `game_loop/tests/seed_of_destruction_tests.rs` (`the_fortress_door_is_broken_down`) updated to the new door answer. Built with `cargo clippy --all-targets -D warnings`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## 1. M — UCTower/Door damage tail

> UCTower/Door damage tail: the rest of `UCTower.reduceCurrentHp` (Java skips damage events, hate, the HP-block check and the damage message, and kills directly; the port runs the team gate then the generic NPC path); `Door.isAutoAttackable` for a script-attackable door answers true at once in Java, the port adds `current_hp > 0` — round50-backlog-ai §Left

**a. UCTower.reduceCurrentHp.** The whole body: `if (attacker.getTeam() == getTeam()) return; if (amountValue < getCurrentHp()) getStatus().setCurrentHp(getCurrentHp() - amountValue); else doDie(attacker);`. Nothing of `Creature.reduceCurrentHp` runs: no fake-death stand-up, no damage events, no `DAMAGE_LIMIT` cap, no PvP/PvE damage-taken stats, no champion division, no `status.reduceHp` (so no HP-block/invul, GM `canGiveDamage`, undying floor, `stopEffectsOnDamage`, stun or Real Target break, duel interrupt or attack-by list), no `sendDamageMessage`. And since `UCTower` is a `Folk`, not an `Attackable`, no `addDamage`, hate, faction call, AI reaction or `OnAttackableAttack`. `setCurrentHp` refuses the dead and broadcasts the status update when `(int) oldHp != newHp`; `doDie` sets HP 0 and dead. The death line is `amount >= currentHp`, not the generic `< 0.5`.

The port now sends a tower hit to `uc_tower_reduce_current_hp` at the top of `npc_receive_damage` (after the existing dead check, which both of Java's branches imply) and returns `None`, so `apply_physical_damage` sends no damage message and adds no Olympiad damage. The amount is the raw one handed in. **F**.

**b. Door.isAutoAttackable, script-attackable door.** Java: `if (!attacker.isPlayable()) return false; if (_isAttackableDoor) return true;`. The port answered `current_hp > 0` there. The callers:

- `combat::target::is_auto_attackable` (click, `MyTargetSelected` colour, the skill target handlers, area scopes, auto-play, next-action): the scopes skip a breached door themselves (`attack.rs`'s area-swing scan, `affect.rs` `creature_dead`); `Enemy`/`EnemyOnly` test `target_state`'s dead flag first; the click goes to `player_attack_think`, which stops on `target_is_dead` (Java's `checkTargetLostOrDead`). `EnemyNot` now refuses a broken script door, as Java's does.
- `skills/cast/target.rs` `Artillery`: tests `door.current_hp > 0` itself (Java's `!targetDoor.isDead()`).
- `intent.rs` `do_door_swing`: reached only from `player_attack_think` past its dead check.
- `attack.rs` `handle_attack_hit`'s door branch: **no dead check**. Java's `onFirstHitTimeUp` (and the dual-hit pair) drops the hit when `target.isDead()`. Without it the hit on a gate broken since the swing began called the guards and sent the damage message; that was already so for a siege gate, whose branch of `attackable_door` never tested HP. Added `target_is_dead` there.

With that, `attackable_door` answers `true` at once, as Java. **F**.

**c. The sweep.** Every `reduceCurrentHp` and status override under `model/actor/instance/` against the port's damage path:

| Class | Java | Port before | Outcome |
|---|---|---|---|
| `Artefact` | both overloads empty | the generic NPC path (unreachable from a fight, since it is never auto-attackable or force-attackable, but a script's `reduceCurrentHp` or `//kill` would cut its HP) | **F**: `npc_receive_damage` returns at once, no message |
| `Door` (7-arg) | a wall outside an instance: only a `SIEGE_WEAPON` servitor's hit goes on, every other returns before `super` | `wall_refuses`, but the refused hit still got the damage message; the round-17 note "as Java's attack path sends it" is wrong: `sendDamageMessage`'s only callers are `Creature.reduceCurrentHp` and three skill effects | **F**: no message |
| `Door` (`DoorStatus` = `CreatureStatus.reduceHp`) | dead → nothing; `isHpBlocked` (a GM `//invul`; DoT aside) → nothing; a GM without `canGiveDamage` → nothing; the message still goes | `damage_door` had the dead and undying legs, not the HP-block or GM ones | **F**: both gates in `apply_door_damage` |
| `Doppelganger` (3-arg) | after `super`, its player summoner hears `C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2` unless dead or HP-blocked | `DamageHit::overload` → `creature_received_damage` | **C** |
| `SiegeFlag` (3-arg) | after `super`, while its siege runs and `_canTalk`, the clan hears `YOUR_BASE_IS_BEING_ATTACKED`, then 20 s quiet | warned on every hit, from the top of `npc_receive_damage`, ahead of the damage events and the HP cut | **J, fixed** (kept on every hit: Java overrides only the 3-arg overload, which no fight calls, so a camp never warns in a siege); moved after the hit and its damage message (`apply_physical_damage`), as the override orders it, and added to the script `npc_reduce_current_hp` (the literal 3-arg call). Marked in `battlefield.rs` |
| `SiegeFlag` (`SiegeFlagStatus`) | advanced HQ: `value / 2` then `value` (1.5x) | half (plan F16, J fixed) | **C** (earlier J) |
| `UCTower` | see a | team gate, then generic | **F** |
| `Folk` (`FolkStatus`) | `reduceHp` empty | `has_folk_status` → `blocked` | **C** |
| `StaticObject` (`StaticObjectStatus`) | not a combat target in the port | no damage path | **C** |
| `Defender`, `FortCommander`, `GrandBoss`, `RaidBoss`, `Monster`, `Guard`, `ControlTower`, `FlameTower`, `Chest`, `Trap`, `Decoy`, `Pet`, `Servitor`, the folk subclasses | no `reduceCurrentHp` override (their damage tails are `addDamage`/`addDamageHate`/`doDie` overrides, compared in earlier rounds) | — | **C** (nothing to compare) |

Outside `instance/`, `Summon`'s 3-arg override is the same pattern as `Doppelganger`'s (`overload`, **C**); `Attackable`'s 7-arg override (loot rights, `addDamage`, raid curse, minion assist, `super`) is the order `npc_receive_damage` already documents, not re-read line by line.

Gameplay changes visible on the dist:
- A Coliseum tower hit by the enemy now loses exactly the raw hit: no damage message to the attacker, no cap or damage-taken stats, no `//invul` protection, no hate or aggro, no damage events or quest `onAttack`; a hit just short of its HP leaves a sliver (no `< 0.5` death), and a hit at least equal to its HP fells it.
- A script's or `//kill`'s hit on an artefact does nothing (it used to cut its HP).
- A player's hit on a castle wall no longer sends him "You hit for S1 damage".
- A siege gate under a GM's `//invul`, or struck by a GM whose access level gives no damage, keeps its HP.
- An HQ camp's "Your base is being attacked" now follows the hit's damage message (it came first); scripts that call `reduceCurrentHp` on a camp warn too.
- A swing that lands on a gate (siege or script) broken since the swing began does nothing: no damage message, no call to the guards.
- A broken script door (Seed of Destruction's fortress gate) is still auto-attackable: its target colour stays red and a heal (`EnemyNot`) on it is refused; attacks and skills stop on it as on any dead target.

## Left

- `ctx_ai::npc_reduce_current_hp` (scripts' `npc.reduceCurrentHp(amount, attacker, null)`) calls `npc_receive_damage` only, so the script hit sends no `sendDamageMessage` and no `overload` message, where Java's 3-arg call runs the whole `Creature.reduceCurrentHp` (message included). Not an `instance/` override; outside this slice.
