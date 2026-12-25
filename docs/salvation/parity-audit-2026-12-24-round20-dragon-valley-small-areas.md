# Parity audit 20: Dragon Valley and the small areas — page NPCs and monsters (scripts batch 11)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/ai/areas/`: `DragonValley/{DragonValleySummoners,LairOfAntharas,LeopardDragonHachling,MercenaryCaptain,Namo,Rakun}.java`, `DragonValley/{DragonVortex,MercenaryTeleport,SeparatedSoul}/*.java`, `AncientCityArcan/{Lykus,Mumu}`, `AteliaFortress/TeleportDevice`, `BloodySwampland/BloodySwampland`, `EnchantedValley/FlowerBud`, `FaeronVillage/AltarOfSouls`, `FairySettlement/Wisp`, `GainakUnderground/Lailly`, `GardenOfGenesis/{GardenWatchman,GenesisVines}`, `GardenOfSpirits/{Eubina,FuryKiku,Rotoeh}`, `GiantsCave/GiantsCave`, `Heine/WrapGate`, `HellboundIsland/{LeonaBlackbird,Masa,Theorn}`, `IsleOfPrayer/{EvasGiftBox,IsleOfPrayer,Rignos}`, `KeucereusAllianceBase/SeedTeleportDevice`, `MithrilMines/{GraveRobbers,MithrilMinesTeleporter}`, `OrcBarracks/OrcBarracks`, `StakatoNest/StakatoNestTeleporter`, `TownOfGludio/Acateo`, `WallOfArgos/ElmoredenServantsGhost`, `WharfGludioAirships/FortuneTelling`, `WindyHill/WindVortex` (39 files); the pages of their directories; `java/.../commons/util/Rnd.java` (`get(min, max)` is inclusive), `model/actor/Attackable.java` (`returnHome`), `model/script/Quest.java` (`notifyFirstTalk`). Port = `crates/gameserver/src/scripts/{area_npcs,area_monsters}.rs`; Theorn's and Lailly's calls are in `scripts/ai/areas/talking_island/talking_island_folk.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_dragon_valley_small_areas_tests.rs`. `last_areas_tests::theorn_pays_or_does_not` pinned Theorn's light on the old roll sense; its two pinned rolls are swapped to Java's (§5.1). F255 (the first port) and F257 (Theorn) had fixed several Java bugs; they are listed as matching where they stand.

## 1. Dragon Valley monsters (`DragonValleySummoners`, `LairOfAntharas`, `LeopardDragonHachling`, `MercenaryCaptain`, `Namo`, `Rakun` → `area_monsters.rs`)

1. **M: the called dead and the risen knights went for the summon.** Java's `onKill(npc, killer, isSummon)` hands `addAttackPlayerDesire` the **player** (`killer`, the owner when a summon struck); the port used `killing_playable`, the summon itself. **F** both go for the player. Tests `the_called_dead_appear_summoned_and_go_for_the_killer`, `the_risen_knight_appears_summoned`.
2. **M: they appeared plainly.** Both `addSpawn(…, isSummonSpawn = true)`. **F** `appears_summoned` (the summon animation flag, then a fresh `NpcInfo`). Same tests.
3. Lair of Antharas, compared and matching: the knights' `getRandom(100) > 30` (test `a_knight_rolling_thirty_stays_down`), the shouts, Knoriks' 60 % / 50 % shout, the guards' and mages' 10 s home check (out of combat, beyond 10 → clear the hate and walk home), its end at death. **Left (M):** within 10 of home Java also turns the guard back to its spawn heading (`setHeading` + `ValidateLocation`); the port's `Npc` keeps no spawn heading. `setRandomWalking(true)` is the default.
4. Leopard Dragon Hachling: the first blow's line, the run to the nearest of the four vortices (first on ties), the 1 s check, the 0–3 leopards at under 100 (`getRandom(1, 4)` inclusive, counter from 1), their 5 minutes, line and hate, the hatchling's end. Matching (F255's hate fix stands). The port takes its core AI away rather than aborting each attack; the same outcome.
5. Mercenary Captain, Namo, Rakun: the line every 3 s once a player is seen, the captain's and the other two's lines. Matching. **J, fixed (F255):** Java never stops the 3 s timer; the port stops it when nobody is within 1500.
6. The summoners' 15 %, the +40/+40 place, the 2 minutes and the line. Matching.

## 2. The other monsters (`area_monsters.rs`)

1. Bloody Swampland's Corpse Collector: below 30 % HP once, its `Skill01_ID` (14635, the datapack's parameter). Matching; the port casts at once where Java adds a cast desire, and tries again on the next blow if the cast could not start (Java's desire would also wait for it).
2. Flower Bud: 3 s after the kill one of the four flowers, 2 minutes, hating the killer. Matching.
3. Fairy Settlement wisps: 10 % grow into a Large Wisp at spawn; the heal on a seen player, the 5 s fade, the 60–120 s return as a small wisp. Matching; Java's `stopRespawn` has no counterpart because the port's despawn does not schedule a respawn.
4. Garden of Genesis: the watchman's trap every 50–100 s (50 s first), the setup cast, the trap's display effect and 90 s; the trap's 3 s check for a player within 100 in sight, the harmful spell, its end; the vines' core AI off, their spell every 3 s, the 150 s. Matching. **J, fixed (F255):** Java lets the watchman's chain die if it is in combat when the timer fires; the port tries again later. **J, fixed (F255):** Java deletes the trap in the same breath as its cast; the port trigger-casts and goes 0.5 s later.
5. Garden of Spirits' Fury Kiku: 50 % on a Barrena's death, one per party member after 2 s, 3 minutes, summoned; their run and aggression on players within 300 a second after spawn. **F** (M) they now appear summoned (`isSummonSpawn`). **J, fixed (F255):** Java sends one to every member wherever they are; the port to the killer and the members within 1500.
6. Masa: the two lines 5 s apart for a player first seen within 450 (3D), forgotten after 10 s. Matching. **J, fixed (F255):** Java never re-sees a player first seen beyond 450; the port forgets such a sighting.
7. Isle of Prayer: the fifteen shard chances (`getRandom(10000) <= chance`), Eva's Gift Box under Kiss of Eva (`MAX_BREATH_UP`): 50 % crystal fragment, 33 % red coral. Matching.
8. Mithril Mines' grave robbers: `Privates1` or `Privates2` (inclusive). Matching.
9. Orc Barracks and Windy Hill: the footman's two war hounds with `hasMinions`, the Ertheia ambush (80 % on a kill, mage → Illusion / fighter → Mirage, 3 min; the vortex's first blow, Immense / Giant Windima, 2 min), the screen message. Matching.

## 3. Dragon Valley NPCs (`DragonVortex`, `MercenaryTeleport`, `SeparatedSoul` → `area_npcs.rs`)

1. **M: the vortex's raid appeared plainly.** `addSpawn(raid, …, true)` is a summon spawn. **F** Test `the_vortex_raid_appears_summoned`.
2. Dragon Vortex, compared and matching: the bone, the seven raids' shares (3/5/7/10/20/22/33), ±500 (inclusive), +20, 30 minutes. **J, fixed (F255):** Java never sets the script value its "noTime" page asks, so the minute's rest never was; the port rests the minute.
3. Mercenary teleports and separated souls: the eleven and eight places, the scattered landing, level 80, the synthesis. Matching (an unknown event, a null `Location` and an exception in Java, does nothing).

## 4. Page NPCs and teleporters (`area_npcs.rs`)

1. **M: a Teleport Crystal away from its three spots showed the no-quest page.** Java's `super.onFirstTalk` is null: nothing is shown. **F** Test `a_crystal_elsewhere_has_no_page`. (The three datapack crystals all stand on their spots.)
2. **M: the ghost of the Wall of Argos read any `teleportN`.** Java knows `teleport1` and `teleport2`; others did the refusal page. **F** Test `the_ghost_knows_two_places`.
3. **M: Lykus polished all only for `tradeAll`.** Java: any `trade…` but `trade1` (the pages send only these two). **F** Test `lykus_polishes_all_on_any_other_trade`.
4. **M: the Altar of Souls' bosses appeared plainly.** `addSpawn(…, true)`. **F** Test `the_altar_boss_appears_summoned`. The rest matching: one of each at a time (Java's three fields; the bosses are in no spawn list, so counting the living of each id is the same), the stone, ±300 about the player (inclusive), +20, a random heading, the pages.
5. Compared and matching: Mumu and Leona Blackbird (pages and movies), Eubina and Rotoeh (Unworldly Visitors 4, the campsite; F255's Eubina button), Wrap Gate (the movie on Q10455 cond 1, Hellbound), Acateo (academy page, one circlet), Atelia's Teleport Device (Kingdom's Royal Guards 3, the four places), the Seed Teleport Device (the four seeds, level 95 for Hellfire), the Stakato Nest teleporter (Q240 completed; party members within 1000, 3D, scattered, the player exactly), the Mithril Mines crystal's six places, the fortune teller (1000 adena, one of the 387 fortunes), Giants' Cave (the voices and their odds, the pages), Rignos (level 78, the race's half hour, the Event Timer on the player and the summons, the stamps; 4 stamps → 3 keys).

## 5. Theorn and Lailly (`area_npcs.rs`, `talking_island_folk.rs`)

1. **M: Theorn's light won on the low rolls.** Java: `isLight ? getRandom(10) > 4 : getRandom(10) < 5` — half either way, but light on 5–9. **F** Test `theorns_light_wins_high_and_darkness_low`; `theorn_pays_or_does_not`'s pinned rolls follow.
2. **M: every payment's screen message carried the player's name.** Only the ×32 line (`S1_ACQUIRED_32_TIMES…`) has a parameter; the ×2–×16 lines go without. **F**.
3. Theorn, compared and matching: the five pages by the current reward buff, 500 000 SP and 100 000 adena, the reward spells, the payments (1–16 million SP) and the end of the buff. **J, fixed (F257):** any reward could be tried for at once, and a loser kept the buff 3 s and could be paid; the port takes the steps in order and ends the buff at once.
4. Lailly: the page, the way back into a story still going (Tauti, Kelbim, Freya). Matching. **J, fixed:** with a live instance of another template Java's inner `break` leaves the outer switch and shows nothing; the port shows the "no story" page.
5. Theorn's call every 180–207 s and Lailly's every 180 s are `talking_island_folk.rs`'s (batch 15's file) and were not changed here. Left (M): Java's first Theorn call is 3 s after the spawn.

## Left

- Lair of Antharas (§1.3): the guards and mages are not turned back to their spawn heading at home — the port's `Npc` keeps no spawn heading (M).
- Theorn (§5.5): the first call comes on the folk table's period rather than 3 s after the spawn — `talking_island_folk.rs`, batch 15's (M).
