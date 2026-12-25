# Parity audit 5: quests 10000 and up

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): every finding fixed (**F**); nothing left.

Covered: the thirty quests from 10000 up that no F-entry and no checked line named, lowest start level first:
10320, 10321, 10732, 10735 (with the Faeron Training Grounds instance 251), 10740, 10363, 10364, 10743, 10365, 10744, 10366, 10746, 10755, 10756, 10757, 10760, 10761, 10359, 10762, 10763, 10764, 10391, 10392, 10460, 10769, 10770, 10772, 10393, 10394, 10395.
The shared code they run on was read with them: `LetterQuest` (`scripts/quests/letter_quest.rs`, for 10755, 10760, 10769, 10393), `scripts/letters_from_the_queen.rs` (10755, 10760), `scripts/chain_key_quest.rs` (10762, 10763), `scripts/instances/faeron_training_grounds.rs` (10735), the Pantheon and Ye Sagira device AIs (10320, 10365) and `QuestCtx::give_item_randomly`.

Gaps: none. Every one of the thirty is ported.

## 10743 Strange Fungus, 10744 Stronger Than Steel, 10746 See the World

1. **J: the start buttons do not check the offer.** Java `Q10743` 87, `Q10744` 75 and `Q10746` 74 start the quest on the button alone; the race and level gates (`addCondRace(ERTHEIA)`, `addCondLevel`) are only read when the NPC is talked to. A quest state exists after any talk to one of the quest's talk NPCs (Milone, Dolkin, Astiel, Levian), so a non-Ertheia, or an Ertheia out of the level range, starts the quest with a sent bypass. Port `scripts/quests/q10743_strange_fungus.rs:65`, `q10744_stronger_than_steel.rs:60` and `q10746_see_the_world.rs:57` did the same; F176 gates every other start button. **F**: the three buttons check `is_created` and `start_condition_html`, as F176's do. Test: three new rows in `quest_start_button_tests::STARTS` (`a_start_button_checks_the_npcs_offer`).

## 10364 Obligations of the Seeker, 10365 For the Searchdog King

1. **M: the drop step skips Java's `setCond(0)`.** Java `Q10364` 127 and `Q10365` 111 move the quest on from the last drop with `setCond(0)` and then `setCond(3)` (10364) or `setCond(2)` (10365). Going through 0 is what makes `QuestState.setCond` write `__compltdStateFlags`: 0x80000005 for 10364 (steps 1 and 3 done, 2 skipped) and 0x80000003 for 10365. Port `scripts/quests/q10364_obligations_of_the_seeker.rs:99` and `q10365_for_the_searchdog_king.rs:85` set the new cond straight, so no flags are stored and the quest log's QuestList carries a plain cond where Java's carries the flags. **F**: both go through `set_cond(0)` first, as the other ports of this pattern (10360, 10544, 10751, 10753, 10796) already do. Test: `talking_island_tests::q10364_and_q10365_drops_move_the_cond_through_zero`.

## 10756 An Interdimensional Draft, 10770 In Search of the Grail

1. **M: a champion's kill pays the champion bonus.** Java `Q10756` 141 and `Q10770` 168 call the `giveItemRandomly(player, itemId, amount, limit, chance, playSound)` overload, which passes no NPC, so `(npc != null) && CHAMPION_ENABLE && npc.isChampion()` is false and a champion drops at the plain chance and amount. Port `scripts/quests/q10756_an_interdimensional_draft.rs:89` and `q10770_in_search_of_the_grail.rs:89` called `give_item_randomly`, whose champion lookup (`game_loop/quests/ctx_items.rs:178`) reads the killed NPC. Effect, with champions on: up to `ChampionRewardsAmount` winds or fragments a kill and `ChampionRewardsChance` times the chance. **F**: `QuestCtx::give_item_randomly_without_npc` is that overload (the NPC is out of the lookup for the call); the two quests use it. Test: `ertheia_wind_tests::q10756_and_q10770_drops_take_no_champion_bonus`.

## 10755, 10760, 10769, 10393: the `LetterQuest` base

1. **J: the question mark answers whatever the quest's state.** Java `LetterQuest.onPlayerPressTutorialMark` (150-161) tests only the mark id and `canStartQuest` (the race and level conditions), then calls `startQuest` (a no-op unless the state is new) and `giveItems(_startSOE, 1)`. The mark is shown only while the player has no quest state, but the press is a client packet: a player in the level range with the letter under way or finished gets another start scroll (a usable Scroll of Escape, for 10755 to Levian in Gludin) each time they send it. Port `scripts/quests/letter_quest.rs:93` did the same for all 24 letter quests. **F**: the press starts only a new quest (`is_created`), so nothing is given otherwise. Test: `ertheia_wind_tests::a_letter_mark_starts_only_a_new_letter`.

## Compared and found matching

- **10320, 10321:** start gates (level 20 and under; not Ertheia; 10321 after 10320), the "arrow hack" cond 2 then 1, `ExTutorialShowId` 9 and 11, the pay buttons (started only, once), every page by state and NPC; the `TI_presentation_movie` flag set at creation for non-Ertheia, the movie zone (`SI_ILLUSION_01`/`02` by quest state, level 20 and under, flag dropped after); Pantheon's "begin tutorial quests" line before 10320 exists.
- **10732:** Ertheia and level gates, `ExShowUsm.ERTHEIA_FIRST_QUEST`, Gereth's pay (tutorial id 9, 90 exp) only while started, the completed page at both NPCs.
- **10735 and the Faeron Training Grounds (251):** class/race/level/10734 gates, the instance's stages (two kills each, memo-state count, `ITEMSOUND` sounds, NPC log), the shots and the level-under-5 exp at cond 3 once (`shots` var), the Ratel's half-HP skill hit, cond 7 pay (900 adena, 500 spiritshots, 3154 exp). F84's respawn is the port's own.
- **10740:** relic drop at cond 1 only (limit 20, chance 1), the tower's `action` event and the relics taken only at cond 2 with 20, the cond 3 pay.
- **10363, 10364, 10365, 10366:** level and chain gates and pages; drops (15 at 0.8, 5 at 0.5, 20 at 0.5) and the screen messages (10 s at the NPC, 4.5 s at the drop); Walter's step at cond 1 only; every pay button tied to its cond; 10366's forty kills with the item sound before the last and the "Defeat the husks" log; Ye Sagira's ten destinations and the observatory movie once (the area-5 event Java sends 10365 has no handler there).
- **10743:** the third Growler's Evolved Growler on the player, the kill count, spores only from the evolved ones, the ten-spore cap and the log; Milone's pay at cond 2 only.
- **10744:** Dolkin's step at cond 1, leaves at cond 2 only (20 and 15, chance 1), cond 3 when both are full, the pay at cond 3 on talk.
- **10746:** Astiel's step on talk, the Gludin teleport at cond 2, Levian's pay at cond 2 only.
- **10755, 10760 (`letters_from_the_queen.rs`), 10769, 10393:** start conditions (race, level, the `canShowTutorialMark` variants), the mark at login and level-up (not with `DisableTutorial`, not for Balthus classes), the popup, the teleport and its six refusals, any bypass at cond 1 to cond 2, the second scroll and its hint, the pay at cond 3 only, which events answer with their page when their cond is not met, abandoning restarts with SM 4091; 10393's watcher hint at cond 3.
- **10756, 10757:** gates and pages; 30 winds at 0.7; 10757's five vortexes and one Windima, a later Windima only re-setting the count to 1, the log; pay at cond 2 only.
- **10761, 10762, 10763 (`chain_key_quest.rs`), 10764:** thirty Turek kills with the item sound on every kill; the chain key at 70 in 100 (10762) or always (10763); 10764's ten key bundles at the start, the spirits freed on talk at cond 1 (chain, sound, the freed spirit for 2.5 s, the old one gone), cond 2 at ten chains, the Sylph and the pay at cond 2 only, the spirits' and Sylph's lines.
- **10359:** gates (not Ertheia, 34–40), Fred's step at cond 1, fragments at 40 in 100 until 20, the race/class split to cond 4–11 and the 20 fragments taken, each master's page per race and class (all eight tables), the pay at any master for cond 4–11 once, the completed pages.
- **10391, 10392, 10460, 10394, 10395:** gates and pages; 10391's card for the material at cond 1, pay at cond 2; 10392's fragments (1–4 a kill, 30, 0.8) and the cond 2 step at Iason; 10460's leather roll (10/30/60 in 100 for the three kinds, 1–2 a kill up to 10/20/30, cond 2 at 60 in all); 10394's 15/20/20 with the log; 10395's 50 kills at 75 in 100; the level-46 exp check on the pay.
- **10770, 10772:** Janssen's step at cond 2 and pay at cond 3; the owl spawned only at cond 1 with none within 700, its line, cast and removal after 4 s, cond 2, the pay at cond 2 only.

## Not reached

- Fourteen other Java scripts call the npc-less `giveItemRandomly` overload; they are outside these thirty and still read the NPC for the champion bonus.
- `giveItemRandomly`'s `validateCapacityByItemId` check (a full inventory drops nothing) is not in `QuestCtx::give_item_randomly`; it is engine-wide and was not compared here.
- The order of the start conditions where one quest has a level and a race gate with different pages (10391, 10392, 10394, 10395, 10460): Java keeps them in a `ConcurrentHashMap` key set, whose order is not the order they were added; the port checks them in a fixed order.
- 10769 repeats the `letters_from_the_queen.rs` logic with two reward items added; not a parity difference.
