# Parity audit 6: quests below 10000, top levels

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`.
Port = `crates/gameserver/src/scripts/`. Severity: V visible in ordinary play,
M minor/edge, J Java's own bug.

**Quests covered (30).** These are the quests below 10000 that no F-entry in
`docs/PLAN_SALVATION.md`, no line of `parity-checked.md` and no quest of
`parity-audit-2026-12-23-round5-quests-a.md` names, the highest start level
first (another agent takes the same range from the lowest level up):
674, 675 (103); 737, 743, 790, 792, 823, 841, 931, 932 (102); 816, 817, 845,
846 (101); 824, 826, 827, 828, 829, 830, 831, 842, 843, 844, 923, 924, 928
(100); 760, 772, 775 (99, the lowest ids of that level).

Most of them came in with F237's block of 177 quests, which names none of
them one by one.

**Gaps.** None. Every quest in the selection is ported. 842 and 932 run on
the shared `faction_hunt_daily.rs`; 827–831 are the five Ashen Shadow dailies
of one shape.

Each quest was read line by line on both sides. The checks were: start
conditions and their refusal pages; every event and the cond it answers at;
kill credit; rewards and the page shown; completion, repeat and daily reset;
timers. The tests of the fixes are in
`crates/gameserver/src/game_loop/tests/quests_tests/round6_c.rs`.

## 817 Black Atelia Research

1. **M: the reward page without the powder.** Java `onTalk` (`:121`) shows
   `34051-06.html` at cond 2 only to a holder of the Black Atelia Powder, and
   the no-quest page otherwise. Port `q00817_black_atelia_research.rs:79`
   showed it at cond 2 alone. **F**: the page also wants the powder. Test:
   `kaysia_wants_the_powder_for_the_reward_page`.

## 843 Giant Evolution Control

1. **M: Krenaht refused to pay below level 100.** Java `onNpcMenuSelect`
   (replies 3101–3202, `:253`–`:401`) checks the cond and, for the doubled pay,
   the amity token, but no level. Port `q00843_giant_evolution_control.rs:167`
   also wanted level 100, and a player who had lost a level got nothing and no
   page. **F**: the cond alone. Test:
   `krenaht_pays_the_marred_giants_below_level_100`.
2. **M: the mission choice played the middle sound.** Java replies 21 and 22
   (`:243`, `:249`) call `qs.setCond(n)`, which plays nothing; the port called
   `set_cond(n, true)`. **F**: `set_cond(n, false)`, as in 841.
3. **J (already done the intended way): the plain hundred-kill pay.** Java
   3201 (`:340`) rolls the 50-kill mission's table (mostly the basic box),
   where 3202 and every other faction daily give the larger mission mostly the
   intermediate box. The port gives both 3201 and 3202 the larger table.
4. **J (already done the intended way): the day's-done page.** Java `:138`
   answers with `getAlreadyCompletedMsg(player)`, the one-time page, for a
   daily quest. The port uses the daily page.
5. Kept as F237 decided: Krenaht gives the Shine Stone his pages speak of,
   the mission replies check cond 1 and the trust (Java's set the cond back
   from any step), and the cond-1 talk offers the trusted `08a`.

## 928 100 Day Subjugation Operation

1. **M: the page after the hundredth trace.** Java pays the hundredth
   dimensional trace with `exitQuest(QuestType.ONE_TIME)` (`:115`), which keeps
   no restart time, so Lias answers `getAlreadyCompletedMsg(player)`, "You
   have already completed this quest", from then on. Port
   `q00928_100_day_subjugation_operation.rs:108` answered with the daily page,
   "resets at 6:30am every day", for good. **F**: the one-time page when the
   quest holds no restart time; the daily page still answers a day's run
   (where Java's one-time page is the J of 843 item 4). Test:
   `lias_after_the_hundredth_trace`.

## 775 Retrieving the Chaos Fragment

1. **J: most missions paid no box.** Java's `31595-10.html` (`:185`, `:209`,
   `:233`) gives `CHAOS_FRAGMENT` in the slot every other faction daily gives
   the basic supply box: 80 % of the 250 mission, 18 % of the 500 and 2 % of
   the 750. The fragment is a registered quest item, and the `exitQuest` right
   after takes it back, so those rolls paid nothing. The port copied this.
   **F**: the Blackbird Clan Basic Supply Box (47172), the set of the
   intermediate and advanced boxes (47173, 47174) the quest already pays.
   Test: `leona_pays_the_basic_box_not_a_fragment`.

## 675 What the Thread of the Past Shows

1. **M: the largest mission paid one adena short.** Java
   `Q00675_WhatTheThreadOfThePastShows.java` (case 7 of `34412-10.html`)
   gives 7,486,978 adena; cases 5 and 6 give 2,495,659 and 4,991,318. Port
   `q00675_what_the_thread_of_the_past_shows.rs:126` paid
   `2_495_659 * size`, which is 7,486,977 for the 90-petal mission. **F**:
   the three sums are listed as Java writes them. Test:
   `nerupa_pays_the_largest_petal_mission_javas_sum`.

## 841 Contamination Containment

1. **M: Irene refused to pay below level 102.** Java's reward replies
   (`onNpcMenuSelect`, 3101–3302) check only the cond and, for the doubled
   pay, the amity token. Port `q00841_contamination_containment.rs:183`
   also required level 102, and a player below it got no page at all.
   **F**: the level gate is gone. Test:
   `irene_pays_the_nymph_mission_below_level_102`.
2. **M: the mission choice played the middle sound.** Java replies 21–23
   call `qs.setCond(n)`, which plays nothing. The port called
   `set_cond(n, true)`. **F**: `set_cond(n, false)` (`:168`, `:173`, `:178`).
3. **J: the day's-done page.** Java answers a completed, not yet available
   quest with `getAlreadyCompletedMsg(player)`, the one-time page, where
   every other faction daily uses the daily one. **Left**: the port keeps the
   daily page, which is what Java means for a daily quest.

## 827 Einhasad's Order, 828 Eva's Blessing, 829 Maphr's Salvation, 830 The Way of the Giant's Pawn, 831 Sayha's Scheme

The five Ashen Shadow Revolutionaries dailies share one shape: a start NPC in
Gludin and a second one inside the instance (34151–34155) who pays.

1. **M: the field NPC answered only at cond 2.** Java `Q00827` 153–164 (and
   `Q00828` 158–169, `Q00829` 118–129, `Q00830` 152–163, `Q00831` 119–130)
   gives the report page (`34151-01.html` … `34155-01.html`) at any step;
   its button pays at cond 2 only. The port (`q00827_einhasads_order.rs:93`
   and the same match in the other four) gave the no-quest page at cond 1.
   **F**: the field NPC answers at any step; the pay button keeps its cond-2
   gate.
2. **M: the field NPC gave the no-quest page after the day's run.** Java
   `Q00827` 165–176 (and the same block in the four others) answers a
   completed quest at the field NPC with the start NPC's day's-done page
   (`34096-06.html` …), and offers the next day's quest at the start NPC only.
   The port reset and answered only at the start NPC. **F**: a completed quest
   gets the day's-done page from the field NPC, and from the start NPC until
   the reset. Test: `gludin_dailies_field_npc_answers_every_step` (all five).

## 846 Building Up Strength

1. **M: the pay buttons asked for level 101.** Java `onNpcMenuSelect` 533–655
   pays at cond 5, 6 or 7 with no level check. The port
   (`q00846_building_up_strength.rs:181`) also wanted level 101, so a player
   who had lost a level got nothing and no page. **F**: the cond alone. Test:
   `building_up_strength_pays_without_a_level_check`.
2. **J (already done the intended way): the single basic pay's SP.** Java 545
   pays 1,429,400 SP for 3101, where every other line is a multiple of
   17,429,400 (3102 pays twice that). The port pays 17,429,400.
3. **J (already done the intended way): the completed page.** Java 135 uses
   `getAlreadyCompletedMsg(player)`, the one-time quest's page, for a daily.
   The port answers with the daily page.
4. **J (already done the intended way): a level-101 player without the
   Royal Guards' trust.** Java 152 answers `royal_maestre_q0845_02a.htm`, a
   page of 845 that 846's folder lacks. The port answers 846's own
   `roayl_quartermaster_q0846_02a.htm` through the start conditions.
5. Left as F237 decided: the captives free on talk (the datapack has no page
   for Java's menu), the counts are kept under the ids they are written under,
   the boxes are 47175–47177, and the paid page is `…_13{,a,b}.htm`.

## 824 Attack the Command Post

1. **J (left): Elikia offers the quest.** Java 137–149 resets a completed
   quest that is available again at either NPC and answers `34089-01.htm`,
   Devianne's offer, from Elikia too. The port resets it and gives the
   no-quest page at Elikia; the offer stays Devianne's. No change.

## Compared and found matching

- **674:** Ceriel's three missions by Mother Tree Guardians level (6, 7),
  200/400/600 kills counted for the killer alone (`PARTY_QUEST = false`),
  Nerupa's pay (box table by mission, exp, faction points 100/200/300) and
  the daily reset. Kill log NpcString 92411 checked against Java. After the
  reset Java shows Ceriel's offer `34415-01.htm` from Nerupa too (J, as
  824 below); the port gives her no-quest page, the plain answer.
- **737:** Histy, Giant Trackers 4/8/9, 10/20/30 proofs for every party
  member in range, exp and 1/3/5 fighter stone shards.
- **743:** Ferin; the 2 % harpe calls (night beasts call 23561, day beasts
  23562), 15 % essence off a harpe, cond 2 on the essence, daily pay.
- **790:** Cyphona, 200/400/600 souls at Unworldly Visitors 0/1/2.
- **792:** Histy, 100/200/300 traces at Giant Trackers 0/6/7, after 10856.
- **823:** Mimyu, 100/200/300 stamens at Mother Tree Guardians 0/1/2,
  exp 5,536,944,000 per hundred.
- **931:** Cyphona, the beasts' 50 % Energy of Wind and 25 % El Fera calls,
  the 50 % El Floato call, memories at 50 % to 12 or 24 within party range.
- **932:** Belas through `faction_hunt_daily.rs`: random party member
  (`-1`, 3), 200/400 kills, Unworldly Visitors 4/5, NpcString 93211.
- **824:** level 100, Burnstein's kill credit for the party in 3D range
  (`executeForEachPlayer(…, true, false)`), Elikia's pay at cond 2 (F237),
  the daily reset at Devianne.
- **826:** level 100, eight certificates from the commanders to each party
  member in range at 100 %, the coupon at cond 2, and Neti's day's-done page
  `34095-08.html`.
- **816:** level 101, the trust-tiered mission pages (`return`,
  `select_mission`), the four missions gated by trust (F237), 200–800
  materials at 100 % per party member in range, the pay table by size (exp,
  SP and faction points are exact multiples; the largest box table as F237
  decided) with the level-reward refusal page, and the daily page.
- **845:** level 101, 10844 done and Royal Guards level 2, the three missions
  (trust 5 and 8), 40–120 supplies at 50 %, and the pay table with the
  level-reward refusal page.
- **828:** the captive's first talk counts for each party member at cond 1
  (no range in Java either), twenty for cond 2, the captive's shout and the
  random `captive-0{1..3}.html`.
- **829:** the goods crate gives each party member at cond 1 one crate and
  cond 2, then disappears.
- **830:** 45 elite soldiers per party member in range, with the NPC log.
- **831:** ten fragments from the altars at 100 % per party member in range.
- **827:** thirty map pieces at 100 % per party member in range.
- **842:** Sthor through `faction_hunt_daily.rs`: level 100 and Giant
  Trackers 1, the 400 mission from trust 3, the random party member
  (`-1`, 3) and 200/400 kills under `AncientGhosts`, the two box tables, exp,
  SP and faction points (the larger mission exactly twice), and the level
  refusal at the pay. Java's start button and `07a` check nothing; the port
  checks the offer and the trust (F176, F237).
- **844:** Krenaht's old boxes: Giant Trackers 2 and level 100, the 20 box
  mission from trust 4, ten or twenty boxes at 100 % for each party member in
  range, the two box tables and the level refusal. Java's pay also counts the
  boxes, which cond 4 and 5 already imply.
- **923, 924:** Shumadriba's dust and giants: the three missions at trust
  0/1/3, dust at 100 % for each party member in range (923), kills for a
  random party member (924, NpcString 92411 shown from cond 2), the three box
  tables, exp, SP and faction points.
- **760:** Kurtiz: the Dark Rider's death moves every party member at cond 1
  (no range in Java either), the reward box at cond 2 with the level refusal.
- **772:** Quincy: fifty souls of darkness at 10 % for a random party member,
  the faint souls of light at 40 % at any step, the three pay bands by faint
  souls held (under 1000, to 1999, 2000 up) and `33838-10.htm` for the day's
  done quest.
- The daily resets of all of them: a completed quest is offered again after
  06:30 and, in the port, the start refusal is shown at once when the level
  or trust is short (Java offers the start page and refuses at the next
  talk).

## Not reached

- The other level-99 quests no F-entry names (783, 930) and everything below
  them, for the next batch from the top; the other agent works up from the
  bottom.
- 833 (Devil's Treasure, Tauti) has no level condition at all; it is started
  from the Mystic Tavern instance and was left with the tavern.
