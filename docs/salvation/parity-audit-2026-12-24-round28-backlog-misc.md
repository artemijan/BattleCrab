# Parity audit 2026-12-24, round 28 backlog: macros, quests and admin

Java = L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`: `network/clientpackets/RequestMakeMacro.java`, `model/actor/holders/player/MacroList.java`, `model/script/Quest.java` (`executeForEachPlayer`), `quests/Q00493_KickingOutUnwelcomeGuests/Q00493_KickingOutUnwelcomeGuests.java`, `quests/Q00569_BasicMissionSealOfShilen/Q00569_BasicMissionSealOfShilen.java`, `quests/Q00454_CompletelyLost/Q00454_CompletelyLost.java`, `quests/Q00623_TheFinestFood/Q00623_TheFinestFood.java`, `model/World.java` (grid constants).

Port = `crates/gameserver/src/`: `game_loop/client/shortcuts.rs`, `scripts/quests/seal_of_shilen_missions.rs`, `scripts/quests/q00454_completely_lost.rs`, `scripts/quests/q00623_the_finest_food.rs`, `world.rs`, `game_loop/admin/debug_draw.rs`, `game_loop/admin/spawn_file.rs`.

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J as in the backlog. Tests are in `game_loop/tests/round28_backlog_misc_tests.rs` unless named elsewhere.

## Entries

1. **M** Follow Java (user decision 2026-12-24): drop the port-only SHORTCUT-macro refusal (SM 810) — round16-skill-progression-windows §3.3.
   Java's `RequestMakeMacro.runImpl` checks the name, the 255-character total, the 48-macro cap, the taken name and the 32-character description, then `registerMacro`. Nothing looks at the command types. The port's extra refusal of a `SHORTCUT` command (type 4) is removed, along with its doc comments. **F**. `shortcuts_tests::make_macro_validations` (renamed from `make_macro_validations_and_recurring_rejection`) no longer expects the refusal. Test `a_shortcut_macro_is_accepted`.

2. **M** Follow Java (user decision 2026-12-24): Q493/569 kill credit without the extra 3D AltPartyRange gate — round23-backlog-quests §10 (found in round24-backlog-quests §2).
   Q493's `onKill` is `executeForEachPlayer(player, npc, isSummon, true, false)`. Java's `executeForEachPlayer` walks the party (or the killer alone) with no range check, and `actionForEachPlayer` checks only `isCond(1)`. The port's extra `in_range_of_npc(player, AltPartyRange, true)` gate is gone. Q569 has no kill listener, so it had no gate. **F**. `isle_of_souls_tests::counts_and_ranges` now expects a party member 5000 away to take the kill.

3. **J** Q454: a soldier struck mid-escort still arrives — round25-backlog-quests §Left.
   Java's `onAttacked` sets script value 1, drops the follow (`IDLE` then `ACTIVE`) and arms `SAY_TIMER1`, whatever the value. On the way (value 2), this fails `onMoveFinished`'s `isScriptValue(2)`. The escort can no longer succeed and runs out on `TIME_LIMIT5`. The blow is meant to calm the soldier who rushes at players (value 0, `onCreatureSee`). TIME_LIMIT4's line ("the place you struck me before now hurts") shows the blow belongs before the escort.
   **F**, J, fixed (comment in `on_damage_received`): on the way, the blow only arms the gasp. The soldier keeps value 2 and his follow, and he still arrives. At values 0, 1 and 3 the blow does what Java does. This is the smallest change that keeps Java's gasp. Test `q454_a_soldier_struck_on_the_way_still_arrives`.

4. **J** Q623: a 940–999 roll pays instead of taking the ingredients for nothing — round5-quests-a §623.1.
   Java's hand-in rolls `getRandom(1000)` against bands of 120, 240, 340 and 940. A roll of 940–999 (6%) skips every band, then `exitQuest(true, true)` takes the 300 quest items and gives nothing.
   **F**, J, fixed (comment at the branch): the last band (73000 adena plus 230000 XP / 18200 SP) is now the `else`. This is the smallest fix that matches the script's evident intent, that every hand-in pays. The three item prizes keep their written odds (12%, 12%, 10%). The plain adena-and-XP prize goes from 60% to 66%. The alternative, `getRandom(940)`, would raise the item odds instead. Test `q623_the_last_band_pays`.

5. **M** `admin/debug_draw.rs` and `admin/spawn_file.rs` keep their own copies of the world grid constants now in `world.rs` — round27-backlog-world-net §Left.
   **F**: `world.rs`'s `REGION_OFFSET_X/Y` and `REGIONS_X/Y` are now `pub`. `debug_draw.rs` imports them in place of its literal 144/128/288/272, which have the same values. `spawn_file.rs` drops its own `TILE_X_MIN`/`TILE_Y_MIN`/`WORLD_X_MIN`/`WORLD_Y_MIN` and imports `crate::geo::{TILE_X_MIN, TILE_Y_MIN}` and `crate::world::{WORLD_X_MIN, WORLD_Y_MIN}`, which also have the same values. No re-exports. No behaviour change.

## Left

- Nothing from this slice.
- New, found on the way:
  - **M** Q493's port sends the NPC log list on every kill that does not finish the step (`send_npc_log_list` in `on_kill`). Java's `actionForEachPlayer` sends nothing itself. Not checked whether `Quest.notifyKill` (`Quest.java:1614`) sends it to the killer only.
