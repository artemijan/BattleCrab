# Parity audit 5: boss scripts (B)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/ai/bosses/`. Port = `crates/gameserver/src/scripts/`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Earlier fixes recorded in `docs/PLAN_SALVATION.md` (F218 Kimerian, F226 Tauti, F229 Istina, F231 Trasken, F239 Lindvior, F241 Ramona, F242 Kelbim, F243 Anais, F258 Limit Barrier) were taken as given and not redone.
Anakim, Lilith, Helios, Balok, Teredor and Tiat were audited before and are left out.

## 1. Anais (`Anais/Anais.java`, `anais.rs`)

1. **M: a ward struck down left its furnace lit for good.** Java `onKill` (registered for `GRAIL_WARD`) sets `_current` to display effect 2 and stops the ward's timers. The port registered no kill hook (`anais.rs`, `QuestScript` impl had only `attack_npcs`), so a ward killed before its burst left its furnace burning, and the next furnace still lit beside it. **F**: `kill_npcs` = `[WARD]`, `on_kill` cancels the ward's `GUARD_ATTACK` and `SUICIDE` timers and puts its furnace out (`anais.rs:76-88`); the ward now remembers its prey (`PREY`, `anais.rs:120`) so the timers can be found. Test `a_ward_struck_down_puts_out_its_furnace`.
2. **J: no player to send the ward after.** Java's `CHECK` dereferences `_nextTarget` without a null test when only summons attack, and throws. The port returns before the spawn (`anais.rs`, `CHECK`), so no ward comes; the furnace count is still spent. Left: it only matters while no player has hit him, and Java has no behaviour to match there.

## 2. Limit Barrier (`LimitBarrier.java`, `limit_barrier.rs`)

1. **V: a script Java switches off was on.** `LimitBarrier.java` carries `@Disabled`, so `ScriptExecutor.executeMainMethod` returns before `main` and the script never registers. F258 ported it and registered it (`scripts/mod.rs:1478`), so Orfen, Queen Ant, Core and the other 18 raid bosses of its list put up the barrier (32203) at 90/60/30%, shouted 1083481, and healed to full when fewer than 500 blows broke it. None of that happens in Java. **F**: the script is removed and unregistered; `limit_barrier.rs` keeps only `SeeThroughSilentMove`. Test `six_hundred_blows_bring_the_barrier_down` is replaced by `no_raid_boss_puts_up_the_limit_barrier` (`last_gates_tests.rs`). This reverses F258's barrier on purpose; if the barrier was wanted as a custom feature it should come back behind a config switch.

## 3. Lindvior (`Lindvior/Lindvior.java`, `LindviorBoss.java`, `KatoSicanus.java`, `LindviorHerald.java`, `Vortex.java`; `lindvior.rs`)

1. **J: the big whirlwind's heal.** Java `Vortex` sets HP to 20% of max for anyone it catches, healing whoever had less. The port takes the lower of the two (F239). Kept.
2. **J: `lindvior4` deletes a small whirlwind only when `_vortex` happens to be one**, and `lindvior5` runs `clean` after ten minutes, ending the brood mid-fight. The port's stages (F239) follow the health marks instead; the ten-minute `clean` is not ported. Left: Java's own timing quirk, replaced by F239's design.

## 4. Octavis and Lydia (`Octavis.java`, `octavis_warzone.rs`)

1. **J: `MINION_CALL` measures `npc.calculateDistance3D(npc)`**, always 0, so it calls minions whatever the distance. The port measures to the most hated player. Kept.
2. **M: `ATTACK_TIMER` range test is 3D in the port, 2D in Java.** Inside the flat warzone floor the two agree. Left.

## 5. Istina and Rumiese (`Istina.java`, `istina_cavern.rs`)

1. **J: `LOW_ERUPTION` sorts by a comparator that never returns 0 or a consistent order.** The port picks the nearest player. Kept (F229).
2. **M: the port's `battleTeleport` answers only while the fight is on.** Java teleports in any status; outside the fight the instance has nobody to send. Left.

## 6. Spezion (`Spezion.java`, `SpezionCannon` part; `spezion_cannons.rs`)

1. **J: `LIGHT_CHECK` would transform a dead cannon's corpse.** The port skips the dead. Kept.

## 7. Freya (`IceQueensCastle`, `IceQueensCastleBattle`, `FreyasSteward`, `Jinia`, `Sirra`)

1. **M: `ATTACK_KNIGHT` in IceQueensCastle.** Java adds hate and sets the attack intention; the port adds hate only (`ice_queens_castle.rs`), and the knight's own AI turns to the top of its hate list on its next think. Left: the same knight attacks the same player a tick later.

## Compared and found matching

- **Queen Shyeed** (`QueenShyeed.java`, `queen_shyeed.rs`): spawn, respawn, the cry and blessing zones; the port clears the blessing zone on leave, which Java leaves as it was and nobody can tell apart.
- **Tauti** (`tauti_warzone.rs`), with F226's choices kept.
- **Kelbim** (`kelbim.rs`), F242 kept; the port's ten-second watch against Java's minute only shortens the wait to empty the place.
- **Kimerian** (`kimerian.rs`), F218 kept; Java's repeating `KIMERIAN_INVUL_END` and the port's one-shot timer do the same.
- **Ramona** (`ramona.rs`), F241 kept (Napalm Death 16643 against Hyper Mega Telekinesis 16646).
- **Trasken and Daichir** (`trasken.rs`), as reworked by F231.
- **Lindvior**: Kato Sicanus, the herald, the whirlwinds, `LindviorBoss`'s blow tables, the generators, their charging, the scales by stage, the fall and the end of the fight.
- **Octavis' warzone** apart from the two items above, Lydia included.
- **Istina's cavern** apart from the two items above, Rumiese included.
- **Spezion's cannons and `PresentSpezion`.**
- **Freya**: `FreyasSteward`, Jinia, Sirra, `IceQueensCastle` and `IceQueensCastleBattle` (Glakias' cancel below 2%, the glaciers' Cold Mana Fragment: it is a `SELF` skill, so Java's `player` is null and the breath goes after a random player, as in the port).

## Not reached

- Lindvior's ten-minute `_collapseTask` after `lindvior5`, beyond what item 3.2 says.
- Grand-boss respawn bookkeeping on kill (`GrandBossManager` status and `respawn_time`) was not traced per boss; it runs through `grand_boss.rs`, audited with the framework.
