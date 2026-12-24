# Parity audit 22: quests batch 8 — Seeds, Guillotine Fortress, Tauti, the soul bottles (80–98)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`: Q10373–Q10384, Q10386–Q10389, Q00751, Q00754–Q00756, Q00759, Q00777, Q00779, Q00782, Q10351, Q10354, Q10703–Q10705, Q00149, Q00150 (31 scripts, 5,548 lines) with their html pages, the `AdventOfDelusion` instance where it sets 10376's steps, and `Quest.executeForEachPlayer`, `QuestState.exitQuest`/`startQuest`/`isNowAvailable` where the quests lean on them. Port = `crates/gameserver/src/scripts/`: `q10373_…` to `q10378_…`, `endrigos_hunts.rs` (10379, 10380), `q10381_…` to `q10384_…`, `q10386_…` to `q10389_…`, `q00751_…`, `q00754_…` to `q00756_…`, `q00759_…`, `q00777_…`, `q00779_…`, `q00782_…`, `q10351_…`, `q10354_…`, `bottle_of_soul.rs` with `q10703_…`–`q10705_…`, `q00149_…`, `q00150_…`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round22_quests_b8_seeds_tauti_tests.rs`.

General: each script was read whole against its port: event and talk pages and the steps that gate them, kill counting (party rules, `getRandomPartyMemberState`, `executeForEachPlayer`, ranges), drop chances, rewards (items, adena, exp/sp), level and prior-quest gates, daily/one-time exits, and the page files present in the datapack. Every NpcString the ports name was checked against `NpcStringId` (17 ids; all match). The earlier F-entries (F176 start buttons; F215, F216, F222, F226–F229, F231, F235, F237) were re-read and found in place; their J fixes are listed per quest below and kept.

A pattern across the batch: where Java's `onEvent` answers `getNoQuestMsg` for a player with no quest state (10373, 10378, 10380, 10382–10384, 751, 754, 755, 10388, 10389; 759 already did), the port answered nothing. **M, F**: those now answer the no-quest page. Test `event_without_quest_state`.

## 1. Succubus chain (10374–10376)

1. **M: 10374 Zenya** turns away all but the third class (`FOURTH_CLASS_GROUP`) with `noClass.html` before Java looks at the quest's state, so also when the quest is not taken or finished; the port did so only while it was under way. **F**. Test `zenya_turns_away_other_classes_in_any_state`.
2. **M: 10375 Zenya**: the same check came after the finished-quest answer. **F** (same test).
3. 10375 step 3 shows `32140-04.html` (the order page) where Java has no page and answers "no quest" (J, kept from F237). Java's kill sounds go to the killer, not the party member credited (J, fixed: the member hears them). Counting (5 and 5, then 5 and 5, `getRandomPartyMemberState(killer, -1, 3)`), rewards and the NPC log match.
4. 10374: counts (15/10/5/5/5), party pick, reward, Zenya's line 537451 match. Java's buttons set steps at any step (J, fixed by F237's gates).
5. 10376: Java's finished-quest page at Zenya (`32140-05.htm`) does not exist; the port answers "already completed" (J, kept). Steps 3 and 5 are set by the Advent of Delusion instance, as in Java; `return` (in-combat refusal, top-centre 5 s) matches.

## 2. Guillotine Fortress (10377–10380, 751)

1. 10377: pages, items (Harlan's orders, Endrigo's report), the three tombstones' steps and the reward match. Sylvain's start line `$s1` is sent without its name by Java (J, fixed: the player's name). Guillotine's tombstone keeps no chat window (earlier decision, F222).
2. 10378: both mandragora drops (5 + 5, every party member in `ALT_PARTY_RANGE`), reward and lines match.
3. **M: 10380** answers `getNoQuestMsg` to any event it does not name and to a refused one; the port answered nothing. **F** (`endrigos_hunts.rs`; 10379 answers nothing, as Java). Test `endrigo_unknown_events`.
4. 10379/10380: the 5 % call of Scaldisect / the Guillotine per party member in range, the 150 s / 180 s stay, the counts and steps match. Java's log reads the wrong var key (always 0) and the Scaldisect screen line lacks its name (J, fixed by F222). 10380 paid at any step in Java (J, fixed by F222).
5. 751: the 20 % flesh up to 40 for a random party member, Scaldisect's call at 40 (memo state), its kill, the daily exit match. Java gives the flesh and the screen line to the killer (J, fixed by F222: the member).

## 3. Seed of Hellfire and Tauti (10381–10384, 754–756, 782, 10705)

1. **M: 10381 Keucereus** has his "haven't you left yet?" page only at step 1; at step 2 Java answers "no quest". The port showed the step-1 page at any step. **F**. Test `keucereus_is_silent_once_kbaldir_is_found`.
2. **M: 10384 Fergason** at step 3 shows the fragment page only with Tauti's fragment in the bag (Java `hasQuestItems`), else "no quest"; and Java answers "no quest" to an event it does not name. The port showed the page at step 3 regardless and answered nothing. **F**. Test `fergason_wants_the_fragment`.
3. 10381/10382/10383/10384: rewards, items and lines match. Kept J fixes: the start and Kbaldir pages that Java never returns, the pay at any step, the whole channel counted at Tauti, Aku's step-back button, the southern Zofan's petras (F226).
4. 754, 755: kill counts, 75 % petras up to 50, rewards and the daily reset match; F227's fixes (the reset, Aku's minion, only fifty petras taken) kept.
5. 756: the item talk and Aku's pay match; F227's fixes kept. Left: the Lesser Zahak drop of Zahak's Petra is the port's own (F216); nothing in Salvation drops it.
6. 782: party members within 1000, 25 % up to 500, one Petra per five, the level gate at the pay, repeatable exit match.

## 4. Isle of Souls and the Pagans (10386–10389)

1. 10386: vaccine box, movie 73 (`SC_SOULISLAND_QUEST`), steps and reward match.
2. 10387: steps, movie 74, the three rewards match; F215's four pouches kept. Java credits the whole party wherever they are; the port adds the party range (kept; Spicula is inside the Nornil instance).
3. 10388/10389: steps and rewards match. The low-level start page is `nolvl.html` / `no_level.html` (the explicit pages Java's own `addCondMinLevel(…, getNoQuestMsg)` shadows) — kept. 10388's Elia at step 1 shows `go.html` (kept from F237).

## 5. Octavis, Istina and the soul bottles (10351, 10354, 149, 150, 10703–10705)

1. **M: the bottle hand-in button** (`…-06.html`) outside step 1 is answered with "no quest" by Java; the port answered nothing. **F** (`bottle_of_soul.rs`). Test `bottle_hand_in_outside_its_step`.
2. 10351, 10354, 149, 150: the whole command channel in range is credited (F228/F229, kept); rewards, the elemental-stone choice, `%name%` pages match. 10354 pays the bottle alone on 10704's second run (memo state, F228 — Java sets the memo and 10384 reads it; 10354 forgot to: J, kept).
3. 10703–10705: start (page shown, F227–F229), bottle taken, the boss's quest set back to not taken (with memo state for 10704/10705, not 10703, as Java).

## 6. 759, 777, 779

Compared and matching, with F231 (Trasken, not Istina; the raid credited) and F235 (channel credit; 779's pay gate) in place. 779's 07 page at 500 totems, the 20 % totem roll and the 50 step match.

## Behaviour changes other tests may see

- Zenya answers `noClass.html` to a non-third-class player for 10374/10375 in any state.
- 10381 Keucereus at step 2, 10384 Fergason at step 3 without the fragment: the no-quest page.
- 10373, 10378, 10380, 10382–10384, 751, 754, 755, 10388, 10389: an event with no quest state answers the no-quest page; 10380/10384 also for events they do not name, and the bottle quests for the hand-in outside step 1.

## Left

- **M** 756: the Lesser Zahak drop of Zahak's Petra is the port's (F216); Salvation has no source for the item, so the quest cannot start otherwise.
- **M** 10387: the party range on Spicula's credit is the port's; Java credits the party anywhere.
- **M** 10388/10389: the explicit low-level pages are shown where Java's level condition answers "no quest" first.
- **M** 149/782: a refused reward button shows Java's reward page without pay in Java; the port answers nothing.
