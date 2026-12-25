# Parity audit 15: the quest API, `script/Quest` (core-model batch 15)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `model/script/Quest.java` (6 384 lines), with the callees it leans on (`Player.addItem`/`destroyItemByItemId`/`reduceAdena`, `PlayerInventory.validateCapacityByItemId`, `Npc.dropItem`, `QuestTimer.equals`, `QuestState.exitQuest`, `actor/holders/player/Radar`). Port = `crates/gameserver/src`: `game_loop/quests/{ctx,ctx_items,ctx_npc,ctx_player,ctx_ui,ctx_ai,dispatch,timers}.rs`, `game_loop/character/inventory.rs`, `game_loop/items/ground_items.rs`, `data/item_data/kinds.rs`, and the 27 scripts that call `getRandomPartyMember(player, cond)`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy. The tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round15_quest_api_tests.rs`.

`QuestState`, `QuestTimer`, `TimerExecutor` and the variable stores are batch 16's; this pass covers what `Quest.java` itself does with them.

## 1. Items: give, take, counts

Java `getQuestItemsCount`, `hasQuestItems`, `hasAtLeastOneQuestItem`, `ownsAtLeastOneItem`, `giveItems` (all overloads), `takeItems`, `takeItem`, `takeAllItems`, `removeRegisteredQuestItems` vs `game_loop/quests/ctx_items.rs`, `game_loop/character/inventory.rs`.

1. **V: taking quest items said nothing.** `Quest.takeItems` destroys through `player.destroyItemByItemId(QUEST, id, n, player, sendMessage = true)`, so every turn-in shows "S2 S1(s) disappeared" / "S1 disappeared", and adena goes through `reduceAdena(…, true)`: "S1 adena disappeared". `removeRegisteredQuestItems` (the `exitQuest` sweep) takes through the same call. The port's `QuestCtx::take_items` sent only the `InventoryUpdate`. **F**: the message follows the update, with the count that actually left; nothing is said when the item is not held, as Java returns before the destroy. Test: `take_items_says_what_disappeared`.
2. **J, fixed (already): `takeItems` on a non-stackable item took one piece.** Java clamps the amount to the first instance's count (`amountValue < 0 || amountValue > item.getCount()`), which is 1 for a non-stackable, so `-1` ("all") or any amount destroyed a single piece. The port takes what is asked for (`Inventory::remove_item`), "-1 = all" included. Now noted in the code.
3. Compared and matching: `getQuestItemsCount` (all instances), `hasQuestItems` (any instance), `ownsAtLeastOneItem` (inventory, warehouse, pet, mail with `AllowMail`, commission; servitors carry no inventory), `giveItems` (simulated and `count <= 0` guards, no template → nothing, `QuestItemDropAmountMultiplier` on a quest-item template, `sendItemGetMessage`: "You have earned S1 adena" / "S2 S1(s)" / "S1", then the weight and adena counters), the equipped-item unequip before a destroy (round 11), `takeItems(player, amount, ids…)` (scripts loop).

## 2. Rewards and rates

Java `rewardItems`, `giveAdena`, `giveItemRandomly` (three overloads), `addExpAndSp`, `addFactionPoints` vs `ctx_items.rs`, `ctx.rs`.

1. **M: `UseQuestRewardMultipliers` was not ported.** With the flag on, `rewardItems` scales an EtcItem by its type: POTION by `RateQuestRewardPotion`, ENCHT_WP/ENCHT_AM/SCROLL by `RateQuestRewardScroll`, RECIPE by `RateQuestRewardRecipe`, MATERIAL by `RateQuestRewardMaterial`, anything else by `RateQuestReward`; a weapon or armor piece gets no rate at all (Java's `instanceof EtcItem` arm has no else). The port always used `RateQuestReward`. The flag is off on this dist, so nothing changed at default settings. **F**: `EtcItemType` gains `Recipe` and `Material`; `reward_items` follows Java's three arms. Test: `reward_items_applies_the_per_type_rates`.
2. **M: `rewardItems` with an unknown item id.** Java returns on a missing template; the port's add path minted the item. **F**, same test.
3. **M: `giveItemRandomly` did not check the bag (backlog, round 5).** Java gives only if `validateCapacityByItemId(itemId)`: one slot unless a stack is already held, against the quest bag for a quest item. A full bag dropped nothing in Java and overfilled it in the port. **F**: `QuestCtx::has_room_for`. Test: `give_item_randomly_checks_the_bag`.
4. **M: `giveItemRandomly`'s message for adena.** It adds through `player.addItem(QUEST, …, sendMessage = true)`, whose QUEST arm says "You have earned S2 S1(s)" / "S1" for every item, adena included; the port used `sendItemGetMessage`'s "You have earned S1 adena". **F**, same test (the message).
5. **M: Lindvior's scales took the champion bonus (backlog, round 6).** `Lindvior.java` calls `giveItemRandomly(p, null, …)`. **F**: `scripts/ai/bosses/lindvior.rs` uses `give_item_randomly_without_npc`.
6. **M: `addExpAndSp`'s premium rounding.** `addExp *= PREMIUM_RATE_QUEST_XP` and `addSp *= PREMIUM_RATE_QUEST_SP` truncate (a `long` and an `int`) before the server rate multiplies; the port kept the fraction until the end. Only visible with both a premium rate and a server quest rate other than 1. **F** in `add_quest_exp_and_sp`.
7. Compared and matching: `giveItemRandomly`'s limit (already reached → true), the amount ×`QuestItemDropAmountMultiplier` truncated before and after the champion multiply, the champion arm (adena/ancient adena pair vs the plain pair, only with an NPC), `Rnd.get(min, max)` when they differ, the chance test `>=`, the cap at the limit, MIDDLE at the limit / ITEMGET otherwise, the return values. `addExpAndSp`'s two-argument `Player.addExpAndSp` (no vitality), the PC café points on the rate-multiplied exp. `Stat.EXPSP_RATE` wraps both but no effect in this datapack modifies it. `addFactionPoints` ×`RateQuestRewardFP`.

## 3. Party and command-channel helpers

Java `getRandomPartyMember` (four forms), `getRandomPartyMemberState` (two forms), `checkPartyMember`, `checkDistanceToTarget`, `executeForEachPlayer` vs `ctx_npc.rs`, `ctx_player.rs`.

1. **V: `getRandomPartyMember(player, cond)` could lose a drop to a far member.** The `"cond"` form (`getRandomPartyMember(player, "cond", value)`) filters before it picks: candidates are the members on that cond, in the player's instance and within `AltPartyRange` (3D) of the player's target (the player without one), and the pick is uniform. Solo, the player qualifies on the cond alone, with no range check. The port emulated it with `retarget_random_party_member(cond, 1)`, which is `getRandomPartyMemberState`: it picks among all members on the cond and only then checks the range, against the killed NPC, so a party with one member out of range lost the item as often as that member was drawn; solo it range-checked too. 27 scripts use the form: quests 34, 35, 36, 125, 134, 135, 139, 140, 141, 142, 146, 193, 197, 198, 238, 239, 240, 270, 310, 617, 618, 620, 627, 641, 643, 645, 688. **F**: `QuestCtx::retarget_random_party_member_on_cond`, and the 27 scripts call it. Q10369 keeps its F237 call. Test: `random_party_member_on_cond_filters_before_picking`.
2. Compared and matching: `getRandomPartyMemberState(player, condition, playerChance, target)` (`playerChance < 1` refusal aside, which no script passes: the player weighted `playerChance` times, the pick range-checked after against the NPC, solo range-checked), `executeForEachPlayer` (`players_for_each`: the command channel only when included and the party is in one, the party only when included, else the player).
3. **M: `getRandomPartyMember(player)` (any member, same instance) and `getRandomPartyMember(player, npc)` (highest roll over `checkPartyMember`) have no shared helper.** Left: no quest script uses them; Maguen (`seed_of_annihilation.rs`) picks uniformly from the party by hand, and the Sailren arm of PrimevalIsle's Deinonychus is not ported.

## 4. Timers

Java `startQuestTimer`, `getQuestTimer`, `cancelQuestTimer(s)`, `removeQuestTimer` vs `ctx_npc.rs`, `dispatch.rs::handle_quest_timer`.

1. **V: a restarted timer was pushed back.** `startQuestTimer` adds a timer only when `getQuestTimer(name, npc, player)` finds none: a second call while the first is pending is refused, and the first fires on its own schedule. The port superseded it, so a script that starts a timer on every hit (Den of Evil's low-HP "reward", started from `onAttack`) fired only after the hits stopped. **F**: `start_quest_timer_on` returns while the player has a pending timer of that name; `cancel_quest_timer` now removes the entry (it used to re-key it, which would have blocked the next start). A fired timer already left the map. Test: `start_quest_timer_keeps_the_pending_timer`.
2. **M: the timer key is (quest, name) per player, not (quest, name, npc, player).** Left: unchanged design; scripts whose Java timers differ only by NPC put the NPC in the name (Q450), and NPC-only timers (no player) run on `npc/area.rs`.

## 5. Spawn helpers and drops

Java `addSpawn` (all overloads), `addMinion`, `addTrap`, `Npc.dropItem` vs `ctx_npc.rs`, `ctx_ui.rs`, `items/ground_items.rs`.

1. **M: three spawn helpers skipped `Spawn.doSpawn`'s tail.** `spawn_near_npc` (and `spawn_attacker`/`spawn_attacker_on` over it), `spawn_attacker_at` and `spawn_bystander_at` placed the NPC without `WalkingManager.onSpawn` or the minion escort, which `add_spawn` already ran. **F**: one `spawn_world_npc` does the spawn, the introduction, the route and the minions for all four.
2. **M: `addSpawn(npcId, npc, …)` faces the NPC's way.** The `IPositionable` overloads pass `pos.getHeading()`; `spawn_near_npc` passed -1. **F**.
3. **M: `addSpawn` at (0, 0).** Java logs and returns null. **F** in `add_spawn`.
4. **M: a script's `npc.dropItem(player, …)` skipped `Npc.dropItem` (backlog, round 13).** Java scatters each drop within 70 of the NPC on x and y, 20 above, pulls it back to a walkable cell, makes one object per piece of a non-stackable with `MultipleItemDrop`, and protects it for the creature for 15 s. The port put one unprotected stack at the NPC's feet. **F**: `QuestCtx::drop_item_from_npc` calls `ground_items::drop_item_from_npc` with the acting player and `LOOT_PROTECTION_TICKS`. Test: `script_drop_is_protected_for_the_player`. Where Java names another creature (`world.getFirstPlayer()` in two instance scripts), the port protects for the acting player.
5. Compared and matching: the random offset (±50..100 per axis, independent signs), the despawn delay, the instance arm, `addSummonedNpc` for the summoner overloads (`link_summoned`).

## 6. UI helpers and the rest

Java `showOnScreenMsg`, `playSound`, `addRadar`/`removeRadar`/`clearRadar`, `playMovie`, `giveStoryQuestReward`, `getRandom*`, `addCond*`/`canStartQuest`, `sendNpcLogList`, `addKillId`'s log tail vs `ctx_player.rs`, `ctx_ui.rs`, `ctx_ai.rs`, `dispatch.rs`.

1. **M: the radar keeps no marker list.** Java's `Radar` remembers markers: `clearRadar` sends one `RadarControl(2, 2, x, y, z)` per marker (none without markers) and `loadMarkers` re-sends them after a teleport; `removeRadar` sends `RadarControl(1, 1, …)`. The port's `clear_radar` sends one clear-all, and nothing is re-sent. Left: needs a per-player marker component; the client clears all markers on the one packet.
2. Compared and matching: `playSound` (simulated guard), `showOnScreenMsg` overloads, `addRadar` (the clear then the type-1 marker), `playMovie` (one player / a shared group), `giveStoryQuestReward` (`StoryQuestRewardBuff`, trigger cast of 27580 by the NPC), `addKillId`'s `sendNpcLogList` while the log is non-empty and the killer holds the quest, `sendNpcLogList` (round 14).

## Left

- 3.3: `getRandomPartyMember(player)` and `(player, npc)` have no shared helper (no quest uses them).
- 4.2: quest timers are keyed (quest, name) per player.
- 6.1: no radar marker list (`clearRadar` per marker, `loadMarkers` after teleport, `removeRadar`).
- Not compared here: start-condition order (backlog, round 5/6), the stale accept button (F176, backlog), the listener registration layer (`registerConsumer` and the 60 `set*Id` methods), which the port replaces with the registry's per-event NPC lists.

## Behaviour changes other tests may see

- Every `QuestCtx::take_items` that takes something (turn-ins, `exitQuest`'s sweep) now sends a "disappeared" system message after the `InventoryUpdate`; tests that count packets or system messages after a turn-in see one more per item.
- `start_quest_timer` with the same name while one is pending does nothing (it used to restart it).
- `drop_item_from_npc` consumes two rolls per object for the scatter and protects the drop for the acting player (area_monsters, sel_mahum, chamber_of_delusion, q00464, tauti_warzone, pailaka scripts).
- The 27 scripts listed in 3.1 pick party members with the new helper: no player-chance weighting, range to the killer's target, no solo range check.
- `give_item_randomly` refuses when the bag is full and sends "You have earned S2 S1(s)" for adena.
- Spawns through `spawn_near_npc`, `spawn_attacker*` and `spawn_bystander_at` bring their minions and walk their routes; `spawn_near_npc` uses the NPC's heading.
