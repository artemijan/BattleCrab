# Parity audit 2026-12-24: round 45 backlog, guard and aggro tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`.

Java files: `model/actor/instance/Guard.java` (`isAutoAttackable`, `onAction`), `model/actor/Player.java` (`isAutoAttackable`, `_isGood`/`_isEvil`, `restore`, `storeCharBase`), `config/custom/FactionSystemConfig.java`, `dist/game/config/Custom/FactionSystem.ini`, `dist/game/data/scripts/custom/FactionSystem/FactionSystem.java`, `dist/game/data/stats/npcs/custom/gve_factions.xml`, `model/actor/templates/NpcTemplate.java` (`isClan(String…)`), `data/xml/NpcData.java` (`getClanId`), `model/skill/SkillCaster.java` (`callSkill`), `dist/game/data/scripts/ai/bosses/Orfen/Orfen.java` (`onSkillSee`), `ai/AttackableAI.java` (`isAggressiveTowards`), `config/NpcConfig.java`, `model/zone/type/NoPvPZone.java`.

Port files (under `crates/gameserver/src/`): `config/custom_misc.rs` (the four `FactionSystem.ini` keys), `config/npc.rs` (the `AltMobAgroInPeaceZone` note), `model/mod.rs` (`Player.is_good`/`is_evil`), `model/player_load.rs`, `db/character.rs` and `db/queries/character_load.rs` (`characters.faction`), `game_loop/combat/pvp.rs` (`faction_guard_hostile`, the `Guard` arm of `is_player_auto_attackable`), `game_loop/combat/target.rs` (`is_auto_attackable`'s guard leg, the NPC click), `game_loop/npc/ai/perception.rs` (`guard_aggro_scan`), `game_loop/skills/cast/{lifecycle,mod}.rs` (`skill_see_scan`, `skill_see_react`), `game_loop/quests/{dispatch,ctx}.rs` (`notify_skill_see`'s `is_summon`), `scripts/ai/bosses/orfen.rs`, the 25 `notify_skill_see` callers (`false`); `crates/tools/tests/config_census.rs` (`UNREAD_KEYS` 566 → 562), `crates/tools/tests/persistence_census.rs` (the `characters.faction` reason); `docs/salvation/coverage/core-handler-ai-tasks.md` (the `FactionSystemConfig` row).

Tests: `game_loop/tests/round45_backlog_npc_tests.rs`; `config/custom_misc.rs` `dist_values_load` extended. Built with clippy. The tests were not run.

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** Guard/aggro tail: the faction-guard legs of `Guard.isAutoAttackable`/`onAction` (faction system not ported); the skill-see scan's player gate covers only players and servitors (Java also decoy, totem, trap, Incarnation casters, crediting support hate to the player behind a totem); `AltMobAgroInPeaceZone` read but not consulted (round44-backlog-npc §Left).
   - **Faction guards**: **F**. Salvation `368d1d560b0` does have the Good-vs-Evil custom (`FactionSystem.ini`, `EnableFactionSystem = False` on the dist). The port now carries the state the guard legs need, and nothing more:
     - Config: `EnableFactionSystem` (False), `EnableFactionGuards` (True), `GoodTeamName`/`EvilTeamName` ("Good"/"Evil") in `CustomMiscConfig`.
     - Player state: `Player.is_good`/`is_evil`, restored from `characters.faction` (1 good, 2 evil) as `Player.restore` does. Nothing in the port picks a side (the faction manager script is not ported), so the column is read, never written back. The persistence census reason now says so.
     - `faction_guard_hostile(player, guard)`: both keys on, and a good player against a guard whose template `isClan(EvilTeamName)`, or an evil player against `isClan(GoodTeamName)`. That test goes through `NpcTemplate::is_clan`, so the generic `ALL` clan counts, as in Java. Java's clan names are case-sensitive, and so are the port's.
     - `Guard.isAutoAttackable`: a playable attacker whose `asPlayer()` (a summon's owner) is hostile → open (`combat::target::is_auto_attackable`).
     - `Guard.onAction`: the attack intention ahead of `setTarget`. A selecting click or a shift-click on a guard of the other side already attacks it, through the same arm as round 44's fake-guard one. The interact click on the selected guard reaches `interact_with_npc`, whose `NpcClick` arm now finds the guard auto-attackable and attacks. Java's `interact = false` has the same outcome there.
     - Also ported, the same predicate on the other side: `Player.isAutoAttackable`'s `attacker instanceof Guard` arm (`faction || reputation < 0`). Through it, the guard's `isAggressiveTowards` (which ends in `target.isAutoAttackable(me)`) takes a player of the other side, so `guard_aggro_scan` seeds hate on one as it does on a PK.

     Nothing changes on the dist (the system is off). Tests `a_faction_guard_and_the_other_side_are_open_to_each_other`, `a_faction_guard_is_attacked_on_the_first_click`.
   - **Skill-see scan**: **F**. `callSkill`'s `final Player player = caster.asPlayer(); if (player != null)` gates the scan as it gates the consequences. Both now use `caster_has_player`, which covers a player, a pet or servitor, and a decoy, symbol totem, trap or Incarnation a player summoned. The scan is split out as `skill_see_scan` (before the effects) and `skill_see_react` (after them). What changed:
     - **The gate.** It took a player or a summon only; now it takes everything with a player behind it.
     - **The centre.** Java's `forEachVisibleObjectInRange(player, Npc.class, 1000, …)` is around the *player*. The port scanned around the caster, so a summon's or totem's witnesses were counted from the wrong spot.
     - **`OnNpcSkillSee(npc, player, skill, caster.isSummon(), targets)`.** Scripts are told the player, with `is_summon` exposed through the `attack_is_summon()` accessor that `onAttack`/`onKill` already use. Before, a summon's cast reached no script at all: the summon's object id has no client.
     - **Support hate.** It goes to `caster.isSummon() ? caster : player`: the summon itself for a pet or servitor, and the player for a totem, trap, decoy or Incarnation.
     - **The raid curse.** The scan's curse (`player.getLevel()`, applied to `player`) is for the player behind the cast. Before, it was skipped for any caster that was not a player.

     **Gameplay change visible on the dist**:
     - A beneficial skill (`effectPoint > 0`) from a symbol totem, trap, decoy or Incarnation, aimed at a mob's current target or at the mob, now draws `effectPoint * 150 / (level + 7)` hate onto the player behind it. Before, it drew none.
     - A summon's beneficial skill is now judged from where its owner stands.
     - `onSkillSee` scripts (Beast Farm spices, Seed of Annihilation, the Frintezza portraits, …) now react to casts by a summon, totem or trap, with the player as caster. Orfen's summon arm is the exception (Left).
     - An over-levelled player's summon or totem casting near a fighting raid boss now curses the player.

     Tests `a_totems_support_skill_is_seen_around_the_player_and_hates_the_player`, `a_summons_support_skill_hates_the_summon`.
   - **`AltMobAgroInPeaceZone`**: **C**, not reachable. Java consults it at exactly one place, `AttackableAI.isAggressiveTowards`'s `else if (me.isMonster())` arm: a target with no player behind it (`asPlayer()` null, which in practice means a fake player; a summon or decoy goes to the player arm), and only when `target.isInsideZone(PEACE) && target.isInsideZone(NO_PVP)`. Only `NoPvPZone.onEnter` sets `NO_PVP`. The datapack at `368d1d560b0` defines no `NoPvPZone`, and the port loads no such zone type. So the skip can never fire on this datapack, whatever the key says (True on the dist anyway). The `NpcConfig` field's note now says so. No code change.

## Left

- Orfen's `onSkillSee` summon arm (`isSummon ? caster's servitor or pet : caster` is pulled onto Orfen and paralysed): the port has no `teleToLocation` for a summon, so a summon's cast is left alone in `scripts/ai/bosses/orfen.rs`. That matches the old behaviour, when a summon's cast reached no script.
- The rest of the faction system, all behind `EnableFactionSystem` (off on the dist), none of it in this item:
  - `Player.isAutoAttackable`'s good-versus-evil player leg.
  - `Player.onPvPKill`'s same-faction check.
  - `RespawnAtFactionBase` (`MapRegionData`).
  - The faction chat filters (`EnableFactionChat`).
  - `Unstuck`'s no-side refusal.
  - `EnterWorld`'s faction name colours and title.
  - `CharacterSelect`'s online balance (`BalanceOnlinePlayers`).
  - The faction manager script (`custom/FactionSystem`, npc 500), which is what writes `characters.faction`.
- `guard_aggro_scan` takes players only, where Java's scan takes every playable: a summon of a PK, or of a faction enemy, is not noticed on its own. This predates this round (PK case).
- The `NoPvPZone` zone type is not loaded (the datapack has none). A `NO_PVP` zone would also matter to `Creature.isInsidePeaceZone` and the duel checks.
