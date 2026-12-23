# Parity audit 10: `Player`, lines 4000-8000 (core-model batch 6)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/Player.java` lines 4000-8000 (`exchangeItemsById` to `setOfflinePlay`), with the parts of `PlayerInventory.validateCapacity`, `Party.distributeItem(Player, Item)`, `MyTargetSelected`, `Creature.broadcastPacket` and `AbstractOlympiadGame`/`TrainingCamp` (`setLastLocation`) they call. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `Player` lines 4000-8000: `exchangeItemsById`, `dropItem` (both overloads), `checkItemManipulation`, spawn/teleport/fake-death protection, `broadcastStatusUpdate` (`needCpUpdate`/`needMpUpdate`), `broadcastUserInfo`, `broadcastCharInfo`, `broadcastTitleInfo`, `broadcastPacket`, `doInteract`, `doAutoLoot`, `doPickupItem`, `canOpenPrivateStore`, `tryOpenPrivateBuyStore`, `setTarget`, the equipment getters (`getActiveWeaponInstance` to `getSecondaryWeaponItem`, `isWearing*Armor`), the wedding fields, `updatePvpTitleAndColor`, `isLucky`, `restoreExp`, `stopAllTimers`, the summon getters, the request/transaction state, warehouses and the trade callbacks, `setPrivateStoreType`, `setClan`, `checkAndEquipAmmunition`, `disarmWeapons`, `disarmShield`, `mount` (both), `mountPlayer`, `dismount`, the party accessors, `setAccessLevel`, `updateAndBroadcastStatus`, `broadcastReputation`, `setOnlineStatus`, `createDb`, `restore`, the forums, `restoreSubClassData`, `restoreCharData`, `restoreRecipeBook`, the premium item list, `store`, `storeCharBase`, `storeCharSub`, `storeEffect`, `storeItemReuseDelay`, `startOfflinePlay`. The death/karma paths (`doDie`, `onDieDropItem`, `onPlayerKill`, `updatePvPStatus`, `calculateDeathExpPenalty`) were compared in rounds 1 and 2 and are skipped.

## 1. Picking an item up (`doPickupItem`)

Java `Player.java:4708-4896`, `PlayerInventory.java:932-969` (`validateCapacity`), `Party.java:732-760`, `Player.java:3608-3653` (`addItem(process, Item, …)`), `:6375-6406` (`checkAndEquipAmmunition`) vs `game_loop/items/ground_items.rs:379` `pickup_ground_item`, `game_loop/combat/ranged.rs:257` `equip_ammunition`.

1. **V: a herb picked up went into the bag instead of being used.** Java's herb branch runs the item's handler on the spot (`handler.onItemUse(this, target, false)`) and destroys the item; with `AutoLootHerbs = False` (this dist) every herb a monster drops is walked over and picked up this way, which is the whole point of a herb. The port gave it like any other item, so the player got a herb in the inventory and no effect. **F** `use_picked_up_herb`: the item is put in the inventory without a packet for `use_item_by_object_id` to find, and what the handler left of it is taken out again, as the pet's pickup already did (`servitor/pet.rs:638`). The herb never reaches the party split, as in Java. No new test: the herb skills need the full item-skill fixture; `a_recovery_herb_heals_the_servitor_too` covers the skill side.
2. **V: the pickup said "You have earned …" where Java says "You have obtained …".** `addItem(PICKUP, item, null, true)` (and the party looter's `addItem(LOOT, item, …)`) sends SM 29/30, or 369 "You have obtained +$s1 $s2." for a single enchanted item; the port went through the quest-reward helper, SM 52-54. Adena while the bag already holds adena goes through `addAdena`, "You have earned $s1 adena.", which was right. **F** `obtained_sm` picks Java's message; `inventory::give_item_carrying` is the add of `give_item_with_earned_message_carrying` with the caller's message. Test `picking_up_an_enchanted_weapon_announces_it_and_says_obtained`.
3. **V: no "Attention: $c1 has picked up …".** Java broadcasts SM 1533 ("… has picked up $s2.") or 1534 ("… +$s2 $s3.") to the picker and the onlookers whenever the item is a weapon or armour (`getItemType() instanceof ArmorType || WeaponType`), before the party split. **F** `sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2`/`_S2_S3` added, sent with `broadcast_including_self`. Same test.
4. **V: a full bag picked the item up anyway.** Java refuses with "Your inventory is full." when the player is alone or the party loots finders-keepers and `validateCapacity(item)` fails: the item needs a slot unless it is a stackable already held or a stackable herb, and quest items are measured against `MaximumSlotsForQuestItems`. The port had no check, so the item went over the slot limit. **F** `pickup_fits`. Test `a_full_bag_refuses_the_pickup`.
5. **M: an invulnerable non-GM could pick up.** `isInvul() && !isGM()` → "You have failed to pick up $s1." (`Player.isInvul` includes the teleport protection). **F** with `damage_message::is_invul`.
6. **M: arrows picked up under an empty-handed bow stayed in the bag.** After a solo pickup Java calls `checkAndEquipAmmunition` when the player holds a bow and picked up arrows, or a crossbow and picked up bolts: with the left hand empty the first matching stack goes into it, with an `InventoryUpdate`. The port equipped ammunition only at the next shot. **F** `ranged::equip_picked_up_ammunition`. No new test.

## 2. Selecting a target (`setTarget`)

Java `Player.java:4991-5076`, `MyTargetSelected.java:42-46` vs `game_loop/combat/target.rs:650` `target_info`, `:743` `set_target`.

1. **V: a target more than 1000 away in Z could not be selected.** Java's "/target exploiting" guard drops a target more than **3000** away in Z, and never a member of the player's own party; the port used 1000 for everyone, so a player on a castle wall, a tower or a cliff above could not be targeted from below. **F** 3000, party members exempt. Test `a_target_up_to_3000_away_in_z_can_be_selected`.
2. **V: an attackable player's target window had no level colour.** `MyTargetSelected` colours by `player.getLevel() - target.getLevel()` whenever `target.isAutoAttackable(player)`, players included (a PK, a flagged player, a war enemy, a siege enemy); the port wrote 0 for every player. **F** `target_info` takes the viewer and asks `pvp::is_player_auto_attackable`.
3. **V: the target window kept the previous target's buffs.** Java sends `ExAbnormalStatusUpdateFromTarget` on every select, an empty one included; the port sent it only when the new target carried buffs, so selecting an unbuffed target after a buffed one left the old row up. **F** always sent, after `TargetSelected` as in Java. `action_selects_switches_and_cancels_target`, `action_on_npc_selects_then_second_click_opens_chat_window` and `action_on_monster_colors_target_and_never_talks` now expect it.
4. **M: no `ValidateLocation` for a player target.** Java sends it for any creature but oneself; the port only for NPCs, doors and static objects. **F** for every target but oneself. Same tests.

## 3. Broadcasting the player (`broadcastCharInfo`, `broadcastReputation`, `broadcastStatusUpdate`)

Java `Player.java:4486-4543`, `:6922-6957`, `:4314-4454`, `Creature.java:5872` (`getKnownRelations`) vs `game_loop/character/player_info.rs:221` `broadcast_user_info`, `:260` `broadcast_char_info_now`, `game_loop/combat/pvp.rs:1037` `set_reputation`, `game_loop/party/mod.rs:184` `notify_party_vitals`.

1. **V: `CharInfo` broadcasts never refreshed the relation.** After each `CharInfo` Java compares `getRelation(viewer)` and `isAutoAttackable(viewer)` with the `RelationCache` it last sent that viewer and sends a `RelationChanged` (with the summons) when either moved. The port sent `RelationChanged` only on first sight, on PvP-flag changes and on siege-zone moves, so a player who joined a clan or party, became clan leader, or changed relation any other way kept the old name colour, crown and attackability on other screens until they walked out of view. **F** `Player::known_relations` (Java's `_knownRelations`) and `refresh_known_relation`, run for every onlooker the `CharInfo` reached.
2. **V: a reputation change reached onlookers only with the next `CharInfo`.** `setReputation` → `broadcastReputation`: `broadcastUserInfo(SOCIAL)` and, at once, the cached `RelationChanged` to every onlooker, so a player whose reputation turns negative is attackable to everyone immediately. The port only called `broadcast_user_info`, and that `CharInfo` carries no attackability. **F** `player_info::broadcast_reputation`, called from `set_reputation`. Test `reputation_change_sends_the_relation_once`.
3. **M: party/Olympiad HP updates go out on every change.** Java's `needCpUpdate`/`needHpUpdate`/`needMpUpdate` only send `PartySmallWindowUpdate` when the bar moved by a pixel (`MAX_HP_BAR_PX` steps) and add only the components that moved; the Olympiad audience and the duel opponents get the update only for CP/HP. Left: packet economy only, every packet the port sends carries the same values the client would draw.

## 4. Load and save (`restore`, `setAccessLevel`, `storeCharBase`)

Java `Player.java:7063-7375` (`restore`), `:6830-6879` (`setAccessLevel`), `:7662-7743` (`storeCharBase`), `:9791-9849` (`enterObserverMode`, `enterOlympiadObserverMode`) vs `model/player_load.rs:228` `from_char`, `db/queries/character_load.rs:166`, `db/types/save.rs:142` `PlayerSnapshot::of`, `game_loop/net/persistence.rs:133`.

1. **M: the heading was saved and never loaded.** `restore` reads `setHeading(rset.getInt("heading"))`; the port wrote `characters.heading` but entered every character facing 0. **F** `CharData::heading`, loaded and put on the `Position`.
2. **M: the name and title colours ignored `DefaultAccessLevel`.** `setAccessLevel` takes the colours of the tier it settled on, which promotes a level-0 character to `DefaultAccessLevel`; the port looked the colours up by the stored column, while every other access check already used the promoted level. Inert at the dist's 0. **F** `from_char` looks up the effective level.
3. **M: an observer was saved at the camera.** `storeCharBase` writes `_lastLoc` while it is set, and both observer modes set it; the port saved it only for the training camp, so an autosave (or a crash) while watching from a Broadcasting Tower seat or an Olympiad stand stored the spectator's flying spot. **F** `build_save_data` takes `Observing`/`OlympiadObserver`'s `return_pos` too.
4. **M: an Olympiad fighter's `_lastLoc` is not saved.** Java also stores the pre-arena location during a match (`AbstractOlympiadGame.java:184`). Left: the port keeps it on the match (`Fighter::return_pos`), which outlives the port back, so using it here would save a stale spot after the match; the disconnect path (`matches::forfeit`) already moves the stored position.
5. **M: the stored Z is not run through the geodata on load.** `restore` sets `GeoEngine.getHeight(x, y, z)`; the port uses the column as stored. Left: `from_char` has no geodata, and a stored Z comes from a validated position.

## 5. Mounting (`mount`, `disarmWeapons`, `disarmShield`)

Java `Player.java:6412-6516`, `:6518-6730` vs `game_loop/admin/mounts.rs:90-260`, `game_loop/client/user_commands.rs:709`.

1. **M: `disarmWeapons` neither refuses on an equipped combat flag nor aborts the attack.** Java returns false when `_combatFlagEquippedId`, and calls `abortAttack()` after unequipping. Left: the flag is refused earlier on this path (`mountPlayer`'s item 9819 check), and no mount path is reachable mid-swing (noted in `disarm_hands`).

## Compared and found matching

- `exchangeItemsById`'s order (capacity, weight, destroy, add) where scripts do it; `dropItem` (both overloads): the ±25 scatter at z+20 for the process drop, the auto-destroy/protected rules, the `InventoryUpdate` and "You have dropped $s1."; `checkItemManipulation` (the world-object check is moot: an inventory item is always known).
- `isSpawnProtected`/`isTeleportProtected`/`setRecentFakeDeath`, `isFakeDeath`/`isAlikeDead`, `enableSkill`.
- `broadcastUserInfo` (UserInfo to self, coalesced 100 ms `CharInfo`, hidden players to GMs with the see-invisible variant and to their party), `broadcastTitleInfo` (the `CharInfo` carries the title), `broadcastPacket`, `updateAndBroadcastStatus`.
- `doInteract`'s store windows and the buff shop menu, `doAutoLoot` (herbs never shared, adena vs items), `canOpenPrivateStore` (both range rules, sell-buffs, dead, Olympiad, mounted, NO_STORE, casting), `tryOpenPrivateBuyStore`.
- `doPickupItem`'s trade-window refusal, the loot-owner refusal and its three messages, the combat-flag gate, the cursed-weapon branch, the party split (adena by `distributeAdena`, items by `getActualLooter`, the `C1_HAS_OBTAINED` lines), the `GetItem` broadcast.
- The equipment getters; `isWearingHeavy/Light/MagicArmor` have no caller outside `Player`.
- The request/transaction state (`onTransactionRequest`, `isRequestExpired`, `getActiveRequester`'s expiry), `startTrade`/`onTradeStart`/`onTradeConfirm`/`onTradeCancel`/`onTradeFinish`/`cancelActiveTrade` (Java's own name in the canceller's "C1 has cancelled the trade." kept).
- `setPrivateStoreType`'s `OfflineDisconnectFinished`, `setClan`'s clearing, `isClanLeader`.
- `mount(Summon)`'s siege gate, `mount(npcId, …)`, `mountPlayer`'s refusal ladder, `dismount`'s altitude/water rules, `SetupGauge(3, 0, 0)`, `storePetFood` (round 2 pets §2).
- `updatePvpTitleAndColor` (the five rungs, `®` wrapping, no demotion), `restoreExp`, `isLucky`, `stopAllTimers`.
- `setAccessLevel`'s `DefaultAccessLevel` promotion and GM test (`effective_access_level`).
- `restore`'s clan block (power grade 5 default, leader grade 1, pledge class), expiry resets, the subclass/exploit fallback (round 9 §1), `isDead` below 0.5 HP; `storeCharBase`'s base-class level/exp/sp/vitality while on a subclass, online time (offline shop counted as Java does), `online` 2 for an offline shop, `expBeforeDeath`; `storeCharSub`; `storeEffect`'s skip list (delete-on-leave, `LIFE_FORCE_OTHERS`, toggles unless necessary, mentoring, dances, one row per skill) and the reuse rows.

## Not reached

- `storeItemReuseDelay` and the premium item list (`loadPremiumItemList`, `updatePremiumItem`, `deletePremiumItem`) beyond their callers' shape.
- `restoreRecipeBook`'s dwarven/common split per class index (round 1 corrected the split; not re-read here), `restoreCharData`'s pet inventory restore.
- The forums (`getMail`, `getMemo`): community board forums, not modelled.
- `startOfflinePlay`: `OfflinePlay` is a custom feature, off on this dist.
- The wedding fields and `engageAnswer`: `AllowWedding` is off on this dist.
- `createDb`: the port's `create_character` was compared in round 9 §2.
- Outside this batch, noticed on the way: `pvp::update_pvp_flag` (Java `updatePvPFlag`, Player line 1860-1905) sends its `RelationChanged` without updating `known_relations`; Java puts it in the cache. A later `CharInfo` may resend one relation once. `Player.addItem`'s overflow drop (`add_item_dropping_overflow`) does not drop-protect the item for the player (`dropItem(..., true, true)`).
