# Parity audit 5: quests below 10000

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`.
Port = `crates/gameserver/src/scripts/`. Severity: V visible in ordinary play,
M minor/edge, J Java's own bug.

**Quests covered (30).** These are the quests below 10000 that no F-entry in
`docs/PLAN_SALVATION.md` and no line of `parity-checked.md` names, the lowest
start level first:
210, 137, 142, 143, 32, 344, 128, 470, 474, 761, 31, 621, 623, 13, 111, 124,
553, 642, 688, 195, 450, 451, 456, 787, 20, 270, 631, 37, 337, 500.

**Gaps.** None. Every quest in the selection is ported. 497 (Incarnation of
Greed Zellaka, Solo) first looked missing because it has no `q00497_*` file.
It is ported in the shared `kartia_incarnations.rs`.

Each quest was read line by line on both sides. The checks were: start
conditions and their refusal pages; every event and the cond it answers at;
kill credit; rewards and the page shown; completion, repeat and daily reset;
timers. Some quests have no findings. Their notes are under "Compared and
found matching".

## 137 Temple Champion - 1

1. **M: the talk buttons set the step at any cond.** Java
   `Q00137_TempleChampionPart1.java:91` sets `talk` to 1 or 2 on
   `30070-05.html` and `30070-06.html` with no cond check. At cond 3,
   `talk == 1` means the fragments are handed in, so a press before the
   hand-in skipped it. Port `q00137_temple_champion_part1.rs:80` copied this.
   **F**: both buttons answer at cond 1 only.
2. **J: the pay button does not wait for the hand-in.** Java `:110` pays at
   cond 3 with both badges whether or not Sylvain has taken the thirty
   fragments. **F**: `30070-16.html` also needs `talk == 1`, the step Sylvain
   sets when he takes them (`:87`).

## 143 Fallen Angel - Request of Dusk

1. **M: the angel talks about the quest after the message.** Java `:302`
   answers `32369-01.html` at cond 1–3 and cond 4's pages at cond 4. At cond 5
   it falls through to the no-quest page. Port
   `q00143_fallen_angel_request_of_dusk.rs` answered `32369-01.html` at every
   cond but 4. The quest's own angel is deleted at cond 5, but another
   player's angel still answers. **F**: `32369-01.html` at cond 1–3 only
   (`:172`).

## 128 Pailaka - Song of Ice and Fire

1. **M: the Adler at the temple's end ignores a finished player.** Java
   `:271` (`case ADLER2`) answers a completed quest with `32510-00.htm` ("use
   the Scroll of Escape I gave you"). The port answered only the entrance
   Adler, so the one at the end gave the no-quest page during the five
   minutes before the instance closes. **F**: `q00128_pailaka_song_of_ice_and_fire.rs:165`.
2. **J: Sinai and the Inspector answer a finished player as a new one.** Java
   `:228` and the `INSPECTOR` switch read `getCond()`, which is 0 once the
   quest is done, so Sinai opens his first-meeting page `32500-01.htm`. **Left
   as is**: Java has no intended page there, and the port's no-quest page is
   the plain answer.

## 37 Make Formal Wear

1. **J: every step button answers at any step.** Java `:98`–`:150` checks no
   cond. Leikar's last button (`31520-12.html`, `:128`) makes the Formal Wear
   at cond 1 for anyone holding the Dress Shoes Box, which comes from quest 33
   alone. That skips the Sewing Kit, Jewel Box and Cloth and completes the
   quest. Jeremy's and Leikar's other buttons gave their items again and set
   the cond back or forward. The port (`q00037_make_formal_wear.rs`) copied
   this on purpose. **F**: each button answers only at its own step (1, 2, 3,
   4, 5, 6, 7 in order; `:119`–`:154`).

## 337 Audience with the Land Dragon

1. **M: Gabrielle takes every mark for the Herald.** Java `:205` takes one
   Mark of Watchman at cond 2. The port took all of them. **F**:
   `q00337_audience_with_the_land_dragon.rs:249` takes one.
2. **J (already done the intended way): Kendra skips the `drop2` check.** Java
   `:224` trades any totem at cond 1. Because she never checks that her mark
   was given, totems from zealots spawned earlier buy more marks. At any other
   step she answers `30851-03/04` even to a player who is not on the quest.
   The port runs Kendra through the same `watchman` helper as the other three
   (`:260`). No change.
3. **J (already done the intended way): the jewels ignore their step
   column.** Java `onAttack` (`:490`) needs only `getCond() >= 2` and never
   reads `DROP_ON_ATTACK[i][1]`. Jewels 1 and 2 therefore still give fragments
   and call guardians at cond 3–4. The port gates each jewel on its step
   (`:363`). No change.

## 500 Brothers Bound in Chains

1. **M: the day's-done page.** Java `:179` leaves `getNoQuestMsg` for a
   completed quest that is not yet available again. The port answered
   `alreadyCompletedDaily.html`. The port already copies the same Java
   choice in 470.
   **F**: `q00500_brothers_bound_in_chains.rs:96`.

## 623 The Finest Food

1. **J: 6 % of hand-ins pay nothing.** Java `:119` rolls 1000 and covers only
   0–939. A roll of 940–999 takes the 300 ingredients, exits and gives
   nothing. **Left**: the four bands look deliberate and the intent is not
   clear, so this is not plainly a bug. The port keeps it and says so at the
   branch.

## Compared and found matching

- **210:** the four-NPC chain. Each step is gated on its cond, and Lundy at
  cond 3 gives the no-quest page as in Java. The start button also checks
  level 15 (F176 style).
- **142:** steps, kill table (chance in 1000), angel spawn and pay. Java gives
  the prophecy fragments to the killer but moves the chosen member's cond;
  the port gives both to the member, the intended way. The Rock remembers its
  angel instead of Java's one flag for the whole server (F237).
- **32:** every button checks Java's cond and items. Herbs come from
  `getRandomPartyMemberState(killer, 3, 3, npc)` to 20, and the ears cost 70
  fragments and 145 gems.
- **344:** level band 48–55, the articles gamble (`getRandom(1000) >= count`),
  the four relics with their memo states, and the four scholars' tables
  (`rand <= 52/76/98`, …). Repeatable exit at cond 1.
- **470, 474:** the Adventurers' Guide dailies. The completed-to-created reset
  on the guide, Agripel's and Vishotsky's pay, and the drops (ash 20 % to
  20; meats 16 % to 30 each).
- **761:** race, level and fighter-group refusals, the shell then talon drop
  at 15 %, and the ten-tier pay table.
- **31:** the journal, then the monuments in order by cond, and the pay at
  cond 7.
- **621:** the egg round by cond, Jeremy's five prices, and Valentine's
  1000-roll.
- **13:** the package and Vulcan's pay. A missing package gives
  `31539-02.html`.
- **111:** memo states 1–12, the drop table (memo 4 diary to 50, memo 11
  trophies to 10 each), the two Elroki songs, and the level-checked reward.
- **124:** cond chain and Asamah's pay with the egg; the no-quest page without
  it.
- **553:** two, five and ten wins in a row. A loss or both fighters crashing
  clears the run. The early cash-out button pays per confirmation. A tie
  counts as a loss, as decided in F259.
- **642, 688:** Dinn's two repeatables. Tissue at 30.9 % or 98.8 %, the egg
  always; fang necklaces at 448 in 1000. Payouts and exits match.
- **195:** every Raymond button at cond 2 or 3, the transformation casts, the
  password device teleport, the shelf contract, and Iason Heine's
  level-checked pay.
- **450:** the grave robber warriors (66 % evidence, otherwise the monster
  and the two grunts) and the daily reset.
- **451:** one bead at each altar, `findother.html` for a second visit, and
  the NPC log.
- **456:** the 18-member channel check, corpse credit for those who fought in
  range, essences, the reward table and the daily reset. Java's corpse timer
  is started on the dead boss, so the corpse never leaves. The port times out
  the corpse itself, the intended way.
- **787:** Ertheia 81–84. Fifty dust, then fragments to 900 from the same
  kill. Each hundred fragments adds a box and a share of exp (the ten tiers
  are exact multiples).
- **20:** Tunatun's jewel from taming at 5 % (`beast_farm.rs`) and the Water
  Crystal.
- **270:** the 10288 and level-82 check, the ten drop rates with the at-least-
  one flag, and the five rag tiers with their recipe, piece and scroll rolls.
  Both exits match.
- **631:** 120 Prime Meat to the chosen member at the animals' rates, and the
  ten-way reward.

## Not reached

- 497 (in `kartia_incarnations.rs`) and the other level-85+ quests that no
  F-entry names: 726, 781, 903, 906, 937, 938 and up. They wait for the next
  batch.
- 128's instance script (`pailaka_song_of_ice_and_fire.rs`, the bottles,
  Bloom and entry). It is not a quest script and was already covered by F245.
