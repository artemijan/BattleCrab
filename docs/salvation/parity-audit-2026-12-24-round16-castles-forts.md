# Parity audit 16: castles and fortresses, the rest (core-model batch 18)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `siege/{Castle,Fort,FortSiege,FortUpdater,SiegeClan,TowerSpawn}.java`, `actor/Tower.java`, `actor/instance/{Artefact,Doorman,FortDoorman,FortLogistics,FortCommander,Defender,SiegeFlag}.java`, `actor/tasks/player/FameTask.java`, with the callers they lean on (`AbstractResidence.give/removeResidentialSkills`, `EnterWorld`'s residence skills, `CommonSkill`, `DoorStat.getMaxHp`, `FortSiegeManager`'s commander and flag tables). Port = `crates/gameserver/src`: `game_loop/siege/{treasury,battlefield,doors,capture,side,mod}.rs`, `game_loop/fort/{mod,owner,npcs,console}.rs`, `game_loop/clans/clan_skills.rs`, `game_loop/combat/{target,damage}.rs`, `game_loop/npc/{mod,ai/perception}.rs`, `model/{npc,siege,fort}.rs`, `data/{fort_data,siege_data}.rs`, `db/`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_castles_forts_tests.rs`. `CastleManager`, `FortManager` and `SiegeManager` were audited in round 15 (`parity-audit-2026-12-24-round15-residences-minigames-seasonal.md`) and were not redone; the fortress foreman NPC (`actor/instance/FortManager.java`) was not part of this batch's units.

## 1. Castle: residential skills, taxes, treasury

Java `Castle.{giveResidentialSkills,removeResidentialSkills,addToTreasury,addToTreasuryNoTax,getTaxPercent,setOwner,removeOwner,setSide,spawnSideNpcs,setShowNpcCrest,setTicketBuyCount}` vs `game_loop/clans/clan_skills.rs`, `game_loop/siege/{treasury,capture,side}.rs`.

1. **V: castle owners never got the side titles.** `Castle.giveResidentialSkills` adds, after the residence's own skills, Knight of Splendor (32117) and Protection of Light (32119) to the leader and Elite members (`pledgeType` 100), Protection of Light alone to everyone else; a Dark castle gives Knight of Darkness (32120) and Protection of Darkness (32122) instead. `removeResidentialSkills` takes all four. The port granted the pledge-tree residence skills only, so a castle clan's leader went without the +500 P./M. Def and the 10 % PvP damage. **F** `clan_skills::castle_side_skills` on every grant (`record_residential_skills`: capture, login) and the four ids on the removal. Test `castle_owners_get_the_side_titles`.
2. Compared and matching: `getTaxPercent`/`getTaxRate` by side off `Feature.ini`; `addToTreasury`'s liege cascade (Schuttgart/Goddard → Rune, the five old castles → Aden, the liege's buy rate, the cut taken whether the liege is owned or not); `addToTreasuryNoTax` (unowned → nothing, a withdrawal larger than the balance refused, a credit clamped at `MAX_ADENA`, saved each time); `setOwner`'s old-owner half (circlets once, wyvern dismount, skills, `castle_id` 0), `updateOwnerInDB`'s pledge refresh and victory music, `setShowNpcCrest(false)`, a fortress dropped by its new castle lord, `midVictory`; `setSide` (stored, `ExCastleState` to everyone, side NPCs respawned); `engrave`.
3. **M: `Castle.removeOwner`** (clan dissolution, admin) — called from `Clan`, model batch 17's unit this round. Left: not reached here.

## 2. Castle: functions and door upgrades

Java `Castle.CastleFunction`, `loadFunctions`, `updateFunctions`, `removeFunction`, `removeUpgrade`, `setDoorUpgrade`, `loadDoorUpgrade`, `removeDoorUpgrade`, `setTrapUpgrade`, `spawnDoor` vs `game_loop/siege/{treasury,doors}.rs`.

1. **V: rented castle functions were lost at every restart.** Java writes `castle_functions` (`dbSave` after each period and on a cheaper change, `removeFunction` deletes the row) and `loadFunctions` brings each back with its task: a period still running finishes, one already over is charged at once. The port kept them in memory only, though the table exists in the schema. **F** `DbCommand::SaveCastleFunction`/`DeleteCastleFunction`, `load_castle_functions` sent with `CastlesLoaded`, and `treasury::resume_castle_functions` arms each renewal. Test `castle_functions_are_saved_and_come_back_after_a_restart`.
2. **J: a replaced period is charged again.** `updateFunctions` with a dearer level drops the old `CastleFunction` and makes a new one, but the old object's `FunctionTask` is never cancelled; it keeps running, charges the warehouse its old fee every period and writes its old level back over the row. The port had the same shape (a stale renewal acted on the current function). **F** (J, fixed) `ScheduledTask::CastleFunctionRenew` carries the end time it was armed for; a run whose period was replaced does nothing. `castle_treasury_tests.rs`'s `castle_functions_buy_renew_and_lapse` passes the end time. Test `a_replaced_castle_function_period_is_not_charged`.
3. **V: an upgraded gate came back at the plain maximum.** `spawnDoor` revives a broken door at `getMaxHp()`, which is the template's times `DoorStat.getUpgradeHpRatio`; the port used the template's. **F** `spawn_castle_doors` and `doors::is_damaged` multiply by the castle's ratio. Test `an_upgraded_gate_comes_back_upgraded`.
4. **M: the door's maximum HP elsewhere ignores the upgrade.** `DoorStatusUpdate`/`StaticObjectInfo`, the HP percentage, the target window and the regeneration cap read the template's maximum, so an upgraded gate shows more HP than its maximum. Left: `Door`/`DoorStat` are the next batch (core-model 19); the fix is a max-HP derivation on the door itself.
5. Compared and matching: `updateFunctions` (fresh → task at once without charging, dearer → new period, cheaper/equal → same period with the new level and lease, level 0 and lease 0 → removed), `FunctionTask` (pays `_fee` from the clan warehouse or loses the function; nothing for an unowned castle), `removeUpgrade` (doors back to ratio 1 with HP clamped, traps to 0, functions gone) at `midVictory`, `setTrapUpgrade` read by the flame towers at their next spawn (the stale "unported" comment is corrected), `loadDoorUpgrade` at boot, the door/trap rows kept in `global_variables` (same round trip).

## 3. Towers and the artefact

Java `Tower.java`, `Artefact.java`, `TowerSpawn.java` vs `game_loop/siege/battlefield.rs`, `game_loop/combat/target.rs`.

1. **V: anyone could attack a control or flame tower.** `Tower.isAutoAttackable` is a player (not a summon) whose clan is a registered attacker of the castle, while its siege runs. The port answered yes for anyone in a live siege zone, the defenders included, so a defender could tear down its own towers. **F** `attackable_siege_tower(world, tower, attacker)`. `siege_defence.rs`'s tower test passes an attacker. Test `only_a_registered_attacker_may_attack_a_control_tower`.
2. **M: a click on a tower could open a chat window.** `Tower.onAction` never talks: the second click attacks only when auto-attackable, within 100 in height and in sight, and always answers `ActionFailed`. With item 1 a defender's click would have fallen through to the talk path. **F** a tower branch in `interact_with_npc`.
3. Compared and matching: `Tower.canBeAttacked` with `onForcedAttack → onAction` (the port refuses the forced attack, the same outcome); `Artefact` (never attackable, never damaged, `onForcedAttack` an `ActionFailed`, the click walks up and does nothing, `registerArtefact` as the engrave target check); `TowerSpawn` (id, location, zone list, upgrade level) in `siege_data.rs`.

## 4. Defender and FortCommander

Java `Defender.java`, `FortCommander.java` vs `game_loop/combat/{damage,target}.rs`, `game_loop/siege/battlefield.rs`, `game_loop/fort/npcs.rs`, `game_loop/npc/mod.rs`.

1. **V: a struck siege guard did not call the guards around it.** `Defender.addDamage` puts `addDamageHate(attacker, 0, 10)` on every other `Defender` within 500 (fortress commanders included); `addDamageHate` ignores a `Defender` attacker. **F** in `npc_receive_damage`, through `perception::guards_in_range`, which now takes the kind to look for. Test `a_struck_siege_guard_brings_the_guards_around_it`.
2. **M: a monster or a defender's summon could open on a siege guard, a summon on a commander.** `Defender.isAutoAttackable` wants a playable and reads its player (`asPlayer()`, the owner of a summon); `FortCommander.isAutoAttackable` wants a player. The port asked the attacker object itself, so a summon counted as clanless and a monster as an enemy. **F** in `attackable_siege_guard`. Test `a_monster_cannot_open_on_a_siege_guard`.
3. **M: siege guards and fortress officers played idle animations.** `hasRandomAnimation()` is false for `Defender`, `FortCommander` and `FortLogistics` (as for `Chest`). **F** `model::npc::never_animates`. Test `siege_guards_and_fortress_officers_never_idle_animate`.
4. **M: `returnHome` (40 for a guard, 200 for a commander), `useMagic`'s lowest-HP heal target, `addDamageHate`'s zero-hate skip for a defender of the field, `onAction`'s 600 height limit.** Left: read by `SiegeGuardAI`/`FortSiegeGuardAI`, core-ai's units; the port's guard think has its own leash.
5. Compared and matching: `FortCommander.addDamage` (the 1/2/3 shouts by commander number, a summon's owner named in the second, ten seconds of silence), `doDie → killedCommander` only while the siege runs, `addDamageHate` ignoring another commander.

## 5. FortSiege: commanders and barracks

Java `FortSiege.{killedCommander,spawnCommanders,removeCommanders,resetSiege,ScheduleSiegeRestore,spawnSiegeGuard,unspawnSiegeGuard,startSiege,endSiege,checkAutoTask,announceToPlayer,updatePlayerSiegeStateFlags,teleportPlayer}` vs `game_loop/fort/{mod,npcs}.rs`, `data/fort_data.rs`.

1. Compared and matching: `killedCommander` (the four death shouts, the barracks message and the `CountDownLength` restore armed once, the last commander spawning the combat flags, cancelling the restore, opening every door that shows no HP — the control-room door at a big fortress with them, as Java's TODO says — and `ALL_BARRACKS_ARE_OCCUPIED`); `ScheduleSiegeRestore` (commanders respawned, doors reset, the restored message); `spawnCommanders` with no respawn; the siege guards (respawn by row, 0 none, killed in place at the end); `startSiege`/`endSiege` order (camps, flags, side flags, banish, zone, clans, NPC commanders back, guards, doors, merchant in `SuspiciousMerchantRespawnDelay`, flag pole); `announceToPlayer` (attackers and owner); the attacker teleport at the start (GMs exempt); the `FortSiege.ini` commander and flag tables (by fortress name, numbered 1–4 and 1–3).
2. **J: `checkAutoTask` arms two start chains.** For a siege more than an hour away Java schedules the 3600 task and then, in the next `if`, a 600 task too; both run their countdowns, so the attackers hear every line twice. The port arms the first matching step only (unchanged; noted).

## 6. Fort and FortUpdater

Java `Fort.{setOwner,removeOwner,openCloseDoor,resetDoors,upgradeDoor,raiseSupplyLeveL,setSupplyLeveL,setFortState,setVisibleFlag,updateFunctions,FortFunction,load,spawnSpecialEnvoys,spawnNpcCommanders,getTimeTillRebelArmy,getTimeTillNextFortUpdate}`, `FortUpdater.java` vs `game_loop/fort/{owner,npcs,mod}.rs`.

1. **M: a fortress kept past its limit ran a periodic update before going back.** `Fort.load`: a fortress already owned `FS_MAX_OWN_TIME` hours schedules only the one-minute `MAX_OWN_TIME` check; the port also armed `PERIODIC_UPDATE`, which could add a Blood Oath (and charge the contract fee) in that minute. **F** `owner::resume_updater`. No test: the fortress boot path reads the wall clock for the owned time.
2. Compared and matching: `setOwner` (the finished message, old owner's reputation and wyvern, the rebel recapture when the new clan holds a castle, the reputation, envoys, a second fortress dropped, supply 0, the victory message to everyone, pledge refresh and music, updaters restarted, the siege ended, skills); `removeOwner` (skills, pledge refresh, supply, functions, flag pole); `PERIODIC_UPDATE` (a Blood Oath, a contracted fortress pays `FS_FEE_FOR_CASTLE` into the castle treasury untaxed and raises its supply up to `FS_MAX_SUPPLY_LEVEL`, or turns independent); `MAX_OWN_TIME` hourly; the time-till-rebels and next-update reports; `FortFunction` and `updateFunctions` (as castles'; the fortress rows were already saved); `openCloseDoor` (the owner clan, its own doors); `resetDoors` with the door additions; `setVisibleFlag` on the flag pole.

## 7. Doormen and logistics

Java `Doorman.java`, `FortDoorman.java`, `FortLogistics.java` vs `game_loop/fort/console.rs`.

1. Compared and matching: `Doorman` (`Chat`, `open_doors`/`close_doors` skipping the residence number, `tele` through the `OTHER` teleport list, owner checks true for the plain doorman); `FortDoorman` (the `-no`/`-busy`/main pages, the busy page on a door command during the siege, doors through `Fort.openDoor`); `FortLogistics` (`rewards`, `blood` paying the Blood Oaths as item 9910 and resetting them, `supplylvl` for a contracted fortress's clan leader, `supply` spawning the level's box at (−23, +41) and resetting the level, `logistics-1` when not contracted, the `%clanname%` page).
2. **M: `Doorman.isAutoAttackable` answers yes to a monster.** Left: nothing in the port's monster AI picks a doorman, so the answer is never asked.

## 8. SiegeClan, SiegeFlag, FameTask

Java `SiegeClan.java`, `SiegeFlag.java`, `FameTask.java` vs `model/siege.rs`, `game_loop/siege/{battlefield,mod}.rs`.

1. Compared and matching: `SiegeClan` (flags per clan, `removeFlag` deleting the NPC, the type); `SiegeFlag` (open to anyone while not invulnerable, `doDie` dropping it from its clan, the 20 s warning, round 3 and round 9); `FameTask` (no pay for a corpse unless `FameForDeadPlayers`, none for a detached client unless `OfflineFame`, the amount clamped by `setFame`, the message).
2. **M: `SiegeFlag.onAction`'s 100 height limit on the attack click.** Left: the generic NPC click attacks without it; a flag stands where its leader stood.
3. **M: `FameTask` sends `UserInfo` to the player alone; the port's `broadcast_user_info` also refreshes onlookers.** Left: the same values, a few more packets.

## Left

- §1.3 `Castle.removeOwner` through clan dissolution: model batch 17 (`Clan`).
- §2.4 Door maximum HP in packets, HP percentage, target window and regeneration ignores the castle upgrade ratio: `Door`/`DoorStat` (core-model 19).
- §4.4 `Defender.returnHome` radii, `useMagic` heal target, `addDamageHate`'s zero-hate skip, `onAction`'s 600 height: siege guard AI (core-ai).
- §5.2 (J) `checkAutoTask`'s second start chain: not copied.
- §7.2 `Doorman.isAutoAttackable` for a monster: never asked in the port.
- §8.2 `SiegeFlag.onAction`'s 100 height limit.
- §8.3 `FameTask`'s `UserInfo` to self only.
