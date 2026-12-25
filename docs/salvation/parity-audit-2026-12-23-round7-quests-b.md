# Parity audit 7: quests batch 2, levels 76–84

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): every V and M fixed (**F**); the J findings are done as Java means (901 changed; 61, 488, 10452 and 10532 already were).

Covered: batch 2 of `coverage/quests.md`'s "Suggested next audits", 31 quests:
10521, 10522, 10523, 10524, 10525, 10526, 10527, 10528, 10530, 10531, 10532, 10534, 10452, 764, 765, 10370, 10371, 10372, 491, 61, 901, 10501, 10502, 10503, 10273, 10274, 476, 485, 488, 489, 119.
The shared code they run on was read with them: `scripts/queen_navaris_letter.rs` (10521, 10525), `scripts/ertheia_assassination.rs` (10523, 10524, 10527, 10528), `scripts/weakening_forces.rs` (764, 765), `scripts/dragon_valley_hunt.rs` (10531, 10532), `scripts/quests/soul_cloak.rs` (10501–10503) and `scripts/quests/adventurer_daily_hunt.rs` (485, 488, 489). `scripts/quests/letter_quest.rs` (10521, 10525, 10530) was not changed.

Findings: V 0, M 5, J 5.

## 764 Weakening the Varka Silenos Forces, 765 Weakening the Ketra Orc Forces

1. **M: the offer after the daily reset skips the start conditions.** Java `Q00764` 212-221 (765 the same) answers the first talk after the reset with `setState(State.CREATED)` and the no-quest page; the next talk goes through `Quest.notifyTalk`, which reads the start conditions (`addCondLevel(76, 80, "33853-00.htm")`, `addCondNotRace(ERTHEIA, "33853-07.html")`) for a CREATED state before `onTalk`. F201 made the port offer the quest on that first talk (`scripts/weakening_forces.rs:108-112`), but straight to `01.htm`, past the conditions: a player who finished the daily at 80 and is now 81 is offered a quest whose start button (`04.htm`, gated by F176) then does nothing. **F**: after the state goes back to CREATED the talk answers with `start_condition_html` when it refuses, as the dispatcher does for every other CREATED talk. Test: `round7_b::a_weakening_forces_offer_after_the_reset_checks_the_level`.

## 10521 Queen Navari's Letter: Varka Silenos Barracks, 10525 Queen Navari's Letter: Ketra Orc Outpost

Nothing found (see below).

## 10522 The Dark Secret of Varka Silenos, 10526 The Dark Secret of the Ketra Orcs

Nothing found (see below).

## 10523, 10524, 10527, 10528: the assassinations

Nothing found (see below).

## 10501 Zaken, 10502 Freya, 10503 Frintezza Embroidered Soul Cloak

1. **M: the fragments counted the height.** Java `Q10501_ZakenEmbroideredSoulCloak.actionForEachPlayer` (59; the same line in `Q10502` 64 and `Q10503` 60) gives fragments only to a member with `LocationUtil.checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: `includeZ` is false, so the range is flat. Port `scripts/quests/soul_cloak.rs:96` used `geo::distance::within_3d`, so a command-channel member on another floor or ledge within 1,500 on the map but more than 1,500 away in 3D got nothing at Zaken, Freya or Scarlet van Halisha. **F**: the gate is `QuestCtx::in_range_of_npc(player, AltPartyRange, false)`, as 10874's. Test: `round7_b::soul_cloak_fragments_ignore_height`.

## 10531 Odd Happenings at Dragon Valley, 10532 Uncovering the Conspiracy (`dragon_valley_hunt.rs`)

1. **J: 10532's Namo answers nothing at cond 1.** Java `Q10532.onTalk` (129) starts `htmltext` at `null`, where `Q10531.onTalk` (133) starts it at `getNoQuestMsg(player)`; at cond 1 neither sets a page, so 10531 shows the no-quest page and 10532 shows nothing (and, its answer not being the no-quest page, stays in Namo's quest list). The two scripts are the same quest for two halves of the valley; the difference is a slip in one of them. Port `scripts/dragon_valley_hunt.rs:87` shows the no-quest page for both, the 10531 answer. Left as is (the port does what Java means). Both `onEvent`s start at `null`, as the port's.

## 10452 Is It Edible

1. **J: a kill at cond 2 sets cond 2 again.** Java `Q10452_IsItEdible.onKill` 174-178 checks for the three items after the switch whatever the cond, so every kill of the three kinds made at cond 2 calls `setCond(2, true)` again and replays the middle sound. Port `scripts/quests/q10452_is_it_edible.rs` checks the kill at cond 1 only, which is what Java means. Left as is.

## 10530, 10534, 10273, 10274

No finding; what was compared is listed below.

## 10370 Menacing Times

1. **M: Gerkenshtein's step skips Java's `setCond(0)`.** Java `Q10370_MenacingTimes.java` 144-150 moves the quest from cond 2 with `setCond(0)` and then `setCond(3, true)`; going through 0 is what makes `QuestState.setCond` store `__compltdStateFlags` (0x80000005: steps 1 and 3, step 2 skipped), so the quest log's QuestList carries the flags. Port `scripts/quests/q10370_menacing_times.rs:96` set cond 3 straight. **F**: through `set_cond(0, false)` first, as 10364/10365 do. Test: `round7_b::q10370_and_q10372_gerkenshtein_steps_go_through_cond_zero`.

## 10371 Grasp Thy Power

1. **M: the count's sound went to the party member.** Java `Q10371_GraspThyPower.java` 138-197 picks the credited member with `getRandomPartyMemberState(killer, 1, 3, npc)` but plays `ITEMSOUND_QUEST_ITEMGET` with `playSound(killer, …)`; only the NPC log goes to `qs.getPlayer()` (206). Port `scripts/quests/q10371_grasp_thy_power.rs:110` played it through the re-targeted context, so the member heard it and the killer did not. **F**: the sound is played to the killer, the log still to the member. Test: `round7_b::q10371_count_sound_goes_to_the_killer`.

## 10372 Purgatory Volvere

1. **M: the report step skips Java's `setCond(0)`.** Java `Q10372_PurgatoryVolvere.java` 95-103 takes the essences, gives the report, then `setCond(0)` and `setCond(3, true)` (flags 0x80000005). Port `scripts/quests/q10372_purgatory_volvere.rs:77` set cond 3 straight. **F**: through `set_cond(0, false)` first. Test: `round7_b::q10370_and_q10372_gerkenshtein_steps_go_through_cond_zero`.

## 491 In Nomine Patris

No findings.

## 61 Law Enforcement

1. **J: Kekropus' `32138-09.html` button shows no page.** Java `Q00061_LawEnforcement.java` 104-111 sets cond 3 but never sets `htmltext`, so the press answers with nothing although the page (sending the player to Eindburgh) ships and `32138-08.html` links to it. Port `scripts/quests/q00061_law_enforcement.rs:79` already shows the page at cond 2 (what Java means) and nothing otherwise. Left as is; nothing to change.

## 901 How Lavasauruses Are Made

1. **J: the count closes only on the kill after the last fragment.** Java `Q00901_HowLavasaurusesAreMade.java` 208-220 gives a fragment while under ten and checks `gotAllQuestItems` only in the `else` arm, so after the fortieth fragment the step stays at cond 1 until one more kill of a kind already at ten; the quest log keeps saying hunt with every fragment in the bag. Port `scripts/quests/q00901_how_lavasauruses_are_made.rs:136` copied it ("as written"). **F**: the check runs after the give too, so the last fragment moves the quest to cond 2 (a later kill at ten still does too). Test: `round7_b::q901_last_fragment_closes_the_count`.

## 476 Plain Mission, 485 Hot Spring Water, 488 Wonders of Caring, 489 In This Quiet Place

1. **J: 488's Adventurer shows the cond 1 reminder at cond 2.** Java `Q00488_WondersOfCaring` 120 answers the Adventurer at cond 2 with `32327-05.html` ("Just so you don't forget… collect 50 Relic Boxes"), where 476 (137), 485 (121) and 489 (117) send `32327-06.html`; 488's own `32327-06.html` ("The hero returns!… take the 50 Relic Boxes you collected to Dolphren") is in its folder and nothing else sends it. Port `scripts/quests/adventurer_daily_hunt.rs:100` sends `32327-06.html` for all three family quests, which is what the page set means. **F** (already the port's behaviour; kept and now pinned): test `round7_b::q488_adventurer_greets_the_returning_hunter_at_cond_2`.

## 119 Last Imperial Prince

No new finding. F197 (quitting without the brooch drops the quest instead of completing it, `scripts/quests/q00119_last_imperial_prince.rs:92`) was re-read against `31453-08.html` ("Try again after you obtain it. This quest is terminated.") and stands.

## Compared and found matching

- **10521, 10525 (`queen_navaris_letter.rs` over `letter_quest.rs`):** `setIsErtheiaQuest`, levels 76–80, the mark for Ripper (186) or Stratomancer (187) only, the start scroll to Goddard (46731) and the teleport (147711, -52920, -2728), the start voice `Npcdialog1.serenia_quest_13`; both scrolls registered as quest items; Gregory's `02.htm` at any state, `03.htm` only at cond 2 (cond 3 and the Barracks/Outpost scroll 46730/46732); Hansen's/Lugonnes' `02.htm` only at cond 3, the level-76 check with the no-reward-level page, 1,277,640 exp / 306 SP, the story reward, the 8 s top-centre "You have completed all of Queen Navari's Letter" (1802678), one-time exit; Gregory's `01.htm` at cond 2 and `04.html` otherwise, the second NPC's `01.html` at cond 3, the no-quest page elsewhere. The `LetterQuest` base itself was audited in round 5 and not re-read beyond what these two call.
- **10522, 10526:** start conditions and their pages (10522: not Ertheia or not FIGHTER_GROUP `33853-00a.html`, level `33853-00.html`; 10526: not Ertheia `33852-00a.html`, not MAGE_GROUP and level `33852-00.htm`); `02`/`03` at any state, `04` starts, `07` at cond 2 with the level-76 check and 492,760,460 exp / 5,519 SP; the talk pages by state; the kill lists (7 + 2 Varka, 9 + 5 Ketra, the two backups each), killer only; a backup shooter or wizard spawned on the dead one's spot and heading for 60 s with "You dare interfere with Embryo? …" (1802372) and an attack desire on the killer, also after the count is full; 100 of each backup with the item sound up to the cap; cond 2 when both are full; the NPC log at cond 1.
- **10523, 10524, 10527, 10528 (`ertheia_assassination.rs`):** Ertheia, class group (FIGHTER at Hansen, MAGE at Lugonnes), levels 76–80 and the previous quest, with Java's pages (F199's `33852-00a.htm` for 10527's missing `.html`); `02`/`03` at any state, `04` starts, `07` at cond 2 with the level-76 check and 327,446,943 (commanders) or 351,479,151 (chiefs) exp with 1,839 SP; talk pages by state; the kill at cond 1 only, killer only; the chiefs' "Come, Kampf/Belos! Protect me!" (1802369/1802370), the clone spawned on the chief for 120 s with an attack desire on the killer, before cond 2.
- **764, 765 (`weakening_forces.rs`):** level 76–80 and not-Ertheia gates and pages; the fighter/mage split at the talk (`00.htm`); the badge ids, monster lists and General's chances (0.85 Varka, 0.35 Ketra); the Soldier's Badge at 0.15 to 50 with cond 2, and the same kill rolling a General's Badge at once (Java's two `if`s), up to 900; the ten reward tiers (Java's ten branches: 19,164,600 exp, 191,646 SP and one Steel Door Guild Box per tier of 100 General's Badges, capped at ten) only with 50 Soldier's Badges; the daily exit; `06.html` before the reset; F201's offer at once.
- **10530:** the `LetterQuest` base (level 81–84, not Ertheia, `Npcdialog1.kekrops_quest_15`, the Giran scroll and teleport to 84015 147219 −3395, the mark for every class); Jeronin's `30121-03.htm` at cond 2 only (cond 3, the Dragon Valley scroll), Namo's `33973-03.html` at cond 3 only (story reward, 1,533,168 exp and 306 SP from 81, NpcString 1802574 at the top for 6 s, one-time); talk pages by NPC and cond; the invisible NPC's 1802562 hint at cond 3 only.
- **10531, 10532:** start level 81–84 with the no-quest page; pages 02/03/05 on any state, the start at 04; 200 kills at cond 1 counted on the killer only (`KILLED_COUNT`), item sound before the last, cond 2 with the middle sound; the reward at cond 2 only with the level-81 check and `getNoQuestLevelRewardMsg`; 651,696,104 exp and 23,435 / 30,466 SP; one-time; the NPC log (553111 / 553211) at cond 1 only. F204's monster swaps (23440 for 20146, 23433 for 23426) stay.
- **10534:** start 81–84 with 34221-08; 02/03 any state, the start at 04; flashes 1 a kill at 0.7 up to 50 with the champion bonus (the npc overload), cond 2 at 50; pages 05/06 by cond; the reward at cond 2 only with the level check; 362,053,391 exp, 19,840 SP; one-time.
- **10452:** start from 81 with 32743-08; 02/09/10/11 any state, the start at 03; one item per kind while not held (F204 keeps each kind to its own item), item sound, cond 2 when all three are held; talk at cond 2 takes the three and sets cond 3 silently; 299,940 adena (rated), 14,120,400 exp, 3,388 SP at cond 3 (F204); `Complete.html` once done. Java's last check sets cond 2 again on every kill made at cond 2 and replays the middle sound (J, a stray sound); the port checks the kill at cond 1 only, which is what Java means.
- **10273:** Lekon's level-75 gate (32557-00), the falcon/owl auras 5982/5983 on the player, the `transform` var, 32557-13 re-applying the chosen form, five marks from either Vulture Rider at cond 1 (sound, cond 2 at the fifth), the reward on talk at five marks (13553 or 13554 by form, 13857, 25,160 exp, 2,525 SP), one-time, 32557-0a once done; F197's started-only form buttons stay.
- **10274:** the start page only at 75 with 10273 completed, eight scrolls at the start, skill 2630 seen by a Star Stone at cond 1 gives its colour, the item sound and the stone's death; eight stones of any colour for 13728, 25,160 exp, 2,525 SP; one-time.
- **10501–10503:** bosses (Zaken 29181, Freya 29179/29180, Scarlet van Halisha 29047), levels 78/82/80, the start button gated by level, the command channel, else the party, else the killer; one to three fragments (`getRandom(1, 3)`), capped at twenty with cond 2; the cloak on talk at cond 2 with twenty, pages 01/02/03/05/06.
- **10370:** start at the six race masters only for their race and `FOURTH_CLASS_GROUP` (`noRace.htm` otherwise), level 76–81 (`no_level.htm`); the `-02.htm` pages at any state; the `-03.htm` starts gated (F176); Andrei's `31292-03.html` at cond 1 only (F200); Gerkenshtein at cond 2 only; Andrei's and Gerkenshtein's pages per cond and the completed pages; Remnant Ashes for the killer only at cond 3, 30 at 0.15 with the NPC (champion bonus), cond 4 on the last; the pay at cond 4 on talk (ashes taken, 22,451,400 exp / 5,388 sp, 479,620 adena, not repeatable). Java's CREATED case falling into STARTED changes nothing (cond 0 matches no page).
- **10371:** gates (76–81, 10370 done, `restriction.html`, fourth class for `33648-01.htm`), the start at `33648-04.htm` only for a new quest, counts 12/12/8/8/5 by `getRandomPartyMemberState(killer, 1, 3, npc)` (killer weighted 3×, cond 1 only, 3D range), the log on every kill to the credited member, cond 2 when all are full; pay at cond 2 only (22,641,900 / 5,434, 484,990 adena); no login log (Java has no `getNpcLogList`).
- **10372:** gates (76–81, 10371 done, fourth class else `complete.htm`); ten essences at 0.2 from Bloody Succubi for the killer at cond 1; Gerkenshtein's pages per cond (`33648-07.html` again at cond 3); Andrei's `31292-01.html` only at cond 3 with the report; the six crystal ids of `31292-03.html`, fifteen of the pick, 23,009,000 / 5,522, report taken, not repeatable.
- **491:** gates (76–81, awakened = `SIXTH_CLASS_GROUP` else `33649-00.html`), Sirik's two NpcStrings (49151 at the start, 49153 at the pay), fifty fragments at 0.5 for the killer at cond 1, the pay at cond 2 only: exp 184,210 and sp 45 times the level, daily exit; the completed page before the reset and the offer right after it.
- **61:** the three start conditions and their pages (level `32222-03.htm`, race `32222-02.htm`, Inspector `32222-03.htm`), the info pages at any state, the start at `32222-05.html`, Pantheon's page and the museum teleport at cond 1 only (no page), Kekropus' pages at 2 and 3, Eindburgh's transfer at cond 3: level refusal page, Judicator, 26,000 adena, not repeatable; already-completed message at any NPC.
- **901:** level 76 offer (`32049-02.htm` below), the info pages, start at `32049-04.htm`, fragments one each to ten per kind with the item sound, the cond 2 talk taking all forty and showing `32049-06.html`, then `32049-07.html` with the four totems, the four totem ids and pages, the pay at cond 2 only with the daily exit, `32049-16.html` before the reset.
- **476:** level band 65–69 on the offer and (F176) on the `32327-04.htm` start button; the Adventurer's and Andrei's pages by state and cond; kill credit for the killer alone, at cond 1 only, one counter per group (`killed_<first id>`), capped at 45 with the item sound only while counting, cond 2 when all four reach 45; the NPC log (four rows, cond 1 only); Andrei's pay at cond 2 only (142,200 adena; 4,685,175 exp and 1,124 SP only at level 65 and up), the daily exit, his done page while not yet available, and the Adventurer resetting a completed quest to created when available.
- **485, 488, 489 (`adventurer_daily_hunt.rs`):** bands 70–74 / 75–79 / 75–79; start pages (`32327-01.html` for 485, `.htm` for the others); kill credit for the killer alone at cond 1, 40 % a kill through the NPC-less `giveItemRandomly` (no champion bonus), caps 40 / 50 / 77, cond 2 at the cap; the payers' pages (489's Bestian answers with the `32180-0x` names its folder holds), pays (371,745 / 490,545 / 426,045 adena; exp and SP only at the band's minimum and up), daily exit with the quest item taken, the done page and the Adventurer's reset.
- **119:** offer (level 74 and the Antique Brooch, else `31453-05.html`, at either NPC while created), F176's start-button gate, the `brooch` check at Devorin, cond 2 only from cond 1 with the brooch, the pay (150,292 adena, 902,439 exp, 90,067 SP) only at cond 2 and the quest completed for good, every page by state, NPC and cond; the brooch is not a quest item and stays.

## Not reached

- `LetterQuest`'s popup, teleport refusals and abandon handling (round 5) and `giveStoryQuestReward` (engine) were not re-read.
- `QuestState.setCond` with the same value (764/765 call `setCond(2, true)` again when the 900th General's Badge drops) was taken as the engine's and not compared.
- `checkIfInRange` also adds both collision radii and refuses objects in different instance worlds; `QuestCtx::in_range_of_npc` measures centre to centre and does not compare instances (its own documented choice). A boss's radius adds tens of units to the 1,500; a command-channel member outside Freya's instance standing at the same coordinates is not a case the port separates. Engine-wide, not changed here.
- 10530's Den of Evil hint at Dragon Valley is Java's line as written (the port's header notes it).
- Java's `addCondMinLevel` / `addCondRace` / `addCondClassId` order for 61 (a `ConcurrentHashMap` key set in Java); the port checks level, race, class in that order.
- 61's `PunishmentManager.handleIllegalPlayerAction` branch (an Inspector's first next class is always Judicator, so Java never takes it); and whether `set_class_id` sends everything `setPlayerClass` + `broadcastUserInfo` does was not compared here.
- 491/901's daily reset time (`isNowAvailable`) is engine-wide and was not compared.
- How the engine answers an empty-html level refusal (`addCondLevel(…, "")`) for 476/485/488/489 was not compared here; it is the shared `cond_level` path.
