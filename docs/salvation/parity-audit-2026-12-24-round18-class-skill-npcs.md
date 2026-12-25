# Parity audit 18: class and skill NPCs, Talking Island core (scripts batch 2)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `ai/areas/IvoryTower/AvantGarde/AvantGarde.java`, `ai/areas/TalkingIsland/{Hardin/Hardin,MonkOfChaos/MonkOfChaos,Toyron/Toyron,Trandon/Trandon}.java`, `ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/{HarnakUndergroundRuinsZone,HurnakMobMsg}.java`, `ai/others/{AlchemistManager/AlchemistManager,HealerTrainer/HealerTrainer,Minigame/Minigame}.java`, `instances/{AdventOfDelusion,EvasHiddenSpace,FaeronTrainingGrounds2,HarnakUndergroundRuins,KaraphonHabitat,MithrilMine}/*.java`, with their htmls, the instance templates (`data/instances/*.xml`) and the parts of `SkillTreeData.java`, `PlayerStat.java` and `NpcStringId.java` they read. Port = `crates/gameserver/src`: `scripts/{avant_garde,hardin,monk_of_chaos,toyron,trandon,harnak_ruins,alchemist_manager,healer_trainer,minigame,advent_of_delusion,evas_hidden_space,faeron_training_grounds,harnak_underground_ruins,karaphon_habitat,mithril_mine}.rs`, `game_loop/character/certification.rs`, `game_loop/skills/acquire.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built with `cargo check`/clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round18_class_skill_npcs_tests.rs`; they reuse the Harnak setup of `awakening_tests.rs`, whose helpers are now `pub(super)`.

Round 2 had compared only the skill-list openers these trainers call (the `getAvailable*Skills` trees and `ExAcquirableSkillListByClass`); this pass read the scripts themselves: page selection, bypasses, conditions, fees, refunds and messages.

## 1. Skill-learning trainers

Java `AvantGarde`, `AlchemistManager`, `HealerTrainer`, `MonkOfChaos`, `Trandon` vs the port scripts and `certification.rs`.

1. **V: the skill resets left the skills' effects and shortcuts.** Java's resets call `player.removeSkill(skill)`, which takes the skill out of the book, stops its passive effects (`recalculateStats`) and deletes its shortcuts. Three port paths only dropped the book entry:
   - the Monk of Chaos's `CancelRevelationSkills`: the revelation passives kept their stats until the next stat rebuild, and their shortcuts stayed on the panel;
   - Trandon's `deleteSubSkill` / `deleteDualSkill` (`certification::take_skills`): the certification passives (P. Atk., Max HP …) kept their stats; the port also removed a listed skill only at the exact level in the list, where `removeSkill(SkillData.getSkill(id, level))` removes the id at whatever level is known;
   - the Healer Trainer's `SkillTransferCleanse`: the transfer skills' shortcuts stayed.
   **F** all three through `skills::remove_player_skill` and `shortcuts::remove_skill_shortcuts` (`QuestCtx::remove_skill` in the scripts). Tests `monk_cancel_removes_the_revelations_and_their_shortcuts`, `trandon_reset_removes_the_certification_skill_by_id`, `healer_cleanse_removes_the_transfer_skill_and_its_shortcut`.
2. Compared and matching: AvantGarde's pages, `canTransform` gates (32323-03/-04), the transformation multisell (32323001, not inventory-only) and the re-shown list; the Alchemists' pages, the alchemy tutorial (`ExTutorialShowId(26)`) and the Ertheia gate; the Healer Trainer's 45 NPCs, `HEAL_MASTER` and 4th–6th class 76+ gates, the fee check before the book check (`cleanse-no_skills.html` for an unused Cardinal/Eva's Saint/Shillien Saint book), the refunds and the single fee; the Monk of Chaos's level/category/subclass gates, the base/dual list and variables, the 100M fee and one pomander per cancelled skill; Trandon's 13 pass-through pages, `33490-12/-26` gates (Ertheia, all certified, subclass/dual, inventory 90 % and weight), `subCertify`/`giveSubCertify` (levels 65–80, `SubSkill-<classIndex>-<level>`, the per-class `SUB_CERTIFICATE_COUNT`), `dualCertify` (85–105, base level from `PlayerStat.getBaseLevel`), the learn gates and the resets' certificate, warehouse, fee and variable clean-up; the login and class-change re-grant (`certification::restore`).

## 2. Hardin and Toyron

Java `Hardin`, `Toyron` vs `scripts/{hardin,toyron}.rs`.

1. Compared and matching (Hardin): `getHtmlMessage`'s order (Ertheia's Q10472 cond 7–17, `HardinEnableErtheias`, sixth class, dual/sub/main Chaos Essence, servitor, Olympiad match or fought), the class list's filters (`HardinEnableErtheias`, current and base class, dual-class checks, all races/specs, the awaken group's off-by-one name cut, the Tyrr Maestro / Iss Dominator limits) and its button markup, and `try_`: essence for two pomanders, `OriginalClass`, the Ertheia female switch, the class change, awakening clean-up, race skills, `HardinRemovedSkills`, dual skills, store, user info, skill list, `ExSubjobInfo`, `ExUserInfoInvenWeight`. The F94 guard (only a listed class) stays.
2. **M: Toyron's `museum_teleport` uses `getPlayerInstance(player, true)`**, which also finds an instance the player is allowed into but standing outside of; such a player talking to an overworld Toyron would close that instance and stay where they are. Left: the port reads the instance the player stands in, so the player is always moved out (what the button says); Toyron only spawns in the Museum.
3. Compared and matching (Toyron): the invulnerable spawn, the Museum template (182) and the Q10542 cond 3/4 pages.

## 3. Minigame (Sumiel's furnaces)

Java `Minigame` vs `scripts/ai/others/minigame.rs`. The port-time quirks F148–F152 (listener never removed, `getRandom(8)`, the "teleport1" chat line, `currentPot` kept on restart, Mirage with no target) stay fixed.

1. Compared and matching: the room (nine burners within 1000, 2D), `restart`'s torch and participant gates, the Unlit/Lit Torchlight swap, the eight NpcStrings (60000–60007), the 120/180/190 s clock, the pattern (`start` at 1 s, a pot every 3 s, each lit 2 s), the hit/miss/third-miss branches, the Abbey chest at the player and its 180 s life, `end`'s reset, `teleport1/2`, the pass-through pages.
2. **M: `restart` during a started game** (a hand-made bypass; no page offers it then) skips the torch check, gives a Lit Torchlight for nothing and restarts the pattern, in Java as in the port. Left: not reachable from the pages; the intended behaviour is not clear from Java.

## 4. Harnak Underground Ruins: the open zone

Java `HarnakUndergroundRuinsZone`, `HurnakMobMsg` vs `scripts/ai/areas/talking_island/harnak_ruins.rs`. F254's rework (rooms told by their middle, the demonic twins, the clock kept on screen) stays.

1. Compared and matching: the 300-kill danger count and its `ExSendUIEvent` (NORNIL, `DANGER_INCREASING`), the stage-1+ damage count capped at 10 (`MONITOR_THE_DAMAGE`), the six 5 s lines (1600064–1600070), the activation at 10 (1600071, the 600 s `DEMONIC_SYSTEM_ACTIVATED` clock), the reset under 10, the 10-minute end with `ExSendUIEvent` removal, the glowing one-in-twenty (`getRandom(20) > 18`) and its avenger (500/99999 hate), HurnakMobMsg's lines (1622011/13/14 on attack every 3–9 s, 1622015/16 on Seknus's death).
2. **M: HurnakMobMsg's `ATTACK` line comes from a dead NPC in Java** when the timer outlives it; the port skips a dead speaker. Left: a corpse's line is not what the script means.

## 5. Harnak Underground Ruins: the instance

Java `instances/HarnakUndergroundRuins` vs `scripts/instances/harnak_underground_ruins.rs`.

1. **J/V: the seals could not be released.** The script registers the Seal Control Device (33548) for first talk but has no `onFirstTalk`, so a click shows nothing and `33548.html`'s `activate_seal` is out of reach; only the Wraith's death frees Hermuncus. The port had kept this. **F** (J, fixed) the device's first talk shows `33548.html`; releasing both seals sets Q10338 cond 3, clears the room and brings Hermuncus as in Java's `activate_seal`. Test `releasing_both_seals_frees_hermuncus`.
2. **J/V: the seals' countdown never counted.** `seal_say` reads `timerCount` from the instance and stores it back unchanged, so each seal shouts "50 seconds are remaining" every 10 s until the fail clock; one shared counter would also have the two seals step each other's lines. **F** (J, fixed) each seal keeps its own counter (an NPC variable) and advances it per line: 50, 40, 30, 20, 10 at 10 s, then 5 … 1 at 1 s (Java's timings). Test `each_seal_counts_its_clock_down`.
3. **M: `moveNpcRoom1`'s `timer`** has no handler, and nothing starts the guards' `*_say` lines. Left: what the timer was for is not in the script.
4. Compared and matching: the template's level, doors and groups; `onEnter`'s 21-minute fail clock and the three opening lines; the first room's call-up order and its lines, the out-of-turn rouse (status 0, all attack); the power sources' Release of Power and Hermuncus' whisper; room 2's category wave (EnumMap order), the three waves, the Maximum Defense source (three casts, 60 s apart, then gone), Ultimate Buff under 80 %; room 3's opening movie and 29.95 s spawn, the Light Heal source, the Wraith's 80/60/50 % lines, the 60 s seal clock, the fail movie and 13.5 s exit, the Wraith's death, the 25.05 s Hermuncus.

## 6. The small solo instances

Java `AdventOfDelusion`, `EvasHiddenSpace`, `FaeronTrainingGrounds2`, `KaraphonHabitat`, `MithrilMine` vs their port files.

1. Compared and matching (Advent of Delusion): the Q10376 enter (cond 3) and exit to Goddard (cond 5), with F237's step gates; the Blood Thirst kill (cond 4) through the quest's own `onKill`.
2. Compared and matching (Eva's Hidden Space): the Q10369 pages (31281.html, 31281-01.html), the cond 14→15 and 17→18 steps on entry; the exit, a finish where Java ejects — the same for this solo template (fixed exit, `empty="0"`). Eva's Avatar's `33686.html` (Java registers the first talk and answers nothing) stays shown, as round 1 decided.
3. Compared and matching (Faeron Training Grounds 2): a line-for-line twin of FTG1 (audited in round 1) but for Katalin (33945), template 252, the No-Grade Soulshots (1835) and "Talk to Katalin" (1802618); `KILL_COUNT` is 0 in both quests. F84's stage respawn applies to both.
4. Compared and matching (Karaphon Habitat): the Q10745 gate, entry and exit, Dolkin's page, the re-entry penalty on the Karaphon's death. Dolkin (33954) is not registered as a start/talk NPC in the port: the enter bypass comes from Q10745's pages and the port's `Script` router needs no registration.
5. Compared and matching (Mithril Mine): Krun/Tarun's potion and entry (cond 4), Kegor's talk (cond 5, the attackers at 3 s, the blessing at 3.5 s and every 30 s within 1000), the five attackers, memo 3 / cond 6, `FINISH`'s follow and line, the instance finish, Kegor's death (finish in 1 min) and the reward (296 425 adena, 921 805 XP, 82 230 SP). F207 (every attacker death counts) stays. Java cancels the blessing timer on the millipede instead of Kegor, so it keeps re-arming (idle once Kegor's script value is 2); the port cancels it on Kegor.

## Behaviour changes other tests may see

- The Monk of Chaos's cancel, Trandon's resets and the Healer Trainer's cleanse now remove the skills' shortcuts and passive effects; Trandon's reset removes a listed skill at any known level.
- A Seal Control Device answers its first talk with `33548.html`; the seals' countdown advances.

## Left

- **M** Toyron's `getPlayerInstance(player, true)` — the port reads the instance the player stands in (§2.2).
- **M** Minigame `restart` during a started game gives a free Lit Torchlight (hand-made bypass only) (§3.2).
- **M** HurnakMobMsg: a dead Noctum/Krakia's pending `ATTACK` line is not said (§4.2).
- **M** Harnak instance: `moveNpcRoom1`'s `timer` and the guards' `*_say` lines have no trigger in Java (§5.3).
