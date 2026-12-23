# Parity audit 4: the auction house

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (paths below are under `java/org/l2jmobius/gameserver/` or `dist/game/data/scripts/`).
Port = `crates/gameserver/src/` (paths below are relative to it; line numbers are from before the fixes, a6f8caa49).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (copied, or deliberately not copied).
Clan hall auctions were checked in round 2 and are left out.
Status (2026-12-23): all V and M findings fixed (**F**); the J findings are marked with what the port does.

Salvation has both auction houses: the commission auction house
(`ItemCommissionManager`, the `CommissionManager` NPC, `RequestCommission*`)
and the item auction (`ItemAuctionManager`, `ItemAuctionInstance`,
`ItemAuction`, `ItemAuctionLink`, `ItemAuctions.xml`: one instance, the Giran
auctioneer 34328 on Saturdays at 17:00).

## 1. Commission auction house

No differences found; see "Compared and found matching". The three
deliberate departures already on the plan (F113 every voucher is spent, F114
`isAvailable`'s inverted casting test, F115 `hasCommissionItems` compares the
character id) were re-read and stand.

## 2. Item auction: bidding

1. **V: the escrow is silent.** Java `ItemAuction.reduceItemCount` calls `player.reduceAdena(FEE, count, player, true)`: an `InventoryUpdate` and `S1_ADENA_DISAPPEARED`. Port `game_loop/items/item_auction.rs:475` (local `reduce_adena`, :825) took the adena from the `Inventory` component with no packet. Effect: after a bid the client still showed the old adena count and no message. **F**: `inventory::reduce_adena`. Test `a_bid_shows_the_adena_it_takes`.
2. **V: the refund of a cancelled bid is silent.** Java `increaseItemCount` is `player.addAdena(REFUND, count, player, true)`: "You have earned s1 adena" and the update. Port `item_auction.rs:641` (local `add_adena`, :838) used `inventory::add_inventory_item` alone. Effect: the adena came back invisibly until the next inventory refresh. **F**: `inventory::give_item_with_earned_message`. Test `a_canceled_bid_refund_is_announced`.
3. **M: an equal bid took the lead.** Java keeps `_highestBid` and moves it in `onPlayerBid` only when the new bid is strictly higher (`registerBid` refuses only a lower bid); the constructor picks the first of the highest loaded bids. Port `model/item_auction.rs:100` (`highest_bid`) took `max_by_key`, the last of equal bids, and `item_auction.rs:508` sent "You were outbid" to the previous leader whenever another player bid. Effect: a second player matching the top bid became the winner, and the first was told they were outbid. **F**: `ItemAuction::highest_bidder` moved only by `note_bid` (also run over the loaded bids in `db/queries/commerce.rs`); the outbid message goes only when the lead changes. Test `an_equal_bid_leaves_the_earlier_bidder_in_front`.
4. **M: the packet's bid cap.** Java `RequestBidItemAuction` drops a bid only past `Inventory.MAX_ADENA` (`MaxAdena`, 9 999 999 999 999 on this dist); `registerBid` then answers a bid over 100 bn with `THE_HIGHEST_BID_IS_OVER_999_9_BILLION…`. Port `item_auction.rs:734` dropped everything over 100 bn at the packet. Effect: no message for such a bid. **F**: the packet gate uses `MaxAdena`. Test `a_bid_past_the_bid_cap_is_told_so`.
5. **M: "You are bidding too fast."** Java `RequestBidItemAuction` answers a refused `canPerformTransaction` with that text. Port `game_loop/client/dispatch.rs:649` dropped the packet silently. **F**: the dispatcher sends the text for this one packet. Test `bidding_too_fast_is_told`.
6. **J (not copied): the bid refusal twice.** On a shortfall Java sends `YOU_DO_NOT_HAVE_ENOUGH_ADENA` (from `reduceAdena`), then `YOU_DO_NOT_HAVE_ENOUGH_ADENA_FOR_THIS_BID` from `reduceItemCount` and again from `registerBid`. The port sends the first and one of the second (with 2.1). Test `a_bid_without_the_adena_is_refused_once`.
7. **J (not copied): the outbid message has no amount.** Java sends `YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA` with no parameter; the port fills in the new bid (as before).
8. **J (not copied): the last bidder is not recorded on the first extension.** Java `onPlayerBid` updates `_lastBidPlayerObjId` only inside the `EXTEND_BY_5_MIN` and later cases (and not at all in `EXTEND_BY_3_MIN` with `AltItemAuctionTimeExtendsOnBid = 0`), so the bidder whose bid gave the +5 minutes can bid again and give +3 minutes alone. Port `item_auction.rs:584` records every bid in the last ten minutes, so the 3-minute step needs a different bidder, as the gate means. Left as it was.
9. **M: the bidder broadcasts skipped cancelled bids.** Java `broadcastToAllBiddersInternal` sends to every bid in the list, a cancelled one included. Port `item_auction.rs:848` skipped cancelled bids. Effect: a player who took their bid back did not hear about the extensions (or, with 3.1, the end). **F**. Test `the_end_of_an_auction_is_told_to_bidders_and_the_winner`.

## 3. Item auction: the end of an auction

1. **V: no "auction has ended".** Java `ItemAuctionInstance.onAuctionFinished` opens with `broadcastToAllBiddersInternal(S1_S_AUCTION_HAS_ENDED + auctionId)`. Port `item_auction.rs:239` sent nothing. **F**; new `sm_ids::S1_S_AUCTION_HAS_ENDED` (2173, checked against `SystemMessageId`). Test `the_end_of_an_auction_is_told_to_bidders_and_the_winner`.
2. **V: the winner is not told.** Java sends an online winner `YOU_HAVE_BID_THE_HIGHEST_PRICE_AND_HAVE_WON_THE_ITEM…` after the warehouse add. Port `item_auction.rs:255` only added the item. **F**; new `sm_ids` entry (2131, checked). Same test.
3. **J (not copied): `<extra enchant_level>` is ignored.** The `ItemAuctions.xml` header documents `<extra enchant_level="15"/>`, but `AuctionItem._itemExtra` is unused and `createNewItemInstance` stamps the template's `enchanted` default. The port stamps the extra (`data/item_auction_data.rs:26`). No shipped item has either, so nothing differs on this data.

## 4. Item auction: the auctioneer and the window

1. **V: no date for the next auction.** Java `ItemAuctionLink` "show" with no current auction sends `IT_IS_NOT_AN_AUCTION_PERIOD` and then "The next auction will begin on the HH:mm:ss dd.MM.yyyy." Port `item_auction.rs:694` sent only the first. Effect: talking to the auctioneer any time but Saturday 17:00–18:00 gave no date. **F** (the date is UTC, as round 2's clan halls 3.8). Test `the_auctioneer_names_the_next_auction_outside_the_auction_hour`.
2. **M: auctions switched off.** Java answers `ItemAuction` on any NPC with `IT_IS_NOT_AN_AUCTION_PERIOD` when `AltItemAuctionEnabled` is off. Port `item_auction.rs:680` returned silently (no instances). **F**. Test `with_auctions_off_the_link_says_it_is_not_an_auction_period`.
3. **M: "show" was not rate-limited.** Java refuses "show" under `canUseItemAuction` and while `isItemAuctionPolling` (two seconds after `RequestInfoItemAuction` answered, `updateLastItemAuctionRequest`). Port `item_auction.rs:684` and `:742` had neither. **F**: the flood gate, and `ItemAuctionPolledAt` (the game tick) set by `on_request_info`. Test `the_show_link_waits_while_the_window_polls`.
4. **M: the command word is case-insensitive in Java** (`equalsIgnoreCase`); port `item_auction.rs:683` matched `show`/`cancel` exactly. **F**. Covered by `the_auctioneer_names_the_next_auction_outside_the_auction_hour` ("SHOW").

## 5. Item auction: boot and config

1. **M: broken auctions survived the boot.** Java `ItemAuctionInstance.loadAuction` returns null, and `deleteAuction` drops the rows, for an auction whose start is not before its end or whose `auctionItemId` is no longer in the instance's catalogue; it only loads auctions of configured instances. Port `item_auction.rs:45` dropped only expired finished auctions, of every instance. Effect: an auction whose item left `ItemAuctions.xml` could still run and then deliver nothing. **F**. Test `a_broken_auction_is_dropped_at_boot`.
2. **M: `AltItemAuctionEnabled` fallback.** Java's code default is `true`; port `config/general.rs:836` fell back to the derived `Default` (`false`). Only matters with the key missing from the ini. **F**. Test `item_auctions_run_when_the_key_is_missing` (in `config/general.rs`'s own test module: `from_parser` is private there).

## Compared and found matching

- Commission: `isPlayerAllowedToInteract` (last folk NPC is a `CommissionManager` within 250, set by every NPC click) and `ExCloseCommission` on every packet; `show_commission`.
- `RequestCommissionRegister`: field order, the silent returns for a bad discount/duration or a missing voucher, the discount formula (`min(type * 30 * type, 100)`), then `registerItem`: count, total price `<= 1000`, the item check (`isAvailable(false, false)`, count), the 10-listing limit, the fee `max(1000, total * 0.0001 * min(days, 7))`, the item list after the detach, a part of a stack under a new object id, the voucher destroy messages, the form preset `(days - 1) / 2`, the messages and `ExResponseCommissionRegister`.
- `RequestCommissionDelete`, `RequestCommissionBuyItem` → `deleteItem`/`buyItem`: refusals and messages in order, the weight/slot gate, the price, the sale fee with its float discount, the seller's letter (subject empty, content the item name, item id, enchant and attributes on a sale letter), `ExResponseCommissionBuyItem` before the item update.
- `RequestCommissionList`: tree and leaf categories (`CommissionTreeType`, `CommissionItemType`, 41 absent), grade 0–9, name filter, 999 cap, chunks of 120 sent last first; `RequestCommissionRegisteredItem` (ten, empty reply type); `RequestCommissionBuyInfo`; `RequestCommissionInfo`; `RequestCommissionRegistrableItemList` (types 1 and 2); `RequestCommissionCancel` (nothing).
- Every commission server packet's layout; the expiry task, the boot expiry and the returned-item letter; persistence of listings; `hasCommissionedItemId` in quest item checks; the mail letters load before the listings at boot.
- Item auction: `ItemAuctions.xml` is byte-identical; `AuctionDateGenerator` (day mapping, `calcDestTime`; UTC); `checkAndSetCurrentAndNextAuction` for 0, 1 and several auctions; the state task with the extension chase; `createAuction`; `storeMe` on every state change; the auction id seed.
- `registerBid`'s order of checks (minimum, 100 bn, state, below the highest, below one's own), the escrow amounts, the extension ladder and its two messages, `AltItemAuctionTimeExtendsOnBid` in seconds; `cancelBid` (created, expired finished, highest, cancelled, refund, row update or delete); `clearCanceledBids` (the port also drops them from memory, which nothing reads after the end); the warehouse delivery online and offline.
- `ExItemAuctionInfoPacket` layout and time left; `RequestInfoItemAuction`; `RequestItemAuctionStatus`/`ExItemAuctionStatus` (the port reads the live auctioneer's spawn point where Java reads the spawn table; the same while it stands).

## Not reached

- `CommissionManager.isAutoAttackable` (monsters may attack the commission manager).
- Java's database-failure branches (`deleteItemFromDB` false, insert exceptions): the port's writes are fire-and-forget.
- `Player.addAdena`'s `MaxAdena` cap on a refund: shared by every adena gain, so it belongs to an inventory audit.
