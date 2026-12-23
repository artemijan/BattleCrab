# Parity audit 4: the manor

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Port line numbers are those before the fixes (a6f8caa49).

`AllowManor = True` on this dist (`General.ini`), so the manor runs in
ordinary play: several port comments still say it is off. `Seeds.xml` is
byte-identical on both sides; the `Manor` keys of `General.ini` and
`RateDropManor` match.

## 1. The period scheduler and the settlement (`CastleManorManager`)

1. **J: the boot mode.** Java's constructor tests `(hour >= ALT_MANOR_REFRESH_TIME && min >= maintenanceMin) || hour < approveTime || (hour == approveTime && min <= approveMin)`. The minute half ignores the hour, so a boot at 21:00–21:05 (22:00–22:05, 23:00–23:05) guesses APPROVED, and `min <= approveMin` makes a boot at 04:30 MODIFIABLE. Port `game_loop/manor/schedule.rs:52` (`boot_mode`) kept both. Effect in Java: the late-evening boot stays approved until the next evening (no setup window that night); the 04:30 boot stays editable for a day and skips that evening's rollover. Effect in the port, which fired a past APPROVED change at once (1.2): a restart at 21:03 after the server ran through 20:00 rolled the period a **second** time, settling and refunding a period that had just begun. **F**: the mode is decided on minutes of the day (maintenance from the refresh time for its length, editable until the approve time, approved after).
2. **M: a past cutover fired at once.** Java `scheduleModeChange` (this revision) moves the change to tomorrow for all three modes when today's time has passed, and waits at least a second. Port `schedule.rs:74` (`next_mode_change_millis`) did that for MODIFIABLE only and returned a past APPROVED/MAINTENANCE time to fire immediately (its comment cites a `Math.max(0, …)` that is not in this revision). **F**: tomorrow for every mode, and the 1 s minimum.
3. **M: no write at approval under `AltManorSaveAllActions`.** Java `changeMode`'s MODIFIABLE case ends with `storeMe()` when the option is on. Port `schedule.rs:156` wrote nothing. **F**: each owned castle is stored after its charge when the option is on.
4. **J: an unaffordable period ran free.** Java gates the charge on `!cwh.validateCapacity(requiredSlots) && castle.getTreasury() < manorCost`; a castle with warehouse room but too little treasury is "charged", `addToTreasuryNoTax` refuses the debit, and the period runs without being paid for. Port `game_loop/manor/settlement.rs:118` kept the `&&`. **F**: the setup is cleared and the leader warned when either test fails, as the check's own comment ("enough capacity and funds") and the warning mean.
5. **J (already not copied): the slot count.** Java counts a slot per crop line when `cwh.getAllItemsByItemId(matureId) == null`, which is never (the method returns an empty list), so it always counts 0. Port `settlement.rs:111` counts lines whose mature crop has no stack yet. Kept.
6. **J (already not copied): a consolation crop for nothing sold.** Java's settlement gives one mature crop 90 % of the time for every line set up, even when no crop was sold (`(start − amount) × 0.9 = 0 < 1`). Port `settlement.rs:41` pays only lines where something was sold. Kept.
7. **J (already not copied): shared period objects.** Java's rollover puts the same `SeedProduction`/`CropProcure` objects in the current and the next list, so seed purchases also lower the next period's displayed amounts (and, after a restart, its starting stock). Port `model/manor.rs` (`roll_period`) clones them. Kept.

## 2. Owner change and `//manor`

1. **M: taking a castle kept its manor.** Java `Castle.updateOwnerInDB(null)` (from `removeOwner`, the `//castlemanage … takeCastle` path) calls `CastleManorManager.resetManorData(castleId)`, clearing the four lists (and their rows under `AltManorSaveAllActions`). Port `game_loop/admin/castle.rs:196` (`take_castle`) left them. **F**: `manor::reset_manor_data`, with `ManorState::reset`.
2. **M: `//manor` with the manor off.** Java `getNextModeChange()` returns "Disabled" when nothing is scheduled. Port `admin/castle.rs:403` formatted a computed date. **F**.

## 3. Client packets

1. **V: bought seeds come without "You have obtained".** Java `RequestBuySeed` adds each line with `player.addItem(BUY, id, count, manager, true)`, which sends `YOU_HAVE_OBTAINED_S2_S1` / `YOU_HAVE_OBTAINED_S1`. Port `game_loop/manor/packets.rs:317` added silently. **F**.
2. **M: no flood protector on seed purchases.** Java checks `canPerformTransaction()` ("You are buying seeds too fast!") before anything else, then answers a malformed batch with `ActionFailed`. Port `packets.rs:206` had neither. **F**.
3. **M: no `ActionFailed` after the over-the-cap punishment.** Java sends `ActionFailed` after `handleIllegalPlayerAction` when the total passes `MAX_ADENA`. Port `packets.rs:264` did not. **F**.
4. **M: no write of the seed stock under `AltManorSaveAllActions`.** Java calls `updateCurrentProduction` after a sale. Port wrote nothing. **F**: the castle is stored after a sale when the option is on.
5. **M: batch cap.** Java refuses a batch longer than `PlayerConfig.MAX_ITEM_IN_PACKET` (the largest inventory size, 250 here) in all four packets. Port `packets.rs:70` / `packets.rs:358` used 1000. **F**.
6. **V: crop sales say nothing.** Java `RequestProcureCropList` takes the fee with `reduceAdena(FEE, fee, manager, true)` ("S1 adena disappeared"), the crops with `destroyItem(FEE, …, true)` ("S2 S1(s) disappeared") and pays with `addItem(REWARD, …, true)` ("You have obtained"). Port `packets.rs:466`–`478` did all three silently. **F**.
7. **M: no weight or slot check on crop sales.** Java adds up the rewards' weight (`count × reward weight`, the crop count standing in for the reward count) and slots and refuses with `YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT` / `YOUR_INVENTORY_IS_FULL`. Port `packets.rs:389` checked neither. **F**, Java's arithmetic as written.
8. **M: the fee shortfall message.** Java sends `FAILED_IN_TRADING_S2_OF_S1_CROPS` (crop, count) and then `YOU_DO_NOT_HAVE_ENOUGH_ADENA`. Port `packets.rs:455` sent only the second. **F**.
9. **J: the procure write goes to the wrong castle.** Under `AltManorSaveAllActions` Java calls `updateCurrentProcure(castleId, updateList)` with the *manager's* castle for every line, so a crop sold to another manor's procure is written against the wrong castle (and not written at all). Port wrote nothing. **F**: each manor whose procure a sale changed is stored.
10. **M: `RequestManorList`.** Java answers `ExSendManorList.STATIC_PACKET`: every castle, manor on or off. Port `game_loop/client/dispatch.rs:686` sent the seed catalogue's castles, or an empty list with the manor off. **F**: every castle, by id.

## 4. Sowing and harvesting

1. **V: the seed is never spent.** Java's `Sow` effect consumes the seed (`destroyItemByItemId(seedId, 1, …, false)`) before the roll and does nothing without one. Port `game_loop/skills/effects/gathering.rs:281` left that to the item-skill path, but a seed's `default_action` is `SEED` (`ActionType::Other`) and skill 2097 has no item consume, so `check_consume` (`items/etc_item.rs:817`) never destroyed it: one seed sowed forever. **F**: `apply_sow` takes the seed, silently.
2. **V: the seed handler's target checks.** Java `Seed.onItemUse` answers a non-monster, a raid or a chest with `THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING` and a corpse with `INVALID_TARGET`; whether the monster can be sown is left to the `Sow` effect (the skill is cast and nothing happens, the seed kept). Port `items/etc_item.rs:573` answered all of these, and a live monster that cannot be sown, with `INVALID_TARGET` and cast nothing. **F**: Java's checks in Java's order.
3. **J: the sow chance has no floor.** Java's `Math.max(basicSuccess, 1);` discards its result, so a large level gap makes sowing always fail, against its own "chance can't be less than 1%". Port `gathering.rs:420` copied it. **F**: floored at 1 %.
4. **V: a failed harvest is silent.** Java sends `THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN` on a corpse whose seed did not take and `THE_HARVEST_HAS_FAILED` on a failed roll. Port `gathering.rs:463`/`466` sent nothing. **F** (new `sm_ids` 892, 893, checked against `SystemMessageId`).
5. **V: the party is not told of a harvest.** Java sends `C1_HARVESTED_S2` / `C1_HARVESTED_S3_S2_S` to the other party members. Port did not. **F** (new `sm_ids` 1137, 1138).
6. **J: the harvest messages.** Java picks between the one- and many-item messages by the *harvester's* stack count (`item.getCount()`), names the harvester in `YOU_HAVE_OBTAINED_S2_S1`, and gives the party message its count before the item (`$s3` would then be the crop name). The port's own message already went by the crop and its count; the new party message does too, with the item as `$s2` and the count as `$s3` like the sweeper's. **F** with 4.5.

New `sm_ids`: `THE_HARVEST_HAS_FAILED` 892, `THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN` 893, `C1_HARVESTED_S3_S2_S` 1137, `C1_HARVESTED_S2` 1138, `THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING` 1516.

## Compared and found matching

- `CastleChamberlain.onNpcManorBypass` (requests 3, 4, 5, 7, 8; owner and maintenance gates; `-1` manor id), the chamberlain's `manor` page gate and help pages.
- `ManorManager`: first talk (lord page), help pages, `onNpcManorBypass` requests 1 (own castle only, `HERE_YOU_CAN_BUY_ONLY_SEEDS_OF_S1_MANOR`), 2, 3, 4, 5, 6 (buylist `300000 + npcId`), 9.
- `RequestBypassToServer`'s `manor_menu_select` gate (manor on, last folk NPC, `canInteract`).
- `RequestSetSeed` / `RequestSetCrop`: reading, the item checks, modifiable and privilege gates, the limit and price filters (`getSeedByCrop(cropId, castleId)` for crops).
- `RequestBuySeed`: castle and manager gates, per-line checks, weight then slots then adena, treasury credit.
- `RequestProcureCropList`: item and procure validation, reward count, the 5 % cross-manor fee.
- Server packets: `ExShowSeedInfo`, `ExShowCropInfo`, `ExShowManorDefaultInfo`, `ExShowSeedSetting`, `ExShowCropSetting`, `BuyListSeed`, `ExShowSellCropList`, `ExShowProcureCropDetail`, `ExSendManorList` (layouts and filters).
- `changeMode`: the APPROVED settlement (payout of mature crops, refund of unspent money, rollover, gate of the next period on the treasury), the MAINTENANCE notice, the charge; `getManorCost`; `storeMe`, the autosave and the shutdown save; the database load and its unknown-id filter.
- `Attackable.setSeeded` (the crop count with the strong-type skills and the high-level bonus, × `RateDropManor`), the seeded corpse's longer decay, the reset on respawn.
- `Harvester.onItemUse`; `Harvesting.calcSuccess`; the `Sow` result message to the party; the `Sow`/`Harvesting` owner checks.

## Not reached

- `RequestProcureCropList` takes the manager's castle from `npc.getCastle()` (by zone) and refuses when its `manor_id` parameter differs; the port trusts the parameter. Not checked manager by manager against the spawns and castle zones.
- `SellListProcure`: a Java server packet nothing sends.
- How the client draws the manor windows.
