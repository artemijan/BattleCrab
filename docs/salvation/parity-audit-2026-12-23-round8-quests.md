# Parity audit 8: quests batch 3, Ertheia: Queen Navari's letters and the Seal line

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): the one M is fixed (**F**); of the seven J findings six are changed to what Java means and one (10795/10798's quest state on talk) already was.

Covered: batch 3 of `coverage/quests.md`'s "Suggested next audits", 30 quests:
10707, 10708, 10709, 10710, 10771, 10774, 10775, 10776, 10777, 10779, 10780, 10781, 10782, 10783, 10784, 10785, 10786, 10787, 10789, 10790, 10791, 10792, 10793, 10794, 10795, 10796, 10797, 10798, 10799, 10800.
The shared code they run on was read with them: `scripts/letters_from_the_queen.rs` (the eight letters; changed), `scripts/ertheia_dragon_valley_hunt.rs` (10799, 10800), and the monster lists and start-condition helpers the quests borrow from 10398, 10399, 10402, 10403, 10405, 10416, 10772, 10790, 10793 and 10796. `scripts/quests/letter_quest.rs` (audited in round 5) was not changed.

Findings: V 0, M 1, J 7.

## 10774, 10779, 10782, 10785, 10789, 10792, 10795, 10798: Letters from the Queen (`letters_from_the_queen.rs`)

1. **J: 10774's and 10779's town NPC answers a done step with its page.** Java `Q10774.onEvent` 73-105 and `Q10779.onEvent` 73-104 start `htmltext` at `event` and only `default` sets it to `null`, so `30070-03.html` / `30191-03.html` sent at cond 3 (a stale window's button, once the second scroll is given) shows the step's page again with nothing done. 10782, 10785, 10789, 10795 and 10798 start at `null` and set the page inside the `isCond` branch, so they show nothing; 10792 is written as 10774, and F194 already made it answer nothing, as 10789. Port `scripts/letters_from_the_queen.rs` had a third answer kind, `PagesAndSteps`, used by 10774 and 10779 only, that copied the quirk. **F**: both use `PagesOnly`, as 10792; the variant is gone. 10755 and 10760 (`Everything`, round 5) are outside this batch and unchanged. Test: `round8::a_letter_step_after_the_step_answers_nothing`.
2. **J: 10795's and 10798's `onTalk` make a quest state.** Java `Q10795.onTalk` 113 and `Q10798.onTalk` 113 call `getQuestState(player, true)`; `ScriptLink.showQuestWindow` runs every talk quest's `onTalk` to build the NPC's quest list, so any player who talks to Gregory, Hermit, Maximilian or Namo gets an in-memory CREATED state, and `LetterQuest.onPlayerLevelChanged` (which wants `qs == null`) then shows no letter mark on a level-up until the next login. The other six use `false`. Port `letters_from_the_queen.rs` `on_talk` reads the state without making one, for all eight, which is what Java means. Left as is.

## 10799 Strange Things Afoot in the Valley, 10800 Reconnaissance at Dragon Valley (`ertheia_dragon_valley_hunt.rs`)

No findings. The two Java differences already handled are F176 (the start buttons check race, level and, for 10800, 10799) and F204 (10799's `33973-04.htm` showed no page; `giveReward_<id>` took any id). Java `Q10800.onEvent` 81-84 answers an event with no quest state with the no-quest page where 10799 and the port answer nothing; both scripts' `onTalk` make the state (`getQuestState(player, true)`, port `ensure_qs`), and `showQuestWindow` runs it for every Namo talk, so only a hand-made bypass sent before ever talking to Namo reaches it. Not changed.

## 10707 Flames of Sorrow

No findings. (F176 and F178 stand: the start button checks Leo's offer; `spawnMonster` works only at a warning fire.)

## 10708 Strengthen the Barrier

No findings. (F176, F178 stand: `activateKey` works only at the Barrier Enforcer, whose default page `html/default/33960.htm` carries the button.)

## 10709 The Stolen Seed

1. **M: the Cursed Akum's kill skips Java's `setCond(0)`.** Java `Q10709_TheStolenSeed.onKill` (209-218) moves the quest from cond 2 with `qs.setCond(0)` and then `setCond(3, true)`; going through 0 is what makes `QuestState.setCond` store `__compltdStateFlags` (0x80000005: steps 1 and 3, step 2 skipped), which the quest log's QuestList carries. Port `scripts/quests/q10709_the_stolen_seed.rs:165` (before the fix) set cond 3 straight, so the log showed step 2 as done. **F**: through `set_cond(0, false)` first, as 10370/10372 (round 7). Test: `round8::b_q10709_akum_kill_goes_through_cond_zero`.

## 10710 Life Energy Repository

No findings. (F190 stands: the repository is 33962, the NPC whose default page carries `action`; Java's 33961 is 10709's control device.)

## 10771 Volatile Power

No findings. (F173 stands: a crusher grinds once.)

## 10775 In Search of an Ancient Giant

No findings.

## 10776 The Wrath of the Giants

1. **J: the device's button works at any NPC.** Java `Q10776_TheWrathOfTheGiants.onEvent` `spawn_narsides` (100-118) acts on `npc`, whichever NPC the player last talked to: sent by hand at Belkadhi it sets cond 2, writes the player's name as Belkadhi's title, claims him with the script value and spawns Narsides with Belkadhi as summoner. Port `scripts/quests/q10776_the_wrath_of_the_giants.rs:92` (F174 gated it to cond 1–3 but not to the NPC) did the same. This is the F178 pattern of 10707–10709; Java means the destroyed device. **F**: `spawn_narsides` is answered only at the device (32366). Test: `round8::b_q10776_narsides_wakes_only_at_the_device`.

## 10777 Reports from Cruma Tower, Part 2

1. **J: the owl's send-off button works at any NPC.** Java `Q10777_ReportsFromCrumaTowerPart2.onEvent` `despawn` (99-111) acts on `npc`: sent by hand at Belkadhi it sets cond 2 with no owl summoned, Belkadhi says the owl's line and casts its teleport (2588). Port `scripts/quests/q10777_reports_from_cruma_tower_part2.rs:72` took any NPC. **F**: `despawn` is answered only at the magic owl (33991). Test: `round8::b_q10777_report_goes_only_by_the_owl`. The same shape is in 10772's `despawn_owl` (`scripts/quests/q10772_reports_from_cruma_tower_part1.rs:70`, audited in round 5, outside this batch); not changed here.

## 10780 A Weakened Barrier

No findings.

## 10781 Ingredients to Enforcements

No findings.

## 10783 Traces of an Ambush

No findings. F176 (start gated) and F179 (reward only at cond 2) stand.

## 10784 The Broken Device

No findings. F176 stands.

## 10786 Resident Problem Solver

No findings. F176 stands.

## 10787 A Spy Mission

No findings. F176 and F191 (the search button only at a Suspicious Box) stand.

## 10790 A Mercenary Helper

No findings. F176 and F194 (only the reward button pays) stand. The port's module note says "after 10789", but Java (`Q10790_AMercenaryHelper.java` 70-79) has no completed-quest condition, and neither does the port.

## 10791 The Man of Mystery

1. **J: the 10790 refusal page has the wrong level band and the wrong speaker.** Java `Q10791_TheManOfMystery.java` 69 sends `restriction.html` to a Marauder who has not finished 10790. The page, copied from another quest, opens "Research Pio:" and asks for "Lv. 58-61", but the quest is Tracker Dokara's for 65–70 (`addCondLevel(65, 70, …)`, 66). **F**: `dist/.../Q10791_TheManOfMystery/restriction.html` now reads "Tracker Dokara:" and "Lv. 65-70". Test: `round8::c_ertheia_refusal_pages_name_their_own_quest`.

F176 and F194 (the captain only while its step is open; "thank" deletes only Kain; only the reward button pays) stand.

## 10793 Save the Souls

No findings. F176 stands.

## 10794 Investigate the Forest

1. **J: the 10793 refusal page names the wrong quest and the wrong speaker.** Java `Q10794_InvestigateTheForest.java` 100 sends `restriction.html` to an Ertheia mage who has not finished 10793 (Save the Souls). The page, copied from another quest, opens "Research Pio:" and asks for "Investigate the Forest" itself. **F**: the page now reads "Tracker Hatuba:" and asks for "Save the Souls". Test: `round8::c_ertheia_refusal_pages_name_their_own_quest`.

F176 and F194 (the box only at the Tombstone, after the hundred kills, once) stand.

## 10796 The Eye That Defied the Gods

No findings. F176 stands.

## 10797 Crossing Fate

1. **J: the Eye of Argos's refusal pages carry other NPCs' names.** Java `Q10797_CrossingFate.java` 74-75 sends `noErtheia.html` ("High Priest Orven:") and `restriction.html` ("Research Pio:"). Both are refusals from the Eye of Argos, the start NPC. **F**: both pages now read "Eye of Argos:". Test: `round8::c_ertheia_refusal_pages_name_their_own_quest`.

F176 stands.

## Compared and found matching

- **Letters 10774, 10779, 10782, 10785, 10789, 10792, 10795, 10798:** the two NPCs, the two scrolls (both registered quest items), the teleport location, start sound, level bands and Ertheia gate, the 10789 fighter / 10792 mage split (`canShowTutorialMark`), 10774's scroll hint (NpcString 1802592, 8 s; none of the others has one), the cond-2 step to cond 3 with the second scroll, the cond-3 pay (`giveStoryQuestReward`, then the exp/SP: 483,840/116, 635,250/152, 731,010/175, 807,240/193, 942,690/226 twice, 1,088,640/261, 1,277,640/306), the farewell NpcStrings 1802672–1802678, `exitQuest(false, true)`, which events answer at all (`default` gives nothing), the talk pages (`-01` at cond 2, `-04` otherwise for the town NPC; `-01` at cond 3 for the second); every html file exists and every button names an event the script answers. The `LetterQuest` part (mark, popup, teleport refusals, any bypass at cond 1, abandon) is `letter_quest.rs`, audited in round 5 and unchanged.
- **10799, 10800:** monster lists (11 and 8), level bands, condition pages and their order (race, level, then 10799 for 10800), the 200-kill count in `KillCount` / `KillCounts` for the killer only with the item sound below 200 and cond 2 at 200, the log counter (NpcStrings 579911 / 580011, shown from the first kill at cond 1), the pay at cond 2 and level ≥ the minimum (exit first, `giveStoryQuestReward`, 30 stones, 543,080,087 exp and 23,435 / 30,466 SP, `33973-08.html`), the six stones of `33973-07.html`, the talk pages by state.
- 10707: start conditions (level 46–51, 10395 completed, `33863-07.htm`); pages per cond; Leo's completed answer; warning fire's first-talk page by cond; `spawnMonster` (fire deleted, spirit at the player with random offset, 60 s, attack desire, one of two lines by a 1-in-2 roll); kill: own quest only, cond 1, 75 % chance, mark + item sound, thanking spirit for 5 s, cond 2 at exactly 5 marks; reward (story reward, 6,049,417 exp / 378 sp at level ≥ 46), `exitQuest(false)`; NpcString ids.
- 10708: start conditions (52–57, 10399); key given on start; `activateKey` at cond 1 (three Laikels, two Sealbreakers at the Enforcer with offset, 120 s, attack desire, key taken, cond 2), `33960-01.html` otherwise; reward 20,881,876 / 152.
- 10709: start conditions (56–61, 10403); memory fragment on start; `action` (fragment taken, Akum at +100/+100, Embryo at +200/+200, lines, invulnerable, 3 s timer), `33961-01.html` otherwise; `EMBRYO_DELAY` (cond 2, three lines, Cursed Akum at the Akum, both deleted); reward (6,000 soulshots A, 6,000 blessed spiritshots A, 3 blessed SoE, Paulina's set A, story reward, 990,000 adena, 5,598,386 / 175); pages per cond; NpcString ids.
- 10710: start conditions (61–65, 10406); `action` at cond 1 (cond 2, fragment, five embryos at the fixed spots for 120 s with line and attack desire), `33962.html` otherwise; Shuvann's pages; reward 15,207,327 / 750.
- 10771: start conditions (Ertheia, 44+, 10770); 20 fragments on start; Janssen's pages; crusher first-talk page; crusher talk by state/cond (`33990-01/-02.html`); grind 1–3 (Java `getRandom(1, 3)` inclusive) capped at what is held, three Fragment Eaters at the player for 70 s, item sound, cond 3 at 20 dust (cond 2 skipped as in Java); `DESTROY_COUNT` / `DESPAWN_MSG` / `DESPAWN` timers, screen message top-centre 5 s; reward 4,150,144 / 650 and the `30484-08.html` page at any cond; NpcString ids.
- 10775: start conditions (Ertheia, 46+, no prior quest in Java); pages; Belkadhi only at cond 2; kill: own quest, cond 1, energy + sound, cond 2 at 40; the nine monsters; reward 10,526,523 / 1,066.
- 10776: start conditions (Ertheia, 46+, 10775); core on start; Belkadhi's pages; device page at cond 1–3; busy device `32366-02.html`; Narsides at the fixed spot, his 62 s despawn, his pages for his owner; `spawn_mob` (line, despawn cancelled, minions after 4 s for 120 s, master after 2 more s, master's 120 s despawn); kill at cond 3 → cond 4 and the device freed; reward 10,046,941 / 1,161; NpcString id.
- 10777: start conditions (Ertheia, 46+, 10776); pages; `summon` (no owl within 700, owl at the fixed spot, 20 s despawn); `despawn` at cond 1 (timer reset to 4 s, cond 2, line, teleport cast); owl page at cond 1; reward 1,257,435 / 36.
- 10780: start conditions (Ertheia, `33845-01.htm`; 52–58, `33845-02.htm`); pages; Bacon's pages by cond; kill count to 80 then cond 2, own quest only; the six Sea of Spores monsters (shared `SEA_OF_SPORES_MONSTERS` equals Java's list); NPC log (578011, shown while count > 0 at cond 1); reward 15,108,843 / 914.
- 10781: start conditions (Ertheia `33846-00.html`; 52–58 and 10780, `33846-01.htm`); pages; kill: own quest, cond 1, fragment while < 80, cond 2 at 80 else item sound; the two monsters (shared `STAKATO_AND_LAIKEL`); reward 19,688,585 / 914.
- 10783: the kill list (`FORSAKEN_PLAINS_MONSTERS` plus 21258/21259, the same ten as Java's), the 70 % predator call on a cond 1 kill (spawned on the dead monster, 120 s, set on the killer, one of three shouts), the 80 % scrap on a predator kill, cond 2 at 50, the ITEMGET sound otherwise, the reward (story reward, 12,146,608 XP / 1,315 SP, one-time), the pages for each state, and the bypass chain 02→03→04→05, 07→08.
- 10784: the plateau list (20647–20650), one fragment per cond 1 kill, cond 2 at 200, the reward (story reward, 990,000 adena, 6,000 soulshots and spiritshots, 3 blessed SoE, Paulina's set, 14,369,328 XP / 1,578 SP), the start conditions (race, level 56–61, 10783 completed) and the pages.
- 10786: the fourteen Fields of Massacre monsters, the `KillCount` var, cond 2 at 150, the NPC log (KILL_MONSTERS_IN_THE_FIELDS_OF_MASSACRE, shown only at cond 1 with a count above 0, sent after each kill by the dispatcher as Java's `addKillId` tail), and the XP only at level 61 or above.
- 10787: the 30 % missive roll, cond 2 and page 03 on success, the purifiers within 150 of the box set on the player, the box deleted after 1 s (its spawn line respawns it, as Java's `onDecay`/`decreaseCount`), the box page only at cond 1, and the reward (17,234,475 XP / 750 SP from level 61).
- 10790: the start conditions in Java's order (level 65–70 `no_level.html`, race `noErtheia.html`, Marauder `no_quest.html`), the twelve stakatos, the `KillCounts` var, cond 2 at 300, the NPC log (KILL_STAKATOS), the no-quest page for a button pressed with no quest state, and the reward order (exit, story reward, 134,158,421 XP / 226 SP).
- 10791: the three cocoon kinds counting to five under the `27536` var with a sound each, the captain at the cocoon (random offset, 600 s) set on the killer, Kain near the killer (±100, random offset, 300 s, invulnerable, set on the captain), cond 2 without a sound, the captain's five stakatos on the first hit (±20, 120 s, once per captain), the captain kill at cond 2 counting under `27542` and moving through cond 1 to cond 3, Kain's first-talk page and "thank", and the reward (46,334,481 XP / 4,072 SP). A captain Kain kills credits no one, in Java (`Attackable.doDie` notifies only a player killer) and in the port; the next cocoon calls another.
- 10793: start conditions (race `00`, level 65–70 and mage class both `01`), the eleven undead, cond 2 at 200, the NPC log (KILL_THE_UNDEAD), the reward (86,636,593 XP / 226 SP from level 65).
- 10794: the 28 undead, kills counting on at cond 1 past 100 (each re-setting cond 1 with its sound, as Java), the Tombstone page only at 100+ kills without the box, the box through cond 2 to cond 4, the reward taking the box (93,856,309 XP / 4,072 SP from level 65), the NPC log.
- 10796: the eight valley beasts (`q10416`'s list, identical to Java's), cond 1 → 0 → 2 at 200 kills, the Eye's reward page only at cond 2 with 200 kills, the level-reward refusal below 70, the XP (178,732,196 / 261), the Hermit and Eye pages per state, the NPC log (DEFEAT_THE_BEASTS_OF_THE_VALLEY_3).
- 10797: the start conditions (level 70–75, race, 10796), the hundred beasts at cond 1, Daimon (27499, spawned at the Wall of Argos) only at cond 2, the reward at cond 3 (306,167,814 XP / 653 SP, one-time), the level-reward refusal, the NPC log (DEFEAT_THE_BEASTS_OF_THE_VALLEY_4).
- Every quest's bypasses in the dist pages lead to events the port handles at the step where Java handles them; all refusal and start pages exist.

## Not reached

- The letters' `LetterQuest` part was not re-read beyond the round 5 audit; the eight letters differ from 10755/10760 only in the fields compared above.
- `giveStoryQuestReward` and `exitQuest` internals (shared engine, audited in earlier rounds) were not re-read.
- Narsides' and the minions' AI after spawning (monster AI, not the quest script).
- Talk at a warning fire, the Enforcer or the control device for a completed quest through a generic Quest button: those NPCs' pages carry no such button (first talk / default page only).
- The client-side look of Kain's run (Java's `setRunning`) when he lands next to the player in 10791: the port sets him on the captain, which makes him run, but no test watches his move type.
- 10791's NPC log: Java's `getNpcLogList` is the default (empty), so its log shows only from the packet `onKill` sends; the port's `npc_log_list` returns both counts and so also shows them at the start and after a relog. Kept (what Java means); not a parity difference worth a fix.

## Added at merge

- **J, 10772 (round 5's file).** The same any-NPC `despawn_owl` button as
  10777: sent by hand at Janssen it finished the step with no owl. Fixed the
  same way; test `b_q10772_report_goes_only_by_the_owl`.
