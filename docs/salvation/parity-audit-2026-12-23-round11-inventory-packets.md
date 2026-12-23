# Parity audit 11: items and inventory packets outside the shops (core-network batch 4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/` (the client and server packets named below), with the parts of `model/item/holders/ItemInfo.java`, `model/item/instance/Item.java` (`isAvailable`, `getLocationSlot`, `getSpecialAbilities`), `Player.sendItemList/sendInventoryUpdate/reduceAdena` and `model/actor/Npc.INTERACTION_DISTANCE` they call. Port = `crates/gameserver/src`: `game_loop/items/handlers.rs`, `game_loop/items/equip.rs`, `game_loop/items/item_reuse.rs`, `game_loop/items/ground_items.rs`, `game_loop/items/ensoul.rs`, `game_loop/items/appearance.rs`, `game_loop/commerce/shop.rs`, `game_loop/social/chat/mod.rs`, `game_loop/client/flood.rs`, `network/enter_world.rs`, `network/trade.rs`, `network/server_packets/{ground_item,ensoul,appearance,npc,skill,games}.rs`, `network/client_packets/items.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `C:UseItem`, `C:RequestUnEquipItem`, `C:RequestDropItem`, `C:RequestDestroyItem`, `C:RequestItemList`, `C:RequestSaveInventoryOrder`, `C:RequestPreviewItem`, `S:ShopPreviewInfo`, `S:ShopPreviewList`, `S:ItemList`, `S:ExQuestItemList`, `S:InventoryUpdate`, `S:AbstractInventoryUpdate`, `S:AbstractItemPacket`, `S:PetInventoryUpdate`, `S:GetItem`, `S:SpawnItem`, `S:DropItem`, `S:ExUseSharedGroupItem`, `C:RequestExRqItemLink`, `S:ExRpItemLink`, `enums/ItemListType`, `enums/InventorySlot`, `C:ensoul/RequestItemEnsoul`, `C:ensoul/RequestTryEnSoulExtraction`, `S:ensoul/ExEnSoulExtractionResult`, `S:ensoul/ExEnsoulResult`, `S:ensoul/ExShowEnsoulExtractionWindow`, `S:ensoul/ExShowEnsoulWindow`, `C:appearance/RequestExCancelShape_Shifting_Item`, `C:appearance/RequestExTryToPutShapeShiftingEnchantSupportItem`, `C:appearance/RequestExTryToPutShapeShiftingTargetItem`, `C:appearance/RequestShapeShiftingItem`, `S:appearance/ExChooseShapeShiftingItem`, `S:appearance/ExCuriousHouseMemberUpdate`, `S:appearance/ExPutShapeShiftingExtractionItemResult`, `S:appearance/ExPutShapeShiftingTargetItemResult`, `S:appearance/ExShapeShiftingResult`.

The batch note counted two units as not ported; both (`PetInventoryUpdate`, `ShopPreviewList`) were ported in round 7, so nothing was left to port.

## 1. Using, unequipping, destroying (`UseItem`, `RequestUnEquipItem`, `RequestDestroyItem`)

Java `UseItem.java:75-385`, `RequestUnEquipItem.java:50-128`, `RequestDestroyItem.java:57-243` vs `game_loop/items/handlers.rs:39` `handle_use_item`, `:180` `equip_allowed`, `:257` `handle_request_un_equip_item`, `:359` `handle_request_destroy_item`, `game_loop/items/equip.rs:16` `use_equipable_item`, `game_loop/items/item_reuse.rs`.

1. **V: taking an item off by its paperdoll slot said nothing.** After `unEquipItemInBodySlotAndRecord`, Java sends "$s1 has been unequipped." (or the `+$s1 $s2` form for an enchanted item) for the first item taken off, then the `InventoryUpdate` (`RequestUnEquipItem.java:107-127`). The port sent only the update. **F** `send_equip_line(…, false)` for the worn item when anything came off. Test `unequip_by_slot_says_the_item_came_off`. (Round 10 put the same line into `use_equippable_item_now` for the `UseItem` path; this is the drag-off path, which never goes through it.)
2. **M: `UseItem`'s `ON_ITEM_USE` event is not dispatched.** Left: no script on the dist listens to it.
3. **M: `UseItem`'s GM branch runs `admin_use_item` without Java's `obj.isItem()` test.** Left: `admin_use_item` searches the inventories itself and answers a missing id the same way.

Compared and matching: the gate order of `UseItem` (jail, trade, store, item lookup, quest item with the F215/F216 fixes, block/control/alike-dead, dead/`canManipulateWithItemId`, `checkCondition`, fishing 6535-6540, the karma teleport skills, the two reuse checks with `reuseData` and `sendSharedGroupUpdate`, `onActionRequest`), the equipable branch (formal wear, combat flag, blocked slot, hands/mount/disarm/cursed, DECO/BROOCH_JEWEL/AGATHION slots, over-enchant, the cast/swing deferral), the reuse stamp after a successful handler; `RequestUnEquipItem`'s refusals (with F260 kept); `RequestDestroyItem` end to end.

## 2. Dropping and the ground-item packets (`RequestDropItem`, `DropItem`, `SpawnItem`, `GetItem`)

Java `RequestDropItem.java:63-226`, `serverpackets/DropItem.java:46-66`, `SpawnItem.java:38-57`, `GetItem.java:38-48` vs `game_loop/items/ground_items.rs:138` `ground_item_view`, `:740` `handle_request_drop_item`, `network/server_packets/ground_item.rs`.

1. **M: a dropped augmented or soul-crystalled item showed as plain.** `DropItem` and `SpawnItem` end with `getAugmentation() != null` and `getSpecialAbilities().size()` (the filled regular soul crystal slots). The port wrote two zeros, on the assumption that a ground item loses those; since `GroundItem.carried` it keeps the dropped instance. **F** `GroundItemView.augmented` / `special_abilities` from `carried`. Test `a_dropped_instance_shows_its_augment_and_soul_crystals`.
2. **M: the toss (`DropItem`) of a player's drop still writes the two zeros.** `spawn_ground_item` broadcasts before the caller attaches `carried` (42 call sites). Left: the `SpawnItem` every later viewer gets is right.
3. **M: a worn item dropped is unequipped with an `InventoryUpdate`.** Java unequips with `unEquipItemInSlot`, `broadcastUserInfo` and a full `sendItemList()` (`:202-207`). Left: the update carries the same change.
4. **M: the drop flood gate is charged before the dead check.** Java returns for a dead player before `canDropItem()`. Left: the hoisted gate, as every other.

Compared and matching: the rest of `RequestDropItem`'s gates in Java's order (with the documented GM asymmetry and the skill-name fallback), the 150/50 range, the adena-drop GM warning; the `GetItem` layout.

## 3. The item lists and the item row (`ItemList`, `ExQuestItemList`, `InventoryUpdate`, `AbstractInventoryUpdate`, `AbstractItemPacket`, `PetInventoryUpdate`, `ExRpItemLink`, `ItemListType`, `InventorySlot`)

Java `AbstractItemPacket.java:75-125`, `ItemInfo.java:99-160` / `:360-376`, `AbstractInventoryUpdate.java:36-135`, `ItemList.java:42-76`, `ExQuestItemList.java:42-75`, `Player.sendItemList` (`Player.java:14915`) vs `network/enter_world.rs:68` `write_item_entry`, `:179` `item_list`, `:277` `item_changes_packet`, `:785` `ex_quest_item_list`, `game_loop/character/inventory.rs:33` `send_inventory_item_list`.

1. **M: a quest item's T1 byte was 0.** `isQuestItem() || equipped ? 0xFF : getLocation()`: every `ExQuestItemList` row carries 0xFF. **F** Test `a_quest_item_row_writes_ff_in_t1`.
2. **M: T1 of an unworn item is 0, not `Item._locData`.** Java writes the slot the client saved with `RequestSaveInventoryOrder`. Left: the port keeps no per-item location; it keeps the saved order as the list order (`apply_inventory_order`, persisted as the running position). Flagged for the main agent: whether the client's grid honours list order or wants T1.
3. **M: the time field differed at the edges.** `getTime()` is `_time > 0 ? _time : _visualExpiration > 0 ? _visualExpiration : -9999`; the port wrote the item's own remaining time even when it was 0 or negative, and ignored a restyle's time on a time-limited item. **F** Java's expression.
4. **V: "available" is always 1.** Java writes `Item.isAvailable()`, the template's `<cond>` blocks tested on the owner, so an item the player cannot use shows red. Left: `write_item_entry` has 30 callers and no world; flagged for the main agent.
5. **M: two changes of one item made two rows.** `AbstractInventoryUpdate` keys its rows by object id, so a later change replaces an earlier one (the ensoul and shape-shift paths add the same item more than once). **F** `item_changes_packet` keeps one row per object id, the last change. Test `inventory_update_writes_one_row_per_item`.
6. **M: `sendItemList` and `sendInventoryUpdate` are not debounced.** Java batches them through 250 ms tasks. Left: one-update batching is the F131 decision.

Compared and matching: the mask bits (`ItemListType`) and their blocks; `ItemList` phases 1 and 2 with the inventory block; `ExQuestItemList`'s two phases; the `InventoryUpdate`/`PetInventoryUpdate` header; `ExRpItemLink` (one row); the `InventorySlot` order (`PAPERDOLL_ORDER`, `LRHAND` = right hand).

## 4. `RequestItemList`, `RequestSaveInventoryOrder`, `RequestExRqItemLink`, `ExUseSharedGroupItem`

1. Compared and matching: `isInventoryDisabled()`; the 125-entry cap and the `INVENTORY`-only filter; the `isPublished()` gate; the seconds conversion of both times.

## 5. Try-on (`RequestPreviewItem`, `ShopPreviewInfo`, `ShopPreviewList`)

Java `RequestPreviewItem.java:110-241` vs `game_loop/commerce/shop.rs:944` `handle_request_preview_item`.

1. **M: the try-on was not flood-gated.** `canPerformTransaction()` → "You are buying too fast." (`:120-124`). The flood table listed the packet as unported. **F** charged in the handler, with the text, as `RequestDestroyItem` does; `flood.rs` docs and `opcodes_map_to_the_java_call_sites` updated.
2. **M: a GM could try items on with no merchant targeted.** Java lets a GM past the type and range gate (`:132-138`) but then returns at "Null merchant!" (`:146-151`). **F** the merchant is required after the count check; the range is Java's 2D 250 (`isInsideRadius2D`) instead of the shop's `can_interact`. Test `a_gm_try_on_needs_a_merchant_targeted`.
3. **M: "You can not try those items on at the same time." came with `ActionFailed`.** Java sends the message only (`:209-213`). **F**
4. **M: the fee did not go through `reduceAdena(…, true)`.** A paid try-on says "$s1 adena disappeared."; one the player cannot afford gets "You do not have enough adena." from `reduceAdena` and again from the packet (a Java quirk, kept), with no `ActionFailed`. The port took the adena silently and answered a shortfall once, with `ActionFailed`. **F** `inventory::reduce_adena`. Test `a_try_on_pays_through_reduce_adena`.

Compared and matching: the 100-item read cap, the karma gate, `_listId >= 4000000`, the false-list and false-item punishments, the slot mapping (slotless items at `PAPERDOLL_TOTALSLOTS`), the Kamael skips, the `MAX_ADENA` punishment, the wear-off task; `ShopPreviewInfo` (19 slots, right hand twice) and `ShopPreviewList`.

## 6. Soul crystals (`RequestItemEnsoul`, `RequestTryEnSoulExtraction`, the four ensoul server packets)

Java `RequestItemEnsoul.java:45-288`, `RequestTryEnSoulExtraction.java:46-133` vs `game_loop/items/ensoul.rs:392`, `:661`, `network/server_packets/ensoul.rs`.

1. Compared and matching: the read (the last entry's type drives the slot gate), the eight state refusals with FREEZING carrying on, the item refusals, the per-entry loop with its quirks (documented on the handler), the update, the re-grant on a worn weapon, the result; the extraction's position fallback, the empty-fee return (no grade on the dist has a removal fee), the fee check, the rune and the full item list; all four server layouts. The duplicate item rows Java collapses are now collapsed by §3.5.

## 7. Appearance stones (the four shape-shifting client packets and five server packets)

Java `RequestExTryToPutShapeShiftingTargetItem.java:45-113`, `RequestExTryToPutShapeShiftingEnchantSupportItem.java:50-156`, `RequestShapeShiftingItem.java:55-300`, `RequestExCancelShape_Shifting_Item.java:35-45` vs `game_loop/items/appearance.rs:284` `handle_put_target`, `:335` `handle_put_extract`, `:440` `handle_cancel`, `:453` `handle_apply`, `network/server_packets/appearance.rs`, `games.rs:245`.

1. **J: a NORMAL stone's consumed extract item is reported as modified.** Java destroys it and then adds it to the update with `addModifiedItem` (`:255`), so the client keeps a stale row. The port reports the removal. Left as the port has it.
2. **M: `isCrafting()` is not in the busy gate.** Left: Java sets and clears it inside one recipe packet, so no other packet can see it set.

Compared and matching: the busy gate and its two replies, the target and extract checks in order, `AppearanceStone.checkConditions`, the adena and stone checks, the four stone kinds, the lifetime, the update, the success packet and the paperdoll refresh; `ExChooseShapeShiftingItem` (target and type ordinals), `ExPutShapeShiftingTargetItemResult`, `ExPutShapeShiftingExtractionItemResult`, `ExShapeShiftingResult`, `ExCuriousHouseMemberUpdate`.

## Not reached

- `AbstractItemPacket.writeItem(ItemInfo, count)` (the trade-row variant that writes 1 for `customType2`) and the `TradeItem`/`WarehouseItem`/`Product` `ItemInfo` constructors: the store and warehouse batches.
- `Item.isAvailable()` per caller (§3.4).
