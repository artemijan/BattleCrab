# Parity audit 19: outposts, camps, wild areas, scenes (scripts batch 10)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/ai/areas/`: `KetraOrcOutpust/KetraOrcSupport/KetraOrcSupport`, `VarkaSilenosBarracks/VarkaSilenosSupport/VarkaSilenosSupport`, `SelMahumTrainingGrounds/{SelMahumDrill,SelMahumSquad}`, `RaidersCrossroads/Kaysen/Kaysen`, `RaidersCrossroads/NervasTemporaryPrison/NervasTemporaryPrison`, `StakatoNest/StakatoNest`, `SilentValley/SilentValley`, `PlainsOfLizardman/PlainsOfLizardman`, `IsleOfSouls/HillsOfGold`, `OrbisTemple/OrbisTempleStatues`, `Aden/CemeteryMonsters`, `GardenOfSpirits/{GardenOfSpirits,Isabella}`, `KeucereusAllianceBase/{GeneralDilios,LindviorScene}`, `Rune/AltarOfSacrifice/AltarOfSacrifice`, `WharfGludioAirships/ZealotOfShilen/ZealotOfShilen`, `PrimevalIsle/PrimevalIsle`, `PrimevalIsle/ElrokiTeleporters/ElrokiTeleporters` (20 units, 3,462 lines without licence and imports). Port = `crates/gameserver/src/scripts/`: `orc_outposts.rs`, `sel_mahum.rs`, `nerva_prison.rs`, `wild_areas.rs`, `area_scenes.rs`, `primeval_isle.rs`, `elroki_teleporters.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The port-time review of these scripts is F256 (and F271 for the Sel Mahum cook, F257 for the Lindvior scene) in `PLAN_SALVATION.md`; this pass compared every handler again. Line numbers are not given; the port files are short. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_outposts_wild_areas_tests.rs`; every roll they depend on is pinned with `force_rolls`.

## 1. Ketra and Varka support

Java `KetraOrcSupport`, `VarkaSilenosSupport` vs `orc_outposts.rs`.

1. Compared and matching: the alliance level from the five marks (Varka's negative levels map one to one), every first-talk page by level, the eight buffs and their prices (Buffalo Horn 7186 / Nepenthes Seed 7187), the full heal after a buff, the "not enough" page, the gatekeeper's `TELEPORT` (lists `list1`/`list2` of `teleporters/others/{Ketra,Varka}.xml` at levels 4 and 5, F256).
2. M: the port registers all seven NPCs as talk NPCs, Java three. Left: a talk on the others has no page in either.

## 2. Sel Mahum Training Grounds

Java `SelMahumDrill`, `SelMahumSquad` vs `sel_mahum.rs`.

1. Compared and matching (drill): the sergeant's 15 s gesture (`getRandom(6)`, four of six pass on the drill to the soldiers of his spawn within 1500), the four drills with their wrong-handed variant (1 in 18 soldiers), repeat counts and intervals, the soldiers' "ATTACKED" call (1 in 10) heard by the chiefs of the spawn within 1000, the chief's death (1 in 4 says a line, aggro cleared, core AI off, a run of ±800, 5 s), the two-minute line-up of the `smtg_drill_group` soldiers. NpcString ids checked (1801112–1801119).
2. Compared and matching (squad): the fire's 30–35 s beat with the night odds, the cook's arrival (one cauldron per fire, F256), the dinner call, the leaders' run to a point 100–200 from the fire, the arrival 3 s later (the full spell when dining, F256), the five-minute end of the signs, `handlePreAttackMotion` on a blow or a faction call, the cauldron's soup failure cast (6688), the cook's reward and its one-minute window, F271's porridge.
3. M: the fire read the wall clock for night. **F** it reads `world.now_millis()` (the same clock in play, pinnable in tests).
4. M: Java's `SCE_CAMPFIRE_END` sends every non-fighting leader within 600 home and re-arms him, at the fire or not, and leaves the sleep/eat sign up until its five-minute timer. The port sends home only those at the fire and takes the sign down with them. Left: kept; Java's version walks every random-walking leader near a fire back to his spawn each time it goes out, which reads as a missing `i_ai0` test.
5. M: `SCE_SOUP_FAILURE` stores `FULL_BARREL_REWARDING_PLAYER` on the leaders. Left: Java's own TODO, no reader.
6. M: a soldier takes the chief's drill index only once he is at ease (Java: on receipt). Left: no visible effect; a drill's repeats end long before the next 15 s gesture.

## 3. Nerva's prisons and Kaysen

Java `Kaysen`, `NervasTemporaryPrison` vs `nerva_prison.rs`.

1. Compared and matching: the eight prisons and eight Kaysens at boot, the doors closed at a prison's spawn and opened by the key (36665) with Kaysen's line, the prison's hour away, Kaysen's 10–15 s call while a door is shut (F256: he keeps calling after a re-shut), the 10% reward (1,000,000 adena) or the Nerva Kaiser (23329, 3 min), Kaysen's hour away, the kill's extra XP (`1e9 / diff` above 9 levels, nothing at 9 below) and its screen message. NpcString ids checked.
2. Kept from F256: `KAYSEN_OKAY` is refused while the prison stands (Java answered a hand-made bypass through the bars).

## 4. The wild areas

Java `StakatoNest`, `SilentValley`, `PlainsOfLizardman`, `HillsOfGold`, `OrbisTempleStatues`, `CemeteryMonsters` vs `wild_areas.rs`.

1. Compared and matching: the Stakato leader's devour (10%, under 30%, a minion above 30%), the nurse's and male's three avengers, the baby's and female's 5 s change (the leader respawns by its line), the cocoon's chief, the chief's cocoons (1500 range, F256); the Silent Valley chest, its curse and 5% break, the guards' Blaze, the 2 in 1000 treasure party, the 5-minute chest and the minute's grace of the guards; the lizardmen's gift table (every arm and chance), the plants, the summoner's hex, the fantasy mushroom; the Yin fragment's four elite guards, the spiculas' golem hunt, the golems' sign; the Orbis statues' wake, weapons, spawn and despawn skills; the Cemetery's 34 lines (every id checked), the quartermasters' XP (F256 J) and the magician's six raiders.
2. M: a summon seen by a Silent Valley guard or monster was ignored. Java's `onCreatureSee` takes any playable, acts on its owner, and looks for the treasure curse on the one seen. **F** `on_creature_see` resolves a summon's owner (`servitor::owner_of`) and checks the curse on the creature itself.
3. M: the Tanta guard (1 in 1000) appeared beside the dead lizardman; Java's `addSpawn(TANTA_GUARD, npc)` puts it on the spot. **F**. Test `the_tanta_guard_comes_on_the_spot`.
4. M: the Stakato chief hatched from a cocoon faces the cocoon's heading (Java: towards the caster); the Yin fragment's guards do not take the attacker's heading + 32500. Left: cosmetic, the attack turns them at once.
5. M: `OrbisTempleStatues.onSpawn` stops a leftover despawn effect. Left: every spawn is a fresh object in the port; there is none.

## 5. The Garden of Spirits

Java `GardenOfSpirits`, `Isabella` vs `area_scenes.rs`.

1. Compared and matching: the eight portal zones and where they lead.
2. V: **Isabella was not ported** (the census put it in `area_scenes.rs`; no code held her ids). Croamis (23563) never stood at her door, the hall's doors (18200001/2) never shut or opened, and she never called her guard. **F** `area_scenes::Isabella`: at her spawn Croamis comes to his post (no random walk, the doors shut); his death opens them; at 80%, 50% and 10% of her health (one mark per blow, Java's ladder) she calls three Croa and three Amis (26132/26133, five minutes, the last a little off the spot) on the striker, 0.5 s on; her death takes every living Croa and Amis within 1500. Test `isabella_calls_her_guard_three_times`.

## 6. The scenes

Java `GeneralDilios`, `LindviorScene`, `AltarOfSacrifice`, `ZealotOfShilen` vs `area_scenes.rs`.

1. Compared and matching: Dilios' six "Stabbing three times!" minutes with the guards' three thrusts, then a shout from the three live lines; the altar's thirteen lines on their delays, looping every 135 s once a player is seen; the wharf patrol's ten-second hunt for the nearest monster, invulnerable and staying put, and its pages; the Lindvior scene's three shouts and the movie for those within 4000 of the camera (F257 fixed the Saturday date).
2. M: the general's lines are Java's three live ones (the four commented out in Java stay out).

## 7. Primeval Isle

Java `PrimevalIsle`, `ElrokiTeleporters` vs `primeval_isle.rs`, `elroki_teleporters.rs`.

1. V: **the Elroki ferry never answered its button.** The pages send `Script ElrokiTeleporters TELEPORT` (Java `onEvent`); the port acted on a bare talk only, and to the landing points of an older chronicle ((4990, −1879), (7557, −5513)). **F** the ferry answers `TELEPORT`, refuses a player in combat with the `-no` page, and lands at Salvation's (5361, −2638, −3176) and (7327, −5501, −3232). `area_scripts_tests.rs`' `elroki_teleporter_refuses_combat_then_ferries` now presses the button and expects the new point. Test `gariachin_ferries_on_the_button`.
2. V: **`onKill` was not ported**: no Deinonychus Mesozoic Stone (14828) ever dropped. **F** Sailren always gives it (to a random member of the killer's party), an Ancient Egg and an Ornithomimus that fled 3% (a Deinonychus and an Ornithomimus that did not, never); with the inventory at most 80% full the stone is given, used at once when no pet is out, and "Life Stone from the Beginning acquired" shown, else the "more than 80%" message. Test `an_egg_leaves_the_stone_of_the_beginning`.
3. V: the dinosaurs' `onSpawn` (`SELFBUFF_USED` 0, `SKILL_MULTIPLER` 1) was not ported, so the `ag_type` 1 on-sight specials multiplied their chance by 0 until the first blow (the port's comment called it Java's behaviour). **F**. Test `a_dinosaur_spawns_with_its_multiplier`.
4. M: the Tyrannosaurus's hunt had no end. Java's `onSpellFinished` for Presentation - Tyranno (6172) kills the prey and, 4 s on, casts Invincible (5225), applying it again 30 s later. **F**. Test `the_tyrannosaurus_finishes_its_hunt`.
5. M: `CollectGhost`: a Tyrannosaurus whose parameters ask for it (22216, 180 min) goes away when left alone that long, re-checking every 30 min while it fights. Not ported. **F**.
6. M: the egg's call reached every NPC in the world within 500 (2D, a scan of all NPCs). Java asks the visible `Attackable`s within 500. **F** `visible_npcs(…, 500)` filtered to the attackable classes.
7. M: the Trex's ranged-or-melee split (`calculateDistance(…, true, false) > 100`) and `TREX_ATTACK`'s `isInsideRadius3D(800)` are 3D; the port measured 2D. **F**.
8. M: Java gates each of the Trex's special rolls on `!isSkillDisabled` first, so a skill on reuse costs no roll. Left: only the order of the random draws differs; the cast itself still waits out the reuse.
9. M: the fleeing herd's 3000-unit run goes through `GeoEngine.getValidLocation`; the port moves straight and lets the movement code's pathing stop it at a wall. Left: same end in open ground.
10. Compared and matching: the Sprigants' 15 s traps, the egg's 80%/coin-flip call, the Trex's aggro-range pause and `TREX_ATTACK`, the Berserk ladder (with Java's unreachable `< 30` arm), the dinosaurs' `onAttack` HP bands, self range buff and specials, the herd's flight from a player, the Trex's hunt on sight.

## Left

- Sel Mahum: `SCE_CAMPFIRE_END` sends home only the leaders at the fire and takes their sign down (Java: every non-fighting leader within 600, sign kept for five minutes) — read as Java's missing test (§2.4).
- Sel Mahum: `FULL_BARREL_REWARDING_PLAYER` (Java TODO, no reader) (§2.5); a soldier takes the drill index only when at ease (§2.6).
- Outposts: all seven NPCs registered for talk (Java three), no visible effect (§1.2).
- Stakato chief's and Spicula elite guards' spawn headings (§4.4); Orbis spawn's `stopSkillEffects` (§4.5).
- Primeval Isle: the Trex's special rolls are drawn even when the skill is on reuse (§7.8); the herd's flight point is not geo-validated (§7.9).
