# Parity audit 22: quests batch 11 — Balthus Knights, Herphah, Best Choice, Blacksmith's Soul (85–99)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/quests/`: `Q10555_ChargeAtAntharas`, `Q10560_WayOfWanderingKnight`, `Q10561_AcrossTheDeathLine`, `Q10562_TakeUpArms`, `Q10563_ControlOfPower`, `Q10564_ProveProgress`, `Q10565_NothingIsImpossible`, `Q10566_BestChoice`, `Q10567_SpecialMissionNornilsGarden`, `Q10571_StrategicReconciliation`, `Q10575_LetsGoFishing`, `Q10576_GlitteringWeapons`, `Q10577_TemperARustingBlade`, `Q10578_TheSoulOfASword`, `Q10579_ContainingTheAttributePower`, `Q10594_FergasonsScheme`, `Q10748_MysteriousSuggestion1`, `Q10749_MysteriousSuggestion2`, `Q10766_ANewCraft`, `Q10767_AWholeNewLevelOfAlchemy`, `Q10355_BlacksmithsSoul1`, `Q10356_BlacksmithsSoul2`, `Q10535_BlacksmithsSoul3`, `Q10701_TheRoadToDestruction`, `Q10702_TheRoadToInfinity`, `Q10282_ToTheSeedOfAnnihilation`, `Q10385_RedThreadOfFate` — each script with its html pages (buttons read for every page), plus `Quest.executeForEachPlayer`, `QuestState.exitQuest(QuestType)` and `ItemManager.createItem`'s `ON_ITEM_CREATE` where the scripts lean on them. Port = `crates/gameserver/src/scripts/`: `q10555_charge_at_antharas.rs`, `q10560_way_of_wandering_knight.rs`, `q10561_across_the_death_line.rs`, `q10562_take_up_arms.rs`, `herphahs_last_lessons.rs` (10563–10565), `q10566_best_choice.rs`, `isle_of_souls_missions.rs` (10567), `q10571_strategic_reconciliation.rs`, `best_choice_missions.rs` (10575–10579), `q10594_fergasons_scheme.rs`, `mysterious_suggestion.rs` with `q10748_…`/`q10749_…`, `q10766_a_new_craft.rs`, `q10767_a_whole_new_level_of_alchemy.rs`, `q10355_blacksmiths_soul_1.rs`, `q10356_blacksmiths_soul_2.rs`, `q10535_blacksmiths_soul_3.rs`, `q10701_the_road_to_destruction.rs`, `q10702_the_road_to_infinity.rs`, `q10282_to_the_seed_of_annihilation.rs`, `q10385_red_thread_of_fate.rs` (with `talking_island_past.rs` for the knight); `game_loop/quests/{mod,dispatch}.rs`, `game_loop/items/alchemy.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy (`--all-targets -D warnings`); the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round22_quests_b11_balthus_tests.rs`. Earlier passes on these quests (F176 start buttons, F223–F225 named fixes, F237 blanket, F246 for 10385) were re-read against Java rather than trusted; what they fixed still holds and is listed as "matching" below.

## 1. Herphah's lessons (10560–10565)

1. Compared and matching: 10560's buttons, tutorial ids (46, 22, 25, the faction page), the guide's three harmonies plus the seven group buffs, the amity-1 gates at Penny and Herphah, the reward (1500/1500 shots, 5 seduction, bracelet, 1,889,719,478 / 1,700,747); 10561's death-penalty tutorial (60), Penny's 200 guild points once per character (J, fixed earlier, F223), the amity-2 gate, the reward; 10562's amity-3 step on Penny's talk, the reward (10 seduction, brooch, emerald), 10561 as the prerequisite (J, fixed earlier: Java leaves it out); 10563–10565's menu rows (`ask` = quest id, 1/2/9), amity 4/5/6, the three rewards, 10565's `02a`/`02b` pages, Penny not speaking Herphah's page (Java's `CREATED` fall-through, J, fixed earlier).
2. **J:** Java names `nolevel.html` in 10561/10562, which is not there; the port shows `noLevel.html` (kept).

## 2. Best Choice and its five missions (10566, 10575–10579)

1. Compared and matching: 10566's premium gate (`34362-99.html`), the mission list, the support box; the missions' 10566-started gate and pages (`noLevel.html`/`-99.html` only where the datapack has them), the practice gear and tutorial ids (111, 56, 38, 57, 39, 36, 40, 58, 41), the completion listeners (enchant +7 or +3, augment, special ensoul, any attribute) through `on_item_improved`, the 597,699,960 / 597,690 reward and certificates, Santiago's five practice catches and his log list.
2. **J:** 10566 asks for the five certificates, which are its own registered quest items: a character who dropped 10566 after a mission could never take that one-time mission again. The port asks whether the five missions are done (kept from F224).
3. **J:** Java's `34362-04.htm` and `34362-07.html` set no page; the port shows them (kept).
4. 10575's log list: Java sends it after the step-3 `setCond`; the port before, but `set_cond` sends it again, so the client ends on the same empty list. Matching.
5. Backlog "Not audited: fishing quest Q10575" (round4-fishing) is done by this pass; the line is removed.

## 3. Penny, Tarti, Fergason (10567, 10571, 10594)

1. Compared and matching: 10567's levels 93–96 and amity-5 gate, Tapoy's wait on Mysterious Journey (10386) and Hesed's on Soulless One (10387), the one scroll home, the reward with 130 guild points; 10571's ten Dimension monsters, `giveItemRandomly(…, 50, 0.5)` for the killer, the level-95 reward gate, 100 Unworldly Visitors points; 10594's three NPCs and pages, the 200 kills, the level-97 reward gate, adena 2,344,896.
2. **M: 10594's kill count was not sent at login.** Java listens to `ON_PLAYER_LOGIN` and sends the log list, so the tracker shows the count again after a relog; the port sent it only at the next kill. **F** `on_login` (the script now takes global events). Test `fergasons_count_is_sent_at_login`.
3. **J:** 10594's list leaves out the two Kundas 23235/23236 that stand among the others (F225, kept).

## 4. Charge at Antharas (10555)

1. Compared and matching: the 10554 prerequisite, the start banner, the Stig friend's start of the gem-dragon wave and `BALTHUS_PHASE` 3, five gem dragons for the killer with the log list, the ten friends' weapons, voices, words and the 5 s leave with the second banner, the 860,081,566 / 300,000 reward and tutorial 18 at step 16.
2. **J:** Java hands a friend's weapon at any step; the port only at the step that friend is called at (F237, kept).

## 5. Mysterious Suggestion (10748, 10749)

1. Compared and matching: level 85 and clan level 3, the Ceremony of Chaos remnant per match (2 and 5), the daily reset, the three endings (no clan, low clan, reward with 2000/3000 fame, clamped as `setFame` does).
2. **J:** 10748's `COMPLETED` case is last and does not fall through, so the first talk on a new day says "no quest"; 10749's falls through to the first page. The port does what 10749 does for both (kept).

## 6. Alchemy (10766, 10767)

1. **M: no `ON_ITEM_CREATE`.** Java moves 10766 to step 4 when the air stone or the potion is made and both are held, and 10767 to step 2 when a thousand of each potion are; the port only looked when the player talked to Zephyra/Veruti, so the tracker lagged. **F** `QuestScript::on_item_create` and `quests::notify_item_create`, fired by alchemy's conversion (each product) and the cube (Air Stones, the Tempest Stone); both scripts take global events. The talk checks stay: Java's event fires only when a new stack is created, so a thousandth potion added to a held stack never fires there (J, fixed). Tests `a_new_craft_moves_on_when_the_stone_is_made`, `the_last_potion_made_moves_the_alchemy_quest_on`. Backlog "No ON_ITEM_CREATE event (Q10766/Q10767 …)" removed.
2. Compared and matching: the Ertheia and class gates (fighters at Katalin, mystics at Ayanthe), tutorial 26, the two potion rewards, 10767's level 97, the 1000-each take and three tomes.
3. **J:** 10767's race page is `noErtheia.htm` in the datapack, `.html` in Java (kept from F237).

## 7. Blacksmith's Soul (10355, 10356, 10535)

1. **V: 10355's Enchanted Valley monsters were not Java's.** Java's `NYMPH_MONSTERS` is 23569, 23583, 23573, 23567, 23578, 23570, 19600, 23581; the port hunted 23569–23573, 23578–23581, so the Nymph Rose 23567 and the Flower Bud 19600 (both spawned in the valley) did not count toward the 3,000, and four Java leaves out (23571, 23572, 23579, 23580) did. **F** Java's list (with F237's Burnstein of the Command Post, 26136, kept). Test `blacksmiths_soul_counts_javas_enchanted_valley_monsters`.
2. **M: at step 7 the leaders' kills did not count.** Java's `actionForEachPlayer` counts every registered kill at step 7, the Dark Rider and Burnstein included; the port skipped them. **F**.
3. Compared and matching: 10355's round of the blacksmiths, five of each leader and five ingots, the whole party credited (`executeForEachPlayer`, no range), the reward; 10356's ingot, shadow weapon and research weapon +7, the crystals at Shadai or Ishuma, the reward; 10535's start on Mammon's first talk, 500 crystals and 500 ores with the party within 1000, Shadai then Ishuma, the reward and ingot.
4. **J:** 10356 registers the ten shadow weapons as quest items, so finishing or dropping the quest took every shadow weapon the player owned (F237, kept). Java's `SHADOW_WEAPON_6` returns the event name as the page (the port shows `31126-06.htm`), and its missing pages (`30756-09.html`, `34227-00a.htm`, `31126-00a.htm`) are answered with the port's started/completed pages.

## 8. Keucereus' roads, the Seed of Annihilation (10701, 10702, 10282)

1. **M: Klemis said "no quest" to who was done.** Java answers `32734-03.htm`. **F**. Test `klemis_has_a_page_for_who_is_done`.
2. **J:** 10282's `exitQuest(QuestType.ONE_TIME)` plays no finish sound, unlike every other quest of the batch; the port keeps the sound.
3. **J:** 10701/10702's accept (`32548-04.html`) sets no page in Java; the port shows it.
4. Compared and matching: levels 93/95/85, the introductions and orders, adena (with rates) and exp/sp, Allenos/Tepios' "no quest" once done.

## 9. Red Thread of Fate (10385)

1. Compared and matching: the start gates (85, sixth class, not Ertheia), the arrow hack, every step's button and its cond, the teleports (repeatable at the next step), the bow before Lanya within 120, the five gifts by skill and step, the messenger's spawn and attack, its kill for the killer, the Anghel Waterfall banner, Darin/Roxxy in either order, Biotin, the film and the instance's end, the reward (40 diamonds, the presentation skill). The Mysterious Dark Knight's talk is in `talking_island_past.rs` (Java gives him Biotin's page).
2. F246's fixes (the places answer at once, the altar calls the messenger again, the film's end closes only the past) were checked and stand.

## Left

- 10766/10767: `ON_ITEM_CREATE` is fired by alchemy only; a stone or potion that reaches the player another way (trade, a GM) moves the quest on at the next talk, as before.
- 10535: Java registers no quest items, so a dropped quest kept its crystals and ores; the port registers them (kept: the step takes them anyway).
