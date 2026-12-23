# Parity audit 12: item conditions, item timers, daily missions (core-ai batch 3)

Java = L2J_Mobius 368d1d560b0, under `java/org/l2jmobius/gameserver/`: `util/DocumentBase.java` (1464), `util/DocumentItem.java` (300), `cache/PaperdollCache.java` (131), `taskmanagers/ItemAppearanceTaskManager.java` (96), `ItemLifeTimeTaskManager.java` (96), `ItemManaTaskManager.java` (101), `ItemsAutoDestroyTaskManager.java` (106), `BuyListTaskManager.java` (136), `MessageDeletionTaskManager.java` (133), `PlayerAutoSaveTaskManager.java` (105), `handler/ItemHandler.java` (97), `handler/AbstractDailyMissionHandler.java` (207), `handler/DailyMissionHandler.java` (69). Read alongside, for the callers: `model/item/instance/Item.java` (`endOfLife`, `scheduleLifeTimeTask`, `decreaseMana`, `scheduleConsumeManaTask`, `scheduleVisualLifeTime`, `onVisualLifeTimeEnd`), `model/item/ItemTemplate.java` (`addFunctionTemplate`, `getStats`, `attachCondition`), `model/item/EtcItem.java`, `model/buylist/Product.java`, `Player.dropItem` (both overloads), `Npc.dropItem`, `managers/ItemsOnGroundManager.load`, `Mail.returnToWh`, `managers/MailManager`, `data/holders/ArmorSet.java`, the stat finalizers. Port = `crates/gameserver/src`: `data/item_cond.rs`, `data/item_data/parse.rs`, `game_loop/items/{life_time,item_mana,appearance,ground_items,armor_sets,etc_item}.rs`, `game_loop/commerce/shop.rs`, `game_loop/mail/expiry.rs`, `game_loop/net/persistence.rs`, `game_loop/clans/mission.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was run; it was compiled with `cargo clippy --all-targets -D warnings`. New tests: `data/item_cond.rs` (`every_condition_element_and_attribute_on_the_dist_is_parsed`), `data/item_data/tests.rs` (`only_an_etc_item_takes_its_handler`), `game_loop/tests/shadow_weapons_tests.rs` (`a_shadow_weapon_taken_off_inside_the_beat_window_drains_again_once_worn`), `game_loop/tests/items_tests/ground.rs` (`a_player_dropped_herb_follows_the_player_gate`).

## 1. `DocumentBase`: the `<conditions>` parser

`DocumentBase`'s only subclass in Salvation is `DocumentItem`; `ArmorSetData` reads its own XML and the armour-set files carry no condition blocks (the elements in `stats/armorsets/` are `set`, `requiredItems`, `optionalItems`, `skills`, `skill`, `stats`, `stat`, `item`). `parseTemplate`, `attachFunc` and `processAlternativeFuncFormat` are never reached from `DocumentItem`, which reads `<stats>` itself (§2).

What the dist uses, counted off the XML with no parser in between: 2196 `<conditions>` blocks (2099 with `msgId`, 655 with `addName`, none with `msg`), every block with exactly one child; 2413 `<player>`, 191 `<and>`, 1 `<target>`; no `<or>`, `<not>`, `<using>` or `<game>`. The 25 attribute kinds (`races` 822, `flyMounted` 453, `categoryType` 261, `level` 243, … `target levelRange` 1) are exactly the arms `item_cond::player_condition`/`target_condition` implement.

Compared and matching: the lower-cased attribute switch (`SiegeZone`, `MinimumVitalityPoints`, `MaximumVitalityPoints` only match because of it); `joinAnd` (one leaf bare, several an `And` in document order); an unknown attribute contributing nothing while its siblings build; an element with nothing recognised being Java's `null`, skipped by `checkCondition`; `levelRange` built only when the split gives two parts; `getFirstChild` on the block and on `<not>` taking the first element child only; an empty `<and>`/`<or>` kept (true / false); `msg` over `msgId`, `addName` read only on the id branch for a positive id; several blocks on one item kept as a list, each with its own message; the `StringTokenizer` + `trim` lists (`clanHall`, `class_id_restriction`, `instanceId`, `insideZoneId`); `isOnSide` against `CastleSide`.

1. **M, F (test): nothing guarded against a dropped element or attribute.** The existing census counts what the parser kept, so an element it ignored (`<using>`, `<game>`) or an attribute arm it lacks (about 80 of `parsePlayerCondition`'s and `parseTargetCondition`'s arms: `hp`, `mp`, `charges`, `souls`, `checkAbnormal`, `npcIdRadius`, …) would have vanished without a trace. The new test reads every block straight off the XML and fails on an element outside `and`/`or`/`not`/`player`/`target` or on an attribute that does not parse to a condition on its own. The missing arms stay unported: no item on this dist uses them, and each would need an evaluator too.
2. **M kept: a malformed value drops the attribute.** Java's `Integer.decode`/`Race.valueOf`/`CategoryType.valueOf` throw on a bad value and lose the whole file ("Error loading file"); the port drops the one attribute. Every value on this dist parses, so it is unobservable.

## 2. `DocumentItem`: the item reader

Compared and matching: the child order rules (`<set>`/`<table>` after the item exists throw and lose the item in Java; no item on this dist has one after `<stats>`/`<skills>`/`<capsuled_items>`/`<conditions>`); `parseBeanSet`'s trimming; `<stats><stat type>` as an `add` template (only the stats a finalizer reads matter: `moveSpeed` (15 items) and `magicSuccRes` (2) are `Stat`s with no finalizer, so Java never reads them off an item either, and the port's dropping them is the same); the elemental power/resistance stats setting the template attribute (`ItemTemplate.addFunctionTemplate`); no item declares one stat twice, so `_funcTemplates.put` replacing an earlier one is unobservable; `<capsuled_items>` with `minEnchant`/`maxEnchant`; `<skills>` `type`, `type_chance`, `type_value`; `additionalName` (14922 items) is read by nothing in Java; element-value children (`<icon>…</icon>`) appear on no item.

1. **V left: `<skill subLevel>` is not read.** 26 talismans (Talisman - Abundance 21364 at sub-levels 2001-9004, items in 24300-24399 and 26400-26499) all grant the skill's level-1 base effect (P. Atk +154, M. Atk +181) instead of their variant (Tactics resistances, Morale crits, Physique HP/MP/CP, the high-grade P./M. Def lines). `ItemSkill` has no sub-level, and the grant path (`item_skills.rs`, `OptionSkills` keyed id → level, the passive pump's `skill_data.get(id, level)`) loses it again downstream. The fix runs through the Inventory paperdoll listeners (items A this round) and the skill book; it needs its own pass. Fixed in round 13 (`parity-audit-2026-12-23-round13-skill-trees-item-data.md` §6).

## 3. Task managers

### 3.1 `ItemLifeTimeTaskManager`

Java registers every timed `Item` from its constructor and from `EnterWorld`, wherever it lies, and sweeps every second; `endOfLife` returns early when the owner is offline (the entry is still removed, so the item waits for the next login). The port keeps one check per online player over the bag and the private warehouse, re-armed for the nearest stamp or 60 s. Compared and matching: unequip, destroy from the inventory or the warehouse, `S1_HAS_EXPIRED` with the item id. Kept (documented in the module): an item moved into the bag with under a minute left can outlive its stamp by under a minute; a timed item in a pet's bag, the clan warehouse or a mail is not swept (Java's `destroyItem` on the player's own inventory fails for those anyway).

### 3.2 `ItemManaTaskManager`

1. **V, J, F: a shadow item taken off inside the beat window stopped draining for good.** `run` calls `decreaseMana(item.isEquipped())`, the worn state as the reset flag. Taken off before the beat, the point is spent but `_consumingMana` stays set and nothing clears it again, so every later equip finds the flag set and never re-arms: the weapon loses one point per equip and is otherwise permanent. The port reproduced it on purpose. Now the beat always clears the flag (`on_mana_tick` passes `true`); a worn item re-arms as before, an unworn one waits for the next equip. The point the beat spends on an item taken off inside the window is kept. Test `a_shadow_weapon_taken_off_inside_the_beat_window_drains_again_once_worn`.

Compared and matching: the 60 s rate, offline owner and offline-trade skip, the 10/5/1 warnings, the 0 branch (message, unequip, destroy), the one point per equip and per login.

### 3.3 `ItemAppearanceTaskManager`

Compared and matching: the end time stamped on apply, `scheduleVisualLifeTime` at load ending an expired look silently, `onVisualLifeTimeEnd` (set skills, the three variables, `UserInfo`, `InventoryUpdate`, the enchanted/plain message). Kept as documented in `appearance.rs`: a look on a warehoused item ends at the next load; the whole `UserInfo` is sent.

### 3.4 `ItemsAutoDestroyTaskManager`

1. **M, F: a player-dropped herb was gated like an NPC drop.** `auto_destroy_delay` applied `Npc.dropItem`'s either/or gate (`AUTODESTROY_ITEM_AFTER > 0` for an ordinary item, `HERB_AUTO_DESTROY_TIME > 0` for a herb) to every source and then added the player flags. `Player.dropItem` has no herb arm: it wants `AUTODESTROY_ITEM_AFTER > 0 && DESTROY_DROPPED_PLAYER_ITEM` and the equipable sub-gate for every item. The gate is now per caller; the delay is still `run`'s (template `auto_destroy_time`, else the herb delay for a herb, else the ordinary one). Test `a_player_dropped_herb_follows_the_player_gate`.
2. **M, J kept fixed: reloaded ground items.** `ItemsOnGroundManager.load` re-adds unprotected items, and `addItem` restamps `setDropTime(now)`, so every restart gives the litter a fresh full delay. The port honours the stored stamp and arms the remaining time; the comment on `restore_from_db`, which said Java "gets this right implicitly", is corrected.
3. **M kept: granularity.** Java sweeps every 5 s and destroys once the delay is passed, so up to 5 s late; the port fires on the delay.

Compared and matching: protected items, cursed-weapon exemption, the `AUTODESTROY_ITEM_AFTER == 0 ? 3600000` fallback (unreachable: every gate that lets a non-herb in wants it above 0).

### 3.5 `BuyListTaskManager`

Compared and matching: `decreaseCount` arms the deadline only when none is held (`add` is `putIfAbsent`), so the clock starts at the first sale after a restock; `restock` back to `maxCount` with the deadline cleared; the save on every decrease and restock.

1. **M, J kept fixed: restart.** `Product.restartRestockTask` passes the *remaining* time to `update`, which stores it as an absolute deadline, so every pending restock fires on the first sweep after boot. The port resumes the real deadline.
2. **M kept: granularity.** Java's product sweep runs every 60 s; the port fires on the deadline (the shortest dist delay is an hour).

### 3.6 `MessageDeletionTaskManager`

Compared and matching: sender online → its warehouse and the "mail was returned" message; sender offline → `returnToWh(null)`, the items' owner (the sender) getting them in the warehouse; the receiver's message when online; the message deleted either way. Kept: J, fixed in round 1, system mail (sender -1) with the receiver offline goes to the receiver's warehouse instead of being deleted; the port also refreshes the receiver's unread count (`ExUnReadMailCount`), which Java does not; 10 s sweep vs exact timer.

### 3.7 `PlayerAutoSaveTaskManager`

Compared and matching: registered at load with `CharacterDataStoreInterval`, removed at logout, at most one save per second (Java's `break`), the item tables only with `UpdateItemsOnCharStore`, offline traders saved too (Java's `isOnline()` stays true for them). Java picks the first due entry in hash order, the port the lowest object id.

## 4. `PaperdollCache`

Compared and matching: `getBaseStatValue` sums each complete set's stat bonus once (the `appliedSets` guard), `getArmorSetEnchant` is the highest `getSetEnchant` over the worn sets, with the lowest enchant over the five armour slots of a complete set and 0 otherwise; `getStats` sums the worn templates' `add`/`set` values per stat, which the port's per-finalizer sums over `item_stats` reproduce. The port computes on demand where Java caches and clears; no observable difference.

## 5. `ItemHandler`

1. **M, F: an armour's `handler` was kept.** `handler` is an `EtcItem` field (`EtcItem._handler`; `getHandler(EtcItem)` takes `item.getEtcItem()`, null for armour and weapons). 33 hair accessories (40329 Santa Hat and others) declare `ItemSkills`; the port stored it on the template. They are equipable, so the use path never reached it, but any handler test would have seen it. `parse.rs` now reads `handler` for `EtcItem` only. Test `only_an_etc_item_takes_its_handler`.

Compared and matching: lookup by simple class name; `ChangeCharacterNameItem` (one item) is on the dist but has no registered handler in Java, and has none in the port; `EventItem` and `BlessedSoulShots` are registered in Java but no item names them.

## 6. Daily missions: `AbstractDailyMissionHandler`, `DailyMissionHandler`

Compared and matching: `getStatus`/`getProgress`/`isRecentlyCompleted` off the entry, `NOT_AVAILABLE` and 0 without one; `requestReward`'s two branches (one-time → `COMPLETED` and the `DAILY_MISSION_ONE_TIME` list; repeatable → `DAILY_MISSION_COUNT` + 1, `NOT_AVAILABLE`, progress 0); `lastCompleted` and the in-memory recently-completed flag; `giveRewards` (clan reputation −200 with its message, fame −300 clamped with its message and `UserInfo`, items through `addItem(REWARD, …, true)`); `storePlayerEntry` as a `REPLACE`. The registry is the `MissionHandler` enum, filled from the mission XML's handler name. Kept fixed from earlier rounds: F14 (`isLevelUpMission` paid every level reward at any level) and F117 (a counting handler's first claim after the count is reached failed). The ten concrete handlers belong to another batch this round.

## 7. Left

1. **V: talisman sub-levels** (§2.1).
2. **M: the condition arms no item uses** (§1.1), guarded by the new test.
