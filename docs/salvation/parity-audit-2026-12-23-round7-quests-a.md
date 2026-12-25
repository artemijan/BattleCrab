# Parity audit 7a: quests batch 1, Kekropus' letters 40–76, 10736, 10737

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`; Java line numbers are file lines).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): both findings fixed (**F**); one cross-cutting M left on purpose (see 10398 and the rest).

Covered: batch 1 of `coverage/quests.md`'s "Suggested next audits", thirty quests:
10390, 10397, 10398, 10399, 10401, 10402, 10403, 10404, 10405, 10406, 10408, 10409, 10410, 10411, 10412, 10413, 10414, 10415, 10416, 10417, 10419, 10420, 10421, 10422, 10424, 10425, 10426, 10427, 10736, 10737.
The shared code they run on was read with them: `scripts/kekropus_letter_wall_of_argos.rs` (10414, 10415), `scripts/quests/suspicious_vagabond.rs` (10409, 10412), `scripts/embryo_supporters.rs` (10420, 10425), `scripts/commander_assassination.rs` (10421, 10426), `scripts/chief_assassination.rs` (10422, 10427), `scripts/quests/q10735_a_special_power.rs` and `scripts/instances/faeron_training_grounds.rs` (10736 with the instance `FaeronTrainingGrounds2`, template 252). `letter_quest.rs` was audited in round 5; here only how each letter uses it was compared.

## 10390 Kekropus' Letter

1. **J: the masters' start buttons do not check 10360.** Java `Q10390` 67 has `addCondCompletedQuest(Q10360_CertificationOfFate)`, read only when a master is talked to; the eight `-04.htm` events (96–109) call `startQuest()` on the button alone. A quest state exists after any talk to Bathis, Gosta, Eli or a master, so a sent bypass started the letter without 10360. Port `scripts/quests/q10390_kekropus_letter.rs:106` (F171) checked the level range and `is_created`, not 10360. **F**: the button also needs `start_condition_html` to pass, as F176's buttons do. Test: `round7_a::kekropus_letter_start_button_needs_10360`.

## 10426 Assassination of the Ketra Orc Commander

1. **J: the briefing's buttons go nowhere.** The shipped `Q10426…/33852-02.htm` and `33852-03.htm` link `bypass -h Q10426_AssassinationOfTheKetraOrcCommander 33852-0N.htm`, without `Script`; Java's `RequestBypassToServer` has no handler for that command, so after "I like the sound of that." the dialog stops and the accept event (`33852-04.htm`, Java 78–83) is never reached: in Java the quest cannot be taken (and 10427 after it). The port's bypass router (`game_loop/client/bypass.rs:88`) likewise answers only `Script …`. Every other page of the batch was checked for the same fault; these two are the only ones. **F**: the two dist pages carry `bypass -h Script Q10426_… 33852-03.htm` / `33852-04.htm`. Test: `round7_a::tayr_briefing_buttons_reach_the_script`.

## 10398 and the rest: an accept button pressed again

1. **M (left): a stale accept button answers nothing.** Java's accept events (10390's `-04.htm`, 10398 `33845-03.html`, 10399 `33846-03.htm`, 10402/10403 `-04.htm`, 10405/10406 `33867-04.htm`, 10409/10410/10412/10413 `-04.htm`, 10416 `33851-04.htm`, 10417 `31683-04.htm`, 10420–10427 `-04.htm`/`-03.htm`) call `startQuest()`, a no-op unless the state is CREATED, and return their page (10390 also plays `kekrops_quest_1`). The port's F176 guard (`if !ctx.is_created() || start_condition_html… { return None }`, e.g. `scripts/quests/q10398_a_suspicious_badge.rs:66`, `suspicious_vagabond.rs:77`, `embryo_supporters.rs:95`) answers nothing once the quest is under way or done. No state, item or reward differs; only a re-clicked old button shows no page. Left: this is F176's rule for every start button (about seventy scripts and the round 5/6 fixes), and changing it for one batch would make the start buttons behave two ways.

## Compared and found matching

- **10390:** NPC and item ids (letter 36706, Heine scroll 37112, Alligator Island scroll 37025); the eight masters, `isRightMaster`'s race and mage/fighter split (Raymond/Esrandell, Rains/Ellenia), the 40–45 pages (`-06`, `-02`/`-01`); `-05` at cond 1; Bathis's eight cond-1 pages by race and mage, `30332-10`/`-11` at cond 2/3; Gosta at cond 3/4, Eli at cond 4; the letter at cond 1 (repeatable, as in Java); the popup at cond 1 to cond 2; the scrolls at cond 2 and 3 only; Eli's pay at cond 4 (story buff, 370440 exp / 88 sp, not repeatable, screen message 1802566 for 6 s); the creature-see line 1802552 at cond 4.
- **10397, 10401, 10404, 10408, 10411, 10419, 10424, 10414, 10415 (letters):** start scroll, teleport, voice line (`kekrops_quest_3`…`_10`), level range, not-Ertheia, the tutorial-mark class split (any / fighters / mages), the second scroll at cond 2 only, exp/sp (635250/152, 731010/175, 807240/193, 942690/226 twice, 1088640/261, 1277640/306 twice), the pay at cond 3 only in Java's order, both NpcStrings, the creature-see line at cond 3; 10424's `.htm` page names; the seven 139-line ports diffed against each other and their Java.
- **10398, 10399:** refusal order and pages; badges (1 a kill, 50, 0.75, champion bonus applies as Java uses the NPC overload) and tablets (50 at 1.0); cond 2 with no sound; pay at cond 2 only, exp only at level 52+.
- **10402, 10403:** 100 kills with the item sound and the log (540211); 10403's ninety fragments (no-NPC overload), Akum at the last kill's spot with his line and aggro, Akum's kill at cond 2 to cond 3 with the fragments taken and his line; pay at cond 2 / cond 3 only.
- **10405, 10406:** 14 Fields of Massacre ids, a hundred seeds (no-NPC overload); ten flowers with sound and the log; pages and pays.
- **10409, 10412 (`suspicious_vagabond.rs`):** the two Java files differ only in NPCs, class group and page names, all carried; the vagabond's step at cond 1, pay at cond 2 (7541520 / 226).
- **10410, 10413:** monster lists (10413's 38 unique ids; Java lists 21599 twice), the Embryo called up for 60 s with aggro and line 1802372 on every other kill, 300 Embryo kills (uncapped count, cond 2 with sound), the log, the pays.
- **10416, 10417:** 200 kills, the log only once something is killed (541611), the below-70 page, the Eye's pages; 10417's steps at cond 2 and 3 only, Daimon's kill at cond 1, the completed page (no-quest, as in Java); F195's exp at level 70 kept.
- **10420, 10425 (`embryo_supporters.rs`):** start gates (10420 has no level cap and no previous quest, as in Java), killer-only credit at cond 1, the backup wizard for casters and shooter for the rest while its count is under 100, 60 s despawn, aggro and line, both counts to 100 with the item sound, cond 2 at both, the log at cond 1, the pay at cond 2 with the exp gate (10420 min level only, 10425 76–80).
- **10421, 10426 (`commander_assassination.rs`), 10422, 10427 (`chief_assassination.rs`):** gates and refusal pages (F198's 10427 page kept), the six stone buttons at cond 2 only (15 stones, story reward, exp gates and amounts 327446943 / 351479151, 1839 sp), the commander or chief at cond 1, Kampf at the chief's camp for 60 s while cond 2, the completed page (already-completed for the commanders, no-quest for the chiefs, as in Java).
- **10736 (`q10735_a_special_power.rs`, `faeron_training_grounds.rs`):** `FaeronTrainingGrounds2` differs from the audited `FaeronTrainingGrounds1` only in NPC 33945, template 252, quest, soulshots 1835 and the leave line (1802618, checked); Katalin's gates (Ertheia fighter, 4–20, 10734), pages by cond, the cond 7 pay (900 adena, 500 soulshots, 3154 exp; Java pays exp before the shots, the port after, no visible effect), the log by cond.
- **10737:** Ertheia gate, the class's teacher and previous quest (10735/10736), 5–20, the arrow-hack conds, the support box, Grakon's pages by class, the weapon (staff or fists), tutorial id 24, the screen message, 2625 exp, the completed page.
- Every page each branch can show exists in the quest's dist folder, and every button links to an event the port handles (save the two 10426 links above).

## Not reached

- `letter_quest.rs` itself (round 5) and the engine helpers (`give_item_randomly`, `start_quest`, `exit_quest`, `give_story_quest_reward`, the NpcLogList refresh after a kill), shared by every quest.
- The quests that reuse these files' monster lists (10780, 10781, 10783, 10784, 10786, 748, 747, 10796, 10797): only the shared ids were compared, not their logic.
