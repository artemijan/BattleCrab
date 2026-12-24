# Parity audit, round 22: quests batch 7 (Hunters' Guild, Garden of Genesis, Orbis/Spezion story, 85–95)

Java = L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/`
(read with `git show`), with each quest's html pages in the datapack.
Port = `crates/gameserver/src/scripts/`. Tests:
`crates/gameserver/src/game_loop/tests/round22_quests_b7_hunters_guild_tests.rs`.

Severity: **V** visible in ordinary play, **M** minor/edge, **J** Java's own bug
(the port does what Java means). Outcome: **F** fixed here, or "Left:" with the
reason. An item marked "(earlier)" was already right in the port (fixed by the
F-entry named), and is listed so the record says it was checked.

**Quests covered (30).** 665, 666, 667, 668, 669, 670, 671, 672, 673, 10301,
10302, 10303, 10304, 10305, 10306, 10307, 10310, 10311, 10312, 10315, 10316,
10317, 10318, 465, 466, 468, 469, 749, 462, 493.

**Files.** `q00665_basic_training_for_hunter_guild_member.rs`,
`hunter_guild_hunts.rs` (666, 668–673), `q00667_how_to_cover_shilens_eyes.rs`,
`q10301_…` to `q10318_…` (one file each), `q00465_we_are_friends.rs`,
`q00466_placing_my_small_power.rs`, `garden_of_genesis_dailies.rs` (468, 469),
`q00749_ties_with_the_guardians.rs`, `q00462_stuffed_ancient_heroes.rs`,
`seal_of_shilen_missions.rs` (493 only; 569 is another batch's).

Each quest was read whole on both sides: start conditions and their refusal
pages, every event and the cond it answers at, talk pages per NPC and state,
kill/attack credit (party, range, chance, counts), rewards (items, exp/sp,
adena, faction points), daily reset, timers, and that every page the port
names is in the quest's html folder (all are).

**Backlog.** 10304 and 462 were named by the backlog line "Not compared
beyond their `verdict.rs` call sites" (2026-12-23-round3); both are read
whole here and dropped from it (551, 10819 stay, other batches).

## 1. Hunters' Guild (665–673)

1. **M: 665 drew the basic mission's hunters before the intermediate ones.**
   Java `Q00665_BasicTrainingForHunterGuildMember.java:236`
   (`getRandomPartyMemberState(killer, -1, 3, npc)`) draws one started member,
   the killer three times over, and then wastes the kill unless that member is
   on cond 2 or 3. F211 kept the kill for members still hunting, but by two
   draws in turn, cond 2 first and cond 3 only when no cond-2 member qualified:
   in a party with both, the intermediate hunters got nothing until every
   basic one was done. **F**: one draw over the members on cond 2 or 3, the
   killer weighted three, within `AltPartyRange` (3D) before the draw.
   Tests: `q665_one_draw_over_both_missions`, `q665_draws_only_hunters_in_range`.
2. (earlier, F211) 665: the faction-level test the right way round (Java
   offers the two-boss page 04a below level 4); 34267-06a's two buttons lack
   `Script`; the mission can be chosen at cond 1 only; the reward only at cond
   4/5. Java's pass-through of 34267-04.htm/04a.htm is not kept (the port
   shows them through `select_mission`/`return`, which apply the level).
3. (earlier, F211) 666, 668–673: the reward button only at cond 2 (Java pays
   at any cond); 666, 668 and 669 answer the next day's first click with the
   offer (Java's COMPLETED arm sets CREATED and falls out with "no quest");
   **J** 672 is registered under its own id (Java `super(673)`, the same id
   as 673). Bosses, amity levels (1, 1, 2, 2, 3, 4, 3) and points (150, 150,
   200, 100, 100, 150, 100) match; kill credit is the party within
   `AltPartyRange`, as Java's `actionForEachPlayer`.
4. (earlier, F211/F233) 667: the level refusal page (Java's `addCondMinLevel`
   has an empty page); Anakim/Lilith also as the grand bosses 25286/25283
   (Java's 25915/25919 are not spawned); the command channel shares the
   credit within 1000. The token reward doubles the points as Java. The
   already-done page is the daily one (Java's untyped `getAlreadyCompletedMsg`
   says "completed" for a daily, **J**).

## 2. Garden of Genesis and the Fairy Settlement dailies (465, 466, 468, 469, 749)

1. **M: 466's tonics moved the quest on with a sound.** Java
   `Q00466_PlacingMySmallPower.java:133` moves cond 4 to 5 through a 100 ms
   timer and `qs.setCond(5)`, without the quest-middle sound; the port played
   it. **F**: `set_cond(5, false)`. Test: `q466_the_tonics_move_on_quietly`.
2. (earlier, F216) 466: Asterios answers cond 2–4 with 30154-04 ("go to
   Noeti") and Noeti cond 5 with 32895-07, where Java shows "no quest"; the
   reward only at cond 5; a COMPLETED talk to Noeti no longer resets the daily
   (Java's fall-through sets CREATED at either NPC). Drop chances (7/10/12 in
   100), the five-of-each cap and solo credit match.
3. (earlier, F217) 465: Java's COMPLETED arm resets the daily when the freed
   citizen is talked to (**J**); the port resets at the Fairy Citizen only.
   Mark, flute and 1–4 Certificates of Promise match.
4. (earlier, F217) 468/469: the reward only at cond 2 (469 pays at any cond
   in Java). 468's level refusal page `32892-00a.html` is not in the folder
   (its `33032-00a.html` is the "already completed" text), so the port
   answers "no quest", the nearest to Java's missing page. Kill counts (4×10,
   30), the random party member on cond 1 and the npc log match.
5. (earlier, F217) 749: **J** Java pays the faction points to the Giant
   Trackers; Rafini is a Mother Tree Guardian and the port pays those (a
   comment now says so). Java's cond-1 page `guardian_leader_q10851_05(a).htm`
   is not in the folder; the port shows the quest's own 05/05a. The page's
   button says reply 12 for the intermediate choice, Java answers 13; both
   are taken. Rewards (1,288,579,410 exp × mission × token) match.

## 3. The Fairy Settlement and Orbis story (10301–10318)

1. **J: 10312's Apherus counted for the party wherever it stood.** Java
   `Q10312_AbandonedGodsCreature.java:153` (`actionForEachPlayer` through
   `executeForEachPlayer`, which checks no distance) moves every party member
   on cond 1 to cond 2, anywhere in the world. **F**: as the other party
   quests (F202, round 6 §760), only members within `AltPartyRange` (3D) of
   Apherus. Test: `q10312_apherus_counts_for_the_party_in_range`.
2. (earlier, F216) 10301, 10302, 10305, 10310: `giveReward_<id>` gives only
   the six attribute stones the pages offer (Java any item the client names).
   10303: the 1-in-100 drop (`getRandom(100) < 0.03` on an int), the minute's
   silence of a refused NPC, and the reward only at cond 1. 10304: Ron moves
   cond 8 to 9 (Java sets 8 again and the quest cannot end, **J**); the
   Konyar that stands in Fortuna (25843–25845, F221). 10306: the reward page
   is the quest's own 32896-06 (Java names `32895-09.html`, not in the
   folder, **J**). 10307: Naomi's cond-2 page 32896-06 (Java `32895-06.html`,
   **J**), the `enter_instance` button goes to KimerianCommon, and 32896-07's
   button leads on to 32896-08. 10310: all five creatures are counted (Java
   checks the Destroyer twice and the Outdoor Gardener never, **J**).
3. (earlier, F217) 10318: the residue goes to the drawn member (Java draws a
   member and gives to the killer, **J**). The six cursed transformations map
   one to one as Java.
4. Compared and found matching: 10311, 10315, 10316, 10317 (start chains,
   pages, rewards, 10316's party credit within `AltPartyRange`).

## 4. Seal of Shilen and the Orbis heroes (493, 462)

1. **M: 462's champions two to ten played the item sound.** Java
   `Q00462_StuffedAncientHeroes.java:184` moves to cond 3 silently for the
   second to the tenth kill and plays the item sound only past ten; the port
   played the cond sound on the second and the item sound from the third.
   **F**: as Java. Test: `q462_champions_two_to_ten_are_silent`.
2. 462 otherwise matches: two certificates for one champion, one per kill
   for more (Java does not cap the count at ten and neither does the port),
   solo credit, the daily.
3. (earlier) 493: the party's credit within `AltPartyRange` (Java checks no
   distance, **J**), fifty of each, the daily. Matches otherwise.

## Left

- 465 cannot be finished: nothing in Java frees a Fairy Citizen (32923) from
  a cocoon (no AI or spawn names it), so no mark is ever given. Left: no Java
  source to port; inventing the cocoon AI is out of scope.
- 468's level refusal: Java names a page that is not in the folder; the port
  answers "no quest". Left: datapack as written.
- 465: Java answers a stranger's freed citizen (on cond 1) with nothing, the
  port with the "no quest" page (the port's `None` would fall through to the
  NPC's quest list instead). Left: a page vs. nothing, no state involved.
