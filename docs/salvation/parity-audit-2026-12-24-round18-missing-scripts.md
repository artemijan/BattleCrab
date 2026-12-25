# Parity audit 18: the six "missing" area scripts (scripts batch 17)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/ai/areas/`: `Aden/Herphah/Herphah.java` (+ `34362*.html`), `Aden/Penny/Penny.java` (+ `34413.html`), `Aden/Tarti/Tarti.java` (+ `34360.html`), `GainakUnderground/GainakSiege.java`, `SeedOfHellfire/Zofan.java`, `Wastelands/Wastelands.java`, with the parts of `model/zone/type/{SiegeZone,PeaceZone}.java`, `model/zone/ZoneType.java` (`isAffected`, `setEnabled`), `model/actor/Npc.java` (`broadcastSay` overloads, `getParameters`, `onRespawn`) and `zones/{custom_script,peace}.xml` they lean on. Port = `crates/gameserver/src`: `scripts/{area_npcs,gainak_siege,zofan,wastelands}.rs`, `game_loop/space/zones.rs`, `game_loop/npc/say.rs`, `game_loop/quests/ctx_npc.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

The batch was listed as "port first: the six missing scripts", but all six had been ported in round 7 (`round7_area_scripts_tests.rs`); the coverage rows already said so. This pass is therefore the audit of those ports. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round18_missing_scripts_tests.rs`.

## 1. Herphah, Penny, Tarti (Aden)

Java `Aden/{Herphah,Penny,Tarti}` vs `scripts/ai/areas/area_npcs.rs` (`AREA_NPCS` entries).

1. Compared and matching: Herphah's first page `34362.html` with no voice (Java's `PlaySound` is commented out), its ten pages `34362-01..10.html` and nothing else; Tarti's and Penny's `PlaySound(3, …)` greeting, one of three by `getRandom(3)`, sent to the talker only, then `34360.html` / `34413.html`; Penny's `medal` / `grand_medal` events returning nothing, as in Java; Tarti having no talk id. The html is the datapack's own.

## 2. GainakSiege

Java `GainakUnderground/GainakSiege.java`, `SiegeZone.java`, `PeaceZone.java`, `ZoneType.java` vs `scripts/ai/areas/gainak_underground/gainak_siege.rs`, `game_loop/space/zones.rs`.

1. **V: Gainak's war did not reach summons and NPCs.** Players carry cached zone flags, to which `apply_war` adds the battlefield's `PVP`/`SIEGE` and from which it takes the disabled town's `PEACE`. A summon or an NPC has no cached flags and is asked through `zones::in_zone(kind)`, which read the raw geometry: a pet in Gainak's town at war still stood in a peace zone (so `is_inside_peace_zone` refused fights involving it), and anything on the battlefield counted as inside a `SIEGE` zone even at peace (Gainak's castle-less zone was not filtered, unlike `mask_at`). Java's `SiegeZone.onEnter` sets the flags on every creature while active, and the disabled `PeaceZone` holds nobody. **F** `in_zone` answers `Peace`/`Pvp`/`Siege` from `mask_at` plus `apply_war`. Test `gainaks_war_reaches_npcs_and_summons_too`.
2. **M: a logout on the battlefield at war stayed there.** `Player.deleteMe` → `SiegeZone.onPlayerLogoutInside`: `getClanId() != siegableId` (-1 for Gainak's zone, never equal) → `teleToLocation(TOWN)`. The port's `on_player_logout_inside` only looked at castle and fortress sieges. Java has no active check, so it would send everyone off the battlefield at any time; the port's earlier fix of the same method reads it as "only while the siege runs" (J, fixed there), and Gainak now follows that reading. **F** `on_player_logout_inside` stores a player on Gainak's battlefield at war in town (`gainak_siege::on_battlefield_at_war`, also used by `on_player_death`). Test `a_logout_on_gainaks_battlefield_at_war_is_stored_in_town`.
3. **J: no war light for whoever walks into the town during the war.** The script registers `onEnterZone` for the town too, but a disabled zone adds nobody (`ZoneType.isAffected` checks `isEnabled()`), so the town's `onEnterZone` never fires while the war is on, and only those already inside at the start see `OnEventTrigger(20140700)`. **F** (J, fixed; already so since round 7) the port shows it on entry. The module comment said Java's town peace came back at the next zone check; that was wrong (`isAffected` refuses them) and is corrected. The outcome, no peace in the town for the whole war, was already right.
4. Compared and matching: the first timer and every peace at `getRandom(120, 180)` minutes (both ends inclusive), the war at 30; three assassins (random of 19471–19473, random offset, 30 min) at the three points; the town's `OnEventTrigger` and the `GAINAK_IN_WAR` 1600063 / `GAINAK_IN_PEACE` 1600066 top-centre 5 s banners with effect; the siege zone's `updateZoneStatusForCharactersInside` (combat-zone messages, mount rules with no castle lord, and at the end "left a combat zone" without a PvP flag); `onExit` while active (message, PvP flag); an assassin killed on the active battlefield coming back where it fell a minute later (unconditionally, as Java's `ThreadPool` task); the PvP kill for a player killing a player on the battlefield at war; `AnnounceGainakSiege = False`.
5. **M: `NO_SUMMON_FRIEND` on the battlefield ("FIXME: Custom ?").** Left: as round 7 recorded, that zone kind is asked of the geometry, not a flag; Gainak's castle-less zone adds none.

## 3. Zofan

Java `SeedOfHellfire/Zofan.java` vs `scripts/ai/areas/seed_of_hellfire/zofan.rs`.

1. Compared and matching: outside instances and with a spawn, unless `i_childrengarden_guard`, each of the nine `i_adult1_sil … i_child6_sil` parameters present adds that minion. `Npc.getParameters()` merges template and spawn-line parameters; the five Zofan templates carry none of these, so reading the spawn line's parameters gives the same answer, and a minion or script-placed Zofan (no line) brings nobody, as in Java.

## 4. Wastelands

Java `Wastelands/Wastelands.java`, `Npc.broadcastSay` vs `scripts/ai/areas/wastelands.rs`, `game_loop/npc/say.rs`.

1. **M: the commander's shout carried 1250.** `SOCIAL_SHOW` calls `broadcastSay(NPC_GENERAL, GUARD_SHOUT[…], 1000)`, the radius overload (`toKnownPlayersInRadius(…, 1000)`); the port used the plain `NPC_GENERAL` say (1250). **F** `say::npc_say_within`; the plain `NPC_GENERAL` path shares its delivery (`send_within`). Test `the_wastelands_commanders_shout_carries_a_thousand`.
2. **J: Joel and Schuazen cry the other's monster.** Joel (against Kanilov) says "Regenerator Poslof appeared again" and Schuazen the reverse. **F** (J, fixed in round 7) each names his own.
3. **J: the attack loop's `return` does not break `forEachVisibleObjectInRange`.** The guard is set on every matching monster in turn and ends on the last. **F** (J, fixed in round 7) he goes for the one found.
4. **M: a corpse counts as "near" in Java.** `START_ATTACK`, `onSpawn` and the kill/death sweeps use `getVisibleObjectsInRange`, which includes corpses not yet decayed; with only a corpse in range Java gives a guard an attack desire on it and stops looking. Left as the port has it since round 7: corpses are skipped, so the guard keeps looking every 5 s until a living one comes (the deletes on Poslof's and Sakum's death lose nothing, a corpse decays anyway).
5. Compared and matching: the ids (Attack! 1811168, Follow me! 1811169, Kanilov 1033804, Poslof 1033814, How dare you! Attack! 1811780); the commander's 13 s repeating salute and the guards' 2.5–3.5 s replies within 500; `setRandomAnimation(false)` on the commander, guards and decoration; the guards' invulnerability (not the commandos'), Schuazen's decoration made invulnerable, the decoration spawned at each Poslof spawn and deleted at its death; `onCreatureSee` (a player, not already attacking, 250 ms); Sakum's waves (count from 0, four commandos then two captains by turns, the 1.5 s blow exchange with the captain's cry, guarded by both being alive); the commandos deleted at Sakum's death. Npc variables are cleared on respawn in Java (`Npc.onRespawn`), as the port's fresh object starts.

## Left

- **M** GainakSiege: `NO_SUMMON_FRIEND` on the battlefield while active (Java's own "FIXME: Custom ?"); the port has no flag for it (§2.5).
- **M** Wastelands: corpses are not "near" (a guard keeps looking every 5 s instead of fixing on a corpse) — kept as the sensible reading (§4.4).
