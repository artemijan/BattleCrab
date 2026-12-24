# Parity audit 22: quests batch 6 — Penny's missions and the area dailies (85–103)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`: Q00561–Q00574, Q00576, Q00580–Q00588, Q00494, Q00497, Q00499, Q00752, Q00753, Q00773, Q00774 (31 scripts, with their html pages). Port = `crates/gameserver/src/scripts/`: `q00561_basic_mission_harnak_underground_ruins.rs`, `altar_and_fairy_missions.rs` (562, 565, 566), `q00563_basic_mission_bloody_swampland.rs`, `kartia_missions.rs` (564, 570), `kartia_incarnations.rs` (494, 497, 499; 495, 496, 498 read with them), `isle_of_souls_missions.rs` (567, 568), `seal_of_shilen_missions.rs` (569), `special_boss_missions.rs` (571–574, 576), `q00580_beyond_the_memories.rs`, `swampland_dailies.rs` (581–584), `fairy_settlement_dailies.rs` (585, 586, 773, 774), `isle_of_souls_dailies.rs` (587, 588, 752, 753), and the quest ctx helpers they call (`retarget_random_party_member`, `other_quest_done_today`, `exit_quest_type`, the kill dispatch's log-list tail).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round22_quests_b6_penny_dailies_tests.rs`.

General. Every script was read whole against the port: talk and event pages and their conditions, cond steps, kill counting and party rules, drops and chances, rewards (items, exp/SP, adena, Adventure Guild points), level and amity gates, daily reset, and the html pages' buttons. F176 and F212–F215 had already fixed most of what Java gets wrong in this block (rewards at any step, yesterday's dailies counting for today, buttons that set the quest back, scrolls of escape given at every click, the first click on the next day saying "no quest", kill credit to finished party members); each of those fixes was re-read and still matches what Java means. Every exp, SP, adena, point and item number of the 31 scripts matches. The kill dispatch sends the quest window after every kill for the killer (Java's `notifyKill` tail), so the scripts that never call `sendNpcLogList` themselves (587, 774) still update the window, as in Java.

## 1. Penny's guided missions (561, 562, 565, 566)

1. **M: 562, 565, 566: Penny's reward button before the host is done** answered nothing in the port; Java answers `34413-08.html` (the way to the host) and pays nothing. **F** (started quests only; before the start there is still no page). Test `q562_family_reward_too_early_answers_not_yet`.
2. Compared and matching: 561's way by Elisa (`ExTutorialShowId(55)`) and Milia, the faction help page on "hear it again" (`TutorialShowHtml help_faction.htm`), Hadel's scroll home at cond 5 with 580 done today and no page (Java's `null`); 562/565/566's way by Elisa, Bella or Rada and the Dark Elf Village's teleport device, the host's scroll and `usescroll`/`keepscroll`; 565's and 566's amity 3 and 4 (`34413-11.html`); the dailies each mission wants (581+582, 773+585, 774+586).
3. Kept from F212/F213: the way's buttons and NPCs work at their own step only; the host takes a player who skipped the way (cond 2–5 → 6); the host's scroll is given once and `usescroll` takes one scroll, not all.

## 2. Bloody Swampland (563) and the swamp dailies (580–584)

1. **M: 563: Penny's reward button before Vollodos's two quests are done** answered nothing; Java answers `34413-07.html`. **F**. Test `q563_reward_too_early_answers_not_yet`.
2. Compared and matching: 580's 200 ghosts (`AncientGhosts`), its start only with 561 under way (`33344-01.html`), `gotoharnak`, the 505,080 adena; 581–584's hundred kills and hundred trophies (drop chance 1, `giveItemRandomly` with the drop rate), the kill counter stopping one short, 582's and 584's "581/583 completed once" gate (`-08.htm`), the "Adventure Guild's mission" page at cond 2 by whether 562/563 is under way, the quest items taken on exit.
3. Kept from F212: the party pick (`getRandomPartyMemberState(killer, -1, 3, npc)`) picks among members on cond 1 only, so a finished member never eats the kill.
4. Left (M): Vollodos at 563's cond 3 shows `30137-02.html` again; Java shows the no-quest page. Harmless, the page only says to go back to Penny.

## 3. Kartia (564, 570; 494, 497, 499)

1. Compared and matching: 564's and 570's three dailies and the points per daily (100, 125, 150), 570's exp per daily and amity 2 (`34413-00.htm`), 564's single scroll and exp, the instance-zone help (`ExTutorialShowId(29)`), the Researcher's step at cond 2; 494/497/499's boss, box (34927, 34930, 34932), level ranges and pages (`33647-00a.html`, `33647-07.html`).
2. Kept from F214: the boss's death counts for who is in the labyrinth (a party's within the party range), not only for the last blow; the reward is refused only below the range, as its page says.
3. The backlog line "Not audited on its own: Q497" is closed (removed).

## 4. Isle of Souls, Nornil's Cave, Seal of Shilen (567, 568, 569) and their dailies (587, 588, 752, 753)

1. **M: 567, 568: Penny's reward button before the dailies are done** answered nothing; Java answers `34413-08.html`. **F**; 10567 (same script, not in this batch) has no such page in Java and is left as it was. Test `q567_q568_reward_too_early_answers_not_yet`.
2. Compared and matching: 567/568's way by Tapoy (10386 done) to Hesed, Hesed's scroll and `usescroll`, amity 5; 569's Georgio step and his scroll home once 493 is done today; 587's 400 kills around the tents and four modules (Control Golem: 50 % a Berserk Control Golem, 120 s, attacking the killer; Berserk: 40 % a module); 588's five larvae; 752's traces (5 % from Yin Spicula and the Elite Guard/Soldier, 10 % from the rest, 10 and 20 needed) and its 93 / 10386 gates (`lvl.htm`, `restriction.html`); 753's keys (20 % each, 30), the 10 % Golem Generator from the three officers (60 s, the screen message), four Battle Golems at each generator's death, Verna's Vaccine (half the generator's HP) and the vaccine taken at the end.
3. Left (M, datapack): nothing spawns 588's Spicula Larva (23304) in this datapack, so 588, and with it 568, cannot be finished. Not a script fault.
4. Left (M): 753's vaccine is taken on a skill that lists the generator among its targets; Java asks for the caster's target to be the generator. Same for a single-target skill.

## 5. Penny's boss missions (571–574, 576)

1. Compared and matching: the boss lists, five kills by the player's own hand within the party range for 571–573 (count, sound, window), one boss for the party for 574/576, the levels and amity (`34413-00.htm`), 574's and 576's scrolls, 576 one-time.
2. Kept from F213: 571 and 572 show the mission to a player with more amity than they were written for (Java showed the refusal and started all the same).

## 6. Fairy Settlement dailies (585, 586, 773, 774)

1. Compared and matching: 585's 100 Traces of Mutation and 586's 25 shells (chance 1, the killer only), 774's 300 kills within the party range, 773's 200 fairies and 200 satyrs for every party member within 1000, its reward only from level 88 (`getNoQuestLevelRewardMsg`), the window at login, and the cross-quest notes to 749 (F217).
2. **J (implicit):** 773's "done today" answer is Java's generic "already completed" message; the port gives the daily one, as every other daily here.

## Left

- 563: Vollodos repeats `30137-02.html` at cond 3 where Java shows the no-quest page (M, harmless).
- 588: Spicula Larva (23304) has no spawn in the datapack, so 588 and 568 cannot be finished (datapack).
- 753: the vaccine's half-HP blow checks the skill's targets, not the caster's current target (M).
