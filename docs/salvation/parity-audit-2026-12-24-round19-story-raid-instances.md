# Parity audit 19: big story and raid instances (scripts batch 7)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/instances/`: `FortressOfTheDead/FortressOfTheDead.java`, `Fortuna/Fortuna.java`, `MemoryOfDisaster/MemoryOfDisaster.java`, `MessiahOuter/MessiahOuter.java`, `MysticTavern/MysticTavern.java`, `MysticTavern/StoryOfFreya/StoryOfFreya.java`, `MysticTavern/StoryOfTauti/StoryOfTauti.java`, `NornilsGarden/NornilsGarden.java`, `PrisonOfDarkness/PrisonOfDarkness.java` (9 units, 5,677 lines), with their instance templates (`dist/game/data/instances/{Fortuna,NornilsGarden}.xml`, `instances/MysticTavern/{StoryOfFreya,StoryOfTauti}.xml`) and the `NpcStringId` table for every line the scripts say. Port = `crates/gameserver/src/scripts/`: `fortress_of_the_dead.rs`, `fortuna.rs`, `memory_of_disaster.rs`, `messiah_outer.rs`, `mystic_tavern.rs`, `story_of_freya.rs`, `story_of_tauti.rs`, `nornils_garden.rs`, `prison_of_darkness.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

All nine had been ported with port-time quirk reviews (F219–F221, F251, F252) that rewrote the parts Java gets wrong; this pass compared what is left: entry conditions, re-entry, stages and waves, scenes, boss phases and rolls, rewards and exits. Every `NpcStringId` the port counts by offset (Messiah's `14250000 + n`, Tauti's `1803000 + n`, the tavern employees' lines) was checked against the Java table: all match. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_story_raid_instances_tests.rs`.

## 1. Fortress of the Dead

1. Compared and matching: the bookshelf's entry, Kain's pages 01–10, the vampires → Von Hellman (180 ms) → `ERT_QUEST_A` → Kain (180 ms), `spawnWizard` with its screen line and the wizard titled after the player, `endCinematic` (Q10752 cond 8 → 9 with the fragment, `ERT_QUEST_B`, exit in 25 s), Kain's first talk only at cond 8.
2. **M: `endCinematic` with Kain or the wizard already gone** stops at Java's NPE point (no movie, no exit timer). Left as written: unreachable in play (both stand there when the wizard's page fires it), and it keeps a repeated bypass from replaying the movie.

## 2. Fortuna

1. Compared and matching: the 61-second grace (60 + 1), the 27 waves and their delays (15 s after waves 3 and 5, 35 s after 9, 5 s otherwise), the six half-minute boss pauses after 10, 15, 18, 22, 25, 26 with the wave they bring, every screen line with its position and time (including Java's double "Darkness…" / "I now have to go…" at 25 and 26), the "only Izael left" test, Ron's death finishing the instance with the configured delay, re-entry to a party member's world under seven players at the enter point (same as `RE_ENTRY_LOCATION`), the template's conditions and daily 06:30 re-entry.
2. F221's fixes (Mukshu with Hornafi, one wave counter however many enter) stand.

## 3. Memory of Disaster

1. Compared and matching: the call to awaken (login and level change: level > 84, fourth class, no subclass, not Judicator, not Ertheia, one `ExCallToChangeClass` and screen line per next class, `DisableTutorial` honoured), entry on the call, the opening (fire trigger, movie, earthquake every 10 s, battle port at 32 s, Rogin at 42 s), Rogin's and Bronk's talks with their lines and Bronk's heading, the tentacles on Bronk, the blow counts (soldiers 10, tentacles 5/20, Teredor 20/80, golem's buster), the reinforcement's walk, the puller and bouncer, Wirphy and Silvera, Trasken's four-skill loop, the dark-elf sacrifice (5–65 s), the final movie and `calltochange_end.htm`.
2. F252's fixes stand.
3. **M: the opening plays to the entering player only** (Java: to every player of the new world). Left: the instance is solo; nobody else can be in it at creation.

## 4. Messiah's outer fort

1. Compared and matching: entry (a command channel of 21, all level 100, GM alone allowed), Violet's teleport, the 31 commanders' banners and spawn lines, their half-life lines (Sakum none, Flynt the same word twice), what each does at half (8 helpers of the right kind, or Embryo Berserker/Guardian after `abortCast`), their skill groups (fighter / vault / mage) and the guns' Energy Spike/Blast, the end after the twelfth commander (Java's `ALIVE_RAIDS` counts 11 → 0 from a default it never sets: twelve kills), `SI_INZONE_FIN`, the monsters cleared, the finish.
2. F251's fixes (per-world commanders and Sayune, the stronghold's own Sayune, helpers per commander, Caranix's line, Varonia/Aronia apart, the guns striking back) stand.

## 5. Mystic Tavern

1. Compared and matching: the globe's checks in Java's order (party, leader, five members, seated within 500, level 99, Q10297 completed, each story's re-entry time), the random story, the employee by the globe's zone with its trigger, walk, heading, three lines at its own delays (Brodien 16/23/31 s … Mei 8/15/23 s), voices, the light off and entry 3 s after the third line, the walk home at 6 s.
2. **J: a GM's press did nothing** in Java (the GM branch skips the roll and the timer). **F** (J, fixed, at port time) a GM is told a story with no party checks.
3. **M: the employee's heading on the walk home** is not reset (Java sets the spawn heading before the move, which the move overrides at once). Left: not visible.

## 6. The story of Freya

1. Compared and matching: Sayan's pages and leader checks, `startInstance` (status 1, to the labyrinth, 50 % the Ice Knights with their 20 s line, else the solo knight), Kanna's door (the template's `1_st_door` 26160602, 60 s then 30 s with ten shards), Sirra's way back, `startFreya` (movie, Freya at 20 s at half HP, the snow trigger), the helpers on first hit (6 Frost Knights in zones 80013/80018, 8 Glacier Golems in 80015, 4 per Frostbringer, 6 for Freya), the zone kills (buffalo, panthera with its line, ursus), Sirra from the Frostbringer for 2 minutes, the finish 5 s after Freya.
2. F252's fixes (each Q835 step once, all shards, Sirra's way back for the party, Kanna with everyone near, the labyrinth arrival, the knights) stand.
3. **M: the Knights take no 1-point blow back from the Ice Knight** (Java hurts both sides by 1 so each hates the other); the port gives the Knights an attack desire instead. Left: same fight.

## 7. The story of Tauti

1. Compared and matching: the zone stages 0 → 9 and their lines, Deton's talks and moves, the 190 s Stakato timer and its cancel, three Stakato waves 50 s apart, flower eating (10,000 off the flower, 15,000 onto the Stakato, 8 s), the scorpion/Ifrit and golem/scarab ways with Q833's 2 → 3 / 2 → 4, the tablet's flower summon and P. Def. debuff, the angel's teleport, the doubles, the last archangel at half, the end movie and the 52 s finish.
2. **M: the tablet moved several steps on one blow.** Java breaks after each step (speak → seal cracking at < 60 % → Arimanes roll at < 40 % → device at < 20 %), one a blow; the port ran them in a row, so one blow below 20 % spoke, cracked, rolled and lit the device at once. **F** one step a blow. Test `the_tauti_tablet_breaks_one_step_a_blow`.
3. **M: the archangel's first blow went straight to its teleport below half.** Java's first blow only speaks (and starts the 6 s and 1 s timers); the teleport comes from a later one. **F** likewise. Test `the_archangels_first_blow_only_speaks`; `mystic_tavern_tests::the_story_of_tauti` strikes twice.
4. **M: Deton follows a leader anywhere in the instance**, Java a leader within 1000 of him. Left: the party enters together beside him; a leader elsewhere has nothing to lead.
5. **M: the hunters' approach.** Java adds a move desire to a spot within 40 of each player before the attack desire; the port gives the attack desire only. Left: they close in anyway.

## 8. Nornil's Garden

1. **M: the clones kept chasing after the third door opened.** Java's `check_agrro` stops once door 16200201 is open; the port's ran while the clone was alive and out of combat. **F** the door check (the instance's own door state). Test `nornil_clones_stop_looking_once_the_third_door_opens`.
2. Compared and matching: the generator's clone waves every 20 s until destroyed, the second hall's four generators (< 6, < 5, < 4, < 3 alive), the 15 s and 10 s door checks, the door shutting on Spicula Zero's attack, his five skills by chance and HP, the end (generators die, `wave_4`, finish, the expiry message), Boz Core's entry.
3. F220's fixes stand.

## 9. Prison of Darkness

1. Compared and matching: the portal's three states (scatter with cannonballs taken and the line, to Orbis, to the lair), the escape device's moves at 5 → 7 → 10 minutes, the records and the pages 01–03, the time bombs' doors and guards, the Pawn's door, the Lattice to the lair, Josephina's movie and Spezion at 36 s with no return home, the lizards' teleport (< 1000, HP > 10 %).
2. F219's fixes stand. **M: Escort Warriors** have a "TODO: attack logic" in Java; nothing to port.

## Left

- **M** Fortress of the Dead: `endCinematic` with Kain or the wizard gone stops at Java's NPE point (§1.2) — unreachable, kept.
- **M** Memory of Disaster: the opening goes to the entering player only (§3.3) — solo instance.
- **M** Mystic Tavern: no heading reset on the employee's walk home (§5.3) — not visible.
- **M** Story of Freya: Knights and Ice Knight do not trade the 1-point blows (§6.3) — attack desire instead.
- **M** Story of Tauti: Deton follows any leader in the instance (§7.4); hunters skip the jittered move desire (§7.5).
