# Parity audit 2026-12-24: round 50 backlog, isAutoAttackable class tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/actor/Npc.java` (`isAutoAttackable`, `canBeAttacked`), `model/actor/Attackable.java` (`canBeAttacked`, `isAttackable`), `model/actor/Tower.java`, `model/actor/Creature.java` (`isInvul`, `getTeam`), `model/actor/Summon.java` (`getTeam`), `model/undergroundColiseum/UCTeam.java` (`spawnTower`), `model/undergroundColiseum/UCArena.java` (`startFight`), and every class under `model/actor/instance/` that overrides `isAutoAttackable`, `canBeAttacked` or `isAttackable`: `Artefact`, `Block`, `CommissionManager`, `Decoy`, `Defender`, `Door`, `Doorman`, `Doppelganger`, `Fence`, `FortCommander`, `FriendlyMob`, `FriendlyNpc`, `Guard`, `Merchant`, `Monster`, `SiegeFlag`, `StaticObject`, `TamedBeast`, `Teleporter`, `Trap`, `UCTower`, `VillageMaster`, `Warehouse`. Datapack: `stats/npcs/35000-35099.xml` (35062 "Headquarters" is typed `Monster`), the `type=` census of `stats/npcs/*.xml`.

Port files (under `crates/gameserver/src/`): `game_loop/combat/target.rs` (`is_auto_attackable`, `npc_can_be_attacked`; `ANSWERS_A_SUMMON_ITSELF` removed), `game_loop/siege/battlefield.rs` (new `is_siege_flag`, `siege_tower_can_be_attacked`; `attackable_siege_flag` rewritten), `game_loop/siege/mod.rs` (exports), `game_loop/events/underground_coliseum.rs` (`tower_attackable` replaced by `is_tower` and `tower_refuses_hit`), `game_loop/combat/damage.rs` (`npc_receive_damage`'s UC tower gate).

Tests: `game_loop/tests/round50_backlog_ai_tests.rs`; `game_loop/tests/arena_event_tests.rs` (`a_wiped_team_without_a_tower_loses_the_coliseum`) updated to the new tower answer. Built with `cargo clippy --all-targets -D warnings`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## 1. M — isAutoAttackable class tail

> `VillageMaster.isAutoAttackable` is true for any monster attacker (the port's monster list lacks village masters, so monster skills skip all 121); `UCTower.isAutoAttackable` is `return true` (the port opens it only to the other team); `SiegeFlag.isAutoAttackable` is `!isInvul()` (the port answers siege in progress) — round49-backlog-ai §Left

**a. VillageMaster.** `if (attacker.isMonster()) return true; return super.isAutoAttackable(attacker);`, the same shape as `Merchant`, `Warehouse`, `Doorman` and `CommissionManager`. `VillageMaster` joins the type list of the port's monster arm. **F**.

**b. UCTower.** `isAutoAttackable` and `canBeAttacked` are both `return true`. The team test lives in its `reduceCurrentHp` override: `if (attacker.getTeam() == getTeam()) return;`. The tower's `getTeam()` is its team's colour (BLUE for index 1, RED otherwise); an attacker's is its own `_team` (a player's is set in `UCArena.startFight`, NONE otherwise), a summon's is its owner's (`Summon.getTeam`), a clone's its summoner's (`Doppelganger.getTeam`), a symbol's its owner's (`EffectPoint.getTeam`). The port folded that test into `is_auto_attackable` and answered it from the Coliseum fighter record. Now `is_auto_attackable` answers true for a tower of a running arena (`underground_coliseum::is_tower`), and `npc_receive_damage` returns at once when `tower_refuses_hit` finds the attacker on the tower's team, read from `Player::team` / `Npc::team` as above. `npc_can_be_attacked` answers true for `UCTower` (it answered `AltAttackableNpcs`). **F**.

**c. SiegeFlag.** `isAutoAttackable` and `canBeAttacked` are `!isInvul()`, for any attacker; the constructor calls `setInvul(false)`, and no script sets a flag invulnerable, so only the GM `//invul` on a flag (and `_isTeleporting`, which a flag never is) closes it. The port answered "its siege is in progress" at the end of `is_auto_attackable`, so the flag's `Monster` template (35062) answered first: a monster attacker was refused by the monster-vs-monster arm, and an `Attackable` attacker went down the hate leg. `is_auto_attackable` now opens with the flag (`siege::is_siege_flag`, a flag registered on any siege) and answers `attackable_siege_flag` = `!is_invul`. `npc_can_be_attacked` asks the same, ahead of the `Attackable` class answer the `Monster` type gave it. A flag lives only while its siege runs (`removeFlags` at the end, the port's `spawned_npcs` cleanup), so the siege test itself never mattered. **F**.

**d. The sweep.** Every class under `model/actor/instance/` that overrides `isAutoAttackable`, `canBeAttacked` or `isAttackable`, against the port's answer for that NPC type:

| Class | Java | Port before | Outcome |
|---|---|---|---|
| `Artefact` | `isAutoAttackable` false, `canBeAttacked` false | false for players and summons, but an `Attackable` attacker went down the hate leg | **F**: early `return false` |
| `Block` | a player only from inside a match; anyone else true | `block_attackable_by` | **C** |
| `CommissionManager` | monster → true, else `super` | monster arm | **C** |
| `Decoy` | its owner's answer | `decoy::owner_of` → owner | **C** |
| `Defender` | not playable → false; in an active siege zone, a player not defending this field → true; never `super` | `attackable_siege_guard` ORed after `Npc`'s hate leg, so a monster or guard that hated a siege guard found it open | **F**: early arm, `attackable_siege_guard` only |
| `Door` | not playable → false; `_isAttackableDoor` → true; no `showHp` → false; active siege, not the owner clan | `siege::attackable_door` | **C**, with the port's extra "while it stands" on a script-attackable door (Left) |
| `Doorman` | monster → true, else `super` | monster arm (`Doorman`, `FortDoorman`) | **C** |
| `Doppelganger` | its summoner's answer, else `super` | `doppelganger::owner_of` → owner, else the generic path | **C** |
| `Fence` | false | not an NPC; no template, so false | **C** |
| `FortCommander` | a player of a non-defender clan while its fort's siege runs; never `super` | as `Defender`, after the hate leg | **F**: early arm |
| `FriendlyMob` | a player → reputation < 0; else `super` | a player got `_isAutoAttackable` (false) | **F**: player arm |
| `FriendlyNpc` | `_isAutoAttackable && !playable && !FriendlyNpc`; `isAttackable()` false | the friendly arm (no script calls `setAutoAttackable` on one) | **C**; its `isAttackable()` false is kept as J, see below |
| `Guard` | monster (not fake) → true; faction leg; else `super` | guard arm | **C** |
| `Merchant` (and `Fisherman`, `PetManager`, `FortLogistics`, `FortManager`) | monster → true, else `super` | monster arm via `is_merchant` | **C** |
| `Monster` | fake-player arm; `GuardAttackAggroMob`; monster → `isFakePlayer`; not playable / `isAttackable` / trap / `EffectPoint` → false; `super` | as Java, but `super`'s `!isTargetable()` was asked of an `Attackable` attacker only | **F**: `isTargetable` now closes the `_isAutoAttackable` leg too |
| `SiegeFlag` | `!isInvul()` both | see c | **F** |
| `StaticObject` | false | not an NPC; false | **C** |
| `TamedBeast` | `!_isFreyaBeast` | false (every tamed beast Salvation makes is a Freya beast) | **C** |
| `Teleporter` | `attacker.isMonster() \|\| super` | monster arm via `is_merchant` | **C** |
| `Trap` | `!canBeSeen(attacker)` | `trap::can_be_seen` | **C** |
| `UCTower` | true both | see b | **F** |
| `VillageMaster` | monster → true, else `super` | see a | **F** |
| `Warehouse` | monster → true, else `super` | monster arm | **C** |

And the non-instance overrides these reach: `Tower.isAutoAttackable` (a player of a registered attacker clan while the castle's siege runs, never `super`) went the same way as `Defender` — `attackable_siege_tower` ORed after the hate leg — and now answers alone, **F**. `Tower.canBeAttacked` is "its castle's siege is in progress", for anyone; the port answered false, so a defender's (or any non-attacker's) Ctrl-attack on a control or flame tower was refused. Now `siege_tower_can_be_attacked`, **F**. `Npc.canBeAttacked` (`AltAttackableNpcs`) and `Attackable.canBeAttacked` (true) **C**.

With the five classes that answer without `super` now answering before the summon arm, the summon arm's exclusion list (`ANSWERS_A_SUMMON_ITSELF` and the inline flag scan) is gone; the answers are unchanged for a summon (towers, artefacts, defenders and commanders refuse it outside the cases their own checks allow; a flag takes it).

`Monster.isAutoAttackable`'s "Anything considers monsters friendly except Players, Attackables (Guards, Friendly NPC), Traps and EffectPoints" tests `attacker.isAttackable()`, which `FriendlyNpc` overrides to false; read literally, a friendly NPC finds no monster open, and in `Npc.isAutoAttackable` it gets `_isAutoAttackable` instead of its hate. The comment names Friendly NPC as an exception, and the port lets the `Attackable` class (friendly NPCs included) through: **J, fixed** (marked in `target.rs`; the behaviour was already the port's).

Gameplay changes visible on the dist:
- A monster's offensive and `NOT_FRIEND` area skills now take a village master (121 NPCs); like the other folk, it takes no HP (`FolkStatus`).
- A Coliseum tower is open to anyone's click and skills: a fighter of its own team auto-attacks it on a click, and an area skill sweeps it, but the hit does nothing. A monster or an outsider now harms it.
- An HQ flag is open to monsters (their offensive and area skills) and to guards and other `Attackable` NPCs without hate; an HQ flag under a GM's `//invul` is shut to everyone, Ctrl-attack included.
- A guard, monster or friendly NPC that hates a siege guard, fortress commander, siege tower or artefact no longer finds it open (their offensive skills and `checkTarget`).
- A defender (or anyone not of an attacking clan) may now Ctrl-attack a control or flame tower while its siege runs; Ctrl-attack on a UC tower is allowed whatever `AltAttackableNpcs`.
- A player with negative reputation attacks one of the five `FriendlyMob` NPCs on a click, and his area skills sweep them up.
- A player's area or offensive skill no longer takes an untargetable monster (template `targetable="false"` or an untargetable effect/flag).

## Left

- `UCTower.reduceCurrentHp` overrides all of `Creature.reduceCurrentHp`: no damage events, no hate or AI reaction, no invul/HP-block test, no damage message, and `doDie` once the hit reaches the current HP. The port runs only the team gate and then the generic NPC path (events, hate, HP cut, damage message). Not compared further this round.
- `Door.isAutoAttackable`: `_isAttackableDoor` → true at once; the port's `attackable_door` adds "while it stands" (`current_hp > 0`). The callers' own dead checks were not audited, so it was left.
