# Parity audit 19: Pailakas, Seven Signs, the past, the class-transfer instances (scripts batch 6)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/instances/`: `ChamberOfProphecies`, `EvilIncubator`, `JiniaGuildHideout1`–`4`, `LabyrinthOfBelis`, `Nursery`, `PailakaDevilsLegacy`, `PailakaInjuredDragon`, `PailakaRuneCastle`, `PailakaSongOfIceAndFire`, `SSQDisciplesNecropolisPast`, `SSQElcadiasTent`, `SSQHideoutOfTheDawn`, `SSQLibraryOfSages`, `SSQMonasteryOfSilence`, `SSQSanctumOftheLordsOfDawn`, `TalkingIslandPast` (19 units, each `<Name>/<Name>.java` with its htmls). Datapack consulted: `instances/{ChamberOfProphecies,EvilIncubator,LabyrinthOfBelis,SSQHideoutOfTheDawn}.xml`, `instances/PailakaRuneCastle/*.xml` (conditions, re-entry), the NPC templates of the Injured Dragon's Varka (18635–18659: `Skill01_ID`/`Skill02_ID`, no `LongRangeGuardRate`), skill 5759 (target `SELF`), and the quest scripts that hold the entry buttons (`Q10753_WindsOfFateChoices`, `ThirdClassTransferQuest`).
Port = `crates/gameserver/src/scripts/`: `chamber_of_prophecies.rs`, `evil_incubator.rs`, `jinia_guild_hideout.rs`, `labyrinth_of_belis.rs`, `nursery.rs`, `pailaka_devils_legacy.rs`, `pailaka_injured_dragon.rs`, `pailaka_rune_castle.rs`, `pailaka_song_of_ice_and_fire.rs`, `ssq_disciples_necropolis_past.rs`, `ssq_elcadias_tent.rs`, `ssq_hideout_of_the_dawn.rs`, `ssq_library_of_sages.rs`, `ssq_monastery_of_silence.rs`, `ssq_sanctum_of_the_lords_of_dawn.rs`, `talking_island_past.rs`; with `game_loop/space/instances.rs` (`enter_instance`), `game_loop/quests/timers.rs` (timer holders stopped on an NPC's decay), `game_loop/npc/ai/faction.rs` (the Varka's faction call).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_pailaka_seven_signs_tests.rs`. None of the nineteen units was found unported. Thirteen of them carry port-time quirk entries (F207, F209, F210, F245, F246 in `PLAN_SALVATION.md`); this pass re-read each against Java and kept those fixes. Chamber of Prophecies, Evil Incubator and Labyrinth of Belis had never been compared; all three fixes of this pass are there.

## 1. Chamber of Prophecies (`ChamberOfProphecies`, template 255)

The port is a literal transcription (the room loop on the 7 s `CHECK_STATUS` beat, the helpers' banter timers with Java's `(name, npc, player)` identity and duplicate refusal, the doors, the Grail, the wizard, `exit`).

1. **V, J: Kain's farewell came before the Grail.** Kain's `status` page offers `31639-02.html` (the farewell with `exit`, which sets Q10753 cond 17) from status 5. Status 5 is set by `CHECK_STATUS` as soon as room 3's second wave falls, before room 4's banter, the Grail and the Atelia. A player who walked back to Kain then left with cond 17 and no Atelia, and Queen Navari (`33931-01.html` needs cond 18 *and* the Atelia) never took the quest further: the Ertheia second class transfer stuck. The page's own text ("The Grail was literally just a simple grail") is the one after the Grail. **F** (J, fixed): the farewell waits for the wizard's last page (status 6, `WIZARD_DONE`); `exit` needs the player inside this chamber at status 6, and moves only a started quest on cond 16. Test `kains_farewell_waits_for_the_wizard`.
2. **M, J: Gereth's entry moved the quest whatever happened.** `enterInstance` set cond 16 for any state of Q10753 (`qs != null`, completed included) and even when the template refused the player (level 85) or another instance held them, and took the Prophecy Machine regardless. **F** (J, fixed): only a started Q10753 on Gereth's step (cond 14, his first page, or 15/16 for his page back in), and the machine and cond only when the entry succeeds. Test `the_chamber_entry_sets_cond_16_only_when_it_lets_in`.
3. **M: a second touch of the Grail.** `33996-02.html` gives an Atelia each time; the Grail is despawned on the first. **F**: the event needs the Grail still in the chamber (a page left open cannot give a second Atelia). No test: whether a stale bare `Script` bypass reaches the script depends on the bypass layer's NPC resolution, not on this script.
4. Compared and matching: the room walk 0 → 5 and its spawn groups, `teleport` (helpers re-made, first or third room by status), the helpers' `ATTACK` loops (a cancel naming Kain never stops the helper's timer, as in Java), `CLOSE` (2D 390 from the Grail), the wizard's pages and screen messages, `DESPAWN_WIZARD`, `finish`. `setCanReturnToSpawnPoint(false)` is not modelled (the friendly AI never walks home).

## 2. Evil Incubator (`EvilIncubator`, template 185)

1. **M, J: the entry set cond 5 when refused.** `enterInstance` set the race quest's cond 5 even when `enterInstance` refused (the player still bound to another instance). **F** (J, fixed): cond 5 and the page only once the player is in. Test `the_incubator_entry_refused_keeps_the_step`.
2. **M: re-entry restarts the quest at cond 5.** The Vanguard Member's page carries the entry button for cond 4–12, and every entry sets cond 5. With `empty="0"` the old world is gone once the player leaves, so the restart is consistent (Adolph's briefing again in a fresh world). Left: Java's design, not a fault.
3. **M: `wave_7` is never spawned.** The template has a `wave_7` group; the script's case 7 only stops the attack (cond 9). Left: datapack as written, the script's reading kept.
4. Compared and matching: `RACE_QUESTS`, `CLASS_BOSS` / `CLASS_ITEMS` (35 classes each), Adolph's and the officers' pages by cond, `selectHelper` (two officers to the line, the rest within 1000 of Adolph deleted), `teamSelected`, the waves 1–6 on the last kill + 5 s, 8–15 every 20 s, the Death Wound with its earthquake, cond 12 on its death and Adolph's Scroll of Escape (13), `managerWorldAttack` (one helper per new monster from `HELPERS`, the rest at the monsters in sight). The wave timers carry the world id (Java's shared null-keyed timers let one world cancel another's; port-time note).

## 3. Labyrinth of Belis (`LabyrinthOfBelis`, template 178)

1. **M, J: Nemertess killed without Q10331.** Java's `onKill` reads `qs.isCond(1)` on the killer's quest state; for a killer without the quest it throws, so her corpse stayed, the ending movie never played and `ROOM_4_DONE` never walked the officer on to his last page (`19155-06.html`, the way out). **F** (J, fixed): the quest moves only when it is on cond 1; the rest runs for any killer. Test `nemertess_falls_the_same_without_the_quest`.
2. **M: kills by the officer do not count.** Room 3 ends on a scripted attacker killed after the sixth wave, and room 4 on Nemertess, both through `onKill`, which fires for player kills only; an attacker the officer finishes leaves the room open. Left: Java behaves the same (a FriendlyNpc kill raises no `ON_ATTACKABLE_KILL`), and the officer rarely lands the last blow.
3. Checked and not a divergence: the shock (`DEBUFF`) timer is held by the generator, and the generator's deletion in `ROOM_3_DONE` stops its holders (`Npc.stopTimerHolders`, `quests::timers::stop_timer_holders`), so nobody is shocked after room 3.
4. Compared and matching: the four rooms' status walk 0 → 9, the doors, `giveBelisMark` (three marks, pages 01–05), the Handyman's 89 % mark, the six attackers every 12.5 s with their lines and hate on the officer, the generator's display effect, the officer's move-finished lines and half turn, the opening/ending movies, `SPAWN_NEMERTESS` at 50 s, the officer's death failing the world (both listeners), `MESSAGE` by status.

## 4. Nursery (`Nursery`, template 171)

Compared and matching (F246 kept): the zone entry, Tie's stages 0–3 and pages, the 1500-second clock with the counter (`ExSendUIEvent` type 3, removed at payout), the score-item hand-in, the crystal bands (10 … 400) and the exp `40000 × points`, the kill rolls (6 % energy with the earthquake, 4 % Maguen, 90 % points `3 + rnd(6)` with the sixth-class bonuses), the Maguen's steal (`> 100`: `21 + rnd(80)`, else `1 + rnd(points)`; > 50 with 20 % gone at once), its surrender of half, its hide timer. Left: nothing.

## 5. Pailaka – Devil's Legacy (`PailakaDevilsLegacy`, template 44)

Compared and matching (F245 kept: Lematan boards by distance, not by `Location` identity; keg kills credited to the shooter; the sea still sends back after Lematan's death; entry needs the quest; cond 2 on any entry while cond 1; only the leaver's tigress goes): the keg's 600-range blast `500 + rnd(0..200)` with 999 hate, the chest table (`rnd(7)`, counts inclusive), Lematan at half HP to the gangway, `AV_TELEPORT`, the deck spawn point and `ON_SHIP`, the eight followers' Energy Ditch every 15 s, the adventurer on his death, `onSpawn`'s immobile followers. Left: nothing.

## 6. Pailaka – Injured Dragon (`PailakaInjuredDragon`, template 45)

Compared and matching (F245 kept): entry and re-entry pages, `exitInstance`, the ten rooms' traps (`control_maker`, the teleport zone shut, shield and potions, the two weapon upgrades once per room set), the wizards' invisibility, `LOOK_NEIGHBOR` heal (70 %, 10 %), their skill every 10 s, the warriors' strike-back on attack and on faction call (`faction.rs`), Latana's two scenes and cameras (all fourteen shots and their delays), `RISE_OF_LATANA` (a `SELF` skill, so casting it on herself is Java's effect), the stun on the dragon target, her attack loop (`< 100`: 30 % Electric Flame else melee; farther: flames at the player's feet or Fire Breath), Anger under 30 % with its 2-minute reset, cond 4's supporter, the death camera. Left: `LongRangeGuardRate` (Ultimate Defence against blows from afar) is not ported; no NPC of this instance carries the parameter, so it never runs in Java either.

## 7. Pailaka under the castles and fortresses (`PailakaRuneCastle`, templates 80–109)

Compared and matching (F245 kept: the waves belong to the world, not to the leader; the last wave is not skipped by the 8-minute force; the day survives a restart): the thirty wardens and templates, the castle/fortress checks (`noProperPledge`, `noContractYet`, `noCastleContract`, `enterRestricted`) ahead of the template's party/residence/quest/re-entry conditions, the 2-minute first wave, the three waves with their banners, the 20 s pause, cond 2 of 727 / 726, `finishInstance`, the victims' pages and `exit`.

1. **M: how a wave is sent at the victims.** Java hits each victim and monster for 1 HP (`reduceCurrentHp(1, …)`, its own TODO) and turns off the monster's random walk; the port puts the same 1 hate both ways, the attack desire and the run without the HP point. Left: the HP point is Java's stand-in for an attack order, and a monster with a target does not random-walk.

## 8. Pailaka – Song of Ice and Fire (`PailakaSongOfIceAndFire`, template 43)

Compared and matching (F245 kept: entry needs the quest): bottles and braziers (`rnd(6)`, the enhancers 1–6, potions 1–10, gone 3 s after the blow), Bloom's visibility every 2–4 minutes, its potion drop, Gargos' laugh, the temple floor sending strays back after 1 s. Left: nothing.

## 9. Disciples' Necropolis Past (`SSQDisciplesNecropolisPast`, template 112)

Compared and matching (F246 kept: Anakim and Lilith speak their own sides' lines; the fight belongs to them and starts once): entry on Q196 cond 3/4, the 4/10/18/28/40 kill doors, the Lilim's aggro and death lines, the four sealing devices (undying, a Seal of Binding each under 10 % HP, 50 % Seal Isolation), four seals → the second movie and the return to the entrance after 27 s, Leon taking the sword and closing the world, the gatekeeper's door and first movie. The fight timer is held by Anakim, so the world's end stops it.

1. **M: a caster already casting.** Java skips a member of either group that is casting; the port issues the blow and relies on `npc_do_cast` refusing a busy caster. Left: same effect.

## 10. Elcadia's Tent, Hideout of the Dawn, Library of Sages, Monastery of Silence, Sanctum of the Lords of Dawn, Talking Island Past

Compared and matching (F209, F210, F246 kept):

- **Elcadia's Tent** (158): the five quest windows of 10292/10293/10294/10296, `32862-01.html` otherwise, Elcadia's exit.
- **Hideout of the Dawn** (113): Wood's entry and page, Jeina's exit.
- **Library of Sages** (156): Elcadia beside the entering player, her follow and four lines every 10 s, `TELEPORT2`, `ENTER`, `exit`.
- **Monastery of Silence** (151): Elcadia and her lines by Q10295's step, her buffs in a fight, the four guardians' barriers on the first entry, the six room teleports and the opening movie, `EXIT`.
- **Sanctum of the Lords of Dawn** (111): entry on Q195 cond 3 with the card and the guard's look (113), the four save-point groups, the guards sending a noticed player back, the two identity devices (three system messages, the doors, the ritual movie), the password device, the Darkness of Dawn and the shelf.
- **Talking Island Past** (241): the knight on Q10385 cond 21 memo 1/2 (by the watcher nearer the first spot, or for one who comes back), the two screen messages, the village zone sending strays back.

Left: nothing.

## 11. Jinia's guild hideouts (`JiniaGuildHideout1`–`4`, templates 140, 141, 145, 146)

Compared and matching (F207 kept: entry while the quest's hideout talk is on, cond 2 once, Sirra brought back for 10285/10286): the four templates and quests (10284–10287), Rafforty, cond 2 on the first entry. Left: nothing.

## Left

- Evil Incubator: an entry at cond 6–12 restarts the quest at cond 5 in a fresh world (Java's design, §2.2); the template's `wave_7` group is never spawned (datapack as written, §2.3).
- Labyrinth of Belis: an attacker or Nemertess finished by the officer, not a player, does not count (as in Java, §3.2).
- Pailaka Rune Castle: the waves are set on the victims by hate, not by Java's 1-HP blows (§7.1).
- Injured Dragon: `LongRangeGuardRate` not ported; no NPC carries it (§6).
- Disciples' Necropolis: the busy-caster skip is left to `npc_do_cast` (§9.1).
