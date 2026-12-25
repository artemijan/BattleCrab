# Parity audit 2026-12-24: round 52 backlog, script reduceCurrentHp messages

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/actor/Creature.java` (`reduceCurrentHp` 3-arg and 7-arg, `sendDamageMessage`), `model/actor/Attackable.java` (`reduceCurrentHp` 7-arg), `model/actor/Player.java` (`reduceCurrentHp` 7-arg, `sendDamageMessage`), `model/actor/Summon.java` (`reduceCurrentHp` 3-arg, `sendDamageMessage`), `model/actor/instance/Doppelganger.java` (same pair), `Trap.java`, `model/cubic/Cubic.java` (`sendDamageMessage`). Every three-argument caller under `dist/game/data/scripts/` (`git grep reduceCurrentHp`): 20 AI/instance/quest scripts, `AdminKill`, `AdminMenu`, `OpenChest`; `DamOverTime`, `HpToOwner`, `Hp`, `HealPercent` use the 7-arg call.

Port files (under `crates/gameserver/src/`): `game_loop/quests/ctx_ai.rs` (`npc_reduce_current_hp`, new `npc_reduce_current_hp_by_skill`), `game_loop/combat/mod.rs` (`npc_receive_damage` re-export now test-only), `game_loop/admin/vitals.rs` (`kill_creature`), `scripts/instances/pailaka_devils_legacy.rs` (`blow_up`). Compared, unchanged: `game_loop/combat/damage.rs` (`apply_physical_damage`), `game_loop/combat/damage_message.rs`, `game_loop/skills/instant.rs` (`OpenChest`).

Tests: `game_loop/tests/round52_backlog_ai_tests.rs`. Built with `cargo clippy --all-targets`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## 1. M — Script reduceCurrentHp messages

> Script reduceCurrentHp messages: `ctx_ai::npc_reduce_current_hp` (a script's `npc.reduceCurrentHp(amount, attacker, null)`) sends neither the attacker's damage message nor the Summon/Doppelganger received-damage message that Java's 3-argument call sends — round51-backlog-ai §Left

**Java.** `reduceCurrentHp(amount, attacker, skill)` is `reduceCurrentHp(amount, attacker, skill, false, false, false, false)`; on an `Attackable` that is its override (loot rights, `addDamage(attacker, (int) value, skill)` which queues `onAttack` with this `skill`, raid curse, minion assist) then `Creature`'s: fake-death stand-up (players), `OnCreatureDamageDealt`/`OnCreatureDamageReceived` (terminate/override), `DAMAGE_LIMIT` (not for a GM attacker), PvP/PvE damage-taken stats, champion division or `status.reduceHp`, then `attacker.sendDamageMessage(this, skill, (int) amount, critical, false)` (each attacker kind's override; the Olympiad tally sits inside those overrides). After `super`, `Summon` and `Doppelganger` tell their owner `C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2` with the amount handed in, unless dead or HP-blocked (`Summon` also unless the owner is in Duelist Fury against an attacker without Face Off). `SiegeFlag`'s 3-arg override warns the clan after `super`.

**Port before.** `npc_reduce_current_hp` called `npc_receive_damage` (the `Attackable` + `Creature` hit up to the HP cut) and then `siege_flag_was_hit`. Missing: the attacker's `sendDamageMessage` and its Olympiad tally, and the `overload` received-damage line. Also missing, found on the way: the call's own `skill` (null). The port carries the skill of a hit to `onAttack` on `world.quest_attack_skill`, set around a skill hit; a script answering a skill hit from `onAttack` and calling `reduceCurrentHp(…, null)` ran its nested `onAttack` with the outer skill still set. `FaeronTrainingGrounds` (halve a Ratel on a skill hit) then heard its own blow as another skill hit and struck again, recursively, killing the Ratel from script 1 alone.

**Fix.** `npc_reduce_current_hp` now runs `apply_physical_damage` — the port's whole `Creature.reduceCurrentHp` (the hit, the damage message with the Olympiad tally, the `SiegeFlag` warning, which it already sent from there; the separate call is gone, so the warning still goes once) — with `DamageHit { overload: true }`, and swaps `world.quest_attack_skill` to `None` for the call, restoring the outer value after. `npc_reduce_current_hp_by_skill(npc, amount, attacker, (id, level))` is the same with a skill (`DamageHit::SKILL`, its `skill_id`, `magic` from the skill data, and `quest_attack_skill = Some(id)`), used by Pailaka's powder keg (`monster.reduceCurrentHp(500 + getRandom(0, 200), npc, BOOM.getSkill())`, skill 5714). **F**.

**Every script-facing helper, compared:**

| Helper / caller | Java | Port now | Outcome |
|---|---|---|---|
| `ctx_ai::npc_reduce_current_hp` (Wastelands, Museum Dungeon, Story of Freya, Evil Incubator, Q10537, Lindvior ×2, Pailaka Rune Castle, Labyrinth of Belis ×2, Dark Water Dragon, Antharas nest (BalthusAntharas), Faeron Training Grounds) | 3-arg, `skill == null` | `apply_physical_damage`, `overload`, skill cleared | **F** |
| `ctx_ai::npc_reduce_current_hp_by_skill` (Pailaka Devil's Legacy keg) | 3-arg with `BOOM` | as above with skill 5714 | **F** (was skill-less) |
| `admin::vitals::kill_creature` (`//kill`, `AdminKill`/`AdminMenu`) | 3-arg, `skill == null` | `apply_physical_damage`, was without `overload` | **F**: `overload` set (a summon or clone kept alive by an undying floor tells its owner) |
| `skills::instant` `OpenChest` | 3-arg with the skill | `apply_physical_damage` with `SKILL` + `overload` | **C** |
| `Hp`/`HealPercent` negative, `DamOverTime`, `HpToOwner` | 7-arg | 7-arg analogs (no `overload`) | **C** (not the 3-arg call) |

**Gameplay changes visible on the dist:**
- A player credited with a script's blow now hears "$c1 has inflicted $s3 damage on $c2" (with its damage popup): Faeron Training Grounds' Ratel halving (each of the two scripts' halves), and Pailaka Devil's Legacy's keg blast when it kills (F245 credits the killing blast to the shooter; Java's attacker is the keg, which sends nothing — a consequence of the kept F245).
- An NPC-on-NPC script blow (every other caller) sends nothing new: an NPC attacker's `sendDamageMessage` is empty, and no caller strikes a summon or clone.
- Faeron's Ratel on a skill hit: before, script 1 struck recursively until the Ratel died; now each of the two registered scripts (`FaeronTrainingGrounds1`/`2`, both on Ratel, as in Java) strikes once, which in sum also kills it, as in Java.
- The keg blast's damage events and any `onAttack` see skill 5714.

## Left

- Scripts whose Java calls `reduceCurrentHp` but whose port does something else (not this helper, outside this slice): `Q10709_TheStolenSeed` (port `npc_add_damage_hate` 1/1 each way instead of the 1-damage blows), `Q10791_TheManOfMystery` (`kain.reduceCurrentHp(1, monster, null)` replaced by an attack desire), `IceQueensCastleBattle` (Jinia/Kegor vs Freya 1-damage blows), `YeSagiraGuards` (guard's 1-damage blow on a monster every 10 s), `IstinaCavern` (`REWARD_DAMAGE` blow, replaced by F229's direct kill), `Q00753_ReactingToACrisis` (`npc.reduceCurrentHp(dmg, player, null)` on the Golem Generator). Each should be re-read against its Java and moved onto `npc_reduce_current_hp` where it differs.
- `AdminKill`'s invul clear/restore around an NPC's blow: the port's doc says NPCs carry no invul flag, but `AdminFlags { invul }` can sit on an NPC (round 51's tests put one there); not re-compared.
