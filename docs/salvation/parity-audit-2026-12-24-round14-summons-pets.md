# Parity audit 14: summons and pets (core-model batch 13)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `actor/Summon.java` (what round 2 did not reach), `actor/instance/{Pet,Servitor,PetManager,TamedBeast}.java`, `actor/stat/{SummonStat,PlayableStat,PetStat}.java`, `actor/tasks/player/PetFeedTask.java`, with the parts of `Player.java` (`onTeleported`'s summon step, `reviveAnswer`, the mount feed accessors), `Creature.doRevive`, `stats/finalizers/SpeedFinalizer.java` and the `network/serverpackets/` writers of `getSummonType()` they lean on. Port = `crates/gameserver/src`: `game_loop/servitor/{mod,evolve,tamed_beast,death,exp,stats,restore,lifetime,ai}.rs`, `game_loop/admin/mounts.rs`, `game_loop/combat/{target,damage_message}.rs`, `game_loop/combat/death/resurrect.rs`, `game_loop/space/visibility.rs`, `game_loop/party/mod.rs`, `model/npc_stats.rs`, `network/server_packets/party.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

Line numbers on the port side are from before this pass. The pass was built and passed `cargo check --tests`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round14_summons_pets_tests.rs`; `servitor_tests/mod.rs`'s `servitor_world`, `give_collar`, `park_collar`, `OWNER`, `CID` and `PANTHER` are now `pub(super)` so the new file can use them.

Round 2 (`parity-audit-2026-12-22-round2.md`, pets and servitors) compared summoning, the control actions, feeding, the death penalty and the servitor upkeep; those were fixed in later passes and were not compared again here.

## 1. The summon-type byte

Java `Servitor.getSummonType()` / `Pet.getSummonType()`, and every writer: `PetSummonInfo`, `PetStatusUpdate`, `PetStatusShow`, `PetDelete` (from `Summon.unSummon` and `deleteMe`), `ExPartyPetWindowAdd/Update/Delete`, `PartySmallWindowAll`'s summon rows, `PartySpelled`.

1. **V: pet and servitor were swapped.** Java writes servitor = 1, pet = 2; the port wrote pet = 1, servitor = 2 in `servitor::summon_type` (which every packet above but the party rows reads) and in `party::summon_views`. **F** both now write Java's values. The existing tests that asserted the old pair (`servitor_tests/pet_summon.rs` `a_pet_declares_the_pet_summon_type`, `a_pet_reports_the_pet_summon_type_in_the_party_window`; `servitor_tests/servitor.rs` the party-window row) now assert Java's. Test `pet_delete_carries_javas_summon_type`. **For the user: please confirm in the client** that the pet window (inventory and food bar) opens for a pet and the servitor window for a servitor, and that party members' summon rows look right.
2. `PartySpelled` is the one packet with the other order: `isServitor() ? 2 : isPet() ? 1 : 0`. The port's `skills/effects/icons.rs` already writes that; unchanged.

## 2. `Summon` (the rest)

Java `Summon.java` vs `game_loop/servitor/{mod,death,ai}.rs`, `game_loop/combat/{damage_message,target}.rs`, `game_loop/space/visibility.rs`.

1. **M: the owner never re-saw a summon.** `Summon.sendInfo(player)` for the owner sends `PetSummonInfo(this, isDead() ? 0 : 1)` and, for a pet, `PetItemList`. The port's visibility path (`send_summon_info`) skipped the owner outright, so a summon coming back into its owner's view (after the owner's view was rebuilt) sent nothing. **F** `servitor::send_info_to_owner`, called from that path; `PetInfoKind` gains `Teleported` (value 0). This settles round13-net-b5 §1.4 (the backlog line read `introduce_npc`'s summon leg as the re-show; that leg is the `updateAndBroadcastStatus(1)` of `broadcastModifiedStats`, which does send the status window and party rows, and stays). Test `the_owner_re_sees_a_pet_with_its_bag_and_nothing_else`.
2. **M: no status update after the owner's teleport.** `Player.onTeleported` ends each summon's step with `updateAndBroadcastStatus(0)`: the owner's `PetSummonInfo` with value 0, `PetStatusUpdate`, and `ExPartyPetWindowUpdate` to the party. The port's `on_owner_teleported` sent only `TeleportToLocation`. **F** it sends `send_pet_info(…, Teleported)`. (`Summon.onTeleported`'s `TeleportToLocation` to the owner was already sent by `teleport_summon`.)
3. Compared and matching: `isInvul` with the owner's spawn protection (`damage_message::is_invul`), `isAutoAttackable` through the owner (`target::is_auto_attackable` for an NPC attacker; the click path for players), `doDie`'s Noblesse store and the hate hand-over to the owner (`death::store_effects_on_death`, `hand_hate_to_owner`, both already ported: the backlog line for the hand-over was stale), `unSummon` (store, `PetDelete`, the party delete, the pet-inventory message, the Beast auto-shot switch-off), `sendDamageMessage` (crit lines by kind, the blocked line, the popup) and `reduceCurrentHp`'s received line with the Duelist Fury term, `useMagic`'s refusal order, `canAttack`, `getReputation`/`getPvpFlag`/`getTeam`/`getClanId` from the owner, the constructor's ±100 spawn point.
4. **M: `setImmobilized`'s follow memory.** Left: only Beleth's script calls `setImmobilized` on a creature that could be a summon, and the port's summon follow has no `_previousFollowStatus`.

## 3. `Pet`

Java `Pet.java` vs `game_loop/servitor/{pet,death,feeding}.rs`, `game_loop/combat/death/resurrect.rs`.

1. **V: a revived pet stayed lying down.** `Pet.doRevive` → `Creature.doRevive` broadcasts `Revive(this)`. The port's `revive_pet` raised the pet and sent the owner's `PetSummonInfo` and the onlookers' `SummonInfo`, but no `Revive`, so clients kept the corpse animation. **F** `broadcast_from(pet, Revive)`. Test `a_revived_pet_stands_up_for_its_viewers`.
2. **M: `doRevive`'s `if (!isHungry()) setRunning()`.** Left: the port's pets are always running (set at summon, never turned off), so the term changes nothing.
3. Compared and matching: `doRevive(revivePower)` restoring exp before the revive (`pet_restore_exp`), the decay task becoming a no-op on a revived corpse (`handle_npc_decay`), `startFeed` on revive, `destroyControlItem` (the `S1_DISAPPEARED` only off the evolve path, the `pets` row deleted), `deleteMe` (bag to the owner first), `unSummon`'s feed stop, `destroyItem`/`destroyItemByItemId` messages and `PetInventoryUpdate`, `getWeapon`/`getArmor` for `PetSummonInfo`, `isHungry`/`isUncontrollable`, `setName`'s collar flag.
4. **M: `getSkillLevel`** (`level > 70 ? 7 + (level − 70) / 5 : level / 10`). Left: it overrides `Creature.getSkillLevel`, whose readers are player-side; no pet path in this pass reads it.
5. **M: `dropAllItems`/`dropItemHere`.** Left: no caller in Java.

## 4. `PetManager` (evolve, exchange, restore)

Java `PetManager.java` vs `game_loop/servitor/evolve.rs`, `game_loop/client/bypass.rs`.

1. **M: any NPC took the verbs.** `exchange`/`evolve`/`restore` live on `PetManager.onBypassFeedback` only; the port's bypass router sent them to `evolve.rs` from any NPC. **F** the handlers refuse a non-`PetManager` NPC (`manager_button`); `evolve` and `restore` now share one entry, `handle_evolve_or_restore`, told apart by the command's prefix as Java's `startsWith` does. The existing evolve/exchange/restore tests passed NPC 0 and called the two old entries; they now spawn Lundy and call the shared one (`servitor_tests/{pet_summon,persistence,progression}.rs`).
2. **M: the exchange was silent.** Java: `destroyItemByItemId(…, true)` (the disappear message, or `INCORRECT_ITEM_COUNT_2`), `addItem(…, true)` ("You have obtained $s1"), then the manager's own `petmanager/<npcId>.htm`. The port removed and added with no message and showed no page. **F** through `inventory::destroy_item_by_item_id` and `give_item_carrying`, then the page. Test `the_ticket_exchange_is_the_pet_managers_and_says_so`.
3. **J: the exchange's return page has dead links.** Java's `NpcHtmlMessage` there replaces nothing, so `npc_%objectId%_…` goes out unfilled. **F** (J, fixed) the page helper fills `%objectId%` and `%npcname%` on every manager page.
4. **J: evolve and restore add the carried exp on top of the new pet's base.** `petSummon.getStat().addExp(petexp)` runs on a pet that `Pet.restore` already set to its first level's exp, so the evolved pet ends with base + carried exp, levels above the one it evolved at. The port seeds exactly the carried (floored) exp. Kept (J, fixed); the floor (`getExpForLevel(petminLevel)`) matches.
5. **J: an evolved pet loses its bag.** Java's `unSummon` drops the live inventory and `destroyControlItem` removes the collar the items were keyed to, so the old pet's items are orphaned in the database. The port keeps the pet bag on the owner, so they carry over. Kept (J, fixed).
6. **M: `EvolveFinalizer`'s `MagicSkillLaunched(player, 2046, 1)` 900 ms later.** Left: cosmetic (the animation's second half); needs a scheduler task.
7. **M: `showChatWindow`'s `restore-unsummonpet.htm` for npc 36478 with a summon out.** Left: 36478 has no spawn on this dist.
8. Compared and matching: the three tables, the dead-pet exploit punishment, the species and level gates, the name carried across, the spawn at the old pet's spot, `setEnchantLevel(level)`, `MagicSkillUse(npc, 2046)` and `SUMMONING_YOUR_PET`, `doRestore` reading the collar's enchant floored at the minimum, its `S1_DISAPPEARED` and `pets` row delete.

## 5. `Servitor`

Java `Servitor.java` vs `game_loop/servitor/{restore,lifetime,mod}.rs`, `game_loop/skills/effects/damage.rs`.

1. Compared and matching: `getSummonType` (§1), `getLevel` from the template, `doDie` cancelling the life task (the life tick checks `dead`), `doCast` (a servitor keeps the skill's own level), `storeMe` (dead servitors dropped from the restore table), `storeEffect`/`restoreEffects` keyed by owner, class index and reference skill, `unSummon`'s restore-table removal, `destroyItem*` through the owner, the attack and defence elements from the owner (`damage.rs` `attack_element`), `run()` (round 2 §4, re-read).

## 6. `TamedBeast`

Java `TamedBeast.java` vs `game_loop/servitor/tamed_beast.rs`, `game_loop/combat/target.rs`. Salvation creates only the Freya form (`BeastFarm`, `isFreyaBeast = true`).

1. **V: a tamed beast could be attacked by anyone.** `isAutoAttackable` is `!_isFreyaBeast` — false for every Salvation tamed beast. The port's `TamedBeast` template type counts as a monster, so any player (its owner included) could click-attack it and monsters saw it as fair game. **F** `target::is_auto_attackable` answers false for a `TamedBeastOf`.
2. **M: its click.** `TamedBeast.onAction`: the second click attacks when auto-attackable and within 100 in height, otherwise `ActionFailed`; it never talks. **F** a `TamedBeast` template branch in `interact_with_npc`. Test `a_freya_beast_is_never_auto_attackable_and_never_talks`.
3. Compared and matching: the Freya constructor (title, summon animation, follow at 100, the food check only for food > 0), `CheckDuration`'s Freya arm (one food item with its disappear message and `SocialAction 3`, or leave), the teleport loss (`Player.onTeleported`), `onOwnerGotAttacked`'s Freya arm (the 2000 leash and the offline owner, which the follow beat covers; F22's logout departure is the port's documented choice).
4. Left: the non-Freya branches (template buffs on the owner every 5 s, heals on an attacked owner, the 20-minute clock, `castBeastSkills`): nothing on Salvation spawns a non-Freya beast, and `castBeastSkills` has no caller.

## 7. `SummonStat`, `PlayableStat`, `PetStat`

Java `SummonStat.java`, `PlayableStat.java`, `PetStat.java`, `SpeedFinalizer.java` vs `model/npc_stats.rs`, `game_loop/servitor/{exp,stats}.rs`.

1. **M: no `RunSpeedBoost` on summons.** `SummonStat.getRunSpeed`/`getWalkSpeed` add `RunSpeedBoost` to the finalizer's speed and cap the sum at `MaxRunSpeedSummon`. The port's summon speeds skipped the boost. **F** in `npc_finalized_stats`' summon speed. The dist ships `RunSpeedBoost = 0`, so live play does not change; the port's built-in default (`combat_caps.run_spd_boost`, used by test worlds) is 35, so summons in tests are now 35 faster unless at the cap. Test `a_summon_takes_the_run_speed_boost_under_its_cap`.
2. Compared and matching for a pet: `addExp`'s early returns (below zero, already at the cap), the cap at `getExpForLevel(MAX_PET_LEVEL) − 1`, the level scan from the species minimum, `addLevel`'s refusal past `MAX_PET_LEVEL − 1`, the exp sync, the HP/MP refill and `SocialAction` on a level-up, `PetStat.addExpAndSp` (uncontrollable guard, the `long` message). `removeExp`/`removeSp`/`addSp` have no pet caller; the player side is `PlayerStat` (core-model batch 5).
3. **M: a missing level row in the scan.** Java's `PetStat.getExpForLevel` returns 0 for a missing row (the NPE is caught), which the scan steps over; the port treats a missing row as "not reached". Left: every shipped species has contiguous rows.

## 8. `PetFeedTask` (mount feeding)

Java `PetFeedTask.java`, `Player.{startFeed,stopFeed,setCurrentFeed,getFeedConsume,isHungry}` vs `game_loop/admin/mounts.rs`.

1. **V: a wyvern that ran dry in the air left its rider hanging.** `PetFeedTask`: out of feed while `isFlying() && getMountType() == WYVERN` dismounts **and** `teleToLocation(TeleportWhereType.TOWN)`. The port only dismounted. **F** the town teleport (`death::teleport_to_town`, which also leaves an instance: the port's existing J fix). Test `a_wyvern_out_of_feed_lands_its_rider_in_town`.
2. Compared and matching: the stop on a dismounted rider or one without pet data, the burn (`curFeed > consume`, battle rate while attacking), the out-of-feed message, the gauge, and the auto-eat leg, which never fires in Java (`Player.isHungry` needs `hasPet()`, and mounting unsummons the pet) and is absent in the port.

## Left

- Summon: `setImmobilized`'s follow memory (§2.4); `SummonInfo`'s water/fly and transformation blocks (backlog, round9-info-packets).
- Pet: `doRevive`'s `setRunning` (§3.2); `getSkillLevel` (§3.4); `dropAllItems` (§3.5, no caller).
- PetManager: `EvolveFinalizer`'s `MagicSkillLaunched` 900 ms after an evolve or restore (§4.6); 36478's `restore-unsummonpet.htm` (§4.7, npc not spawned).
- TamedBeast: the non-Freya branches (§6.4, unreachable on Salvation).
- PlayableStat: a missing pet level row in the level scan (§7.3).
- Not compared (outside this batch's units, carried from the backlog lines this pass closed): the baby-pet and Sin Eater scripts; `Doppelganger.onTeleported` and `Cubic.onTeleported`.
- For the user: confirm the summon-type byte (§1.1) in the client.
