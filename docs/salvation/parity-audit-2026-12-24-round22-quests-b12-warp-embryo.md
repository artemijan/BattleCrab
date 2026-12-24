# Parity audit 22: quests batch 12 (Dimensional Warp, Annihilated Plains, Embryo, Teredor, 85–106)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`: Q00459, Q00460, Q10297, Q10423, Q10442–Q10447, Q10450, Q10453–Q10457, Q10459, Q10529, Q10658, Q10801–Q10807 (26 scripts, 4,583 lines), with their html pages. The engine parts they rely on (`Quest.notifyTalk`/`getStartConditionHtml`, `executeForEachPlayer`, `getRandomPartyMemberState`, `giveItemRandomly`) were read where a quest depends on them. Port = `crates/gameserver/src/scripts/`: `q00459_…`, `q00460_…`, `q10297_…`, `q10423_…`, `q10442_…` to `q10447_…`, `q10450_…`, `q10453_…` to `q10457_…`, `q10459_…`, `q10529_…`, `q10658_…`, `q10801_…` to `q10807_…` and the shared `dimensional_warp.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round22_quests_b12_warp_embryo_tests.rs`. Every html page of the 26 quest folders was compared byte for byte with the port's `dist/game/data/scripts/quests/` copy: all present, all identical.

Two port-wide conventions were taken as settled and are not listed per quest: the step sound (`ctx.set_cond(n, true)` plays `MIDDLE`; at the last kill the port plays it alone where some scripts would also play `ITEMGET`, see `QuestCtx::collect_toward`), and the F176 gate on start buttons (a start event only starts a CREATED quest whose start conditions hold).

## 1. Teredor (459, 460)

1. **M: Q459 measured Teredor's range in 3D.** `actionForEachPlayer` tests `checkIfInRange(ALT_PARTY_RANGE, npc, player, false)` — no height. The port passed `include_z = true`, so a command-channel member on a ledge above the boss lost the kill. **F** `false`. Test `q459_teredor_counts_a_member_far_above_him`.
2. **J: Q459 cond 1 repeats the accept page.** Java answers `30535-05.htm` (the end of the start dialogue) on every later talk; `30535-06.html`, the short reminder, is never used. The port shows 06. Kept (J, fixed), now marked in the code.
3. **J: Q459 COMPLETED resets to CREATED even when not yet available** (Java's `setState(CREATED)` runs after the `Complete.html` branch), so the same day a second talk offers the quest again. Already fixed by F230; checked.
4. **M: Q460 Filaur took the fragments at cond 2 alone.** Java's talk shows `30535-01.html` only at cond 2 **and** 20 fragments; the button (F230 gated it on cond 2) is held to the same now. **F** `ready()` used by talk and button. Test `q460_filaur_wants_the_twenty_fragments`.
5. **J: Q460 fragments went to the killer** (`giveItemRandomly(killer, …)` after drawing a member by `getRandomPartyMemberState`). Already fixed by F230 (the drawn member gets it); checked. Amer's daily restart and the level gate on the restart are as F230 left them.

## 2. The Dimensional Warp (10801–10807)

1. Compared and matching for all seven parts: monster, `killed_<id>` variable, previous-part condition, experience, the extra item (39747 part 1, 35569 part 3, 35567 parts 4–5), 300 warp crystals, level check at the reward, pages.
2. **J: the kill loop.** Java's `onKill` calls `getRandomPartyMemberState` once *per party member*, so a party of N gets N kills credited by lot (some members several, some none). Already fixed by F237: every member in range at cond 1 gets the kill once; checked.
3. **M: `addCondCompletedQuest(…, "")`** — Java shows an empty page when the previous part is missing; the port shows the no-quest page. Kept (an empty page is no answer).

## 3. The Annihilated Plains and Raider's Crossroads (10442–10447, 10450)

1. 10442, 10443, 10444, 10445, 10450: compared and matching (pages per NPC and cond, rewards, the corpse's first-talk page, Krogel's party credit with the 2D range test). Two Java quirks already fixed earlier and checked: 10450's Tuska pays at cond 2, which nothing ever sets (F237: cond 1, J); 10445's `setCond(2)` without the step sound — the port plays it (J, cosmetic).
2. **J: 10446/10447 start buttons answer nothing.** `33840-04.htm` (10446) and `33840-03.htm` (10447) start the quest with `htmltext` left null, so the accept page never shows. The port shows it. Kept (J, fixed).
3. **J: 10446/10447 COMPLETED.** Java answers the no-quest page; the port the already-completed page, like every other quest of the chain. Kept (J, fixed).
4. **M: 10447 ignored the killer's distance.** Java returns at once when the killer is out of `ALT_PARTY_RANGE` (3D) of the orc — no quest key and no stray key. **F**. Test `q10447_a_killer_out_of_range_brings_nothing`.
5. **M: 10447's quest key was a bare 10 % roll.** Java gives it through `giveItemRandomly(member, npc, KEY, 1, 1, 0.1, false)`: the quest drop rate and a champion's bonus apply, and a member who already holds a key (from the stray chance) moves on at once (the limit of one). **F** `give_item_randomly`. Tests `q10447_the_quest_key_drops_at_ten_percent`, `q10447_the_stray_key_is_rare_and_a_held_key_counts`.
6. **J: 10447's stray key.** `getRandom(100) < 0.03` is true for 0 only: 1 %, where the 0.03 is plainly a percentage. **F** (J, fixed) three in ten thousand. Same test.

## 4. Hellbound and the Blackbird Clan (10455, 10456, 10457, 10459)

1. 10455: compared and matching (letter, the two NPC shouts, Devianne's step gated on cond 1 by F232, `%name%`).
2. 10456: compared and matching — start conditions in Java's order (level, Blackbird Clan level 2, 10455), the 5 % on monsters titled "Abnormal Magic Circle" (set by `enchanted_megaliths` at stage 2), killer only, reward with the level check. Java answers the level-reward page also when the button is pressed before cond 2; the port answers nothing then (M, kept: the page would be wrong).
3. 10457: compared and matching — three 25 % stages (Desert Thirst cast, a viper spawned for two minutes and set on the killer, the viper's own 25 %), killer within 3D range. Java's reward button pays at any step; the port at cond 4 (J, fixed earlier).
4. 10459: compared and matching (both Leonas, Darion and Beleth for the whole command channel in 2D range — F232).

## 5. Embryo, Lindvior, the Tavern, Makkum, Sea of Spores (10297, 10423, 10453, 10454, 10529, 10658)

1. 10297: compared and matching (the walk through the six tavern NPCs, the five scrolls).
2. 10423: compared and matching (31 raid bosses, killer only, the NpcString log line).
3. 10453: compared and matching (Lindvior's death for the killer only, reward at cond 2 — Java's button paid at any step, fixed by F237). Java's `setCond(2)` plays no sound; the port does (J, cosmetic).
4. 10454: compared and matching (Camille for the party, no range test, as Java).
5. 10529: compared and matching (menu-select pages, 50 % journal pages to 100, Arminus and Arima alternating through the memo state, reward on reply 10 at 106). Java has no talk page at cond 4; the port shows `_10.htm`, the page with the reward button (F237, J).
6. 10658: compared and matching (the start page on 100 traces, the six prizes of `34265-06.html` only — F237, the traces taken).

## Left

- 10801–10807: the empty start-condition page for a missing previous part shows as the no-quest page (M; an empty page is no answer).
- 10456: the reward button before cond 2 answers nothing where Java shows the level-reward page (M).
- The step sound at the last kill (`ITEMGET` + `MIDDLE` in some scripts, `MIDDLE` alone in the port) and the step sound in 10445/10453 where Java plays none: port-wide conventions, not changed per quest.
