# Parity audit 2026-12-24: round 53 backlog, script HP-hit tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files (under `dist/game/data/scripts/`): `quests/Q10709_TheStolenSeed/Q10709_TheStolenSeed.java`, `quests/Q10791_TheManOfMystery/Q10791_TheManOfMystery.java`, `ai/bosses/Freya/IceQueensCastleBattle/IceQueensCastleBattle.java`, `ai/areas/TalkingIsland/YeSagiraGuards.java`, `ai/bosses/Istina/IstinaCavern.java`, `quests/Q00753_ReactingToACrisis/Q00753_ReactingToACrisis.java`, `handlers/chat/commands/admin/AdminKill.java`, `handlers/chat/commands/admin/AdminMenu.java`. Engine, for what the blow does: `model/actor/Attackable.java` (`reduceCurrentHp`, `addDamage`), `model/actor/instance/FriendlyNpc.java` (`addDamage`, `addDamageHate`), `ai/FriendlyNpcAI.java`, `ai/AttackableAI.java` (`_globalAggro`, `thinkActive`), `model/actor/Creature.java` (`isInvul`, `isHpBlocked`).

Port files (under `crates/gameserver/src/`): `scripts/quests/q10709_the_stolen_seed.rs`, `scripts/quests/q10791_the_man_of_mystery.rs`, `scripts/ai/bosses/freya/ice_queens_castle_battle.rs`, `scripts/ai/bosses/istina/istina_cavern.rs`, `scripts/quests/isle_of_souls_dailies.rs` (753), `game_loop/admin/vitals.rs` (`kill_creature`), `game_loop/admin/menu.rs` (`admin_kill_menu`). Compared, unchanged: `scripts/ai/areas/talking_island/talking_island_folk.rs` (Ye Sagira guards), `game_loop/quests/ctx_ai.rs` (`npc_reduce_current_hp`), `game_loop/combat/damage.rs` (`npc_receive_damage`'s friendly branch), `game_loop/npc/ai/friendly.rs`.

Tests: `game_loop/tests/round53_backlog_ai_tests.rs`; `game_loop/tests/isle_of_souls_tests.rs` (`q753_reacting_to_a_crisis`) now sets the caster's target. Built with `cargo clippy --all-targets`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Kept** a documented deviation stays, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## 1. M — Script HP-hit tail

> Script HP-hit tail: six scripts call `reduceCurrentHp` in Java but do something else in the port — Q10709 (add_damage_hate), Q10791 (attack desire only), IceQueensCastleBattle, YeSagiraGuards, IstinaCavern `REWARD_DAMAGE` (F229's direct kill), Q00753 Golem Generator; `//kill`'s invul clear/restore around the blow not re-compared (`AdminFlags` can sit on an NPC) — round52-backlog-ai §Left

What the blow does in Java, for the friendly cases: `FriendlyNpc.addDamage` passes a monster's blow to `Attackable.addDamage` — `notifyAction(ATTACKED)` (empty in `FriendlyNpcAI`), then `addDamageHate(attacker, 1, 100 / (level + 7))`; the invul flag set just before stops only the HP cut. The friendly then goes for the attacker from `AttackableAI.thinkActive` once its `_globalAggro` (−10 at spawn, one step a second; nothing resets it, since `onActionAttacked` is empty) reaches 0, so about ten seconds after it spawns. The port's `npc_receive_damage` and `friendly::think_active` already do exactly this, so the scripts only had to call `npc_reduce_current_hp`.

| Script | Java | Port before | Outcome |
|---|---|---|---|
| `Q10709_TheStolenSeed` `action` | `akum.reduceCurrentHp(1, embryo, null); embryo.reduceCurrentHp(1, akum, null)`, then both invul | `npc_add_damage_hate` 1/1 each way (no HP cut, no AI reaction) | **F**: two `npc_reduce_current_hp` blows. Both are `Monster`s: each loses 1 HP and turns on the other at once (the `onEvtAttacked` reflex). |
| `Q10791_TheManOfMystery` (fifth cocoon) | `kain.setInvul(true); kain.reduceCurrentHp(1, monster, null)` | `npc_attack_desire(kain, captain)` (attacks at once) | **F**: `npc_reduce_current_hp(kain, 1, captain)`. Kain (a `FriendlyNpc`) takes no HP, holds the captain's hate and goes for it on the think after his calm-after-spawn. |
| `IceQueensCastleBattle` `SPAWN_SUPPORT` | Jinia/Kegor invul, then `friend.reduceCurrentHp(1, freya, null); freya.reduceCurrentHp(1, friend, null)` | `npc_add_damage_hate(friend, freya, 0, 999)`, `npc_add_damage_hate(freya, friend, 0, 1)`, `npc_attack_desire(friend, freya)` | **F**: the two blows. F208 lists nothing here. Freya loses 2 HP (1 from each friend) and puts each on her list; her reflex keeps her target, as her most-hated is still a player. |
| `YeSagiraGuards` `GUARD_AGGRO` | `npc.reduceCurrentHp(1, monster, null)` on the invul guard | `npc_attack_desire(guard, monster)` | **Kept** (F254). `docs/PLAN_SALVATION.md` F254 names it: "the guards of the Ruins of Ye Sagira were set on a monster by a blow of its own that they are proof against"; round 20 rechecked it and kept the attack desire. |
| `IstinaCavern` `INSTANCE_FINISH_TIMER` | `istina.reduceCurrentHp(REWARD_DAMAGE, REWARD_PLAYER, null)`; `REWARD_DAMAGE` is the summed damage of the in-range dealers, `REWARD_PLAYER` the top one | `npc_do_die(istina, killer)` (F229's killer: the top dealer if still inside, else the first player inside) | **F**: `bind_istina` keeps the sum (`REWARD_DAMAGE` instance param) and the finish strikes her with it as that killer's blow. F229 stays as written: its killer fallback is kept, and if the blow leaves her standing (the sum is small because the dealers were out of range, or no one is left inside), `npc_do_die` follows. The blow now adds the sum to the killer's damage on her list, so the reward split favours him as in Java, and he hears the damage message. |
| `Q00753_ReactingToACrisis` `onSkillSee` | `if (!npc.isDead() && player.getTarget() == npc && skill == VACCINE) npc.reduceCurrentHp(maxHp * 0.5, player, null)` | already `npc_reduce_current_hp`, but checked `targets.contains(npc)` | **F**: asks for `ctx.player_target() == Some(npc)`, as Java does. The blow was already right (round 52's helper). |

**`//kill`.** `AdminKill.kill`: a non-player, non-champion target that `isInvul()` is `setInvul(false)`, struck for `maxHp + 1`, then `setInvul(true)`. The port struck without clearing, so an NPC with `npc.setInvul(true)` (on its `AdminFlags`) was floored by the invul (undying) and survived. **F**: `kill_creature` clears the flag for the blow and puts it back. **J, fixed**: Java tests `isInvul()`, which also holds while a creature teleports (and for a summon while its owner is spawn-protected), and restores with `setInvul(true)` whatever made it invul, so such a target left `//kill` invulnerable for good; the port clears and restores the flag alone. A champion keeps its flag (Java's champion branch has no clear). Also found: `AdminMenu.handleKill` (`//kill_menu`) has the same three blows with neither strip — no `stopAllEffects` on a player, no invul clear on an NPC — but the port ran `kill_creature` with `AdminKill`'s strips. **F**: `kill_creature` takes an `admin_kill` flag; `//kill_menu` passes `false`.

**Gameplay changes visible on the dist:**
- Q10709: the remembered Akum and Embryo each lose 1 HP at the start (they become invulnerable right after), and fight from their own reflex rather than a seeded hate list.
- Q10791: Kain van Halter joins the fight against the Needle Stakato Captain about ten seconds after he lands instead of at once.
- Freya stage 4: Jinia and Kegor go for Freya about ten seconds after they appear instead of at once, and with a hate of about 1 on her instead of 999, so a monster that hits them later can draw them off her. Freya loses 2 HP from the opening blows.
- Istina: the killing blow at the end is the summed damage of the in-range dealers, dealt as the top dealer's blow: he hears "$c1 has inflicted $s3 damage on $c2" and his share of the exp/sp and drop rights grows by that sum.
- Q753: the vaccine halves a Golem Generator only when it is the caster's current target.
- `//kill` kills a script-invulnerable NPC (Akum, Kain, Jinia, …) and leaves its flag set on the corpse; `//kill_menu` no longer strips a player's buffs and no longer kills an invulnerable NPC.

## Left

- Nothing from this line.
- Seen on the way, not compared: `IceQueensCastleBattle` calls `setCanReturnToSpawnPoint(false)` on Jinia and Kegor; the port does not, and `friendly.rs` has no return-to-spawn path to switch off, so it has no effect today.
