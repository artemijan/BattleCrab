# Parity audit 2026-12-24: round 47 backlog, NoPvP, fake-player and starting-location tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/actor/Player.java` (`isAutoAttackable`, `sendInfo`), `model/actor/Creature.java` (`isInsideZone`, `isInsidePeaceZone`, the fake-player arms), `model/WorldObject.java` (`broadcastInfo`), `model/zone/type/NoPvPZone.java`, `model/actor/instance/Monster.java` (`isAutoAttackable`), `model/actor/Npc.java` and `model/actor/Attackable.java` (`isAutoAttackable`), `ai/AttackableAI.java` (`isAggressiveTowards`, `thinkActive`), `config/NpcConfig.java`, `config/custom/StartingLocationConfig.java`, `dist/game/config/Custom/StartingLocation.ini`, `network/clientpackets/CharacterCreate.java` (`initNewChar`), `dist/.../handlers/chat/channels/ChatWhisper.java`, `dist/.../handlers/actions/click/NpcClick.java`, `network/serverpackets/FakePlayerInfo.java`.

Port files (under `crates/gameserver/src/`): `game_loop/combat/pvp.rs` (`in_peace`, `inside_pvp_zone`), `model/components/space.rs` (`ZoneFlags::in_no_pvp_zone`), `game_loop/space/zones.rs` (`revalidate_zone`'s `NoPvPZone` edge), `game_loop/combat/target.rs` (`Monster.isAutoAttackable`'s guard arm), `game_loop/npc/ai/perception.rs` (`guard_mob_scan`), `game_loop/npc/ai/think.rs` (`think_active`: the guard scan call, the dead-player target), `game_loop/npc/fake_player.rs` (`notice_fake_players`), `config/npc.rs` (field notes), `config/custom_misc.rs` (`StartingLocation.ini`), `game_loop/client/lobby.rs` (`handle_character_create`); `crates/tools/tests/config_census.rs` (`UNREAD_KEYS` 551 → 547: the four `StartingLocation.ini` keys gained readers); `docs/salvation/coverage/core-handler-ai-tasks.md` (the `StartingLocationConfig` row).

Tests: `game_loop/tests/round47_backlog_tail_tests.rs`. Built with `cargo clippy --all-targets`; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** NO_PVP tail: `Player.isAutoAttackable`'s playable leg (`pvp::is_player_auto_attackable`, `in_peace`) and the active-siege half of `isInsideZone(PVP)` (`pvp::inside_pvp_zone`) do not read `NO_PVP`; `NoPvPZone`'s enter/exit `broadcastInfo` is not sent — round46-backlog-ai §Left.
   **F.**
   - `Player.isAutoAttackable`: `if (attacker.isPlayable()) { if (isInsideZone(PEACE) || isInsideZone(NO_PVP)) return false; …`. `pvp::in_peace` now also asks `space::zones::in_no_pvp` (the `NoPvPZone` geometry past its `PeaceZoneMode` gates).
   - `Creature.isInsideZone(PVP)` is `PVP > 0 && PEACE == 0 && NO_PVP == 0`. The arena half (`in_pvp_zone`) reads the cached mask, which already clears `PVP` under both. The active-siege half did not: `inside_pvp_zone` now drops a running siege zone where the player also stands in a peace zone or a `NoPvPZone`. The peace half was missing as well and is fixed with it. It shows only where a peace zone overlaps a running castle siege zone: a death or kill there is no longer counted as siege PvP (the siege-zone death/kill exemptions in `pvp.rs` read `inside_pvp_zone`).
   - `NoPvPZone.onEnter`: "Send player info to nearby players" (`creature.broadcastInfo()`), after `setInsideZone(NO_PVP, true)`. It is skipped when `PeaceZoneMode` 1's siege-participant `return` fires first. Under mode 2 the flag is not set but the info is still sent. `onExit`: the info unless the player is teleporting. `WorldObject.broadcastInfo` is `sendInfo` to each visible player (`CharInfo` plus the two `RelationChanged`). The port tracks geometric membership in `ZoneFlags::in_no_pvp_zone` and, on each edge, calls `player_info::broadcast_char_info_now` (the `CharInfo` to every onlooker, then the relation refresh). That relation refresh sends a `RelationChanged` only where the relation or the attackability moved, and the zone change is exactly what moves it. The exit-mid-teleport skip is written as Java has it, but `revalidate_zone` already returns while the player is teleporting, so the exit is seen at the arrival, as for every zone.
   On the dist nothing changes: the datapack has no `NoPvPZone`. Tests `a_no_pvp_zone_shields_a_flagged_player`, `a_no_pvp_zone_turns_a_running_siege_zone_off`, `crossing_a_no_pvp_zone_redraws_the_player`.

2. **M** Custom starting location: `StartingLocation.ini` (off on the dist) is not ported — round46-backlog-faction §Left.
   **F.** `StartingLocationConfig`'s four keys (`CustomStartingLocation` False, `CustomStartingLocX/Y/Z` 50821 / 186527 / -3625, Java's defaults) are read into `CustomMiscConfig`. `initNewChar` tests them first: the custom point, else the faction system's `StartingLocation`, else the template's creation point. Test `a_new_character_starts_at_the_custom_start`.

3. **M** Fake-player whisper branch — 2026-12-22-round2 §Chat.
   **C, already resolved by round 42** (`parity-audit-2026-12-24-round42-backlog-fake.md` §1, Chat). Re-compared with `ChatWhisper.onChat`: the branch comes after the chat-ban and jail tests and is gated on `FAKE_PLAYERS_ENABLED && getProperName(target) != null`. A mute fake player gets THAT_PLAYER_IS_NOT_ONLINE. With `FakePlayerChat` off the answer is THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE; otherwise the sender gets the `->Name` echo and `manageChat` runs (`fake_player::whisper`). Matches.

4. **M** ATTACKABLES_CAMP_PLAYER_CORPSES branch — round7-monster-ai §4.5.
   **F.** Round 7 left this because the port kept no NPC target apart from the most-hated. `NpcAi.target` (Java `AbstractAI._target`, set by `thinkAttack` from the most-hated) now plays that part. A kill leaves it on the corpse, as Java's `stopHating` does. `thinkActive` reads `getTarget().isPlayer() && getTarget().asPlayer().isAlikeDead()` twice:
   - the walk home past `MaxDriftRange` is skipped for such a target only with `AttackablesCampPlayerCorpses` (False on the dist);
   - "Do not leave dead player" comes next: such a mob does nothing more that think. It does not follow its leader (a minion) and does not wander.
   The second line was not gated on the key, so it **changes play on the dist**. A mob within its drift radius whose last target lies dead (or is feigning death) no longer random-walks or casts idle buffs. A minion in that state no longer keeps up with its leader. Both last until the player revives, leaves or logs out (a logged-out player is no player any more). Tests `a_mob_camps_a_corpse_only_with_the_key`, `a_minion_stays_by_its_dead_target`.

5. **M** Fake-player branches of AttackableAI/Creature — round7-monster-ai §Not reached.
   **C, already resolved by rounds 43 and 44** (`parity-audit-2026-12-24-round43-backlog-fake.md` §1, `parity-audit-2026-12-24-round44-backlog-npc.md` §1–2). Re-walked every `isFakePlayer` / `FakePlayersConfig` site of `AttackableAI.java` and `Creature.java`:
   - `thinkActive`'s fake pick (`fake_player::pick_target`) and pickup (`think_pickup`);
   - the scan's fake leg (`notice_fake_players`) and the attack timeout's `setWalking` skip (`set_active_unless_fake`);
   - `Creature.doAutoAttack`'s in-combat flag (`flag_on_strike`);
   - `broadcastInfo` / `setRunning`'s `FakePlayerInfo` (`introduce_npc` / `object_info`);
   - `isInsidePeaceZone`'s fake target (`zones::is_inside_peace_zone`), `doAttack`'s FPC spare (`fake_player::spares`) and the vampiric `isPvP`.
   All present. One leg was still missing and is **F** here: `isAggressiveTowards`' `me.isMonster()` arm for a target with no player behind it (a fake player). Without `AltMobAgroInPeaceZone`, a monster leaves alone a target in `PEACE` and `NO_PVP` at once. `notice_fake_players` now applies it. It is inert on the dist twice over: the key is True there, and there is no `NoPvPZone`. The `NpcConfig` field's note says so. Test `a_monster_spares_a_fake_player_in_a_peaceful_no_pvp_zone`.

6. **M** FakePlayerInfo has no writer — round9-info-packets §Not reached.
   **C, already resolved by round 42** (§1, Look: `server_packets::fake_player_info` via `fake_player::info_bytes`, in place of `NpcInfo` on `sendInfo`, `broadcastInfo` and `updateAbnormalVisualEffects`; reputation from round 43).

7. **M** NOPVPZONE compass code — round9-info-packets §Not reached.
   **C, already resolved by round 46** (`parity-audit-2026-12-24-round46-backlog-ai.md`, the compass: `update_danger_and_compass` sends NOPVPZONE after PEACEZONE with PEACEZONE's code, 0x0C).

8. **M** NpcClick fake-player follow — round10-item-click-handlers §Not reached.
   **C, already resolved by round 43** (§1, Smaller sites). Re-compared with `NpcClick`: `if (npc.isFakePlayer() && GeoEngine.canSeeTarget(player, npc)) player.getAI().setIntention(FOLLOW, npc)` after the chat window and `updateNotMoveUntil` → `combat::target`'s `start_follow_intent` behind `can_see_object`. Matches.

9. **M** Monster.isAutoAttackable GUARD_ATTACK_AGGRO_MOB and fake-player arms — round13-npc-world §2.9, round7-monster-ai §6.5.
   The fake arm: **C, already resolved by round 43** (`fake_player::monster_auto_attackable`, and the `attacker.isFakePlayer()` arm in `combat::target::is_auto_attackable`).
   `GuardAttackAggroMob`: **F**, in both places Java reads it.
   - `Monster.isAutoAttackable`: an aggressive monster template is open to a `Guard`. This is written out in `is_auto_attackable`, though the port's plain answer was already open for a monster.
   - `AttackableAI.thinkActive`'s scan: `t.isMonster() && GUARD_ATTACK_AGGRO_MOB && t.isAutoAttackable(npc)`. Only a guard reaches it, since a monster asking about a monster gets `attacker.isFakePlayer()`. Each live monster within the guard's 500 that `isAggressiveTowards` passes (not invulnerable, alive, in sight, open) takes `addDamageHate(t, 0, 0)` while unhated, and every other guard within 500 adds 10 (`perception::guard_mob_scan`). "Open" is Java's answer: the guard arm for an aggressive template, else `Npc.isAutoAttackable`'s "attackables attack everything they hate" (hate above 0). A fake player goes the scan's fake leg instead. The `ON_NPC_HATE` hook Java fires here carries a null player for a monster, and no port script listens for that.
   Inert on the dist (the key is False). Tests `a_guard_hunts_aggressive_monsters_only_with_the_key`, `a_guard_taking_a_monster_draws_the_guards_around`.

## Left

- `AttackableAI.thinkActive`'s walk-home condition has two more legs, `getTarget() == null || getTarget().isInvisible()`. Under them a mob past its drift radius whose AI target is a living, visible creature does not walk home. That target can be a player it gave up on at the attack timeout, or the creature it last buffed (`setTarget(target)` before an idle `doCast`). The port still walks home regardless of a living target. `NpcAi.target` is not yet cleared everywhere Java clears `_target`: `EVT_FORGET_OBJECT` only drops the most-hated, and idle buffs set it only in `npc::cast`. Wiring this leg would strand mobs on a stale target.
- `combat::target::is_auto_attackable` answers open for any monster a guard (or another non-monster `Attackable`) asks about. Java's `Npc.isAutoAttackable` for an `Attackable` attacker is `!isInMyClan && (chaos || getHating(this) > 0)`. A guard's offensive skills and `checkTarget` therefore take a monster it does not hate, where Java's would not. Found while comparing; `guard_mob_scan` uses Java's answer.
- `guard_mob_scan` does not model `isInMyClan` (a guard sharing an NPC clan with a hated, non-aggressive monster would not take it in Java). Whether any shipped guard shares a clan with a monster was not checked; the key is off on the dist.
