# Coverage census: AI, instance, event and other non-quest scripts

Part: `dist/game/data/scripts/` of L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`, **without** `handlers/` and `quests/` (other censuses): `ai/` (areas, bosses, others), `instances/`, `events/`, `custom/`, `features/`, `vehicles/`, `village_master/`. 469 Java files, 107,365 lines (`git show … | wc -l`, licence headers included). Date: 2026-12-23.

Method. Every `.java` file listed with `git ls-tree -r` at `368d1d560b0`. Port location: the port file whose doc comments name the Java class or its directory, else the file that holds the script's NPC ids (`crates/gameserver/src/`, paths below relative to it). Status from the audit trail: `docs/PLAN_SALVATION.md`, `docs/salvation/parity-checked.md`, every `docs/salvation/parity-audit-*.md`, and the round 6 docs still on unmerged branches (`worktree-agent-a0202ffda7d23489d`, `worktree-agent-adb80767792874d54` for bosses A; `worktree-agent-a54521f676a782aaf` for quests 10000+, which read three instance scripts).

Statuses:

- **audited**: a parity audit round compared it with Java (R1 = `parity-audit-2026-12-22.md`, R2 = `…-12-22-round2.md`, R3 = `…-12-23-round3.md`, R4-manor / R4-fishing, R5-A / R5-B = round 5 bosses, R5-QA / R5-QB = round 5 quests, R6 = round 6, R9 = `parity-audit-2026-12-23-round9-town-npcs.md`), or `parity-checked.md` lists it as matching or fixed.
- **partial**: an audit read only part of it (the note says which).
- **ported, not audited**: port code exists, no audit compared it. The F column gives the port-time "Java quirks" entries of `PLAN_SALVATION.md` that name the script or its port slice: Java was read while porting and its bugs were listed, but no separate parity pass was made. Round 5 B calls Anakim, Lilith, Helios, Balok, Teredor and Tiat "audited before"; only their F entries are on record, so they are counted here.
- **not ported**: no port code found by class name, directory or NPC id.
- **n/a**: not needed: `@Disabled` in Java, a custom script the config switches off, dead content, or a `package-info.java`.

## Summary

| Status | Units | Java lines |
|---|---:|---:|
| audited | 57 | 21,786 |
| partial | 10 | 3,374 |
| ported, not audited | 376 | 74,316 |
| not ported | 6 | 853 |
| n/a | 20 | 7,036 |
| **total** | **469** | **107,365** |

Audited share, partial counted as half, n/a left out: **13.8 % of units, 23.4 % of lines**.

Of the "ported, not audited" rows, 262 units (55,297 lines) have a port-time F entry. Counting those as audited too gives 72.2 % of units and 78.5 % of lines; that is the upper bound if the F reviews are accepted as audits.

By directory:

| Directory | Units | Lines | audited | partial | ported, not audited | not ported | n/a | audited % (lines) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `ai/areas` | 184 | 26,675 | 4 | 5 | 166 | 6 | 3 | 9 % |
| `ai/bosses` | 49 | 21,115 | 37 | 0 | 10 | 0 | 2 | 79 % |
| `ai/others` | 108 | 21,154 | 11 | 3 | 93 | 0 | 1 | 18 % |
| `custom` | 18 | 6,996 | 1 | 0 | 4 | 0 | 13 | 5 % |
| `events` | 20 | 3,980 | 0 | 0 | 20 | 0 | 0 | 0 % |
| `features` | 1 | 179 | 0 | 0 | 1 | 0 | 0 | 0 % |
| `instances` | 75 | 24,961 | 4 | 2 | 69 | 0 | 0 | 4 % |
| `vehicles` | 9 | 1,878 | 0 | 0 | 9 | 0 | 0 | 0 % |
| `village_master` | 5 | 427 | 0 | 0 | 4 | 0 | 1 | 0 % |

`@Disabled` in Java: `ai/areas/DenOfEvil/DenOfEvil.java`, `ai/bosses/LimitBarrier.java`, `custom/listeners/ListenerTest.java` (all n/a).

## Full table

Paths relative to `dist/game/data/scripts/`; port paths relative to `crates/gameserver/src/`. Grouped rows list each file with its line count.

### `ai/areas` (184 files, 26,675 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `ai/areas/Aden/CemeteryMonsters.java` | 142 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4 | F256 |
| `ai/areas/Aden/Herphah/Herphah.java` | 90 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/area_npcs.rs | first page + 34362-01..10 (Java's greeting voice is commented out); test `herphah_tarti_and_penny_show_their_pages` |  |
| `ai/areas/Aden/Penny/Penny.java` | 84 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/area_npcs.rs | one of three greeting voices + 34413.html; medal buttons empty as in Java; test `herphah_tarti_and_penny_show_their_pages` |  |
| `ai/areas/Aden/Ruine/Ruine.java` | 103 | audited | scripts/ruine.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/Aden/Tarti/Tarti.java` | 63 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/area_npcs.rs | one of three greeting voices + 34360.html; shares the name "Tarti" with `BalthusTarti` (neither has events); test `herphah_tarti_and_penny_show_their_pages` |  |
| `ai/areas/AncientCityArcan/AncientArcanCity.java` | 168 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/arcan_city.rs | §5: screen message effect flag F |  |
| `ai/areas/AncientCityArcan/Lykus/Lykus.java` | 99 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.3: any other `trade…` polishes all F | F255 |
| `ai/areas/AncientCityArcan/Mumu/Mumu.java` | 71 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/AteliaFortress/AteliaManager/AteliaManager.java` | 737 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/atelia_manager.rs | §4: matching (F257 fixes kept, J noted); Left: alert squads go after 30 min, 18 spies, third-floor range | F257 |
| `ai/areas/AteliaFortress/TeleportDevice/TeleportDevice.java` | 96 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/BeastFarm/BabyPets.java` | 123 | audited | scripts/baby_pets.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §3. Left: heal timer keyed on the pet | F257 |
| `ai/areas/BeastFarm/BeastFarm.java` | 484 | audited | scripts/beast_farm.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §3 | F23 |
| `ai/areas/BeastFarm/ImprovedBabyPets.java` | 199 | audited | scripts/baby_pets.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §3 | F257 |
| `ai/areas/BeastFarm/Tunatun/Tunatun.java` | 95 | audited | scripts/tunatun.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 | F205 |
| `ai/areas/BloodySwampland/BloodySwampland.java` | 51 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.1: matching | F255 |
| `ai/areas/CrumaTower/Alarm/Alarm.java` | 362 | audited | scripts/cruma_alarm.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §4 |  |
| `ai/areas/CrumaTower/CrumaTower.java` | 86 | audited | scripts/cruma_alarm.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §4; was not ported, now `CrumaTower` in this file. Left: no dist device carries `teleport` |  |
| `ai/areas/DenOfEvil/DenOfEvil.java` | 232 | n/a | — | `@Disabled` in Java (the Kasha-eye zone script) |  |
| `ai/areas/DenOfEvil/FrightenedRagnaOrc.java` | 147 | audited | scripts/den_of_evil.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §5 |  |
| `ai/areas/DenOfEvil/RagnaOrcCommander.java` | 58 | audited | scripts/den_of_evil.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §5 |  |
| `ai/areas/DenOfEvil/RagnaOrcHero.java` | 53 | audited | scripts/den_of_evil.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §5 |  |
| `ai/areas/DenOfEvil/RagnaOrcSeer.java` | 53 | audited | scripts/den_of_evil.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §5 |  |
| `ai/areas/DragonValley/DragonValleySummoners.java` | 90 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.1–1.2, §1.6: go for the player, summon spawn F | F255 |
| `ai/areas/DragonValley/DragonVortex/DragonVortex.java` | 124 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §3.1–3.2: raid summon spawn F | F255 |
| `ai/areas/DragonValley/LairOfAntharas.java` | 141 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.1–1.3: knights go for the player, summon spawn F; Left: spawn heading at home | F255 |
| `ai/areas/DragonValley/LeopardDragonHachling.java` | 121 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.4: matching | F255 |
| `ai/areas/DragonValley/MercenaryCaptain.java` | 69 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.5: matching (F255 J kept) | F255 |
| `ai/areas/DragonValley/MercenaryTeleport/MercenaryTeleport.java` | 84 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §3.3: matching | F255 |
| `ai/areas/DragonValley/Namo.java` | 69 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.5: matching (F255 J kept) | F204 F255 |
| `ai/areas/DragonValley/Rakun.java` | 69 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §1.5: matching (F255 J kept) | F255 |
| `ai/areas/DragonValley/SeparatedSoul/SeparatedSoul.java` | 109 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §3.3: matching | F255 |
| `ai/areas/EnchantedValley/Celestiel/Celestiel.java` | 110 | audited | scripts/celestiel.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/EnchantedValley/FlowerBud.java` | 75 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.2: matching | F255 |
| `ai/areas/FaeronVillage/AltarOfSouls/AltarOfSouls.java` | 124 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.4: boss summon spawn F | F255 |
| `ai/areas/FaeronVillage/RemembranceTower/RemembranceTower.java` | 71 | audited | scripts/remembrance_tower.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/FairySettlement/LargeCocoon/LargeCocoon.java` | 353 | audited | scripts/large_cocoon.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §11 |  |
| `ai/areas/FairySettlement/Wisp.java` | 95 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.3: matching | F255 |
| `ai/areas/FantasyIsle/HandysBlockCheckerEvent.java` | 109 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/handys_block_checker.rs | §6.1: matching; Left: disabled event answers nothing |  |
| `ai/areas/FantasyIsle/KrateisCube.java` | 83 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/krateis_cube.rs, game_loop/events/krateis_cube.rs | §6.2: matching; respawn by the config shares F (backlog r17 §3.3) | F263 |
| `ai/areas/FantasyIsle/Parade.java` | 301 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/fantasy_isle.rs | §6.3: matching | F257 |
| `ai/areas/FantasyIsle/TalentShow.java` | 524 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/fantasy_isle.rs | §6.4: matching | F257 |
| `ai/areas/ForestOfTheDead/EilhalderVonHellmann.java` | 94 | audited | game_loop/npc/area.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §7. Left: isInCombat read as a hate list |  |
| `ai/areas/ForgeOfTheGods/ForgeOfTheGods.java` | 208 | audited | scripts/forge_of_the_gods.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §6 |  |
| `ai/areas/ForgeOfTheGods/Rooney.java` | 144 | audited | scripts/forge_of_the_gods.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §6; was not ported, now `Rooney` in this file. Left: seen list after his teleport | F67 |
| `ai/areas/FrozenLabyrinth/FrozenLabyrinth.java` | 66 | audited | scripts/frozen_labyrinth.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §11 |  |
| `ai/areas/GainakUnderground/GainakSiege.java` | 182 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/gainak_siege.rs (+ zone_data.rs loads siege zone 60019) | 120-180 min peace / 30 min war, assassins, town trigger + screen messages, PvP/siege flags in 60019, town peace off for the whole war, also for summons/NPCs; logout on the battlefield at war goes to town; `AnnounceGainakSiege = False`; test `gainak_goes_to_war_every_two_to_three_hours`, round 18 tests. Left: NO_SUMMON_FRIEND flag (Java FIXME) |  |
| `ai/areas/GainakUnderground/Lailly/Lailly.java` | 110 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §5.4: matching (J noted) | F255 |
| `ai/areas/GainakUnderground/TavernEmployee/TavernEmployee.java` | 215 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §1.3–1.5: to every known player, not talkable, line order F | F254 |
| `ai/areas/GardenOfGenesis/Apherus/Apherus.java` | 201 | audited | scripts/apherus.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §9. Left: a summon is not sent out of the shut prison | F218 |
| `ai/areas/GardenOfGenesis/ApherusLookout/ApherusLookout.java` | 85 | audited | scripts/apherus.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §9 |  |
| `ai/areas/GardenOfGenesis/GardenWatchman.java` | 109 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.4: matching (F255 J kept) | F255 |
| `ai/areas/GardenOfGenesis/GenesisVines.java` | 81 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.4: matching | F255 |
| `ai/areas/GardenOfGenesis/Statues/Statues.java` | 126 | audited | scripts/statues.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §9 |  |
| `ai/areas/GardenOfSpirits/Belas/Belas.java` | 99 | audited | scripts/belas.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/GardenOfSpirits/Dinford/Dinford.java` | 113 | audited | scripts/dinford.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/GardenOfSpirits/Eubina/Eubina.java` | 79 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/GardenOfSpirits/FuryKiku.java` | 105 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.5: summon spawn F (F255 J kept) | F255 |
| `ai/areas/GardenOfSpirits/GardenOfSpirits.java` | 114 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §5 | F256 |
| `ai/areas/GardenOfSpirits/Isabella.java` | 142 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §5; ported this round | F256 |
| `ai/areas/GardenOfSpirits/Rotoeh/Rotoeh.java` | 79 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/GiantsCave/GiantsCave.java` | 137 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/Giran/Kekropus/Kekropus.java` | 191 | audited | scripts/helios.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §1 | F240 |
| `ai/areas/GuillotineFortress/GuillotineFortress.java` | 113 | audited | scripts/guillotine_fortress.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §10 | F222 |
| `ai/areas/GuillotineFortress/Spirit.java` | 139 | audited | scripts/guillotine_fortress.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §10 | F197 |
| `ai/areas/Heine/WrapGate.java` | 77 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/HellboundIsland/BelethsMagicCircle/EnchantedMegaliths.java` | 341 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/enchanted_megaliths.rs | §7.1: matching | F257 |
| `ai/areas/HellboundIsland/LeonaBlackbird/LeonaBlackbird.java` | 74 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/HellboundIsland/Masa/Masa.java` | 96 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.6: matching (F255 J kept) | F255 |
| `ai/areas/HellboundIsland/Theorn/Theorn.java` | 245 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §5.1–5.3: light roll sense, screen message params F; Left: first call 3 s after spawn (talking_island_folk.rs) | F255 F257 |
| `ai/areas/HotSprings/HotSprings.java` | 110 | audited | scripts/hot_springs.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §11 |  |
| `ai/areas/HuntersVillage/Merlot/Merlot.java` | 108 | audited | scripts/merlot.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/ImperialTomb/BloodySuccubus.java` | 285 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/succubi.rs | §7.3: matching | F257 |
| `ai/areas/ImperialTomb/FourSepulchers/FourSepulchers.java` | 813 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/four_sepulchers.rs, game_loop/activities/four_sepulchers.rs | §1: ENTER/OPEN_GATE bypasses, entry at :55, chest on the hour, 50-min oust to town, announcements, gatekeeper reset, goblets, wave-2 roll, statue/victim F |  |
| `ai/areas/ImperialTomb/Zenya/Zenya.java` | 84 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/zenya.rs | parity-checked: "ported 2026-12-22" (page-button census), not compared; §7.4: matching |  |
| `ai/areas/IsleOfPrayer/DarkWaterDragon.java` | 246 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/dark_water_dragon.rs | §7.2: matching | F257 |
| `ai/areas/IsleOfPrayer/EvasGiftBox.java` | 65 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.7: matching | F255 |
| `ai/areas/IsleOfPrayer/IsleOfPrayer.java` | 79 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.7: matching | F255 |
| `ai/areas/IsleOfPrayer/Rignos/Rignos.java` | 115 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/IsleOfSouls/HillsOfGold.java` | 115 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4; Left: spawn headings | F256 |
| `ai/areas/IvoryTower/AvantGarde/AvantGarde.java` | 152 | audited | scripts/avant_garde.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `ai/areas/KetraOrcOutpust/KetraOrcSupport/KetraOrcSupport.java` | 245 | audited | scripts/orc_outposts.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §1 | F256 |
| `ai/areas/KeucereusAllianceBase/El.java` | 60 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §1.2: unported line added F | F254 |
| `ai/areas/KeucereusAllianceBase/GeneralDilios.java` | 113 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §6 | F256 |
| `ai/areas/KeucereusAllianceBase/Lekon/Lekon.java` | 102 | audited | scripts/lekon.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/KeucereusAllianceBase/LindviorScene.java` | 164 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §6 | F256 |
| `ai/areas/KeucereusAllianceBase/Nottingale/Nottingale.java` | 132 | audited | scripts/nottingale.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/KeucereusAllianceBase/Plenos.java` | 60 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §6: matching | F254 |
| `ai/areas/KeucereusAllianceBase/SeedTeleportDevice/SeedTeleportDevice.java` | 94 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/MithrilMines/GraveRobbers.java` | 58 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.8: matching | F255 |
| `ai/areas/MithrilMines/MithrilMinesTeleporter/MithrilMinesTeleporter.java` | 89 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.1: no page away from its spots F | F255 |
| `ai/areas/MonasteryOfSilence/MonasteryOfSilence.java` | 296 | n/a | — | dead content on this dist: none of its NPCs spawn (port note, scripts/mod.rs "slice 7"; not re-verified) |  |
| `ai/areas/OrbisTemple/OrbisTempleStatues.java` | 138 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4 | F256 |
| `ai/areas/OrcBarracks/OrcBarracks.java` | 88 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.9: matching | F255 |
| `ai/areas/PaganTemple/PaganKeys.java` | 112 | audited | scripts/pagan_keys.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §8 |  |
| `ai/areas/PaganTemple/PaganTeleporters/PaganTeleporters.java` | 145 | audited | scripts/pagan_teleporters.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §8 |  |
| `ai/areas/Parnassus/EntrancePortalToCrystalCaverns/EntrancePortalToCrystalCaverns.java` | 214 | audited | scripts/crystal_caverns.rs | parity-audit-2026-12-24-round19-caverns-chambers §1 | F248 |
| `ai/areas/Parnassus/Fioren/Fioren.java` | 61 | audited | scripts/fioren.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/PlainsOfDion/PlainsOfDion.java` | 94 | audited | scripts/plains_of_dion.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §11 |  |
| `ai/areas/PlainsOfLizardman/PlainsOfLizardman.java` | 248 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4 | F256 |
| `ai/areas/PrimevalIsle/ElrokiTeleporters/ElrokiTeleporters.java` | 76 | audited | scripts/elroki_teleporters.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §7 |  |
| `ai/areas/PrimevalIsle/PrimevalIsle.java` | 503 | audited | scripts/primeval_isle.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §7; Left: reuse-gated rolls, geo-checked flight point |  |
| `ai/areas/RaidersCrossroads/Kaysen/Kaysen.java` | 195 | audited | scripts/nerva_prison.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §3 | F256 |
| `ai/areas/RaidersCrossroads/NervasTemporaryPrison/NervasTemporaryPrison.java` | 133 | audited | scripts/nerva_prison.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §3 | F256 |
| `ai/areas/RuinsOfAgony/RoAGuard.java` | 61 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §6: matching | F254 |
| `ai/areas/RuinsOfDespair/RoDGuard.java` | 61 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §6: matching | F254 |
| `ai/areas/Rune/AltarOfSacrifice/AltarOfSacrifice.java` | 126 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §6 | F256 |
| `ai/areas/Rune/RuneCastle/Venom/Venom.java` | 439 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/venom.rs | R3 lists Venom under "Not reached"; §2: teleports locked outside siege, wounded return, marked mass-teleport company F; Left: Massymore kept (J) | F257 |
| `ai/areas/SeedOfAnnihilation/Klemis/Klemis.java` | 74 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/area_npcs.rs | §3.3: matching | F255 |
| `ai/areas/SeedOfAnnihilation/Maguen.java` | 399 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/seed_of_annihilation.rs | §3: summon-spawn look F; Left: ways teleport players only | F246 F257 |
| `ai/areas/SeedOfAnnihilation/Nemo/Nemo.java` | 133 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/seed_of_annihilation.rs | §3: summon-spawn look F | F257 |
| `ai/areas/SeedOfAnnihilation/SeedOfAnnihilation.java` | 387 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/seed_of_annihilation.rs | §3.3: matching; Left: ways teleport players only, Q454 soldier by follow | F257 |
| `ai/areas/SeedOfAnnihilation/Seyo/Seyo.java` | 187 | audited, round 19 (parity-audit-2026-12-24-round19-late-areas.md) | scripts/area_npcs.rs | §3.2: line parameters F | F255 |
| `ai/areas/SeedOfHellfire/Zofan.java` | 81 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/zofan.rs | spawn-param minions outside instances; test `a_zofan_brings_the_family_its_spawn_line_names` |  |
| `ai/areas/SelMahumTrainingGrounds/SelMahumDrill.java` | 318 | audited | scripts/sel_mahum.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §2 | F256 F271 |
| `ai/areas/SelMahumTrainingGrounds/SelMahumSquad.java` | 413 | audited | scripts/sel_mahum.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §2; Left: campfire-end scope, soup-failure TODO | F256 F271 |
| `ai/areas/SilentValley/SilentValley.java` | 215 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4 | F256 |
| `ai/areas/StakatoNest/StakatoNest.java` | 275 | audited | scripts/wild_areas.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §4; Left: chief heading | F256 |
| `ai/areas/StakatoNest/StakatoNestTeleporter/StakatoNestTeleporter.java` | 87 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| Talking Island folk, 44 files in `ai/areas/TalkingIsland/`: Apprentice/Apprentice.java (84), Banette.java (79), Bink.java (60), BoyAndGirl.java (98), Devno.java (93), DrillSergeant.java (88), Eleve.java (84), Gagabu.java (67), Galad.java (61), GiantSoldiers/GiantSoldiers.java (156), GuardSoldier.java (66), Hadel/Hadel.java (88), Handermonkey.java (72), Hera.java (61), Heymond.java (79), Holly.java (66), Karonf.java (84), Luderic.java (72), Lumi.java (68), Mahram.java (60), Mai.java (60), MarinSmith.java (60), Marsha.java (84), Milia.java (70), Morgan.java (84), Oris.java (73), Rubentis.java (84), Ruks.java (61), Sebion.java (60), Shannon.java (60), Sodian.java (67), Stiller.java (67), Theodore.java (60), TomaJunior.java (66), TrainingGolem.java (46), TrainningSoldier.java (76), Walkers/Allada.java (79), Walkers/Mei.java (66), Walkers/Remons.java (75), Walkers/Rinne.java (87), Walkers/Rotina.java (79), Walkers/Soros.java (71), Walkers/WalkerAI.java (64), YeSagiraGuards.java (77) | 3262 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §1–5: walker z and first follow, Ye Sagira draw, display id F; Left: walkers follow the nearest leader | F77 F86 F212 F254 |
| `ai/areas/TalkingIsland/AwakeningMaster/AwakeningMaster.java` | 364 | audited | scripts/awakening_master.rs | R1 §D; parity-checked |  |
| `ai/areas/TalkingIsland/Hardin/Hardin.java` | 263 | audited | scripts/hardin.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) | F94 F183 |
| `ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/HarnakUndergroundRuinsZone.java` | 304 | audited | scripts/harnak_ruins.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) | F254 |
| `ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/HurnakMobMsg.java` | 91 | audited | scripts/harnak_ruins.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`); Left: a dead speaker's pending line | F254 |
| `ai/areas/TalkingIsland/MonkOfChaos/MonkOfChaos.java` | 186 | audited | scripts/monk_of_chaos.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `ai/areas/TalkingIsland/Pantheon/Pantheon.java` | 108 | audited | scripts/pantheon.rs | R5-QB (read with 10320) |  |
| `ai/areas/TalkingIsland/Raina/Raina.java` | 979 | audited | scripts/raina.rs | R1 §F; parity-checked | F91 F92 |
| `ai/areas/TalkingIsland/Toyron/Toyron.java` | 106 | audited | scripts/toyron.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`); Left: `getPlayerInstance(player, true)` | F77 |
| `ai/areas/TalkingIsland/Trandon/Trandon.java` | 498 | audited | scripts/trandon.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `ai/areas/TalkingIsland/YeSegiraTeleportDevice/YeSegiraTeleportDevice.java` | 139 | audited | scripts/ye_segira_teleport_device.rs | R5-QB (read with 10365) |  |
| `ai/areas/TowerOfInsolence/ToIVortex/ToIVortex.java` | 145 | audited | scripts/misc_npcs.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §2 |  |
| `ai/areas/TownOfGiran/Alexandria/Alexandria.java` | 152 | audited | scripts/alexandria.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/TownOfGludio/Acateo/Acateo.java` | 69 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/TownOfGoddard/Cerenas/Cerenas.java` | 75 | audited | scripts/cerenas.rs | round20-small-area-scripts (`parity-audit-2026-12-24-round20-small-area-scripts.md`) §1 |  |
| `ai/areas/VarkaSilenosBarracks/VarkaSilenosSupport/VarkaSilenosSupport.java` | 245 | audited | scripts/orc_outposts.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §1 | F256 |
| `ai/areas/WallOfArgos/ElmoredenServantsGhost/ElmoredenServantsGhost.java` | 87 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.2: two places only F | F255 |
| `ai/areas/Wastelands/Wastelands.java` | 353 | audited, round 18 (parity-audit-2026-12-24-round18-missing-scripts.md) | scripts/wastelands.rs | guard salutes, Joel/Schuazen vs Kanilov/Poslof, Sakum commando waves; Java's swapped shouts and last-match attack loop fixed; tests `the_wastelands_commander_has_his_guards_salute`, `joel_goes_for_a_regenerated_kanilov`, `commandos_keep_coming_at_sakum`; commander shout radius 1000. Left: corpses not counted as near |  |
| `ai/areas/WharfGludioAirships/FortuneTelling/FortuneTelling.java` | 63 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_npcs.rs | §4.5: matching | F255 |
| `ai/areas/WharfGludioAirships/ZealotOfShilen/ZealotOfShilen.java` | 110 | audited | scripts/area_scenes.rs | R19-outposts (`parity-audit-2026-12-24-round19-outposts-wild-areas.md`) §6 | F256 |
| `ai/areas/WindmillHill/Commando.java` | 61 | audited, round 20 (parity-audit-2026-12-24-round20-talking-island-folk.md) | scripts/talking_island_folk.rs | §6: matching | F254 |
| `ai/areas/WindyHill/WindVortex.java` | 61 | audited, round 20 (parity-audit-2026-12-24-round20-dragon-valley-small-areas.md) | scripts/area_monsters.rs | §2.9: matching | F255 |
| `ai/areas/package-info.java` | 24 | n/a | — | package doc, no code |  |

### `ai/bosses` (49 files, 21,115 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `ai/bosses/Anais/Anais.java` | 192 | audited | scripts/anais.rs | R5-B §1 | F243 |
| `ai/bosses/Anakim/Anakim.java` | 713 | audited | scripts/anakim_and_lilith.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §2 | F211 F233 F246 |
| `ai/bosses/Antharas/Antharas.java` | 1308 | audited | game_loop/npc/bosses/antharas.rs, scripts/antharas_heart.rs | R5-A §1 + R6 (branch a0202ff) |  |
| `ai/bosses/Baium/Baium.java` | 1015 | audited | game_loop/npc/bosses/baium.rs, scripts/baium.rs | R5-A §2 + R6 (branch a0202ff) |  |
| `ai/bosses/Balok/BalokWarzone.java` | 340 | audited | scripts/balok_warzone.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §3; Left: `removeNpcs` on the kill | F238 |
| `ai/bosses/Baylor/BaylorWarzone.java` | 386 | audited | scripts/baylor_warzone.rs | R5-A §10 + R6 (branch adb8076) | F236 |
| `ai/bosses/Beleth/Beleth.java` | 812 | audited | scripts/beleth.rs | R5-A §11 + R6 (branch adb8076) | F232 F270 |
| `ai/bosses/Beleth/Wormhole/Wormhole.java` | 126 | audited | scripts/beleth.rs | R5-A "Compared and found matching" | F232 |
| `ai/bosses/Core/Core.java` | 453 | audited | game_loop/npc/bosses/core_boss.rs, scripts/core_cube.rs | R5-A §3 |  |
| `ai/bosses/Freya/FreyasSteward/FreyasSteward.java` | 68 | audited | scripts/freyas_steward.rs | R5-B §7 |  |
| `ai/bosses/Freya/IceQueensCastle/IceQueensCastle.java` | 182 | audited | scripts/ice_queens_castle.rs | R5-B §7 |  |
| `ai/bosses/Freya/IceQueensCastleBattle/IceQueensCastleBattle.java` | 1250 | audited | scripts/ice_queens_castle_battle.rs | R5-B §7 | F208 |
| `ai/bosses/Freya/Jinia/Jinia.java` | 105 | audited | scripts/freya_jinia.rs | R5-B §7 | F207 F208 |
| `ai/bosses/Freya/Sirra/Sirra.java` | 65 | audited | scripts/freya_sirra.rs | R5-B §7 | F207 |
| `ai/bosses/Frintezza/LastImperialTomb.java` | 1061 | audited | scripts/last_imperial_tomb.rs, game_loop/npc/bosses/frintezza.rs | R5-A §8 + R6 (branch adb8076); song roll and suicidal soldier: R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §8 |  |
| `ai/bosses/Frintezza/ScarletVanHalisha.java` | 275 | audited | game_loop/npc/bosses/frintezza.rs | R5-A §8.7 (Scarlet AI, R6 branch adb8076) |  |
| Helios forms, 3 files in `ai/bosses/Helios/`: Helios1.java (187), Helios2.java (187), Helios3.java (192) | 566 | audited | scripts/helios.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §1 (with Helios.java) | F240 |
| `ai/bosses/Helios/RoyalArchmageMinion.java` | 182 | audited | scripts/helios.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §1 | F240 |
| `ai/bosses/Istina/IstinaCavern.java` | 711 | audited | scripts/istina_cavern.rs | R5-B §5 | F229 |
| `ai/bosses/Istina/Rumiese/Rumiese.java` | 81 | audited | scripts/istina_cavern.rs | R5-B §5 | F229 |
| `ai/bosses/Kelbim/Kelbim.java` | 470 | audited | scripts/kelbim.rs | R5-B matching | F242 |
| `ai/bosses/Kimerian/KimerianCommon.java` | 453 | audited | scripts/kimerian.rs | R5-B matching | F216 F218 |
| `ai/bosses/Lilith/Lilith.java` | 735 | audited | scripts/anakim_and_lilith.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §2 | F211 F233 F246 |
| `ai/bosses/LimitBarrier.java` | 182 | n/a | (removed; limit_barrier.rs keeps SeeThroughSilentMove) | `@Disabled` in Java; port removed it (R5-B §2) | F258 |
| `ai/bosses/Lindvior/KatoSicanus/KatoSicanus.java` | 149 | audited | scripts/lindvior.rs | R5-B §3 | F239 |
| `ai/bosses/Lindvior/Lindvior.java` | 1035 | audited | scripts/lindvior.rs | R5-B §3 | F239 F257 |
| `ai/bosses/Lindvior/LindviorBoss.java` | 169 | audited | scripts/lindvior.rs | R5-B §3 | F239 |
| `ai/bosses/Lindvior/LindviorHerald.java` | 70 | audited | scripts/lindvior.rs | R5-B §3 | F239 |
| `ai/bosses/Lindvior/Vortex.java` | 164 | audited | scripts/lindvior.rs | R5-B §3 | F239 F255 |
| `ai/bosses/Octavis/Lydia/Lydia.java` | 84 | audited | scripts/octavis_warzone.rs | R5-B §4 |  |
| `ai/bosses/Octavis/OctavisWarzone.java` | 612 | audited | scripts/octavis_warzone.rs | R5-B §4 | F228 |
| `ai/bosses/Orfen/Orfen.java` | 492 | audited | game_loop/npc/bosses/orfen.rs, scripts/orfen.rs | R5-A §4 |  |
| `ai/bosses/QueenAnt/QueenAnt.java` | 522 | audited | game_loop/npc/bosses/queen_ant.rs | R5-A §5 + R6 (branch adb8076) |  |
| `ai/bosses/QueenShyeed/QueenShyeed.java` | 118 | audited | scripts/queen_shyeed.rs | R5-B matching |  |
| `ai/bosses/Ramona/Ramona.java` | 609 | audited | scripts/ramona.rs | R5-B matching | F241 |
| `ai/bosses/Sailren/Sailren.java` | 598 | audited | game_loop/npc/bosses/sailren.rs, scripts/sailren_altar.rs | R5-A §7 + R6 (branch adb8076) |  |
| `ai/bosses/Spezion/Cannon/Cannon.java` | 190 | audited | scripts/spezion_cannons.rs | R5-B §6 |  |
| `ai/bosses/Spezion/PresentSpezion.java` | 46 | audited | scripts/spezion_cannons.rs | R5-B §6 |  |
| `ai/bosses/Tauti/TautiWarzone.java` | 273 | audited | scripts/tauti_warzone.rs | R5-B matching |  |
| `ai/bosses/Teredor/TeredorWarzone.java` | 674 | audited | scripts/teredor_warzone.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §4 | F230 |
| `ai/bosses/Tiat/Stage1.java` | 691 | audited | scripts/seed_of_destruction.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §5 | F235 |
| `ai/bosses/Trasken/Daichir/Daichir.java` | 141 | audited | scripts/trasken.rs | R5-B matching | F231 |
| `ai/bosses/Trasken/Trasken.java` | 940 | audited | scripts/trasken.rs | R5-B matching | F231 F252 |
| `ai/bosses/Valakas/Valakas.java` | 895 | audited | game_loop/npc/bosses/valakas.rs | R5-A §6 + R6 (branch adb8076); target choice: R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §7 |  |
| `ai/bosses/Zaken/CavernOfThePirateCaptain.java` | 360 | audited | scripts/cavern_of_the_pirate_captain.rs | R5-A §9 | F234 |
| `ai/bosses/package-info.java` | 24 | n/a | — | package doc, no code |  |

### `ai/others` (108 files, 21,154 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `ai/others/AdenReconstructorManager.java` | 83 | audited, round 9 | scripts/aden_reconstructor_manager.rs | R9 matching |  |
| `ai/others/AdventureGuildsman/AdventureGuildsman.java` | 497 | audited, round 9 | scripts/adventure_guildsman.rs | R9 matching |  |
| `ai/others/AdventurersGuide/AdventurersGuide.java` | 150 | audited, round 9 | scripts/adventurers_guide.rs | R9 matching |  |
| `ai/others/AlchemistManager/AlchemistManager.java` | 105 | audited | scripts/alchemist_manager.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `ai/others/AltarOfEvil.java` | 83 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/combat_npcs.rs | R20 §2: matching |  |
| `ai/others/ArenaManager/ArenaManager.java` | 145 | audited, round 9 | scripts/misc_npcs.rs | R9: buff package lands all six (was one) F |  |
| `ai/others/Ballista.java` | 99 | audited, round 18 | scripts/fortress_services.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §3: matching | F260 |
| Balthus Knights companions, 16 files in `ai/others/BalthusKnights/Helper/`: AeoreEvasSaintElena/AeoreEvasSaintElena.java (273), BalthusKnightAteld/BalthusKnightAteld.java (124), BalthusKnightFellow/BalthusKnightFellow.java (102), BalthusKnightPaulia/BalthusKnightPaulia.java (102), EvisceratorTariah/EvisceratorTariah.java (225), FeohStormScreamerUltrian/FeohStormScreamerUltrian.java (224), Herphah/Herphah.java (160), IssDoomcryerTakhun/IssDoomcryerTakhun.java (190), OthellFortuneSeekerMion/OthellFortuneSeekerMion.java (229), SayhasSeerNarita/SayhasSeerNarita.java (212), SigelPhoenixKnightRoien/SigelPhoenixKnightRoien.java (229), StigMachFriend/StigMachFriend.java (248), SupportTroopLieutenantRash/SupportTroopLieutenantRash.java (94), TyrrDoombringerBrome/TyrrDoombringerBrome.java (229), WynnArcanaLordElias/WynnArcanaLordElias.java (236), YulGhostSentinelKayleen/YulGhostSentinelKayleen.java (231) | 3108 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/antharas_nest.rs | round20-balthus-knights; Steel Mind, spell weights, first blows, Elena heals apart fixed; Left: casters' opening seconds, Stig does not fight back the gem dragons | F253 |
| `ai/others/BalthusKnights/Helper/BalthusKnights/BalthusKnights.java` | 99 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/antharas_nest.rs, config/balthus_knights.rs | round20-balthus-knights; J fixed: the knights hold back the young (asAttackable on folk) | F253 |
| `ai/others/BalthusKnights/Helper/TartiFriend/TartiFriend.java` | 342 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/tarti_friend.rs | round20-balthus-knights; J: damage listener never registered, port runs it | F253 |
| `ai/others/BalthusKnights/Monsters/BalthusAntharas/BalthusAntharas.java` | 541 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/antharas_nest.rs | round20-balthus-knights; call to arms and cond 15 need the quest; J: fallthrough, null-player bomber timers | F253 |
| `ai/others/BalthusKnights/Monsters/GemDragon/GemDragon.java` | 175 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/hatchling_nests.rs | round20-balthus-knights; the cage yoke only on 10553 cond 3 | F253 |
| `ai/others/BalthusKnights/Npcs/StigMach/StigMach.java` | 88 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/balthus_npcs.rs | round20-balthus-knights | F253 |
| `ai/others/BalthusKnights/Npcs/Tarti/Tarti.java` | 145 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/balthus_npcs.rs | round20-balthus-knights | F253 |
| `ai/others/BlackJudge/BlackJudge.java` | 69 | audited, round 9 | scripts/black_judge.rs | R9 matching |  |
| `ai/others/BlackMarketeerOfMammon/BlackMarketeerOfMammon.java` | 96 | audited, round 9 | scripts/black_marketeer_of_mammon.rs | R9: 31092-04 Back button html (J) F |  |
| `ai/others/CastleAmbassador/CastleAmbassador.java` | 174 | audited, round 18 | scripts/fortress_services.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §3: matching | F260 |
| Castle staff, 7 files in `ai/others/`: CastleBlacksmith/CastleBlacksmith.java (73), CastleCourtMagician/CastleCourtMagician.java (423), CastleDoorManager/CastleDoorManager.java (155), CastleMercenaryManager/CastleMercenaryManager.java (125), CastleSideEffect.java (71), CastleTeleporter/CastleTeleporter.java (262), CastleWarehouse/CastleWarehouse.java (130) | 1239 | audited, round 18 | scripts/castle_services.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §2: doorman limited to the castle's own doors, `-no` page on a bare bypass F | F143 |
| `ai/others/CastleChamberlain/CastleChamberlain.java` | 1279 | audited, round 18 | scripts/castle_chamberlain.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §1: lord cloaks 34996/34997 F (V); negative withdraw F (J); castle-own doors/upgrades F |  |
| `ai/others/CastleSiegeManager/CastleSiegeManager.java` | 84 | audited | scripts/castle_services.rs | R3 sieges, matching |  |
| `ai/others/ClanHallAuctioneer/ClanHallAuctioneer.java` | 543 | audited | scripts/clan_hall_auctioneer.rs, game_loop/clans/hall_auction.rs | R2 §3 (auction) |  |
| `ai/others/ClanHallDoorManager/ClanHallDoorManager.java` | 128 | audited | scripts/clan_hall_door_manager.rs | R2 §3 |  |
| `ai/others/ClanHallManager/ClanHallManager.java` | 538 | audited | scripts/clan_hall_manager.rs, game_loop/clans/hall_function.rs | R2 §3; provisional-hall (33360) branch not covered |  |
| `ai/others/ClanTrader/ClanTrader.java` | 130 | audited, round 18 | scripts/clan_trader.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §5: exchanges need leader/MEMBER_FAME F (J) |  |
| `ai/others/ClassMaster/ClassMaster.java` | 1189 | n/a | — | ClassMaster.xml `classChangeEnabled="false"` (PLAN, page-button census) |  |
| `ai/others/CrimsonHatuOtis.java` | 104 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/combat_npcs.rs | R20 §2: matching |  |
| `ai/others/DelusionTeleport/DelusionTeleport.java` | 94 | audited, round 9 | scripts/delusion_teleport.rs | R9 matching |  |
| `ai/others/DimensionalMerchant/DimensionalMerchant.java` | 182 | audited, round 9 | scripts/dimensional_merchant.rs | R9 matching |  |
| `ai/others/DivineBeast.java` | 65 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/servitor_npcs.rs | R20 §3: matching |  |
| `ai/others/EnergySeeds.java` | 750 | audited | scripts/energy_seeds.rs | R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §6 | F235 |
| Small monster behaviours, 6 files in `ai/others/`: FairyTrees.java (84), FleeMonsters.java (83), NonLethalableNpcs.java (47), PolymorphingOnAttack.java (116), Scarecrow.java (48), TimakOrcTroopLeader.java (86) | 464 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/mob_behaviours.rs | R20 §1: FleeMonsters list, core AI off and run F; Scarecrow ported F; polymorph z+20 and 500 hate F; FairyTrees range and desire F; Interlude PolymorphingAngel removed. Left: Timak isTeleporting |  |
| `ai/others/FameManager/FameManager.java` | 127 | audited, round 18 | scripts/fame_manager.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §5: matching |  |
| `ai/others/FortressArcherCaptain/FortressArcherCaptain.java` | 72 | audited, round 18 | scripts/fortress_services.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §3: matching | F260 |
| `ai/others/FortressSiegeManager/FortressSiegeManager.java` | 217 | audited | scripts/fortress_services.rs | R3 sieges, matching | F260 |
| `ai/others/Gordon.java` | 56 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/combat_npcs.rs, game_loop/npc/walkers.rs | R20 §2: not ported before, F (cursed-weapon desire, no return home) |  |
| `ai/others/HealerTrainer/HealerTrainer.java` | 213 | audited | scripts/healer_trainer.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `ai/others/HermuncusMinion/HermuncusMinion.java` | 166 | audited, round 9 | scripts/hermuncus_minion.rs | R9 matching | F137 |
| `ai/others/Incarnation.java` | 76 | audited | game_loop/npc/doppelganger.rs (`on_summoner_offense`) | parity-audit-2026-12-24-round18-kamaloka-kartia §1 |  |
| `ai/others/LaVieEnRose/LaVieEnRose.java` | 157 | audited, round 9 | scripts/la_vie_en_rose.rs | R9 matching |  |
| `ai/others/Mammons/Mammons.java` | 143 | audited, round 9 | scripts/mammons.rs, game_loop/npc/area.rs | R9 matching |  |
| `ai/others/ManorManager/ManorManager.java` | 176 | audited | scripts/manor_manager.rs | R4-manor matching |  |
| `ai/others/MentorGuide/MentorGuide.java` | 547 | audited, round 9 | scripts/mentor_guide.rs, game_loop/social/mentoring.rs | R9 matching | F109 F111 |
| `ai/others/Minigame/Minigame.java` | 534 | audited | scripts/minigame.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`); Left: restart mid-game (forged bypass) | F150 |
| `ai/others/MonsterBook.java` | 77 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | game_loop/character/monster_book.rs | R20 §5: matching | F261 |
| `ai/others/MonumentOfHeroes/MonumentOfHeroes.java` | 289 | audited | scripts/monument_of_heroes.rs | R3 Olympiad, matching |  |
| `ai/others/MysteriousWizard/MysteriousWizard.java` | 84 | audited, round 9 | scripts/mysterious_wizard.rs | R9 matching |  |
| `ai/others/NameChangeTicket.java` | 123 | audited, round 9 | scripts/name_change_ticket.rs | R9 matching |  |
| `ai/others/NornilTeleportDevice/NornilTeleportDevice.java` | 72 | audited, round 9 | scripts/nornil_teleport_device.rs | R9 matching |  |
| NPC buffers, 5 files in `ai/others/NpcBuffers/`: NpcBufferAI.java (95), NpcBufferData.java (49), NpcBufferSkillData.java (53), NpcBuffers.java (62), NpcBuffersData.java (112) | 371 | audited, round 9 | scripts/npc_buffers.rs | R9 matching | F144 F145 F146 |
| `ai/others/OlyBuffer/OlyBuffer.java` | 114 | audited | scripts/oly_buffer.rs | R3 Olympiad, matching |  |
| `ai/others/OlyManager/OlyManager.java` | 385 | audited | scripts/oly_manager.rs, game_loop/olympiad/ | R3 Olympiad (+ registration in round 1) | F259 |
| `ai/others/PrisonGuards.java` | 153 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/combat_npcs.rs | R20 §2: matching. Left: CHECK_HOME in-combat test |  |
| `ai/others/Proclaimer/Proclaimer.java` | 110 | audited, round 18 | scripts/proclaimer.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §5: matching |  |
| `ai/others/ProvisionalHalls/ProvisionalHalls.java` | 231 | audited, round 18 | scripts/provisional_halls.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §6: matching |  |
| `ai/others/SeeThroughSilentMove.java` | 63 | audited | scripts/limit_barrier.rs | kept in limit_barrier.rs; R18 `parity-audit-2026-12-24-round18-r18-bosses-seeds.md` §1 |  |
| `ai/others/Servitors/ClanFlag.java` | 107 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/servitor_npcs.rs | R20 §3: matching |  |
| `ai/others/Servitors/GateOfUnlimitedSummoning.java` | 112 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/servitor_npcs.rs | R20 §3: matching |  |
| `ai/others/Servitors/SinEater.java` | 172 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/sin_eater.rs | R20 §3: death bark outside the penalty gate F |  |
| `ai/others/Servitors/TreeOfLife.java` | 71 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/servitor_npcs.rs | R20 §3: matching |  |
| `ai/others/SiegeGuards.java` | 330 | audited, round 18 | scripts/siege_guards.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §4: Defender click (600 height, never talks) F. Left: addDamageHate zero-hate skip, useMagic heal target (J), core AI |  |
| `ai/others/Spawns/DayNightSpawns.java` | 99 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | game_loop/npc/spawn_scripts.rs | R20 §4: matching. Left: respawn pending across a phase | F20 |
| `ai/others/Spawns/NoRandomActivity.java` | 61 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | game_loop/npc/spawn_scripts.rs | R20 §4: matching |  |
| `ai/others/StarStones.java` | 114 | audited, round 9 | scripts/star_stones.rs | R9 matching |  |
| `ai/others/SummonPc.java` | 95 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/combat_npcs.rs | R20 §2: matching |  |
| `ai/others/SupportUnitCaptain/SupportUnitCaptain.java` | 284 | audited, round 18 | scripts/fortress_services.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §3: matching | F260 |
| `ai/others/SymbolMaker/SymbolMaker.java` | 93 | audited, round 9 | scripts/misc_npcs.rs | R9 matching |  |
| `ai/others/TeleportToFantasy/TeleportToFantasy.java` | 110 | audited, round 9 | scripts/teleport_to_fantasy.rs | R9 matching |  |
| `ai/others/TeleportToRaceTrack/TeleportToRaceTrack.java` | 104 | audited, round 9 | scripts/teleport_to_race_track.rs | R9: `TELEPORT` event (buttons were dead) F |  |
| `ai/others/TeleportToUndergroundColiseum/TeleportToUndergroundColiseum.java` | 133 | audited, round 9 | scripts/teleport_to_underground_coliseum.rs | R9 matching | F264 |
| `ai/others/TeleportWithCharm/TeleportWithCharm.java` | 88 | audited, round 9 | scripts/teleport_with_charm.rs | R9 matching |  |
| `ai/others/TersisHerald/TersisHerald.java` | 166 | audited, round 9 | scripts/tersis_herald.rs | R9 matching | F139 |
| `ai/others/TrainingCamp/TrainingCamp.java` | 361 | audited, round 9 | scripts/training_camp.rs, game_loop/character/training_camp.rs | R9 matching | F120 |
| `ai/others/Tutorial/Tutorial.java` | 122 | audited | scripts/tutorial.rs | R1 §F; parity-checked | F21 |
| `ai/others/ValakasTeleporters/ValakasTeleporters.java` | 193 | audited | scripts/valakas_teleporters.rs | R5-A §6.1 |  |
| `ai/others/VillageMasters/ClassTransferTalk/ClassTransferTalk.java` | 277 | audited, round 9 | scripts/class_transfer_talk.rs | parity-checked: "ported 2026-12-22" (page-button census), not compared; R9: Devon 32160-10/11 served (J) F |  |
| `ai/others/WarriorFishingBlock.java` | 139 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/warrior_fishing_block.rs | R20 §6: immediate attack on SPAWN F; no dist spawn |  |
| `ai/others/WeaverOlf/WeaverOlf.java` | 244 | audited, round 9 | scripts/weaver_olf.rs | R9 matching | F138 |
| `ai/others/WyvernManager/WyvernManager.java` | 335 | audited, round 18 | scripts/wyvern_manager.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §5: Valens 35638, siege refusal (leader, lord exempt), SM 1249 F |  |

### `custom` (18 files, 6,996 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `custom/DelevelManager/DelevelManager.java` | 83 | n/a | — | custom, off by config (PLAN "Stay out") |  |
| `custom/FactionSystem/FactionSystem.java` | 183 | n/a | scripts/faction_system.rs | good/evil FactionSystem.ini off; ported round 46 (`parity-audit-2026-12-24-round46-backlog-faction.md`) |  |
| `custom/FakePlayers/PvpFlaggingStopTask.java` | 92 | n/a | scripts/fake_players.rs | fake players off; ported behind `EnableFakePlayers`, round 43 (`parity-audit-2026-12-24-round43-backlog-fake.md`) |  |
| `custom/FakePlayers/RecieveAdventurerBuffs.java` | 117 | n/a | scripts/fake_players.rs | fake players off; ported behind `EnableFakePlayers`, round 43 (`parity-audit-2026-12-24-round43-backlog-fake.md`) |  |
| `custom/NoblessMaster/NoblessMaster.java` | 106 | audited | scripts/nobless_master.rs | R1 §F; parity-checked |  |
| `custom/SellBuff/SellBuffBypassHandler.java` | 423 | audited, round 9 | game_loop/commerce/sell_buffs.rs | R9: re-price held to the price bounds (J) F |  |
| `custom/SellBuff/SellBuffCommandHandler.java` | 71 | audited, round 9 | game_loop/commerce/sell_buffs.rs | R9 matching |  |
| `custom/ShadowWeapons/ShadowWeapons.java` | 84 | audited, round 9 | scripts/shadow_weapons.rs | R9 matching | F17 |
| `custom/Transmog/Transmog.java` | 421 | n/a | — | custom, off by config (PLAN "Stay out") |  |
| `custom/events/CaptureTheFlag/CtF.java` | 1670 | n/a | — | custom event, off (PLAN "Stay out", R14b) |  |
| `custom/events/Deathmatch/Deathmatch.java` | 916 | n/a | — | custom event, off (PLAN "Stay out", R14b) |  |
| `custom/events/Elpies/Elpies.java` | 308 | n/a | — | custom admin-started event; left out with CtF/Deathmatch/Rabbits/Race (PLAN R14b) |  |
| `custom/events/Rabbits/Rabbits.java` | 348 | n/a | — | custom event, off (PLAN "Stay out", R14b) |  |
| `custom/events/Race/Race.java` | 509 | n/a | — | custom event, off (PLAN "Stay out", R14b) |  |
| `custom/events/TeamVsTeam/TvT.java` | 1250 | audited | game_loop/events/tvt.rs, scripts/tvt.rs | round20-events-ceremony-of-chaos (`parity-audit-2026-12-24-round20-events-ceremony-of-chaos.md`) §5. Left: a stopped event's pending phase timers can reach a restarted one | F40 |
| `custom/events/Wedding/Wedding.java` | 210 | n/a | — | Wedding ini off (PLAN "Stay out") |  |
| `custom/listeners/ListenerTest.java` | 178 | n/a | — | `@Disabled` example listener |  |
| `custom/package-info.java` | 27 | n/a | — | package doc, no code |  |

### `events` (20 files, 3,980 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| Seasonal events on the shared frame, 18 files in `events/`: BirthOfDraco/BirthOfDraco.java (129), DandysDragonWeapons/DandysDragonWeapons.java (196), EveTheFortuneTeller/EveTheFortuneTeller.java (125), EventShrines.java (82), FreyaCelebration/FreyaCelebration.java (154), GiftOfVitality/GiftOfVitality.java (177), Halloween/Halloween.java (52), HappyHours/HappyHours.java (136), HeavyMedal/HeavyMedal.java (144), HungryHorse/HungryHorse.java (192), HuntForSanta/HuntForSanta.java (203), LetterCollector/LetterCollector.java (252), LoveYourGatekeeper/LoveYourGatekeeper.java (113), LoversJubilee/LoversJubilee.java (275), MasterOfEnchanting/MasterOfEnchanting.java (318), RedLibra/RedLibra.java (83), RudolphsBlessing/RudolphsBlessing.java (170), ThePowerOfLove/ThePowerOfLove.java (139) | 2940 | audited | scripts/seasonal_events.rs | round20-events-ceremony-of-chaos (`parity-audit-2026-12-24-round20-events-ceremony-of-chaos.md`) §1–2. Left: Eve's Lucky Game (stays out), NpcSay reach 1250 not all who know the NPC, event dates in UTC | F262 |
| `events/CharacterBirthday/CharacterBirthday.java` | 231 | audited | game_loop/upkeep/birthday.rs | round20-events-ceremony-of-chaos (`parity-audit-2026-12-24-round20-events-ceremony-of-chaos.md`) §3 |  |
| `events/SavingSanta/SavingSanta.java` | 809 | audited | scripts/saving_santa.rs | round20-events-ceremony-of-chaos (`parity-audit-2026-12-24-round20-events-ceremony-of-chaos.md`) §3 |  |

### `features` (1 files, 179 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `features/SkillTransfer/SkillTransfer.java` | 179 | audited, round 9 | game_loop/character/skill_transfer.rs | R9 matching | F157 |

### `instances` (75 files, 24,961 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `instances/AdventOfDelusion/AdventOfDelusion.java` | 99 | audited | scripts/advent_of_delusion.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `instances/AltarOfShilen/AltarOfShilen.java` | 738 | audited | scripts/altar_of_shilen.rs | parity-audit-2026-12-24-round19-caverns-chambers §5 | F248 |
| `instances/AshenShadowRevolutionaries/AshenShadowRevolutionaries.java` | 381 | audited | scripts/ashen_shadow_revolutionaries.rs | parity-audit-2026-12-24-round19-caverns-chambers §8; Left: town-exit teleport a second late, skips the dead | F249 |
| `instances/BalthusKnights/AntharasNest.java` | 179 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/antharas_nest.rs | round20-balthus-knights; Herphah's leave needs the quest | F253 |
| `instances/BalthusKnights/FaeronVillage/FaeronVillage.java` | 91 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/balthus_powers.rs | round20-balthus-knights | F253 |
| `instances/BalthusKnights/HatchlingCage.java` | 115 | audited | scripts/hatchling_nests.rs | R6-QB (branch a54521f, unmerged), with 10552 | F253 |
| `instances/BalthusKnights/HatchlingNest.java` | 115 | audited | scripts/hatchling_nests.rs | R6-QB (branch a54521f, unmerged), with 10552 | F253 |
| Halls of the eight powers, 8 files in `instances/BalthusKnights/`: PowerOfAbelius/PowerOfAbelius.java (104), PowerOfCranigg/PowerOfCranigg.java (99), PowerOfKashnaga/PowerOfKashnaga.java (99), PowerOfLakcis/PowerOfLakcis.java (95), PowerOfNaviarope/PowerOfNaviarope.java (95), PowerOfRaister/PowerOfRaister.java (109), PowerOfSapyros/PowerOfSapyros.java (111), PowerOfSoltkreig/PowerOfSoltkreig.java (109) | 821 | audited, round 20 (parity-audit-2026-12-24-round20-balthus-knights.md) | scripts/balthus_powers.rs | round20-balthus-knights | F253 |
| `instances/CastleDungeon/CastleDungeon.java` | 258 | audited, round 18 | scripts/castle_dungeon.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §7: matching. Left: script conditions asked before the template's | F251 |
| `instances/CeremonyOfChaos/CeremonyOfChaos.java` | 1060 | audited | game_loop/events/ceremony_of_chaos.rs | round20-events-ceremony-of-chaos (`parity-audit-2026-12-24-round20-events-ceremony-of-chaos.md`) §4. Left: servitors not hidden in the waiting room, no "0 sec" line | F265 |
| `instances/ChamberOfProphecies/ChamberOfProphecies.java` | 574 | audited | scripts/chamber_of_prophecies.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §1 |  |
| `instances/ChambersOfDelusion/ChamberOfDelusion.java` | 461 | audited | scripts/chamber_of_delusion.rs | parity-audit-2026-12-24-round19-caverns-chambers §7; Left: chests' call reaches the instance, not 2000 | F247 |
| `instances/CommandPost/CommandPost.java` | 483 | audited | scripts/command_post.rs | parity-audit-2026-12-24-round19-caverns-chambers §9 | F249 |
| `instances/CrystalCaverns/CrystalCavernsCoralGarden.java` | 249 | audited | scripts/crystal_caverns_coral_garden.rs | parity-audit-2026-12-24-round19-caverns-chambers §2 | F248 |
| `instances/CrystalCaverns/CrystalCavernsEmeraldSquare.java` | 412 | audited | scripts/crystal_caverns_emerald_square.rs | parity-audit-2026-12-24-round19-caverns-chambers §3 | F248 |
| `instances/CrystalCaverns/CrystalCavernsSteamCorridor.java` | 393 | audited | scripts/crystal_caverns_steam_corridor.rs | parity-audit-2026-12-24-round19-caverns-chambers §4 | F248 |
| `instances/DarkCloudMansion/DarkCloudMansion.java` | 453 | audited | scripts/dark_cloud_mansion.rs | parity-audit-2026-12-24-round19-caverns-chambers §6 | F247 |
| `instances/DimensionMakkum/DimensionMakkum.java` | 116 | audited | scripts/dimension_makkum.rs | parity-audit-2026-12-24-round19-caverns-chambers §10 | F250 |
| `instances/DimensionalWrap/DimensionalArchon.java` | 80 | audited | scripts/dimensional_wrap.rs | parity-audit-2026-12-24-round19-caverns-chambers §11 | F250 |
| `instances/DimensionalWrap/DimensionalTrap.java` | 175 | audited | scripts/dimensional_wrap.rs | parity-audit-2026-12-24-round19-caverns-chambers §11 | F250 |
| `instances/DimensionalWrap/DimensionalWrap.java` | 835 | audited | scripts/dimensional_wrap.rs | parity-audit-2026-12-24-round19-caverns-chambers §11 | F250 |
| `instances/EvasHiddenSpace/EvasHiddenSpace.java` | 92 | audited | scripts/evas_hidden_space.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `instances/EvilIncubator/EvilIncubator.java` | 565 | audited | scripts/evil_incubator.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §2; Left: re-entry restarts at cond 5, wave_7 never spawned (as in Java) |  |
| `instances/FaeronTrainingGrounds1/FaeronTrainingGrounds1.java` | 259 | audited | scripts/faeron_training_grounds.rs | R5-QB (read with 10735) | F84 |
| `instances/FaeronTrainingGrounds2/FaeronTrainingGrounds2.java` | 259 | audited | scripts/faeron_training_grounds.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `instances/FortressDungeon/FortressDungeon.java` | 276 | audited, round 18 | scripts/fortress_dungeon.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §7: matching. Left: script conditions asked before the template's |  |
| `instances/FortressOfTheDead/FortressOfTheDead.java` | 178 | audited | scripts/fortress_of_the_dead.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §1; Left: NPE-point stop kept |  |
| `instances/Fortuna/Fortuna.java` | 535 | audited | scripts/fortuna.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §2 | F221 |
| `instances/HarnakUndergroundRuins/HarnakUndergroundRuins.java` | 744 | audited | scripts/harnak_underground_ruins.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`); Left: `moveNpcRoom1` timer has no handler |  |
| Jinia guild hideouts, 4 files in `instances/`: JiniaGuildHideout1/JiniaGuildHideout1.java (71), JiniaGuildHideout2/JiniaGuildHideout2.java (71), JiniaGuildHideout3/JiniaGuildHideout3.java (71), JiniaGuildHideout4/JiniaGuildHideout4.java (71) | 284 | audited | scripts/jinia_guild_hideout.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §11 | F207 |
| `instances/Kamaloka/Kamaloka.java` | 899 | audited | scripts/kamaloka.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §2; Left: minion killed by no player not respawned |  |
| `instances/KaraphonHabitat/KaraphonHabitat.java` | 96 | audited | scripts/karaphon_habitat.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `instances/KartiasLabyrinth/KartiaBoss.java` | 153 | audited | scripts/kartias_labyrinth.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §4 | F214 |
| Kartia helpers, 6 files in `instances/KartiasLabyrinth/`: KartiaHelperAdolph.java (308), KartiaHelperBarton.java (272), KartiaHelperElise.java (296), KartiaHelperEliyah.java (192), KartiaHelperGuardian.java (253), KartiaHelperHayuk.java (257) | 1578 | audited | scripts/kartia_helpers.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §5 | F214 |
| `instances/KartiasLabyrinth/KartiaSupportTroop.java` | 87 | audited | scripts/kartia_helpers.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §5 | F214 |
| `instances/KartiasLabyrinth/KartiasLabyrinth.java` | 949 | audited | scripts/kartias_labyrinth.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §4; Left: Watchman flight, walk after route | F214 |
| `instances/LabyrinthOfBelis/LabyrinthOfBelis.java` | 599 | audited | scripts/labyrinth_of_belis.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §3; Left: kills by the officer do not count (as in Java) |  |
| `instances/MemoryOfDisaster/MemoryOfDisaster.java` | 1036 | audited | scripts/memory_of_disaster.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §3; Left: opening to the entrant only | F252 |
| `instances/MessiahOuter/MessiahOuter.java` | 1302 | audited | scripts/messiah_outer.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §4 | F251 |
| `instances/MithrilMine/MithrilMine.java` | 216 | audited | scripts/mithril_mine.rs | R18-class-skill (`parity-audit-2026-12-24-round18-class-skill-npcs.md`) |  |
| `instances/MuseumDungeon/MuseumDungeon.java` | 332 | audited | scripts/museum_dungeon.rs | R6-QB (branch a54521f, unmerged), with 10542 |  |
| `instances/MysticTavern/MysticTavern.java` | 418 | audited | scripts/mystic_tavern.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §5; Left: no heading reset | F252 |
| `instances/MysticTavern/StoryOfFreya/StoryOfFreya.java` | 490 | audited | scripts/story_of_freya.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §6; Left: knights trade no blows | F252 |
| `instances/MysticTavern/StoryOfTauti/StoryOfTauti.java` | 988 | audited | scripts/story_of_tauti.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §7; Left: Deton follows any leader; hunters skip move desire | F252 |
| `instances/NightmareKamaloka/NightmareKamaloka.java` | 180 | audited | scripts/nightmare_kamaloka.rs | parity-audit-2026-12-24-round18-kamaloka-kartia §3 | F247 |
| `instances/NornilsGarden/NornilsGarden.java` | 320 | audited | scripts/nornils_garden.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §8 | F220 |
| `instances/Nursery/Nursery.java` | 476 | audited | scripts/nursery.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §4 | F246 |
| `instances/PailakaDevilsLegacy/PailakaDevilsLegacy.java` | 304 | audited | scripts/pailaka_devils_legacy.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §5 | F245 |
| `instances/PailakaInjuredDragon/PailakaInjuredDragon.java` | 641 | audited | scripts/pailaka_injured_dragon.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §6; Left: LongRangeGuardRate (no NPC has it) | F245 |
| `instances/PailakaRuneCastle/PailakaRuneCastle.java` | 350 | audited | scripts/pailaka_rune_castle.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §7; Left: waves sent by hate, not 1-HP blows | F245 |
| `instances/PailakaSongOfIceAndFire/PailakaSongOfIceAndFire.java` | 193 | audited | scripts/pailaka_song_of_ice_and_fire.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §8 | F245 |
| `instances/PrisonOfDarkness/PrisonOfDarkness.java` | 410 | audited | scripts/prison_of_darkness.rs | R19 `parity-audit-2026-12-24-round19-story-raid-instances.md` §9 | F219 |
| `instances/SSQDisciplesNecropolisPast/SSQDisciplesNecropolisPast.java` | 454 | audited | scripts/ssq_disciples_necropolis_past.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §9 | F246 |
| `instances/SSQElcadiasTent/SSQElcadiasTent.java` | 84 | audited | scripts/ssq_elcadias_tent.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 |  |
| `instances/SSQHideoutOfTheDawn/SSQHideoutOfTheDawn.java` | 60 | audited | scripts/ssq_hideout_of_the_dawn.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 |  |
| `instances/SSQLibraryOfSages/SSQLibraryOfSages.java` | 133 | audited | scripts/ssq_library_of_sages.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 | F210 |
| `instances/SSQMonasteryOfSilence/SSQMonasteryOfSilence.java` | 246 | audited | scripts/ssq_monastery_of_silence.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 | F210 |
| `instances/SSQSanctumOftheLordsOfDawn/SSQSanctumOftheLordsOfDawn.java` | 221 | audited | scripts/ssq_sanctum_of_the_lords_of_dawn.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 | F246 |
| `instances/TaintedDimension/TaintedDimension.java` | 321 | audited | scripts/tainted_dimension.rs | parity-audit-2026-12-24-round19-caverns-chambers §12 | F250 |
| `instances/TalkingIslandPast/TalkingIslandPast.java` | 145 | audited | scripts/talking_island_past.rs | parity-audit-2026-12-24-round19-pailaka-seven-signs §10 | F246 |

### `vehicles` (9 files, 1,878 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `vehicles/AirShipController.java` | 412 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/air_ship_controller.rs, game_loop/space/clan_airships.rs | R20 §9: matching. Left: isFlyingMounted (dead in Java) | F56 |
| `vehicles/AirShipGludioGracia/AirShipGludioGracia.java` | 329 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | scripts/air_ship_gludio_gracia.rs, game_loop/space/airships.rs | R20 §8: path speed 350/4000 F | F54 |
| Ferries, 3 files in `vehicles/`: BoatGludinRune.java (363), BoatInnadrilTour.java (203), BoatRunePrimeval.java (187) | 753 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | game_loop/space/boats.rs | R20 §7: shared Rune dock busy wait F; arrival/departure sound F; boot schedule F | F166 |
| Airship controllers, 4 files in `vehicles/`: KeucereusNorthController/KeucereusNorthController.java (100), KeucereusSouthController/KeucereusSouthController.java (100), SoDController/SoDController.java (90), SoIController/SoIController.java (94) | 384 | audited, round 20 (parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md) | game_loop/space/clan_airships.rs | R20 §9: matching |  |

### `village_master` (5 files, 427 lines)

| Java path | Lines | Status | Port location | Audit ref / note | F |
|---|---:|---|---|---|---|
| `village_master/AllianceMaster/AllianceMaster.java` | 73 | audited, round 18 | scripts/alliance_master.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §8: matching |  |
| `village_master/ClanMaster/ClanMaster.java` | 170 | audited, round 18 | scripts/clan_master.rs | parity-audit-2026-12-24-round18-castle-fort-scripts §8: Java's four leader pages F; Clan Advent not saved F (J) |  |
| `village_master/ProofOfCourage/ProofOfCourage.java` | 74 | audited, round 9 | scripts/proof_of_courage.rs | R9 matching |  |
| `village_master/ProofOfJustice/ProofOfJustice.java` | 83 | audited, round 9 | scripts/proof_of_courage.rs | R9 matching |  |
| `village_master/package-info.java` | 27 | n/a | — | package doc, no code |  |

## Suggested next audits

Each batch covers every unaudited or partial unit of its theme; together they cover all of them. Ordered by gameplay impact: what every player meets first, then sieges and the levelling instances, then raids and the rest. Line counts are Java lines still to compare (partial units counted whole).

| # | Batch | Units | Java lines | What |
|---:|---|---:|---:|---|
| 1 | Everyday town NPCs and services | 36 | 5,583 | buffers, mentoring, first class transfer pages, guides, teleporters, sell buffs, training camp, skill transfer and the other town staff everybody uses |
| 2 | Class and skill NPCs, Talking Island core | 16 | 3,958 | Hardin, Trandon, the Monk of Chaos and the trainers behind skill learning (R2 compared only the list openers), Eva's space beyond the 10369 entry, the minigame, Harnak and the small solo instances |
| 3 | Kamaloka and Kartia | 12 | 3,922 | the core levelling instances: Kamaloka (19 templates, never compared), Nightmare Kamaloka, Kartia's labyrinth, its boss, helpers and incarnations |
| 4 | Castles, fortresses, clan services | 22 | 5,187 | castle and fortress staff, the chamberlain's doors, traps and functions (R3 left them), siege guards' AI, provisional halls, clan and alliance masters, wyvern and fame managers, castle and fortress dungeons |
| 5 | Raid bosses round 5 skipped, and the Seeds | 13 | 5,433 | the six R18 bosses round 5 skipped (Anakim, Lilith, Helios with its forms, Balok, Teredor, Tiat) and the Seed state they drive; finish Valakas's target choice and the Frintezza song roll while there |
| 6 | Instances: Pailakas, Seven Signs, the past, 3rd-class | 19 | 5,329 | Pailakas, the Seven Signs instances, the past, the Nursery, the third-class Evil Incubator, Chamber of Prophecies, Labyrinth of Belis, Jinia's hideouts |
| 7 | Instances: big story and raid instances | 9 | 5,677 | Memory of Disaster, the Mystic Tavern stories, Messiah's outer fort, Fortuna, the Prison of Darkness, Nornil's Garden, Fortress of the Dead |
| 8 | Instances: Crystal Caverns, chambers, dimensions | 14 | 5,311 | Crystal Caverns and their portal, Altar of Shilen, Dark Cloud Mansion, Chambers of Delusion, Ashen Shadow, Command Post, the dimensions |
| 9 | Late areas: Seed of Annihilation, Atelia, Fantasy Isle, tombs | 17 | 5,310 | Seed of Annihilation, Atelia Fortress, the Megaliths, Fantasy Isle, Venom, Four Sepulchers and the Imperial Tomb, Arcan |
| 10 | Outposts, camps, wild areas, scenes | 20 | 4,030 | Ketra/Varka support, Sel Mahum camps, the wild-area scripts (Stakato Nest, Silent Valley, Lizardmen, Orbis, cemetery), Nerva's prisons, scenes, Primeval Isle |
| 11 | Dragon Valley and the small areas (page NPCs, monsters) | 39 | 3,634 | the small page NPCs and monster callers of `area_npcs.rs` / `area_monsters.rs` (Dragon Valley, Garden of Genesis, wisps, vortices, grave robbers) |
| 12 | Balthus Knights | 32 | 5,589 | Balthus Knights start: companions, Balthus Antharas, gem dragons, the camp NPCs, Antharas' Nest and the halls of the powers |
| 13 | Seasonal events and Ceremony of Chaos | 22 | 6,290 | the seasonal event frame and its 20 events, Saving Santa, birthdays, the Ceremony of Chaos, TvT |
| 14 | Small area scripts with their own file | 36 | 4,921 | the remaining area scripts with their own file (Beast Farm, Cruma, Pagan Temple, Forge of the Gods, Guillotine Fortress, Apherus, Garden of Spirits, page NPCs of the 12-22 census) |
| 15 | Talking Island folk | 50 | 3,780 | the Talking Island folk of `talking_island_folk.rs` and the walkers: 50 small files, mostly lines, gestures and routes |
| 16 | Monster behaviours, servitors, spawns, vehicles | 29 | 3,736 | monster behaviours, servitor NPCs, day/night spawns, the Monster Book, ferries and airships |
| 17 | Port first: the six missing scripts | 6 | 853 | not an audit: port the six missing scripts first (Wastelands, Gainak siege cycle, Zofan minions, the three Aden page NPCs) |

Batch 15 (Talking Island folk) has 50 units but under 4,000 lines; batch 13 runs a little over 6,000 because the event frame is shared. Batches 1-5 together (99 units, 24,083 lines) would lift this part from 23.4 % to about 46 % of lines; all sixteen audit batches would bring it to about 99 % (the six unported scripts stay out until ported).

Members of each batch:

- **1. Everyday town NPCs and services**: `ai/others/AdenReconstructorManager`, `ai/others/AdventureGuildsman/AdventureGuildsman`, `ai/others/AdventurersGuide/AdventurersGuide`, `ai/others/ArenaManager/ArenaManager`, `ai/others/BlackJudge/BlackJudge`, `ai/others/BlackMarketeerOfMammon/BlackMarketeerOfMammon`, `ai/others/DelusionTeleport/DelusionTeleport`, `ai/others/DimensionalMerchant/DimensionalMerchant`, `ai/others/HermuncusMinion/HermuncusMinion`, `ai/others/LaVieEnRose/LaVieEnRose`, `ai/others/Mammons/Mammons`, `ai/others/MentorGuide/MentorGuide`, `ai/others/MysteriousWizard/MysteriousWizard`, `ai/others/NameChangeTicket`, `ai/others/NornilTeleportDevice/NornilTeleportDevice`, `ai/others/NpcBuffers/NpcBufferAI`, `ai/others/NpcBuffers/NpcBufferData`, `ai/others/NpcBuffers/NpcBufferSkillData`, `ai/others/NpcBuffers/NpcBuffers`, `ai/others/NpcBuffers/NpcBuffersData`, `ai/others/StarStones`, `ai/others/SymbolMaker/SymbolMaker`, `ai/others/TeleportToFantasy/TeleportToFantasy`, `ai/others/TeleportToRaceTrack/TeleportToRaceTrack`, `ai/others/TeleportToUndergroundColiseum/TeleportToUndergroundColiseum`, `ai/others/TeleportWithCharm/TeleportWithCharm`, `ai/others/TersisHerald/TersisHerald`, `ai/others/TrainingCamp/TrainingCamp`, `ai/others/VillageMasters/ClassTransferTalk/ClassTransferTalk`, `ai/others/WeaverOlf/WeaverOlf`, `custom/SellBuff/SellBuffBypassHandler`, `custom/SellBuff/SellBuffCommandHandler`, `custom/ShadowWeapons/ShadowWeapons`, `features/SkillTransfer/SkillTransfer`, `village_master/ProofOfCourage/ProofOfCourage`, `village_master/ProofOfJustice/ProofOfJustice`.
- **2. Class and skill NPCs, Talking Island core**: `ai/areas/IvoryTower/AvantGarde/AvantGarde`, `ai/areas/TalkingIsland/Hardin/Hardin`, `ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/HarnakUndergroundRuinsZone`, `ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/HurnakMobMsg`, `ai/areas/TalkingIsland/MonkOfChaos/MonkOfChaos`, `ai/areas/TalkingIsland/Toyron/Toyron`, `ai/areas/TalkingIsland/Trandon/Trandon`, `ai/others/AlchemistManager/AlchemistManager`, `ai/others/HealerTrainer/HealerTrainer`, `ai/others/Minigame/Minigame`, `instances/AdventOfDelusion/AdventOfDelusion`, `instances/EvasHiddenSpace/EvasHiddenSpace`, `instances/FaeronTrainingGrounds2/FaeronTrainingGrounds2`, `instances/HarnakUndergroundRuins/HarnakUndergroundRuins`, `instances/KaraphonHabitat/KaraphonHabitat`, `instances/MithrilMine/MithrilMine`.
- **3. Kamaloka and Kartia**: `ai/others/Incarnation`, `instances/Kamaloka/Kamaloka`, `instances/KartiasLabyrinth/KartiaBoss`, `instances/KartiasLabyrinth/KartiaHelperAdolph`, `instances/KartiasLabyrinth/KartiaHelperBarton`, `instances/KartiasLabyrinth/KartiaHelperElise`, `instances/KartiasLabyrinth/KartiaHelperEliyah`, `instances/KartiasLabyrinth/KartiaHelperGuardian`, `instances/KartiasLabyrinth/KartiaHelperHayuk`, `instances/KartiasLabyrinth/KartiaSupportTroop`, `instances/KartiasLabyrinth/KartiasLabyrinth`, `instances/NightmareKamaloka/NightmareKamaloka`.
- **4. Castles, fortresses, clan services**: `ai/others/Ballista`, `ai/others/CastleAmbassador/CastleAmbassador`, `ai/others/CastleBlacksmith/CastleBlacksmith`, `ai/others/CastleChamberlain/CastleChamberlain`, `ai/others/CastleCourtMagician/CastleCourtMagician`, `ai/others/CastleDoorManager/CastleDoorManager`, `ai/others/CastleMercenaryManager/CastleMercenaryManager`, `ai/others/CastleSideEffect`, `ai/others/CastleTeleporter/CastleTeleporter`, `ai/others/CastleWarehouse/CastleWarehouse`, `ai/others/ClanTrader/ClanTrader`, `ai/others/FameManager/FameManager`, `ai/others/FortressArcherCaptain/FortressArcherCaptain`, `ai/others/Proclaimer/Proclaimer`, `ai/others/ProvisionalHalls/ProvisionalHalls`, `ai/others/SiegeGuards`, `ai/others/SupportUnitCaptain/SupportUnitCaptain`, `ai/others/WyvernManager/WyvernManager`, `instances/CastleDungeon/CastleDungeon`, `instances/FortressDungeon/FortressDungeon`, `village_master/AllianceMaster/AllianceMaster`, `village_master/ClanMaster/ClanMaster`.
- **5. Raid bosses round 5 skipped, and the Seeds**: `ai/areas/Giran/Kekropus/Kekropus`, `ai/bosses/Anakim/Anakim`, `ai/bosses/Balok/BalokWarzone`, `ai/bosses/Helios/Helios`, `ai/bosses/Helios/Helios1`, `ai/bosses/Helios/Helios2`, `ai/bosses/Helios/Helios3`, `ai/bosses/Helios/RoyalArchmageMinion`, `ai/bosses/Lilith/Lilith`, `ai/bosses/Teredor/TeredorWarzone`, `ai/bosses/Tiat/Stage1`, `ai/others/EnergySeeds`, `ai/others/SeeThroughSilentMove`.
- **6. Instances: Pailakas, Seven Signs, the past, 3rd-class**: `instances/ChamberOfProphecies/ChamberOfProphecies`, `instances/EvilIncubator/EvilIncubator`, `instances/JiniaGuildHideout1/JiniaGuildHideout1`, `instances/JiniaGuildHideout2/JiniaGuildHideout2`, `instances/JiniaGuildHideout3/JiniaGuildHideout3`, `instances/JiniaGuildHideout4/JiniaGuildHideout4`, `instances/LabyrinthOfBelis/LabyrinthOfBelis`, `instances/Nursery/Nursery`, `instances/PailakaDevilsLegacy/PailakaDevilsLegacy`, `instances/PailakaInjuredDragon/PailakaInjuredDragon`, `instances/PailakaRuneCastle/PailakaRuneCastle`, `instances/PailakaSongOfIceAndFire/PailakaSongOfIceAndFire`, `instances/SSQDisciplesNecropolisPast/SSQDisciplesNecropolisPast`, `instances/SSQElcadiasTent/SSQElcadiasTent`, `instances/SSQHideoutOfTheDawn/SSQHideoutOfTheDawn`, `instances/SSQLibraryOfSages/SSQLibraryOfSages`, `instances/SSQMonasteryOfSilence/SSQMonasteryOfSilence`, `instances/SSQSanctumOftheLordsOfDawn/SSQSanctumOftheLordsOfDawn`, `instances/TalkingIslandPast/TalkingIslandPast`.
- **7. Instances: big story and raid instances**: `instances/FortressOfTheDead/FortressOfTheDead`, `instances/Fortuna/Fortuna`, `instances/MemoryOfDisaster/MemoryOfDisaster`, `instances/MessiahOuter/MessiahOuter`, `instances/MysticTavern/MysticTavern`, `instances/MysticTavern/StoryOfFreya/StoryOfFreya`, `instances/MysticTavern/StoryOfTauti/StoryOfTauti`, `instances/NornilsGarden/NornilsGarden`, `instances/PrisonOfDarkness/PrisonOfDarkness`.
- **8. Instances: Crystal Caverns, chambers, dimensions**: `ai/areas/Parnassus/EntrancePortalToCrystalCaverns/EntrancePortalToCrystalCaverns`, `instances/AltarOfShilen/AltarOfShilen`, `instances/AshenShadowRevolutionaries/AshenShadowRevolutionaries`, `instances/ChambersOfDelusion/ChamberOfDelusion`, `instances/CommandPost/CommandPost`, `instances/CrystalCaverns/CrystalCavernsCoralGarden`, `instances/CrystalCaverns/CrystalCavernsEmeraldSquare`, `instances/CrystalCaverns/CrystalCavernsSteamCorridor`, `instances/DarkCloudMansion/DarkCloudMansion`, `instances/DimensionMakkum/DimensionMakkum`, `instances/DimensionalWrap/DimensionalArchon`, `instances/DimensionalWrap/DimensionalTrap`, `instances/DimensionalWrap/DimensionalWrap`, `instances/TaintedDimension/TaintedDimension`.
- **9. Late areas: Seed of Annihilation, Atelia, Fantasy Isle, tombs**: `ai/areas/AncientCityArcan/AncientArcanCity`, `ai/areas/AteliaFortress/AteliaManager/AteliaManager`, `ai/areas/FantasyIsle/HandysBlockCheckerEvent`, `ai/areas/FantasyIsle/KrateisCube`, `ai/areas/FantasyIsle/Parade`, `ai/areas/FantasyIsle/TalentShow`, `ai/areas/HellboundIsland/BelethsMagicCircle/EnchantedMegaliths`, `ai/areas/ImperialTomb/BloodySuccubus`, `ai/areas/ImperialTomb/FourSepulchers/FourSepulchers`, `ai/areas/ImperialTomb/Zenya/Zenya`, `ai/areas/IsleOfPrayer/DarkWaterDragon`, `ai/areas/Rune/RuneCastle/Venom/Venom`, `ai/areas/SeedOfAnnihilation/Klemis/Klemis`, `ai/areas/SeedOfAnnihilation/Maguen`, `ai/areas/SeedOfAnnihilation/Nemo/Nemo`, `ai/areas/SeedOfAnnihilation/SeedOfAnnihilation`, `ai/areas/SeedOfAnnihilation/Seyo/Seyo`.
- **10. Outposts, camps, wild areas, scenes**: `ai/areas/Aden/CemeteryMonsters`, `ai/areas/GardenOfSpirits/GardenOfSpirits`, `ai/areas/GardenOfSpirits/Isabella`, `ai/areas/IsleOfSouls/HillsOfGold`, `ai/areas/KetraOrcOutpust/KetraOrcSupport/KetraOrcSupport`, `ai/areas/KeucereusAllianceBase/GeneralDilios`, `ai/areas/KeucereusAllianceBase/LindviorScene`, `ai/areas/OrbisTemple/OrbisTempleStatues`, `ai/areas/PlainsOfLizardman/PlainsOfLizardman`, `ai/areas/PrimevalIsle/ElrokiTeleporters/ElrokiTeleporters`, `ai/areas/PrimevalIsle/PrimevalIsle`, `ai/areas/RaidersCrossroads/Kaysen/Kaysen`, `ai/areas/RaidersCrossroads/NervasTemporaryPrison/NervasTemporaryPrison`, `ai/areas/Rune/AltarOfSacrifice/AltarOfSacrifice`, `ai/areas/SelMahumTrainingGrounds/SelMahumDrill`, `ai/areas/SelMahumTrainingGrounds/SelMahumSquad`, `ai/areas/SilentValley/SilentValley`, `ai/areas/StakatoNest/StakatoNest`, `ai/areas/VarkaSilenosBarracks/VarkaSilenosSupport/VarkaSilenosSupport`, `ai/areas/WharfGludioAirships/ZealotOfShilen/ZealotOfShilen`.
- **11. Dragon Valley and the small areas (page NPCs, monsters)**: `ai/areas/AncientCityArcan/Lykus/Lykus`, `ai/areas/AncientCityArcan/Mumu/Mumu`, `ai/areas/AteliaFortress/TeleportDevice/TeleportDevice`, `ai/areas/BloodySwampland/BloodySwampland`, `ai/areas/DragonValley/DragonValleySummoners`, `ai/areas/DragonValley/DragonVortex/DragonVortex`, `ai/areas/DragonValley/LairOfAntharas`, `ai/areas/DragonValley/LeopardDragonHachling`, `ai/areas/DragonValley/MercenaryCaptain`, `ai/areas/DragonValley/MercenaryTeleport/MercenaryTeleport`, `ai/areas/DragonValley/Namo`, `ai/areas/DragonValley/Rakun`, `ai/areas/DragonValley/SeparatedSoul/SeparatedSoul`, `ai/areas/EnchantedValley/FlowerBud`, `ai/areas/FaeronVillage/AltarOfSouls/AltarOfSouls`, `ai/areas/FairySettlement/Wisp`, `ai/areas/GainakUnderground/Lailly/Lailly`, `ai/areas/GardenOfGenesis/GardenWatchman`, `ai/areas/GardenOfGenesis/GenesisVines`, `ai/areas/GardenOfSpirits/Eubina/Eubina`, `ai/areas/GardenOfSpirits/FuryKiku`, `ai/areas/GardenOfSpirits/Rotoeh/Rotoeh`, `ai/areas/GiantsCave/GiantsCave`, `ai/areas/Heine/WrapGate`, `ai/areas/HellboundIsland/LeonaBlackbird/LeonaBlackbird`, `ai/areas/HellboundIsland/Masa/Masa`, `ai/areas/HellboundIsland/Theorn/Theorn`, `ai/areas/IsleOfPrayer/EvasGiftBox`, `ai/areas/IsleOfPrayer/IsleOfPrayer`, `ai/areas/IsleOfPrayer/Rignos/Rignos`, `ai/areas/KeucereusAllianceBase/SeedTeleportDevice/SeedTeleportDevice`, `ai/areas/MithrilMines/GraveRobbers`, `ai/areas/MithrilMines/MithrilMinesTeleporter/MithrilMinesTeleporter`, `ai/areas/OrcBarracks/OrcBarracks`, `ai/areas/StakatoNest/StakatoNestTeleporter/StakatoNestTeleporter`, `ai/areas/TownOfGludio/Acateo/Acateo`, `ai/areas/WallOfArgos/ElmoredenServantsGhost/ElmoredenServantsGhost`, `ai/areas/WharfGludioAirships/FortuneTelling/FortuneTelling`, `ai/areas/WindyHill/WindVortex`.
- **12. Balthus Knights**: `ai/others/BalthusKnights/Helper/AeoreEvasSaintElena/AeoreEvasSaintElena`, `ai/others/BalthusKnights/Helper/BalthusKnightAteld/BalthusKnightAteld`, `ai/others/BalthusKnights/Helper/BalthusKnightFellow/BalthusKnightFellow`, `ai/others/BalthusKnights/Helper/BalthusKnightPaulia/BalthusKnightPaulia`, `ai/others/BalthusKnights/Helper/BalthusKnights/BalthusKnights`, `ai/others/BalthusKnights/Helper/EvisceratorTariah/EvisceratorTariah`, `ai/others/BalthusKnights/Helper/FeohStormScreamerUltrian/FeohStormScreamerUltrian`, `ai/others/BalthusKnights/Helper/Herphah/Herphah`, `ai/others/BalthusKnights/Helper/IssDoomcryerTakhun/IssDoomcryerTakhun`, `ai/others/BalthusKnights/Helper/OthellFortuneSeekerMion/OthellFortuneSeekerMion`, `ai/others/BalthusKnights/Helper/SayhasSeerNarita/SayhasSeerNarita`, `ai/others/BalthusKnights/Helper/SigelPhoenixKnightRoien/SigelPhoenixKnightRoien`, `ai/others/BalthusKnights/Helper/StigMachFriend/StigMachFriend`, `ai/others/BalthusKnights/Helper/SupportTroopLieutenantRash/SupportTroopLieutenantRash`, `ai/others/BalthusKnights/Helper/TartiFriend/TartiFriend`, `ai/others/BalthusKnights/Helper/TyrrDoombringerBrome/TyrrDoombringerBrome`, `ai/others/BalthusKnights/Helper/WynnArcanaLordElias/WynnArcanaLordElias`, `ai/others/BalthusKnights/Helper/YulGhostSentinelKayleen/YulGhostSentinelKayleen`, `ai/others/BalthusKnights/Monsters/BalthusAntharas/BalthusAntharas`, `ai/others/BalthusKnights/Monsters/GemDragon/GemDragon`, `ai/others/BalthusKnights/Npcs/StigMach/StigMach`, `ai/others/BalthusKnights/Npcs/Tarti/Tarti`, `instances/BalthusKnights/AntharasNest`, `instances/BalthusKnights/FaeronVillage/FaeronVillage`, `instances/BalthusKnights/PowerOfAbelius/PowerOfAbelius`, `instances/BalthusKnights/PowerOfCranigg/PowerOfCranigg`, `instances/BalthusKnights/PowerOfKashnaga/PowerOfKashnaga`, `instances/BalthusKnights/PowerOfLakcis/PowerOfLakcis`, `instances/BalthusKnights/PowerOfNaviarope/PowerOfNaviarope`, `instances/BalthusKnights/PowerOfRaister/PowerOfRaister`, `instances/BalthusKnights/PowerOfSapyros/PowerOfSapyros`, `instances/BalthusKnights/PowerOfSoltkreig/PowerOfSoltkreig`.
- **13. Seasonal events and Ceremony of Chaos**: `custom/events/TeamVsTeam/TvT`, `events/BirthOfDraco/BirthOfDraco`, `events/CharacterBirthday/CharacterBirthday`, `events/DandysDragonWeapons/DandysDragonWeapons`, `events/EveTheFortuneTeller/EveTheFortuneTeller`, `events/EventShrines`, `events/FreyaCelebration/FreyaCelebration`, `events/GiftOfVitality/GiftOfVitality`, `events/Halloween/Halloween`, `events/HappyHours/HappyHours`, `events/HeavyMedal/HeavyMedal`, `events/HungryHorse/HungryHorse`, `events/HuntForSanta/HuntForSanta`, `events/LetterCollector/LetterCollector`, `events/LoveYourGatekeeper/LoveYourGatekeeper`, `events/LoversJubilee/LoversJubilee`, `events/MasterOfEnchanting/MasterOfEnchanting`, `events/RedLibra/RedLibra`, `events/RudolphsBlessing/RudolphsBlessing`, `events/SavingSanta/SavingSanta`, `events/ThePowerOfLove/ThePowerOfLove`, `instances/CeremonyOfChaos/CeremonyOfChaos`.
- **14. Small area scripts with their own file**: `ai/areas/Aden/Ruine/Ruine`, `ai/areas/BeastFarm/BabyPets`, `ai/areas/BeastFarm/BeastFarm`, `ai/areas/BeastFarm/ImprovedBabyPets`, `ai/areas/BeastFarm/Tunatun/Tunatun`, `ai/areas/CrumaTower/Alarm/Alarm`, `ai/areas/CrumaTower/CrumaTower`, `ai/areas/DenOfEvil/FrightenedRagnaOrc`, `ai/areas/DenOfEvil/RagnaOrcCommander`, `ai/areas/DenOfEvil/RagnaOrcHero`, `ai/areas/DenOfEvil/RagnaOrcSeer`, `ai/areas/EnchantedValley/Celestiel/Celestiel`, `ai/areas/FaeronVillage/RemembranceTower/RemembranceTower`, `ai/areas/FairySettlement/LargeCocoon/LargeCocoon`, `ai/areas/ForestOfTheDead/EilhalderVonHellmann`, `ai/areas/ForgeOfTheGods/ForgeOfTheGods`, `ai/areas/ForgeOfTheGods/Rooney`, `ai/areas/FrozenLabyrinth/FrozenLabyrinth`, `ai/areas/GardenOfGenesis/Apherus/Apherus`, `ai/areas/GardenOfGenesis/ApherusLookout/ApherusLookout`, `ai/areas/GardenOfGenesis/Statues/Statues`, `ai/areas/GardenOfSpirits/Belas/Belas`, `ai/areas/GardenOfSpirits/Dinford/Dinford`, `ai/areas/GuillotineFortress/GuillotineFortress`, `ai/areas/GuillotineFortress/Spirit`, `ai/areas/HotSprings/HotSprings`, `ai/areas/HuntersVillage/Merlot/Merlot`, `ai/areas/KeucereusAllianceBase/Lekon/Lekon`, `ai/areas/KeucereusAllianceBase/Nottingale/Nottingale`, `ai/areas/PaganTemple/PaganKeys`, `ai/areas/PaganTemple/PaganTeleporters/PaganTeleporters`, `ai/areas/Parnassus/Fioren/Fioren`, `ai/areas/PlainsOfDion/PlainsOfDion`, `ai/areas/TowerOfInsolence/ToIVortex/ToIVortex`, `ai/areas/TownOfGiran/Alexandria/Alexandria`, `ai/areas/TownOfGoddard/Cerenas/Cerenas`.
- **15. Talking Island folk**: `ai/areas/GainakUnderground/TavernEmployee/TavernEmployee`, `ai/areas/KeucereusAllianceBase/El`, `ai/areas/KeucereusAllianceBase/Plenos`, `ai/areas/RuinsOfAgony/RoAGuard`, `ai/areas/RuinsOfDespair/RoDGuard`, `ai/areas/TalkingIsland/Apprentice/Apprentice`, `ai/areas/TalkingIsland/Banette`, `ai/areas/TalkingIsland/Bink`, `ai/areas/TalkingIsland/BoyAndGirl`, `ai/areas/TalkingIsland/Devno`, `ai/areas/TalkingIsland/DrillSergeant`, `ai/areas/TalkingIsland/Eleve`, `ai/areas/TalkingIsland/Gagabu`, `ai/areas/TalkingIsland/Galad`, `ai/areas/TalkingIsland/GiantSoldiers/GiantSoldiers`, `ai/areas/TalkingIsland/GuardSoldier`, `ai/areas/TalkingIsland/Hadel/Hadel`, `ai/areas/TalkingIsland/Handermonkey`, `ai/areas/TalkingIsland/Hera`, `ai/areas/TalkingIsland/Heymond`, `ai/areas/TalkingIsland/Holly`, `ai/areas/TalkingIsland/Karonf`, `ai/areas/TalkingIsland/Luderic`, `ai/areas/TalkingIsland/Lumi`, `ai/areas/TalkingIsland/Mahram`, `ai/areas/TalkingIsland/Mai`, `ai/areas/TalkingIsland/MarinSmith`, `ai/areas/TalkingIsland/Marsha`, `ai/areas/TalkingIsland/Milia`, `ai/areas/TalkingIsland/Morgan`, `ai/areas/TalkingIsland/Oris`, `ai/areas/TalkingIsland/Rubentis`, `ai/areas/TalkingIsland/Ruks`, `ai/areas/TalkingIsland/Sebion`, `ai/areas/TalkingIsland/Shannon`, `ai/areas/TalkingIsland/Sodian`, `ai/areas/TalkingIsland/Stiller`, `ai/areas/TalkingIsland/Theodore`, `ai/areas/TalkingIsland/TomaJunior`, `ai/areas/TalkingIsland/TrainingGolem`, `ai/areas/TalkingIsland/TrainningSoldier`, `ai/areas/TalkingIsland/Walkers/Allada`, `ai/areas/TalkingIsland/Walkers/Mei`, `ai/areas/TalkingIsland/Walkers/Remons`, `ai/areas/TalkingIsland/Walkers/Rinne`, `ai/areas/TalkingIsland/Walkers/Rotina`, `ai/areas/TalkingIsland/Walkers/Soros`, `ai/areas/TalkingIsland/Walkers/WalkerAI`, `ai/areas/TalkingIsland/YeSagiraGuards`, `ai/areas/WindmillHill/Commando`.
- **16. Monster behaviours, servitors, spawns, vehicles**: `ai/others/AltarOfEvil`, `ai/others/CrimsonHatuOtis`, `ai/others/DivineBeast`, `ai/others/FairyTrees`, `ai/others/FleeMonsters`, `ai/others/Gordon`, `ai/others/MonsterBook`, `ai/others/NonLethalableNpcs`, `ai/others/PolymorphingOnAttack`, `ai/others/PrisonGuards`, `ai/others/Scarecrow`, `ai/others/Servitors/ClanFlag`, `ai/others/Servitors/GateOfUnlimitedSummoning`, `ai/others/Servitors/SinEater`, `ai/others/Servitors/TreeOfLife`, `ai/others/Spawns/DayNightSpawns`, `ai/others/Spawns/NoRandomActivity`, `ai/others/SummonPc`, `ai/others/TimakOrcTroopLeader`, `ai/others/WarriorFishingBlock`, `vehicles/AirShipController`, `vehicles/AirShipGludioGracia/AirShipGludioGracia`, `vehicles/BoatGludinRune`, `vehicles/BoatInnadrilTour`, `vehicles/BoatRunePrimeval`, `vehicles/KeucereusNorthController/KeucereusNorthController`, `vehicles/KeucereusSouthController/KeucereusSouthController`, `vehicles/SoDController/SoDController`, `vehicles/SoIController/SoIController`.
- **17. Port first: the six missing scripts**: `ai/areas/Aden/Herphah/Herphah`, `ai/areas/Aden/Penny/Penny`, `ai/areas/Aden/Tarti/Tarti`, `ai/areas/GainakUnderground/GainakSiege`, `ai/areas/SeedOfHellfire/Zofan`, `ai/areas/Wastelands/Wastelands`.
