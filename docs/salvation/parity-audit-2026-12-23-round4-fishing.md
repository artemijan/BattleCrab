# Parity audit 4: fishing

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port =
`crates/gameserver/src`. Severity: V = visible in ordinary play, M =
minor/edge, J = Java's own bug. Fishing shots were checked in an earlier pass
and are left out. Port line numbers are from before the fixes (a6f8caa49).
`fishing.rs` alone means `game_loop/activities/fishing.rs`.

Counts: 12 V, 19 M, 1 J. Everything below is fixed except 4.11 (left, see there).

## 1. Starting a cast and its refusals (`Fishing.startFishing`, `castLine`, `canFish`)

1. **V: refusals said nothing.** Java `castLine` sends a message and an
   `ActionFailed` for every refusal: no bait (`YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH`, 1454),
   level (`YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS`, 4313), no rod or a
   rod without data (`YOU_DO_NOT_HAVE_A_FISHING_POLE_EQUIPPED`, 1453),
   underwater (`YOU_CANNOT_FISH_WHILE_UNDER_WATER`, 1455). Port `fishing.rs:149`
   ran all of these inside `can_fish` and ended the session silently. Effect:
   pressing the fishing button without bait or rod did nothing visible.
   **F**: `cast_refusal` returns Java's message for each, in Java's order.
2. **V: "You can't fish here" was never sent.** Java's `calculateBaitLocation`
   sends `YOU_CAN_T_FISH_HERE_…` (1457) whenever no FishingZone or WaterZone is
   found. Port `fishing.rs:196` sent it only when the session flag was off, but
   `start_fishing` sets the flag before `cast_line`, so it was always on.
   Effect: casting off a fishing ground failed silently. **F**: always sent,
   with the `ActionFailed`.
3. **M: `canFish` was only "alive".** Java refuses `isAlikeDead()` (fake death),
   `hasBlockActions()` and `isSitting()` too, with
   `YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED` (1458; `_isFishing` always
   holds there). Port `fishing.rs:92` checked death only, silently. **F**.
4. **M: no transformed / boat refusal.** Java refuses `isTransformed() ||
   isInBoat()` with 1456. Port had no such check. **F**.
5. **M: premium gates.** Java checks both only while `EnablePremiumSystem` is on:
   `PremiumOnlyFishing` without premium → `FISHING_IS_AVAILABLE_TO_PREMIUM_USERS_ONLY`
   (4303), a premium-only bait without premium →
   `FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT` (4212). Port
   `fishing.rs:108` refused a premium-only bait even with the system off (and
   silently), and `config/premium.rs` did not load `PremiumOnlyFishing`. **F**:
   the key is loaded (Java default true, dist False) and both gates sit
   behind the system switch.
6. **M: `AllowFishing` off sent no `ActionFailed`.** Java sends the text and an
   `ActionFailed`; port `fishing.rs:137` only the text. **F**.
7. **V: the cast itself was silent.** Java ends `castLine` with `PlaySound(1,
   "sf_p_01", …)` and `YOU_CAST_YOUR_LINE_AND_START_TO_FISH` (1461). Port
   `fishing.rs:232` sent neither. **F**.
8. **M: no `stopMove` on the cast.** Java calls `_player.stopMove(null)`, which
   broadcasts `StopMove`. Port did not. **F**.
9. **M: `ExRequestAutoFish`'s byte was ignored.** Java reads `_start =
   readByte() != 0`: start (`startFishing`, a no-op while fishing) or stop.
   Port `client/dispatch.rs:928` toggled, so a repeated start stopped fishing.
   **F**: `request_auto_fish(start)`.

## 2. Where the bob lands (`calculateBaitLocation`, `computeBaitZ`)

1. **V: the water was looked up at the player's z.** Java finds the WaterZone
   with `ZoneManager.getZones(baitX, baitY)`, which tests each zone at its own
   high z (`ZoneType.isInsideZone(x, y)`), so only the 2D shape counts. Port
   `fishing.rs:449` asked `zones_at(bx, by, p.z)`. Effect: a player standing
   above the water's top (the usual shore) found no water and could not fish.
   **F**: `ZoneData::zones_at_xy` (Java's `getZones(x, y)`).
2. **M: bob distance pinned to the minimum.** Java rolls `Rnd.get(90, 250)`;
   port `fishing.rs:441` used 90. **F**.
3. **M: geodata checks elided.** Java refuses when geodata at the bob puts the
   ground above the water surface, at the surface's z or at the player's z.
   Port skipped both. **F**: ported (no-op without geodata).
4. **M: bob coordinates truncated per term.** Java truncates `x + cos * d`;
   port `fishing.rs:443` added a truncated `cos * d`, one unit off for negative
   fractions. **F**.

## 3. Timing

1. **M: reel time and wait pinned to the minimum.** Java rolls
   `Rnd.get(timeMin, timeMax)` and `Rnd.get(waitMin, waitMax)` at the cast.
   Port `fishing.rs:187` and `fishing.rs:262` used `time_min` and `wait_min`
   (the dist's baits have no max, so nothing changes with the dist). **F**:
   both rolled at the cast; the wait rides in `FishingSession::wait_ms`.

## 4. Reeling in and rewards (`reelInWithReward`, `reelIn`, `FishingBait.getRandom`)

1. **V: `ExFishingEnd` reasons swapped.** Java `FishingEndReason`: LOSE 0,
   WIN 1, STOP 2. Port `fishing.rs:33` had WIN 0, LOSE 1. Effect: the client
   showed a catch as a loss and a loss as a catch. **F**.
2. **V: no "The bait has been lost because the fish got away."** (1452) on a
   lost reel. Port `reel_in` sent nothing. **F**.
3. **V: XP bonus while fishing.** Java `PlayerStat.addExpAndSp`, while
   fishing, multiplies by the rod's `xpMultiplier` / `spMultiplier` (Fancy rods
   1.5, Christmas rod 2.5) instead of the vitality/skill bonus. Port
   `combat/death/progression.rs:126` applied vitality and ignored the rod.
   **F**: `fishing::rod_exp_sp_multipliers`.
4. **M: XP/SP rate pinned to the minimum.** Java rolls `Rnd.get(min, max)` on
   `xpRate` / `spRate`; port `fishing.rs:347` used min (dist: 1/1). **F**.
5. **M: a short catch table always caught.** Java `getRandom` returns null when
   the roll passes every row (Practice Bait's only row is 70 %): WIN, bait
   spent, nothing landed. Port `data/fishing_data.rs:57` fell back to the last
   row, and `fishing.rs:385` turned a missing catch into LOSE. **F**: no catch,
   still WIN.
6. **M: no `ExUserInfoFishing(false)` after a reel.** Java's `finally` sends it
   after every reel; port only on a stop. **F**.
7. **M: item before XP.** Java adds XP/SP, then the fish and its "You have
   earned" line; port the other way round. **F**.
8. **M: shot recharge condition.** Java recharges unless both fishing shot
   kinds are charged (`!fish || !gold`); port `fishing.rs:212` only when
   neither was. **F**.
9. **M: broadcast scope.** Java `broadcastPacket` reaches the player and those
   who see them in the same instance. Port sent `ExFishingStart` to the
   overworld region (`fishing.rs:234`) and `ExFishingEnd` to the region. **F**:
   `broadcast_including_self` for both.
10. **M: `ExFishingStart` fish type.** Java passes -1 (0xFF); port wrote 0.
    **F**.
11. **M, left: `CharInfo`'s bob after fishing.** Java writes the last bob
    location (or zeros after a failed cast) with the fishing flag 0; port
    writes zeros. The client ignores the bob while the flag is 0; changing the
    `CharInfo` state shape for it is not worth it.

## 5. Stopping (`stopFishing`)

1. **V: the player's stop was silent.** Java `stopFishing(PLAYER_STOP)` sends
   `YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING` (1460). Port `fishing.rs:397` had no
   end types and sent nothing. **F**: `EndType::PlayerStop` / `Error`
   (`PLAYER_CANCEL` has no caller in Java).

## 6. Fishing zone and the auto-fish button (`FishingZone`, `ExAutoFishAvailable`)

1. **V: the button needed the full tackle.** Java's `onEnter` poll sends YES
   every 1.5 s while the player is inside, `canFish()` (alive, standing, no
   action block) and not fishing, gated on `AllowFishing || isGM()`; NO on
   leaving. Port `space/zones.rs:185` sent YES only on a zone transition and
   only with rod, bait and level ready. Effect: no button without tackle (Java
   shows it and the cast names what is missing), and none after standing up
   inside the zone. **F**: `on_fishing_zone_change` + the `FishingZonePoll`
   task.
2. **J (not copied): stacked polls.** Leaving and re-entering within 1.5 s
   starts a second Java poll while the first one, finding the player inside
   again, keeps running. The port keeps one poll per stay (`fishing_poll_seq`).

## 7. While fishing (`Player`)

1. **V: no sitting or mounting after the first cast.** Port
   `character/sit_stand.rs:187` and `client/user_commands.rs:810` tested whether
   the `FishingSession` component exists, which it does for the rest of the
   session once a player has fished. **F**: `is_fishing`.
2. **V: walking while fishing.** Java `Player.isMovementDisabled()` includes
   `_fishing.isFishing()`. Port `skills/abnormal.rs:285` did not, so the player
   walked off with the line out. **F**.
3. **V: skills while fishing.** Java `useMagic` refuses every skill without a
   FISHING / FISHING_START effect (none on this dist) with
   `ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME` (1448). Port had no check.
   **F**: before the seated check, after toggle-off (which Java's
   `RequestMagicSkillUse` handles first).
4. **M: duel while fishing.** Java `canDuel` refuses with
   `C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_FISHING` (2018). Port
   `combat/duel.rs:140` did not. **F**.

New system message ids (checked against Java's `SystemMessageId`): 1448, 1452,
1453, 1454, 1455, 1456, 1458, 1460, 1461, 2018, 4212, 4303, 4313.

Tests: `fishing_cast_reel_and_stop_send_javas_packets`,
`fishing_refusals_name_their_reason`,
`fishing_cast_draws_distance_reel_time_and_wait`,
`fishing_win_pays_rod_multiplied_xp_and_may_catch_nothing`,
`fishing_blocks_moving_casting_dueling_and_sitting_until_it_stops`,
`fishing_zone_poll_lights_the_button_once_the_player_can_fish` (in
`game_loop/tests/quests_tests/fishing.rs`), and the Practice Bait rows in
`data/fishing_data.rs`'s `loads_the_real_dist_file`.

## Compared and found matching

- Win roll `Rnd.get(100) <= chance`, fishing shot ×2, gold shot 100 %.
- Catch roll walk (`chance > random`, `random -= chance`), apart from 4.5.
- XP/SP formula: `level^2.2 × multiplier × rate × FISHING_EXP_SP_BONUS`,
  truncated to long, `addExpAndSp(…, true)`.
- One bait spent per reel that rolls; no bait, no reward (LOSE, no message,
  no event).
- `ON_PLAYER_FISHING` only when bait was spent, with the reel's reason; the
  fishing daily mission counts WIN within its level window.
- Store-mode refusal; `AllowFishing` with the GM exception.
- `Fishing.xml` parsing: baits, catches, rods, defaults; the dist's values
  are all whole numbers, so the port's integer chance/multiplier match.
- Opcodes: `ExFishingStart` 0xFE:1E, `ExFishingEnd` 1F, `ExUserInfoFishing`
  159, `ExAutoFishAvailable` 17B, `ExRequestAutoFish` 105,
  `RequestExFishRanking` 18 (Java only logs it; the port ignores it).
- Packet layouts of `ExFishingEnd`, `ExUserInfoFishing`, `ExAutoFishAvailable`.
- `CharInfo` fishing flag and bob while fishing.
- Refusals while fishing elsewhere (item use apart from shots, drop, social
  actions, augmenting, soul crystals, airships, Ceremony of Chaos, TvT, sell
  buffs, training camp) read `is_fishing`.
- `Fisherman.showFishSkillList` (`skills/acquire.rs`).
- No Java caller stops fishing on teleport, death or logout; the port adds
  none either (the next cast's `canFish` ends it).

## Not reached

- The fishing quests (Q00937, Q00938, Q10575) beyond the cast they share.
- `WarriorFishingBlock`: nothing in Salvation's fishing spawns those monsters.
- `OpFishingCast` / `OpFishingPumping` / `OpFishingReeling` and the fishing
  skills: no skill on the dist uses them.
- `fishingSkillTree.xml` contents; `ChangeFishingMastery` (a dummy effect);
  the `FishingExpSpBonus` effect's stat wiring.
- `PlayerStat`'s rod branch with a rod that has no `<rod>` row (a Java NPE);
  equipping is refused while fishing, so it cannot arise.
