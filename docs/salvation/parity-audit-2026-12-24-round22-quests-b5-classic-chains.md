# Parity audit 22: quests batch 5, the classic chains at 40–64

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`, html pages from the same folders).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Covered: batch 5 of `coverage/quests.md`'s "Suggested next audits", 29 quests:
134, 135, 136, 138, 139, 140, 141, 183, 184, 185, 186, 187, 188, 189, 190, 191, 115, 648, 371, 386, 482, 483, 10353, 744, 745, 747, 748, 762, 763.
The shared helper `scripts/quests/nikola_contract.rs` (184 and 185) was read and changed with them; the Cruma Tower `Alarm` AI (`scripts/ai/areas/cruma_tower/cruma_alarm.rs`) was compared by F175 and not reread.

Each quest was read whole: every `onEvent` case, every `onTalk` page per NPC and step, the kill credit (chances, `getRandomPartyMember` / `getRandomPartyMemberState` / the script's own party pick, range checks), rewards (items, adena, exp/sp, level caps), the start gates (`addCond*`, the talk's own checks), the repeat type and the daily reset, and the html pages: every page the port names was checked against the files, and every `bypass` in the pages against the events the port answers.

The pass was built with `cargo clippy -p gameserver --all-targets` and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round22_quests_b5_classic_chains_tests.rs`.

Findings: V 1, M 5, J 33 (a J that recurs across quests is counted once per quest); all fixed. "Left" lists what was kept as Java has it.

Most J findings are round 8's and 9's shape: Java's `onEvent` acts on whichever NPC the player last talked to (`RequestBypassToServer` → `processQuestEvent` checks only reach), and several go-ahead buttons check no step, so a page sent by hand moved the quest back, skipped a hand-in or paid at the wrong NPC. Each page is named after the NPC that shows it (`30067-06.html` is Glyvka's, `enron_q0744_03.htm` Enron's); the fix answers a page only at its NPC (`event.starts_with(npc id)` where the file names carry the id, as 237 does, or `ctx.npc_id == …`) and gives each go-ahead its own step.

## 1. Temple Missionary, Temple Executor, More Than Meets the Eye, Temple Champion 2 (134, 135, 136, 138)

`scripts/quests/q00134_temple_missionary.rs`, `q00135_temple_executor.rs`, `q00136_more_than_meets_the_eye.rs`, `q00138_temple_champion_part2.rs`.

1. **J: 134's go-ahead buttons work at any step.** `30067-06.html` sets cond 2 and `31418-03.html` cond 3 with no check, so a player at cond 4 holding the three reports sent the quest back to the fragment hunt. **F** 06 only at cond 1, 03 only at cond 2. Test `a_q00134_glyvka_go_ahead_takes_its_own_step_at_glyvka`.
2. **J: 135's go-ahead buttons work at any step.** `30068-04.html` (cond 2) and `30291-07.html` (cond 3, unsets `talk`) likewise sent a finished hunt back. **F** 04 at cond 1, 07 at cond 2 after Alex's talk set `talk`.
3. **J: 134, 135, 136, 138 answer each other's NPC pages.** **F** every page at its NPC.
4. Compared and matching: 134's traitor spawn (99 in 100, +20/+20, 60 s), fragment chances, tool exchange by tens, reports, reward (15,100 adena, 30,000/2,000 under 41); 135's drop order (cargo, crystals, maps), chances out of 1000, Pano/Sonin flags, Alex's map check, reward (16,924, 30,000/2,000 under 41); 136's `giveItem` helper, the mirror's double ectoplasm and the extra roll, Errickin's two-talk stabilizing, Clayton's book, reward (9648 + 67,550); 138's start gates (36, 137 done), manifesto, relics count and sounds, Sla's memo pages, reward (84,593, 187,062/20 under 42). F169/F170/F183 hold.

## 2. Shadow Fox 1–3 (139, 140, 141)

`scripts/quests/q00139_shadow_fox_part1.rs`, `q00140_shadow_fox_part2.rs`, `q00141_shadow_fox_part3.rs`.

1. **J (pay): 139's flag button opens the reward without the hand-in.** `30896-11.html` sets `talk` at any step. At cond 2, F170 gates the reward `30896-19.html` on cond 2 + `talk` (meaning "fragments handed in"), so 11 then 19 paid 14,050 adena and the exp with no fragment or chest; the flag also stopped the drops. **F** 11 only at cond 1; 13 (cond 2) only at cond 1 with the flag. Test `a_q00139_no_reward_without_the_fragments`.
2. **J: 140's go-ahead buttons at any step.** `30895-07.html` sent cond 3/4 back to 2; `30912-06.html` / `30912-09.html` set the flag and cond 3 from anywhere (09 skipped Xenovia's talk at cond 1). **F** 07 at cond 1, 06 at cond 2, 09 at cond 2 with the flag.
3. **J: 141's buttons at any step.** `30894-06.html` sent cond 3/4 back to 2; `30894-15.html` set `talk=2` before the reports were taken, and `30894-18.html` moved to cond 4 at `talk` 0 or 1, both skipping the hand-in. **F** 06 at cond 1, 15 at cond 3 with `talk=1`, 18 at cond 3 with `talk=2`. Test `a_q00141_go_ahead_does_not_undo_the_hunt`.
4. **J: each answers the other NPC's pages** (140's Kluck/Xenovia). **F** every page at its NPC.
5. Compared and matching: start gates (37+, previous part done, 139's 30896-03 for a low level), 139's 68 % drop with the 1-in-11 chest, the 3-in-20 failed analysis, rewards (14,050 / 18,775 / 88,888, exp under or at 42), 140's crystal chances and the 8-in-10 oxide forging, 141's report chances and the 30 reports. F169/F170 hold.

## 3. Relic Exploration and Nikola's contracts (183–191)

`scripts/quests/q00183_relic_exploration.rs`, `nikola_contract.rs` (184, 185), `q00186_contract_execution.rs` … `q00191_vain_conclusion.rs`.

1. **M: 184/185's low-level offer is a missing file.** Java names `30621-02.html`; the file is `30621-02.htm`, so Nikola showed nothing to a player under 40 (reachable only after losing levels, since 183 starts at 40). **F** the `.htm`. Test `a_q00184_low_level_offer_page_opens`.
2. **J: the device's alarm button spawns the alarm on any NPC.** `32366-03.html` reads `npc` as the device: sent by hand at Lorain at memo 3 it set Lorain's `SPAWNED`/`PLAYER_ID` and made her the alarm's summoner. **F** with item 3.
3. **J: every Nikola-chain page answers at any NPC.** Steps are memo-gated in Java, but e.g. Luka's `31437-06.html` paid at Lorain, Kusto's `30512-02.html` at Shegfield. **F** each page at its NPC (183's `Contract` / `Consideration` at Nikola). Test `a_q00186_luka_pays_at_luka_only`.
4. Compared and matching: every memo step and page of 183 and 186–191; the start gates (40/41/42, the previous quest, Lorain's certificate for 186/187, 188's "no certificate, 184 done, or 185 done with 186/187 untaken" exactly as Java's talk has it); Lorain's metallograph / broken-pieces payout; 186's range-checked accessory drop; all rewards (18,100; 72,527 + 203,717/14,032; 105,083; 93,383; 98,583; 121,527; 109,427; 117,327; exp under the per-quest cap). F175/F176 hold.

## 4. The Other Side of Truth, An Ice Merchant's Dream (115, 648)

`scripts/quests/q00115_the_other_side_of_truth.rs`, `q00648_an_ice_merchants_dream.rs`.

1. **J: 115's Rafforty, Misa and Kier pages answer anywhere.** E.g. `32020-15.html` (Rafforty's wing-flap step) moved the quest at Misa. **F** each at its NPC; the sculptures' pages already go by the sculpture's bit. Test `a_q00115_rafforty_buttons_only_at_rafforty`.
2. **J: 648's buttons answer at the wrong NPC.** Rafforty's `REWARD` bought the crystals at the ice shelf, the shelf's game (`32023-*`, `REPLY4/5`) ran at Rafforty. **F** each at its own NPC. Test `a_q00648_crystals_sell_at_rafforty_only`.
3. Compared and matching: 115's whole sculpture logic (F184's bit rewrite checked against Java's four copies: the third offers the piece, the fourth `ex == 15 - bit` ends the search), finish/finish2 with and without the tablet, the thunder and wing-flap sounds, reward 193,350 + 956,590/229 at 53; 648's ACCEPT (cond 1 after 115, else cond 2 at once, as Java), every 115-dependent page pair, the 300/1,200 crystal prices, the shelf's guessing game, `getRandomPartyMemberState(-1, 3)` drops with the hemocyte only at cond ≥ 2 after 115. F185 holds.

## 5. Shrieks of Ghosts, Stolen Dignity (371, 386)

`scripts/quests/q00371_shrieks_of_ghosts.rs`, `q00386_stolen_dignity.rs`.

1. **V: 371's low-level refusal is a missing file.** Java names `30867-03.htm`; the file is `30867-03.html`, so a player under 59 talking to Reva got a blank window. **F** the `.html` (J, fixed). Test `a_q00371_low_level_refusal_opens`.
2. **J: 371's Reva and Patrin answer each other's buttons** (the urn purchase at Patrin, the appraisal at Reva). **F** each at its NPC.
3. **M: 386's kill credit.** Java's own `getRandomPlayerFromParty` lists the killer twice when started, with no range check, then every started party member (the killer again) within `AltPartyRange` 3D of the monster, and picks uniformly. The port used `getRandomPartyMemberState(-1, 3)`: the killer weighted three times and range-checked even solo, and a pick standing too far dropped nothing instead of never being a candidate. So a killer whose servitor landed the blow from afar got no ore, and a party with a far member lost drops. **F** Java's candidate list. Test `a_q00386_the_killer_far_off_still_gets_the_ore`.
4. Compared and matching: 371's urn prices (×1000 + 15,000 / 37,700 at 100), the quit payout, the appraisal table (2/30/30/15/23), drops by one roll out of 1000; 386's start (58, the question mark 336), every ask number (3, 5, 6, 8, 9, 10–18, 19–27, 55–63), the board deal, `takeHtml` / `beforeReward` pages, three lines or none at six picks paying 4 or 10 of one of 33 parts, the per-monster ore chances (Crimson Drake's 20.2 as 21 in 1000). F182/F186 hold.

## 6. Certification of Value, Recertification, Intended Tactic (10353, 482, 483)

`scripts/quests/q10353_certification_of_value.rs`, `q00482_recertification_of_value.rs`, `q00483_intended_tactic.rs`. None of the four NPCs spawns in Salvation's data.

1. **J: Kyuori's `02` page leads to nothing.** 482's `oman_cuori_q0482_02.htm` links to `04`, which Java's switch does not list, so the button closed the window. **F** `04` opens at Kyuori. Test `a_q00482_kyuori_second_page_opens`.
2. **J: 483's first talk after the daily reset offers nothing.** Java sets the state back to CREATED and `break`s out with the no-quest page. **F** the quest is offered on that talk, through `start_condition_html` (round 7's 764 rule). Test `a_q00483_offer_right_after_the_reset`.
3. **M: 482's offer after the reset skipped the start conditions** (the port's F180 rework fell through to the offer page). **F** `start_condition_html` at Rieyi, as above.
4. **M: 483's tenth truthful blood was silent.** Java's `onKill` sets cond 2 again when `giveItemRandomly` reaches ten: no new step, but the middle sound. **F** the same call.
5. **J: Kyuori's buttons (10353 `33358-03/06`, 482 `02/07`) answer at any NPC.** **F** at Kyuori only.
6. Compared and matching: 10353's pages per step, ten kills of the 37 tower monsters, the dummy-monster kill log, reward 3,000,000/720 + token; 482's F180 rework (ten kills of any kind after the go-ahead, Kyuori pays at cond 3, buffs to the player and summons); 483's 10 % loyal blood, the bosses' truthful blood, the two `endquest` outcomes, daily exit. Rieyi's `Rieye` buff/teleport script is missing in Java too (left as Java, as F181 recorded).

## 7. The outlaw hunts and the Gainak/Argos dailies (744, 745, 747, 748, 762, 763)

`scripts/quests/q00744_the_alligator_hunter_returns.rs`, `q00745_the_outlaws_are_incoming.rs`, `q00747_defending_the_forsaken_plains.rs`, `q00748_endless_revenge.rs`, `q00762_an_ominous_request.rs`, `q00763_a_daunting_task.rs`.

1. **J: the go-ahead and reward buttons answer at any NPC.** 744's Flutter reward paid at Enron, 745's Mouen reward at Kelios, 747's Paterson reward at Eblune, 748's Mathias reward at Shuvann, 763's Andrei reward at Janitt (and each go-ahead likewise). **F** each at its NPC. Test `a_q00744_flutter_pays_at_flutter_only`.
2. **M: 762's offer after the daily reset skips the start conditions.** Java answers the first talk after the reset with `31522-01.htm` straight, past race, level band and mage group; the start button then refuses (F176). **F** `start_condition_html` first, as round 7 did for 764. Test `a_q00762_offer_after_the_reset_checks_the_level`.
3. Not a finding: 744, 747 and 748's `COMPLETED → setState(CREATED)` branch with a blank page is dead code: they exit as `REPEATABLE`, which deletes the state.
4. Compared and matching: the start gates (744 40–45 main class, 745 46–55 subclass, 747 56–60, 748 61–64, 762 65–70 non-Ertheia mages, 763 70–75), each hunt's monsters and counts (150 leathers; 20/50/80; 200+200 marks; 200 slaughterer marks; 50 bones then blood at 15 %; 200 eyes + 200 malice), rewards (7,574,218/1,380; 39,862,785/3,750; 37,709,985/4,701 + Paulina's set A; 49,177,227/3,193; 762's blood table to ten boxes; 474,767,890/5,026), 762/763's screen messages. F172/F176/F177/F193/F196 hold.

## Left

- 188's offer after 184: Java's talk offers Seal Removal to any player who finished 184 and holds no certificate, which includes one who spent the certificate on 186; for 185 it checks that neither 186 nor 187 was taken. Possibly meant as a choice like 184/185, but nothing in the pages says so; kept as Java's code has it.
- 745's buttons return their page even when the step check fails (`kelios_q0745_03.htm` at cond 2, `mouen_q0745_03.htm` off the subclass): the page shows, nothing moves or pays. As Java.
- 10353's Rieyi buttons name a `Rieye` script that does not exist in Java either.
- 10353/482/483's NPCs (Rieyi, Kyuori, Ende) spawn nowhere in Salvation's data; the quests run only where a GM places them (as F180/F181 recorded).
