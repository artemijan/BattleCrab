# Parity audit 6: quests below 10000 (second batch)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`.
Port = `crates/gameserver/src/scripts/`. Severity: V visible in ordinary play,
M minor/edge, J Java's own bug (the port does what Java means).

**Quests covered (30).** The quests below 10000 that no F-entry in
`docs/PLAN_SALVATION.md`, no line of `parity-checked.md` and no quest of
round 5 (`parity-audit-2026-12-23-round5-quests-a.md`) names, the lowest start
level first (ties by id):
177, 458, 40, 453, 781, 903, 906, 937, 938, 495, 498, 496, 738, 776, 780,
926, 471, 472, 473, 757, 758, 778, 760, 772, 775, 783, 930, 842, 843, 844.

**Gaps.** None. Every quest in the selection is ported. 495, 496 and 498
live in the shared `kartia_incarnations.rs`; 471–473 in
`crystal_caverns_daily.rs`; 842 in `faction_hunt_daily.rs`.

Each quest was read line by line on both sides: start conditions and their
refusal pages; every event and the cond it answers at; kill credit (party,
range, chance, counts, caps); rewards and the page shown; completion, repeat
and daily reset; timers. Quests with no findings are under "Compared and
found matching".

## 738 Dimensional Exploration of the Unworldly Visitors

1. **M: the start button ignores the ten reports.** Java
   `Q00738_DimensionalExplorationOfTheUnworldlyVisitors.java:143` turns away a
   player holding ten Dimensional Exploration Reports with `34360-08.html`
   ("I've already completed the dimension investigation"), but the start
   button (`:99`) checks nothing, so a sent bypass starts the quest again and
   pays an eleventh report, after which Java's `== 10` no longer refuses at
   all. Port `q00738_dimensional_exploration_of_the_unworldly_visitors.rs:69`
   gated the button on the level and 10571 only (F176). **F**: the button also
   refuses at ten reports or more, the check the talk uses (`:103`, `>=`, what
   Java's `== 10` means). Test: `quest_block_tests::tarti_takes_no_one_with_the_ten_reports`.

## 760 Block the Exit

1. **J: the Dark Rider counts for the party wherever it is.** Java
   `Q00760_BlockTheExit.java:139` (`actionForEachPlayer` through
   `executeForEachPlayer`) moves every party member on cond 1 to cond 2 with
   no range check, so a member anywhere in the world gets the kill. Port
   `q00760_block_the_exit.rs:89` copied this. **F**: as the other party
   quests (F202), only members within `AltPartyRange` (3D) of the Rider are
   counted. Test: `quest_block_tests::the_dark_rider_counts_for_the_party_in_range`.

## 783 Vestige of the Magic Power

1. **M: a lone hunter is measured at 1000, not at the party range.** Java
   `Q00783_VestigeOfTheMagicPower.java:254` counts a player with no party
   through `getRandomPartyMemberState(killer, -1, 3, npc)`, whose
   `checkDistanceToTarget` takes `AltPartyRange` (1500); only the party branch
   (`:233`) uses 1000. Port `q00783_vestige_of_the_magic_power.rs:141` used
   1000 for both, so a lone archer or mage killing from 1000–1500 away got no
   fragment. **F**: a lone player is counted within `AltPartyRange`, a party
   member within 1000. Test:
   `quest_block_tests::a_lone_vestige_hunter_is_counted_within_party_range`.

## 843 Giant Evolution Control

1. **M: the reward asks for level 100.** Java
   `Q00843_GiantEvolutionControl.java:253` (replies 3101, 3102, 3201, 3202)
   pays at cond 4 or 5 with no level check. The port's reward
   (`q00843_giant_evolution_control.rs:171`) also asked for level 100 and
   otherwise did nothing, no page: a level-100 player who lost a level to a
   death could not hand the quest in until the level came back. **F**: no
   level check, as in Java. Test:
   `quest_block_tests::krenaht_pays_a_player_below_the_quests_level`.
2. **J: the larger mission's plain reward draws the smaller one's box.** Java
   `:340` (3201, cond 5) draws basic at `<= 60`, else intermediate at `<= 70`,
   else advanced, a copy of 3101's draw; the same mission with the amity token
   (3202, `:377`) draws intermediate first, as the larger missions of 842, 844
   and 930 do. **Left as is**: the port already draws 3201 like 3202 (`:186`),
   what Java means; the file header now says so.

## Compared and found matching

- **177:** Hadel's refusals in Java's order (subclass, 80, fourth class,
  awakened base, the eight alike pairs, a dual class already); the step
  buttons at cond 3, 6, 7 and 9; the hand and foot pieces (first one sure, then
  `giveItemRandomly` to 10), killer only, on the class that started. Java's
  `33344-27.htm` pays at cond 9 before the hand and foot are handed in
  (`:137` checks no memo); the port waits for memo 1, which is the page chain
  24 → 25 → 26 → 27 (J, already intended).
- **458:** the level-82 offer, the four fattened animals to ten each (the
  younger counted as the elder), the three over-hit counters (critical at
  `(maxHp + overhit) / maxHp >= 1.2`, the run reset by a plain kill), the three
  verdict pages with `<?number?>`, the three reward tiers and the daily reset.
- **40:** the three couriers by cond, the Elcyum Crystal for the Wondrous
  Cubic, refusal below 85.
- **453:** 10282 and 85, the three hunts chosen at cond 1 only (F237), the
  elders counted as their kind, the party in `AltPartyRange` (2D), the
  eighteen-row prize table in 1000 and the daily reset.
- **781, 780:** Klemis' dust and Tepios' crystals: 25 % to 500 for the party
  within 1000 (3D), cond 2 at 50 and 3 at 500 on the same kill, a fifth of the
  stones in fragments and the fixed exp at the reward, repeatable.
- **903, 906:** the level and portal-stone (Vacualite) refusals, the leathers
  or fragment for the party in range, the call scroll and the daily reset. Java
  gives the drops to anyone holding a state, a finished or merely offered one
  too (`:95`, `:62`); the port gives them at cond 1, as F202 did for 455 (J,
  already intended).
- **937:** a hundred fishing wins, the NpcString log, the box by the
  fishing guild's level and a repeatable exit.
- **938:** forty Nimble Fish. Java pays at cond 2 even if the fish were sold
  meanwhile (`:105`); the port checks the forty it takes (J, already
  intended).
- **495, 496, 498:** the Kartia researcher's dailies, already read for 497 in
  round 5; the boss, levels and box of each match.
- **776:** Ekimus' death for the command channel in range (F237), a hundred
  freed soul crystals, `Complete.html` until the reset.
- **926:** Beloa's hundred spirit fragments, the 95–102 refusals (the
  no-quest page above 102), the level-checked reward and the daily reset.
- **471, 472, 473:** the three Crystal Caverns bosses for the party in range,
  eight certificates, daily (F237). 472 plays the item sound on the kill too;
  the cond change plays its own.
- **757:** totems at 50 % to 100 and souls at 30 % to 300, killer only, and
  the four reward tiers (the exp, boxes and adena are exact multiples).
- **758:** marks at 25 % to 100 at cond 1, souls at 50 % to 300. Java's
  300th soul sets cond 2 without the hundred marks (`:218`), after which no
  mark drops and the reward button never pays: the quest is stuck. The port
  moves to cond 2 on the marks only (J, already intended).
- **778:** letters at 70 % and weapon fragments, one or two each, to 500 for
  the party in range; the reward list.
- **772:** `getRandomPartyMemberState(-1, 3)` (F237 gives the souls to the
  member chosen), darkness at 10 % to 50, light at 40 %, the three light
  tiers of the reward.
- **775:** Leona's three missions by Blackbird trust (F237), 250/500/750
  fragments at 100 % for the party within `AltPartyRange` (3D), the three
  prize draws and the level-checked reward.
- **930:** the vipers called by the desert phantoms (25 %, then 25 %, for two
  minutes, at the killer), three or six counted at 25 %, the two reward draws,
  the mission pages (F237).
- **842:** `faction_hunt_daily.rs`: Sthor's 200 or 400 for a random party
  member, the NpcString log, the two draws and the doubled exp.
- **844:** Krenaht's ten or twenty old boxes for the party in range (3D), the
  trust-4 mission, the two draws.

## Not reached

- The level-100 quests after 844 that no F-entry names (923, 924, 928) and the
  later ones (816, 817, 845, 846, 737, 743, 790, 792, 823, 841, 931, 932,
  674, 675). They wait for the next batch.
- 843's weekly report to 837 (`Q00837_RequestFromTheGiantTrackers`), which is
  under Java's `not_done/` and was not read.
