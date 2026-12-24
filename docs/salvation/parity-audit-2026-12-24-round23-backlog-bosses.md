# Parity audit 23: backlog, bosses and instances

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (read with `git show`). Read for this pass: `ai/bosses/{Baium,Sailren,Anais,Lindvior,Octavis,Istina,Venom,Balok}`, `instances/{CavernOfThePirateCaptain,IceQueensCastle,IceQueensCastleBattle,CastleDungeon,FortressDungeon,ChambersOfDelusion,AshenShadowRevolutionaries,BalokWarzone}`, `ai/areas/{GainakSiege,LairOfAntharas,TalkingIsland,PrimevalIsle,Apherus,ForgeOfTheGods,Eilhalder}`, `ai/others/AntharasNest` (Balthus), `events/{CeremonyOfChaos,TvT}`, `ai/others/DayNightSpawns`, `ai/others/HandysBlockChecker`, `model/actor/instance/Doppelganger`, `model/cubic/Cubic`, `model/actor/holders/player/Duel`, `model/instancezone/Instance`, `model/actor/Player.setTarget`, `AutoPlayTaskManager`, `managers/BoatManager`, `zones/olympiad_stadium.xml`.
Port files changed: `game_loop/npc/bosses/{baium,sailren}.rs`, `scripts/{cavern_of_the_pirate_captain,octavis_warzone,istina_cavern,ice_queens_castle,ice_queens_castle_battle,anais,castle_dungeon,fortress_dungeon,gainak_siege,venom,balok_warzone,area_monsters,talking_island_folk,antharas_nest,forge_of_the_gods,handys_block_checker,chamber_of_delusion,ashen_shadow_revolutionaries,primeval_isle}.rs`, `game_loop/space/{instances,zones,visibility,boats}.rs`, `game_loop/quests/{ctx_instance,ctx_ai,ctx_npc}.rs`, `game_loop/servitor/lifetime.rs`, `game_loop/events/{ceremony_of_chaos,tvt}.rs`, `scheduler.rs`, `game_loop/npc/{mod,spawn_scripts,area}.rs`, `game_loop/combat/{target,duel}.rs`, `game_loop/admin/shift_click.rs`, `game_loop/automation/use_items.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass; **C** = compared, nothing to change; otherwise "Left:" with the reason.

Built with `cargo check` and `cargo clippy -p gameserver --all-targets`; tests not run (the main agent runs them after the merge). New tests: `game_loop/tests/round23_backlog_bosses_tests.rs`. `duel_tests::a_party_duel_fights_in_an_instance_and_returns_everyone` now forces the two new spot rolls.

## Entries

1. **M** Start-of-siege teleport and zone revalidation PvP flags. Left: not traced this pass; it needs the siege start order and zone revalidation (`siege` start path and `zones.rs`) checked together, which is outside this slice's script files.
2. **M** Chamberlain door/trap prices, function rental, mass gatekeeper, siege RelationChanged bits. Left: a residence/network comparison of its own (chamberlain bypasses, `RelationChanged` bit layout); not reached.
3. **M** Baium fallback player. Java `getRandomPlayer` falls back on the first player its zone scan yields; the port took the nearest. **F** `player_in_range(…, nearest)`: the lair fallback takes the first player of the scan, the archangel stays nearest. Order of "first" is the ECS scan order, Java's is a map's order — neither is defined.
4. **M** Zaken `call`. **F** the crew's attack desire no longer checks the player is still in the instance (Java `addAttackPlayerDesire` unconditional).
5. **M** Octavis ATTACK_TIMER. **F** 2D distance (`distance_2d < 1000`), as Java's `calculateDistance2D`.
6. **M** Istina battleTeleport. **F** answers in any status.
7. **M** Freya ATTACK_KNIGHT. **F** each soldier gets the attack intention on the knight (`npc_attack_desire`) and then the 999 999 hate.
8. **M** Grand boss respawn bookkeeping. Left: a boss-by-boss trace of `GrandBossManager` status/respawn writes across 12 bosses; not reached this pass.
9. **M** Seven Signs/Freya instance templates' spawn lists and doors. Left: a datapack comparison of the template XMLs against the generated tables; not reached.
10. **M** Ice Queen's Castle fights audit. Partly: ATTACK_KNIGHT (§7) and the movie range (§14) fixed. Left: the rest of `IceQueensCastleBattle`, `FreyasSteward`, `Sirra` not audited line by line.
11. **J** Sailren kill outside the zone. **F** (J, fixed): every wave kill counts; the doc on `on_wave_kill` says so.
12. **J** Anais CHECK with only summons attacking. **F** (J, fixed): when no prey is found the furnace count is given back, so the mark relights it.
13. **J** Lindvior `clean`/_collapseTask and `lindvior4`. **C**: Java's `_vortex` is never assigned, so the lindvior4 deletion is dead code; the ten-minute `_collapseTask` is cancelled by `onEnterZone` (any creature, and the big vortex spawns a second later), so it never fires in play. F239's stages kept.
14. **M** Freya movie group. **F** players visible within 8000 of the controller (`visible_players`), Java's `getVisibleObjectsInRange`.
15. **M** `Doppelganger.onTeleported`, `Cubic.onTeleported`. **F** a teleported doppelganger is deleted (`relocate_npc` → `doppelganger::remove`). `Cubic.onTeleported` is empty in Java: **C**.
16. **M** `Instance.spawnGroup` result; instance listeners. **F** `spawn_group` returns every NPC of the group's lines (`group_npcs`, shared with `despawn_group`), earlier spawns and corpses included. Listeners: **C**, they live in each script's call sites (audited with the scripts).
17. **J** Rune harbor dock lock. **C**: the busy-dock wait is ported (`wait_off_busy_harbor`) and both Rune routes have their busy lines; the module doc on `boats.rs` records it (J, fixed).
18. **M** `Castle.removeOwner` through clan dissolution. Left: belongs to the castles/clans pass; not reached.
19. **M** Duel arena close and spawns. **F** the arena instance is destroyed as the party duel is decided (5 s before the teleport home), and each team lands on a random spot of its half of the arena zone's spawn list (`DUEL_SPAWNS`, from `olympiad_stadium.xml`). J, fixed: Java's `Rnd.get(size/2, size)` includes `size`, an out-of-range index one time in four. Test `a_party_duel_spawns_in_each_half_and_closes_its_arena_when_decided`.
20. **M** Balok kill. **F** `removeNpcs`: a 0 ms timer removes the instance's NPCs on Balok's death.
21. **M** Toyron / dungeon conditions. Toyron: **C**, Java's `getPlayerInstance(player, true)` is `containsPlayer`, the port's `instance_of`. Dungeons: **F** castle and fortress dungeons check the template's conditions first (`instance_template_conditions_pass`), then the script's own.
22. **M** Gainak NO_SUMMON_FRIEND. **F** `in_no_summon_friend` also holds on the battlefield while the siege is on.
23. **M** Venom gatekeeper. **F** (J: fix): a gatekeeper spawning while Venom is dead is deleted on the next tick; his spawn line brings him back and he goes again until Venom lives.
24. **M** Lair of Antharas heading; Theorn's first call. **F** both: guards/mages keep their spawn heading and turn back to it at home (outside a fight); Theorn speaks 3 s after spawn, then every (60 + 0..9) × 3 s.
25. **M** Balthus companions' opening; Stig in status 1. **F** Kayleen, Elias, Ultrian, Narita open with the blow at `first`, then fight on their period; Stig takes the attack intention on the dragon that hit him in status 1.
26. **M** CoC servitors / "0 sec"; TvT stale timers. **F** waiting-room servitors are hidden from others until the fight starts; the "0 sec" line is sent; a stopped TvT cancels all its phase timers (`Scheduler::cancel_where`). Test `a_stopped_tvt_leaves_no_phase_timer_behind`.
27. **M** PrisonGuards CHECK_HOME; ferry "under way" while waiting. Left: the port raises an NPC's attack stance only on swings, and the guards mostly cast, so reading the stance would send them home mid-fight; the ferry's voyage shouts are gated on `moving`, so marking it stopped would drop them.
28. **M** DayNightSpawns respawn; `npc_stay_put`/`npc_set_random_walking`. **F** a despawned group's pending respawns are cancelled; both helpers read `random_animation_enabled` with the template's default when no `SpawnActivity` exists yet.
29. **M** Airship helm and packets. Left: a network comparison (`MoveToLocationAirShip`, `AirshipAction`, fuel), not reached.
30. **M** Apherus summon; Eilhalder `isInCombat`; Rooney's teleport. **F** Eilhalder reads the attack stance; Rooney's teleport forgets every seen creature. Left: Apherus — zone script hooks are revalidated for players only (shared `zones.rs` engine).
31. **M** `set_target`, decoy click, mercenary ticket. **F** an unchanged target still sends `ValidateLocation`; a click on a decoy is a plain `setTarget`; shift-click retarget goes through `set_target`. Left: the mercenary ticket — the port's target cannot hold a ground item and there is no player-idle helper.
32. **M** AutoPlay `.playskills`. **F** transient clan skills are listed; learned skills sharing id/level with a worn item's skill are struck. Kept: order by id (Java's map order is undefined). Ensoul/augment strikes have nothing to strike (not in the book).
33. **M** SoA ways; Q454 soldier. Left: the ways — players-only zone hooks (as §30). Q454: **C**, Java's FOLLOW sets both target and follow.
34. **M** Handy's Block Checker disabled. **F** with the event off the managers show their default chat window.
35. **M** Chambers chests' call; Ashen Shadow exit. **F** the call reaches chests within 2000 (`visible_npcs`) and the chest itself; leaving Gludin's zone teleports at once (next tick), the dead too.
36. **M** Sel Mahum campfire end / drill index. Left: not reached.
37. **M** Outposts registration, headings, Orbis `stopSkillEffects`. **C** for registration (no page on the extra four in either); headings and Orbis Left as before (cosmetic; every port spawn is a fresh object).
38. **M** Primeval Isle. **F** the Trex's specials roll only when the skill is off reuse (`npc_skill_disabled`); the herd's flight point goes through `getValidLocation`.
39. **M** Pailaka Rune Castle waves; Disciples' busy caster. Left: not reached.
40. **M** Memory of Disaster, Mystic Tavern, Story of Freya Knights, Story of Tauti. Left: not reached.

## Left

- Siege start teleport vs zone PvP flag (§1); chamberlain prices/functions/mass gatekeeper/RelationChanged (§2).
- Grand boss respawn bookkeeping (§8); Seven Signs/Freya templates (§9); the rest of the Ice Queen's Castle fights (§10).
- `Castle.removeOwner` through clan dissolution (§18).
- PrisonGuards stance and the waiting ferry (§27); airship packets (§29).
- Apherus summon and SoA ways: players-only zone hooks (§30, §33); mercenary ticket target (§31).
- Sel Mahum (§36); Outposts headings and Orbis (§37); Pailaka Rune Castle and Disciples (§39); Memory of Disaster, Mystic Tavern, Story of Freya, Story of Tauti (§40).
- Performance: `Scheduler::cancel_where` rebuilds the heap (O(queue)) on a TvT stop, on each DayNight phase change that despawns groups, and on each `despawn_group` call (Arcan, megaliths, Harnak, admin). The Venom gatekeeper respawns and is deleted every 60 s while Venom is dead.
