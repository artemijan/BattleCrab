# Parity audit 6: quests 10000 and up (second batch)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): every finding fixed (**F**); nothing left.

Covered: the thirty quests from 10000 up that no F-entry, no checked line and no round-5 audit named, lowest start level first. Twelve have no minimum level in Java (only a maximum, or no level condition at all), so they come first:
10541, 10542 (with the Museum Dungeon instance, template 182), 10543, 10544, 10733, 10734, 10552 (with HatchlingNest/HatchlingCage), 10553, 10554, 10556, 10557, 10559, 10738, 10739, 10330, 10362, 10741, 10742, 10745, 10331, 10333, 10332, 10334, 10335, 10336, 10337, 10758, 10358, 10360, 10751.

Gaps: none. Every one of the thirty is ported.

Also fixed: the fourteen other Java scripts that round 5 left under "Not reached" because they call the npc-less `giveItemRandomly` overload (see the last finding).

## 10360 Certification of Fate

1. **J: Selon's race button answers at any step.** Java `Q10360` 176-219 handles `33518-06.htm` with no cond check and sets the race's cond (8–15); Selon's talk leads there only at cond 7, after Sakum's Shine Stone (382-392). Port `scripts/quests/q10360_certification_of_fate.rs` `selon_race_cond` copied this, with a comment saying so. Effect: a sent bypass at cond 1–6 jumps to the masters' `classChange` and the whole second-transfer payout, past Renfad, Joel, Schuazen and the three captains. **F**: the button answers only a started quest at cond 7. Test: `second_class_transfer_tests::selons_race_button_waits_for_the_shine_stone`.

(The port's `classChange` is stricter than Java's `childOf` check, which lets any other class through from cond 8; that is a commented fix of a Java hole, not a difference to undo.)

## 10362 Certification of the Seeker

1. **M: the last kill skips Java's `setCond(0)`.** Java `Q10362` 141-142 moves on with `setCond(0)` then `setCond(3, true)`, which stores `__compltdStateFlags` 0x80000005 (step 2 skipped). Port `scripts/quests/q10362_certification_of_the_seeker.rs` set cond 3 straight, so the quest log carried a plain cond. **F**: through cond 0 first, as round 5 did for 10364 and 10365. Test: `talking_island_tests::q10362_ten_of_each` (the flags after the twentieth kill).

## 10331 Start of Fate

1. **M: the start button does not check Sebion's level.** Java `Q10331` 118-122 starts on `32978-03.htm` with no check; Sebion offers the quest only from level 18 (270). Port `scripts/quests/q10331_start_of_fate.rs` checked the new state and `FIRST_CLASS_GROUP` but not the level, so a sent bypass started it below 18. **F** (F176's rule: the button checks what the offer checks): the button also needs level 18. Test: a new row in `quest_start_button_tests::STARTS` (`a_start_button_checks_the_npcs_offer`).

## 10745 The Secret Ingredients

1. **J: the start button checks nothing.** Java `Q10745` 77-80 starts on `33954-02.htm` for anyone with a quest state (any talk to Dolkin or Karla); port `scripts/quests/q10745_the_secret_ingredients.rs` did the same, unlike every other start of the batch (F176). A non-Ertheia, or an Ertheia outside 17–25, started it with a sent bypass. **F**: the button checks `is_created` and `start_condition_html`. Test: a new row in `quest_start_button_tests::STARTS`.

## 10552, 10553, 10554: the Balthus Knights' pay

1. **M: the rewards took the quest rates.** Java `Q10552` 205, `Q10553` 136 and 226 and `Q10554` 307 pay with `player.addExpAndSp(...)`, the player's own method, not `AbstractScript.addExpAndSp`: no premium quest rate, no `RateQuestRewardXP`/`SP`, no PC café points. Port `scripts/quests/q10552_challenge_balthus_knight.rs`, `q10553_what_matters_more_than_ability.rs` (twice) and `q10554_gift_for_you.rs` called `ctx.add_exp_and_sp`, the rated helper. Effect with a quest rate other than 1 or premium: the 414M–647M exp payouts multiplied, and café points given. **F**: the four calls use `ctx.add_plain_exp_and_sp`. 10738 and 10739 use the rated form in Java and keep it. Test: `balthus_knights_tests::a_balthus_reward_takes_no_quest_rate`.

## 10556, 10557: the awakening

1. **M: the awakening had no flash and a plain banner.** Java `changeBalthusClass` (`Q10556` 670-673, `Q10557` 232-235) shows "Talk to the Monk of Chaos" with `showEffect = true` and broadcasts `MagicSkillUse(player, PRODUCTION_CLAN_TRANSFER 5103, 1, 1000, 0)`. Port `scripts/quests/q10556_forgotten_power_start_of_fate.rs` `change_balthus_class` (shared by 10557) sent the banner without the effect flag and no cast. **F**: the banner goes with the flag (`QuestCtx::send_screen_message_npc_string_effect`, the `showOnScreenMsg(..., showEffect)` overload, beside the plain one, which now calls it with false) and the 5103 cast is broadcast. Test: `balthus_knights_tests::faeron_village_awakens_an_ertheia` (the cast and the banner after the change).

## 10542: the Museum Dungeon

1. **M: "Watch out! You are being attacked!" lost its effect flag.** Java `MuseumDungeon.onFirstTalk` sends it with `showOnScreenMsg(..., 4500, true)`; port `scripts/instances/museum_dungeon.rs` sent it plain. **F**: with the flag. Test: `talking_island_tests::q10542_museum_run` (the banner at the book desk).

## Fourteen scripts: quest drops without the NPC

1. **M: a champion's kill paid the champion bonus.** Round 5 fixed 10756 and 10770; fourteen more Java scripts call the npc-less `giveItemRandomly(player, itemId, amount, limit, chance, playSound)` overload, so a champion drops at the plain chance and amount: 460, 470, 485, 488, 489 (the last three share `scripts/quests/adventurer_daily_hunt.rs`), 751, 753 (`scripts/quests/isle_of_souls_dailies.rs`), 783 (its supply boxes, paid at an NPC), 817, 10318, 10403, 10405, 10538, 10857. The port called `give_item_randomly`, which reads the killed NPC. **F**: they call `QuestCtx::give_item_randomly_without_npc`. Test: `wall_of_argos_tests::q485_drop_takes_no_champion_bonus` (one test for the pattern). Lindvior's scale drops pass a null NPC too; that boss script was not part of this round.

## Compared and found matching

- **10541:** gates (not Ertheia, level 20 and under, 10321 done; `noRace`/`noLevel`); pages; tutorial 25; the start's screen message; four dummies at cond 1 with the item sound and the "Defeating the Scarecrow" log; Shannon's cond 2→3 (count unset) and pay at cond 5; the guide's buffs at cond 3 (F75), cond 4 and four more kills with the NPC log, cond 5.
- **10542 and the Museum Dungeon (182):** gates; `check` (F76) with shots by `MAGE_GROUP` and the screen hints; Toyron at cond 2 (tutorial 15, the class's skill hint by class id) and his button at cond 3 (F77); pay at cond 5; the instance: the book on one desk at first entry, cond 1→2 on entry, the hint at cond 3, Toyron and the thieves at cond 4, the desk at cond 3 (book, cond 4, timers), the thieves hurt only by skills (half HP, Toyron set on), Spoil from close by, the kill count in memo-state-ex and the log, cond 5 on the last.
- **10543:** gates; the arrow hack 2→1 and the training log; Wilford's six weapons, tutorial 24, banner and exp at cond 1 only (F78).
- **10544:** gates; Katerina, Lector (through cond 0), Jackson, Trevor's race cond 5–10 and the four boxes, each at its step (F79); the masters' named pages by race; the armor by mage/fighter, earrings, necklace, exp.
- **10733:** level 20 and under, 10732 done (`33932-04.htm`); tutorial 11 and the recommendation once (F85); Dia's split by mage class; pay at either Katalin or Ayanthe at cond 2 or 3 with the recommendation; every event answering with its own page.
- **10734:** Ertheia only; Katalin for fighters and Ayanthe for wizards with their cond paths (1, 3, 5, 6, 8 and 1, 2, 4, 6, 7); the start restrictions on the buttons (F82); `other_buffs` at cond 4–5 (F83); the guide's buffs (all eight, F86); kills at cond 1 and 6; pay 966/2.
- **10552:** `quest_accept` (tutorial 13, nest entry); Tarti's retry at cond 1; scales at 50 in 100 up to 3 at cond 1 with the NPC; the nest's end (tutorial 11, phase 2, banner, cond 5); the pay at cond 5 with the 32130 self-cast. HatchlingNest and HatchlingCage: entry gate, S expertise, banners, reinforcements, gem dragons.
- **10553:** start after 10552; McCoy's pages; five hatchlings then four gem dragons with the counters and log; the one-time cage bonus; the replies each at the step its page offers (Java answers reply 2 at any cond; the buttons are only on the pages of their step).
- **10554:** start after 10553; every NPC's page and step (F237); tutorials 56, 12, 33, 14; the box by `BALTHUS_MAGE_CLASSES`.
- **10556, 10557:** the start conditions; the page letters by class; buttons 272–279 and 280 to the right hall (each class only its own, as its page offers); the 34 race × reply → class rows; the power item; the gifts; skills cleaned, abilities reset, social action 20, the instance's minute.
- **10559:** start (F237); the teleport; Herphah's pay (tutorial 25, bracelet).
- **10738, 10739:** Ertheia, levels 5–20 and 6–20, the chain; the arrow hack and the note (F85); the weapon box once (F85); Denya, Pelu, Ceri's boxes by cond; Sivanthe's pay at cond 4 with the banner.
- **10330:** gates (not Ertheia, 7–20, 10544 done); the race's master and its pages; Mila's cond 2; pay at cond 2 (F80). Mila's `32169-06.html` answers in the port, which Java's event list leaves out though `32169-05.html` links to it; the page is Java's.
- **10741, 10742, 10745:** Ertheia gates; 10741's jars and honey (Kiku's drop with the NPC, as in Java); 10742's caves, Ricky's spawn, follow and distance checks, the UI timer and Leira's cond 2; 10745's hand-in at cond 2, Karla's pay at cond 3 with the box by class, Karaphon at cond 1 (F87), Dolkin's double once (F88).
- **10333, 10332:** gates and pages; 10333's arrow hack, Vent's step, the kill caps (7 lizardmen, 5 orcs, 5 badges at a coin flip) and the log, the pay at cond 3; 10332's movie zone (flag, movie 107, 11 s message) and Bathis's pay.
- **10334, 10335, 10336, 10337, 10358:** gates and pages; 10335's caps 10/10/15/15 (Zombie Leader as a Ruin Zombie) and log; Kanilov and Poslof kills; the sketches; 10337's caps 15/20/25 with the log ids as Java's; every pay at its cond, once.
- **10758:** Ertheia, 28, 10757 done; the summoned Windima (F167); the pay page at any cond, the pay at cond 2 only, as in Java.
- **10360 (the rest):** the eight masters' starts and pages by race and side; Renfad, Joel, Schuazen and the USM; the teleport; Joel's and Schuazen's first talk; the three kills (Kanilov's through cond 0) and the Shine Stone; the class-change payout and pages; the marks at 38.
- **10751:** Ertheia, `FIRST_CLASS_GROUP`, 38; the mage/fighter split (the mage's through cond 0); Katalin, Ayanthe, Raymond's relic; Telesha and the Mysterious Wizard; the class change at cond 8 or 9; the kills and Telesha's spawn; the tutorial mark, teleport and letters.

## Not reached

- The PowerOf* halls (`scripts/instances/balthus_knights/balthus_powers.rs`) and Faeron Village beyond the awakening, against their Java instance scripts.
- The world spawns of Kanilov, Poslof and Sakum.
- The html pages' texts, except where a page decides a flow.
- Lindvior's npc-less scale drops (a boss script).
- The order of start conditions where Java keeps them in an unordered `ConcurrentHashMap` key set.
