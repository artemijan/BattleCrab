# Parity audit 22: quests batch 10, mixed leftovers 60–99

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; "Left:" with the reason otherwise.
Status (2026-12-24): one V, eleven M and one J fixed; nothing left open inside the batch.

Covered: batch 10 of `coverage/quests.md`'s "Suggested next audits", twenty-seven quests:
15, 16, 17, 19, 618, 627, 663, 129, 144, 146, 310, 551, 645, 902, 905, 492, 10504, 10505, 10290, 10291, 511, 512, 726, 727, 789, 833, 835.
The shared files they run on were read with them: `scripts/quests/hierarch_altar_round.rs` (16, 17), `scripts/under_foot.rs` (511, 512), `scripts/within_the_darkness.rs` (726, 727), `scripts/quests/dragon_jewel.rs` (10504, 10505), and the quest chooser in `game_loop/quests/dispatch.rs` (146).
Each quest's whole Java script was compared: events and their gates, talk pages by state and cond, kill credit (party picks, ranges, chances, counters), rewards, level/class gates, repeat and daily handling, and that every page the port returns exists in the quest's dist folder.

Tests: `game_loop/tests/round22_quests_b10_mixed_leftovers_tests.rs` (named `round22_b10::…` below).

## 1. 663 Seductive Whispers

1. **V: a win streak never passed one win.** In Java the 50-bead buy-in (`30846-15.html`, Java 233) only takes the beads; `winCount` lives on until a loss (`reset(true)`) or the prize button. After a win, the page `30846-18.html` offers "play on" (`30846-19.html`), which links back to the buy-in, so successive deals build the streak the 2–8-win prizes pay for. The port's buy-in (`scripts/quests/q00663_seductive_whispers.rs`, F187) called `reset(ctx, true)`, wiping the streak, so only the one-win prize could ever be had. **F**: the buy-in (and the practice buy-in, which in Java does not touch the streak either) resets only the cards; a won deal ends the deal (`game` unset) for both kinds so the next draw needs a new buy-in; the prize button pays whatever streak there is, as Java's does. Test: `round22_b10::q663_a_streak_runs_over_successive_deals`.
2. **J: Wilbert's first draw never dealt the last card.** `getRandomCard` (Java 395) picks `getRandom(0, 7)` from the cards not drawn; on Wilbert's first draw nine are left, so the ninth (by order, the sun 5 unless the player holds it) never came. **F**: the pick is over every card left (`J, fixed` in the code).

## 2. 144 Pailaka - Injured Dragon

1. **M: a finished quest at the supporter or the officer showed "no quest".** Java's `onTalk` answers COMPLETED with `32499-02.html` at every talk NPC (Java 285); the port only at the shaman. **F**. Test: `round22_b10::q144_finished_page_and_spent_officer`.
2. **M: a spent officer's buff button showed "no more spells".** Java's buff block runs only while the officer's script value is 0 (Java 218); once spent the button shows nothing. The port answered `32509-07.html` and reset the value. **F**: nothing once spent; `32509-07.html` still answers the fifth-plus press that spends him. Same test.
3. Already fixed before this round (marked now): Java answers the second upgrade with `32509-08.html` (the buff list); the port shows `32509-03.html`, the finished-spear page (**J**, comment added).

## 3. 129 Pailaka - Devil's Legacy

1. **M: the supporter and the first adventurer answered only a started quest.** Java's `onTalk` (Java 134) answers at the supporter by cond (`32501-04.htm` above cond 2, else `-01`) and at the adventurer by summon and sword in any state; the port gave "no quest" to a new or finished quest. **F**. Test: `round22_b10::q129_supporter_answers_a_finished_quest`.
2. Kept (F237, J): Java's last adventurer pays whenever an instance exists, at any cond and after the quest is done (`exitQuest` returns early but the pay above it runs); the port pays at cond 4 only.

## 4. 146 The Zero Hour

1. **M: the chooser's button had no label.** Java overrides `getNpcStringId()` to 640 (Java 51), so `QuestLink` writes `<fstring>64001/02/03</fstring>` ("The Zero Hour"); the port wrote 146xx, strings the client does not have. **F**: `QuestScript::npc_string_id()` (default: the old `quest_name_npc_string_id`, moved behind the trait), which 146 overrides; the chooser in `game_loop/quests/dispatch.rs` uses it. Test: `round22_b10::q146_names_itself_by_block_640`.

## 5. 645 Ghosts of Batur

1. **M: no range check from the monster.** Java checks `checkIfInRange(ALT_PARTY_RANGE, npc, player, false)` on the member `getRandomPartyMember` picks (Java 106); the port's comment named the check but did not make it, so solo (where the pick has no range test) a kill far from the player counted. **F**: 2D range from the monster before the roll. Test: `round22_b10::q645_kill_far_from_the_monster_does_not_count`.

## 6. 902 Reclaim Our Era

1. **M: the range counted the height.** Java's `giveItem` uses `checkIfInRange(..., false)` (2D, Java 79); the port measured in 3D, so a member on another floor of the same spot missed the mark. **F**. Test: `round22_b10::q902_range_leaves_the_height_out`.

## 7. 905 Refined Dragon Blood

1. **M: the pay buttons had no level gate.** Every Java event sits under `player.getLevel() >= 85` (Java 118); the port checked only the start button, so a player who had dropped below 85 was still paid. **F**. Test: `round22_b10::q905_pay_wants_level_85`.
2. **M: no item sound on the pay.** Java plays `ITEMSOUND_QUEST_ITEMGET` before the finish sound (Java 138, 146). **F**.

## 8. 10504 / 10505 Jewel of Antharas / Valakas (`dragon_jewel.rs`)

1. **M: the briefing pages had no gate.** Java's events all sit under the level and stone check (Java 81); the port checked only the start button. **F**. Test: `round22_b10::q10504_briefing_wants_the_stone`.
2. **M: no item sound when the crystal fills.** Java plays `ITEMSOUND_QUEST_ITEMGET` before `setCond(2, true)` (Java 66). **F**.

## 9. 833 Devil's Treasure (Tauti)

1. **M: the fifth scorpion or scarab played no item sound.** Java increments and plays the item sound on every counted kill, the fifth too, then sets the step (Java 169, 197); the port played only the step's sound on the fifth. **F**.

## Compared and found matching

- **15:** level gate, pages by NPC and cond, 714215 exp / 171 sp, no sound on cond 2.
- **16, 17 (`hierarch_altar_round.rs`):** levels, previous quests (17, 15), the items given (5 / 4), altar order, memo states, the Hierarch's refund-or-quit (`31517-06.html`, `exitQuest(true)`), pay; 17's missing-blood page (F192's own page per altar) kept.
- **19:** veal / meat pay (299928 adena + 1456218/349, or 50000 + 136766/59), pages.
- **618:** chances, cond-2 party pick, the member's ore cap (F188), Hilda's exact-50 smelt, Klein's pay and repeat.
- **627:** chances, cond-1 party pick, 300 beads, seal / gem steps, the cond-4 pay (F189).
- **310:** 240's 17 monsters and chances, party pick then roll, 500 beads to a Grow Accelerator and a Multi-Colored Jewel, quit.
- **492:** level 80, the awakened-main-class refusal, 50 relics at 0.30, pay 300500/75 per level, daily (F202).
- **511, 512 (`under_foot.rs`), 726, 727 (`within_the_darkness.rs`):** warden lists, castle id from the warden id, fortress ownership, levels 85/90, marks to two epaulettes each, `Warden-10.html` exit, 726/727's PK forgiveness and 200/300 epaulettes; the steps 727/726 get from `pailaka_rune_castle.rs` (template < 89 is 727).
- **551:** level 75 and noble first, the 3/5/10 certificates by match count (both sides), the early and full trades, daily; the F259 listener (also counting ties) kept.
- **789:** pages by cond and ore, cond 2 at 100 and 3 at 400 (F237), the pay; Java's `NOTIFY_Q759` call reaches nothing in 759 (no such event), so the port's leaving it out changes nothing.
- **835:** 10 shards at 1.0 for the party in range at cond 2, the cond-5 pay and its prize roll; the other steps come from `story_of_freya.rs` (Java's `NOTIFY_Q835`).
- **10290, 10291:** the party / command-channel credit within 8000 (2D) only in a party, the necklace swap per member (F237 for 10290's Java bug), the pay.
- Every page each branch can show exists in its dist folder.

## Left

Nothing inside the batch. Two cross-cutting rules were met and left as they are, as in earlier rounds:

- **M** A stale start button pressed again answers nothing (the F176 guard) where Java returns the page — round7-quests-a §10398, already on the backlog.
- **M** Talk replies Java leaves `null` (144 at the officer by talk, 10504 out of state) show the "no quest" page in the port — the shared `on_talk` convention.
