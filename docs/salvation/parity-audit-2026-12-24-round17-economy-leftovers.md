# Parity audit 17: economy leftovers (core-model batch 20)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `options/{Options,VariationInstance}.java`, `item/enchant/{AbstractEnchantItem,EnchantItemGroup,EnchantRateItem,EnchantScroll,EnchantScrollGroup,EnchantSupportItem}.java`, `item/holders/{DropProtection,ItemInfo}.java`, `item/appearance/AppearanceStone.java`, `buylist/Product.java`, `teleporter/TeleportHolder.java`, `actor/instance/{Merchant,Warehouse,CommissionManager,SchemeBuffer}.java`, `actor/request/{AbstractRequest,AbilityLearnRequest,AdenaDistributionRequest,RewardRequest,SayuneRequest,ShapeShiftingItemRequest}.java`, with the callers they lean on (`EffectList.addOption`, `Npc.dropItem`, `ItemManager.createItem`, `Player.doPickupItem`, `Pet.doPickupItem`, `RequestEnchantItem`, `AbstractItemPacket`, `BuyList`, `RequestExPledgeMissionReward`, `Player.setActiveClass`). Port = `crates/gameserver/src`: `game_loop/stats/options.rs`, `data/option_data.rs`, `data/skill_data/mod.rs`, `data/enchant_data.rs`, `game_loop/items/{enchant,ground_items,appearance,item_skills}.rs`, `game_loop/servitor/pet.rs`, `game_loop/combat/{target,death/rewards}.rs`, `game_loop/commerce/shop.rs`, `network/trade.rs`, `game_loop/npc/teleporter.rs`, `game_loop/clans/mission.rs`, `game_loop/space/sayune.rs`, `game_loop/items/item_lock.rs`, `data/scheme_buffer.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Line numbers are not quoted; the port side is as it stood before this pass. The pass was built and passed clippy (`-D warnings`); the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round17_economy_leftovers_tests.rs`.

Already audited and not redone: the enchant packet flow (`parity-audit-2026-12-22` §A), the NPC shop buy/sell/refund (§B), the warehouses (§B, round 12 items-a), the commission house (`-round4-auction` §1), the augment fee and category roll (`-round2` §2), the gatekeeper fees, half price and noble lists (`-2026-12-22` §C, `-round13-skill-trees-item-data` §5).

## 1. Options and VariationInstance

Java `Options.apply`/`remove`, `addSkill`, `EffectList.addOption`/`removeOption`, `VariationInstance.applyBonus`/`removeBonus` vs `stats/options.rs`, `data/option_data.rs`.

1. **V: trait options did nothing.** `OptionData` builds every `<effect>` through the skill effect handlers, and `Options.apply` adds them as an option `BuffInfo` whose `initializeEffects` runs `AttackTrait.onStart` / `DefenceTrait.onStart` (`mergeAttackTrait`, `mergeDefenceTrait`/`mergeInvulnerableTrait`); `remove` runs their `onExit`. The port's loader kept only stat modifiers, so the 340 `AttackTrait` options ("Sleep Attack Success Rate +20%") and the 672 `DefenceTrait` options (resistances) were inert. **F** `OptionEntry` keeps `attack_traits`/`defence_traits` (`skill_data::option_effects` now returns the built effects), `apply_option` merges them beside the stat buff and `remove_option` unmerges them. Tests `the_dist_trait_options_carry_their_traits`, `an_option_merges_its_traits_while_on`.
2. **M / J: the same option twice.** `EffectList.addOption` keeps one info per option id: a second apply replaces the first. The port pushed a second passive buff (stats doubled while two pieces carrying one option id were worn, e.g. a shared enchant option). **F** `drop_option_buff` takes the old copy off first. Java's replace only `setInUse(false)`s the old info and never runs its `onExit`, so a trait option applied twice left one copy of its traits on the player for good — **J, fixed**: the port unmerges the old copy. Test `the_same_option_twice_is_held_once`.
3. **M: SkillCoolTime on an option's active skill.** `addSkill` sends `SkillCoolTime` whenever the granted skill is active (A/CA), so a re-equipped weapon's still-cooling skill shows its timer. The port sent nothing. **F** (`item_skills::send_cool_time`, ahead of the skill list as Java orders them). The reuse restore itself (`addTimeStamp`/`disableSkill`) stays a no-op: `Reuses` is kept by skill id whether the skill is held or not.
4. Compared: instant option effects (`effect.isInstant()` → `instant`): none on the dist — every option effect is a stat or trait effect (census over `stats/augmentation/options`). `continuousInstant`/`pump` are the stat fold. `Options.remove`'s unconditional skill removal when two options grant the same skill is kept as Java has it (documented in the code).
5. **J (kept fixed): subclass change.** `Player.setActiveClass` calls `removeBonus` on every worn augmented item and nothing re-applies it (`applyItemSkills` has no augment half), so in Java a class change strips the augment until the weapon is re-equipped or the player relogs. The port keeps the bonus across the switch.
6. `VariationInstance`: compared. Its constructor throws on an unknown option id; the port tolerates it (the `Variations.xml` gap is backlog's own line).

## 2. Enchant items

Java `AbstractEnchantItem`, `EnchantScroll`, `EnchantSupportItem`, `EnchantItemGroup`, `EnchantRateItem`, `EnchantScrollGroup`, `EnchantItemGroupsData.getItemGroup`, `RequestEnchantItem`'s first check vs `data/enchant_data.rs`, `items/enchant.rs`.

1. **M: the enchant limit followed `DisableOverEnchanting`.** `AbstractEnchantItem.isValid` refuses an item at its template `enchantLimit` unconditionally — in the put-target, support and enchant packets alike. `DISABLE_OVER_ENCHANTING` only adds `RequestEnchantItem`'s extra clause (`level == scroll.maxEnchant || level == enchantLimit`). The port gated the limit itself on the config, so with the config off an item at its limit could be enchanted. **F** the limit check is unconditional in `accepts_target`; the config clause moved to `enchant_over_limit` in `handle_enchant`. Test `an_item_at_its_enchant_limit_is_never_valid`.
2. **M: per-item `altScrollGroupId`.** `EnchantScroll.addItem(id, alt)` files each whitelisted item with its own scroll group (`alt > -1 ? alt : _scrollGroupId`) and `getChance` reads `_items.getOrDefault(itemId, _scrollGroupId)`. The port did not parse it. **F** `item_ids` is a map, `scroll_group_for` feeds `base_chance`. No dist row names one. Test `a_whitelisted_item_reads_its_alternative_scroll_group`.
3. Compared and matching: `EnchantItemGroup.getChance` (first range, else the last, else -1), `EnchantRateItem.validate` (item set, body-part mask, magic-weapon flag), `EnchantScrollGroup.getRateGroup` (document order), the scroll's weapon/blessed/blessed-down/giant/safe flags from its `EtcItemType`, the support's weapon/blessed/giant flags, `isValid`'s whitelist and "claimed by another scroll" checks, the blessed/giant agreement and weapon agreement with the support, `isValidItemType`, the `[minEnchant, maxEnchant)` window, the `crystalTypePlus` grade, `getChance`'s order (scroll group, item group, then safe enchant), `calculateSuccess`'s sum and cap and the `ENCHANT_RATE` grade window, the `randomEnchantMin`/`Max` defaults.
4. Compared: enchanting and augments/attributes. A success touches neither; a failure that unequips (`unEquipItemInSlotAndRecord`) runs the same unequip listener that removes the augment bonus; a destroyed item leaves through the worn-item removal path (`remove_option_ids`). Nothing differs.
5. **M: down supports.** `EnchantSupportItem.isDown` (`ENCHT_AM_DOWN`, `ENCHT_WP_DOWN`) lowers the item by one on failure; the port has no down support. Left: no item of either type on the dist. Likewise `EnchantScroll._isSafe` and `ENCHANT_TYPES` for `ENCHT_ATTR_CRYSTAL_ENCHANT_*` (no such item).

## 3. Drop protection

Java `DropProtection`, `Npc.dropItem`, `ItemManager.createItem(LOOT)`, `Player.doPickupItem`, `Pet.doPickupItem` vs `items/ground_items.rs`, `servitor/pet.rs`, `death/rewards.rs`, `quests/ctx_ui.rs`.

1. **V: one lock where Java has two.** Every NPC drop gets `getDropProtection().protect(creature)`: for 15 s only the killer and **the killer's party** may lift it (`tryPickUp`, no command channel). Separately `createItem(LOOT)` sets `ownerId` (CC-aware `isInLooterParty`): a raid's drop to the claiming channel's leader for `RaidLootRightsInterval` (with `AutoLootRaids` off, nobody without a claim), any other drop to the killer for 15 s but only with `AutoLoot` off, and never an item on `AutoLootItemIds`. The port gave every drop one CC-aware owner, so a channel member outside the killer's party looted at once, and a raid without a claim was owned by the killer. **F** `GroundItem.protect_owner`/`protect_until_tick`, `ground_items::lock_npc_drop` (both locks, Java's rules) for `drop_item_from_npc` and the three scripts that copy `npc.dropItem` (Pagan keys, Den of Evil, Four Sepulchers); `drop_protection_allows` checked first in `pickup_ground_item` (before the capacity check, "You have failed to pick up $s1") and in the pet pickup (against its owner). The owner check moved after the capacity and invul checks, where Java has it. Tests `an_npc_drop_is_protected_for_the_killers_party`, `drop_protection_lapses_after_15_seconds`.
2. Compared: `Player.dropItem(…, protectItem = true)` is only the over-capacity drop in `addItem(Item)`, and `Pet.dropItemHere(item, true)` has no caller; neither reaches the port's paths.

## 4. ItemInfo

Java `ItemInfo`'s four constructors, `AbstractItemPacket.writeItem`/`calculateMask` vs `network/enter_world.rs` (`write_item_row`), `network/trade.rs`.

1. **M: the buy-list row.** `BuyList` writes `ItemInfo(Product)`: custom type 1/2 are the *template's* `type1`/`type2`, mana -1, time -9999. The port wrote 0 for all four (a 0 time can read as an expired timed item). **F** in `trade::buy_list`. Test `a_buy_list_row_writes_the_product_item_info`. (Java's header counts every product, sold-out ones included, then skips those rows — **J, fixed** already: the port counts the rows it writes.)
2. Compared and matching for `ItemInfo(Item)`: mask, T1, type2, custom types, equipped, body part, enchant, mana, `getTime()` with the appearance expiry, augment, elementals, enchant options, visual id, ensoul lists. `getDisplayId()`: no dist item has a `displayId`.
3. Left: the "available" byte in the remaining `ItemInfo(Item)` rows and the trade-row `writeItem(ItemInfo, count)` variant (backlog lines kept): the rows are spread over the network packet files the network batches own, and the red row is cosmetic.

## 5. Merchant, Warehouse, CommissionManager

1. **M: monsters could not target merchants.** `Merchant.isAutoAttackable` (so `Fisherman`, `PetManager`, `Teleporter`, `FortLogistics`, `FortManager`) and `Warehouse.isAutoAttackable` answer true to a monster, as `CommissionManager` does; the port had only the commission manager, so a monster's area skill passed over a gatekeeper or merchant standing in it. **F** in `combat::target::is_auto_attackable`. Test `a_monster_may_attack_merchants_and_warehouse_keepers`. The commission manager's rule (backlog "Not checked") was already in and tested.
2. Compared: `showBuyWindow` (missing list and NPC-not-allowed refusals, inventory block, castle tax and the untaxed variant, the sell tab), `getHtmlPath` for both, `show_commission` (case-insensitive).

## 6. Product

1. Compared: price fallback to the reference price, `CASTLE_GUARD` × `RateSiegeGuardsPrice`, minutes → ms, `getCount` floor, `decreaseCount` arming the timer only on the first sale, `restock`, the upsert.
2. **J (kept fixed):** `restartRestockTask` passes the *remaining* time to `BuyListTaskManager.update` as an end time, so every persisted deadline restocks at the first sweep after boot; the port resumes the deadline.
3. Left: Java's sweep runs every 60 s (backlog line kept) — the cadence is `BuyListTaskManager`'s, outside this batch, and under 2 % of the shortest dist delay.

## 7. TeleportHolder

1. **V: town gatekeepers ignored their castle's siege.** `doTeleport`'s NORMAL block shows `castleteleporter-busy.htm` while `npc.getCastle()` is besieged, and `Npc.getCastle()` is `findNearestCastle` — the containing siege zone, else the nearest castle at any distance. The port used the strict containment form (right for the landing page, which Java resolves differently), which no town gatekeeper passes, so Talking Island's Roxxy kept teleporting during Gludio's siege. **F** `zone_data.nearest_castle_at` for this check. Test `a_town_gatekeeper_is_busy_while_its_nearest_castle_is_besieged`. (Backlog "decide whether to port it": ported.)
2. Compared: the noble gate, the destination-castle refusal, karma and ward refusals, `shouldPayFee`/`calculateFee`, the fee names (no dist list charges a special item), the button list with the quest-zone rows first, `ON_NPC_TELEPORT_REQUEST` (no listener on the dist).
3. Left: the half-price window reads UTC where Java reads server time (backlog line kept) — every calendar rule of the port runs on UTC.

## 8. AppearanceStone

Compared and matching: the constructor (default grades per target type, body part, race, raceNot, the child elements), `checkConditions` (race on an equipped item, RESTORE's three checks, the first target type's arms, ALL's grade and visual lookup, grade, body part, weapon/hand/magic, shield/sigil), `findVisualChange` (the round-13 deterministic order kept). Nothing to fix.

## 9. Requests

1. **M: the mission reward lock.** `RequestExPledgeMissionReward` holds a `RewardRequest` for 300 ms and drops any claim arriving meanwhile. The port called the lock unneeded on a single thread, but it is observable: a second claim inside 300 ms (three ticks, past the 100 ms PlayerAction flood slot) is ignored in Java. **F** `social::RewardRequest`, lazily expiring. Test `a_mission_claim_holds_the_reward_lock_for_300_ms`.
2. Compared: `AbstractRequest` (timestamp, processing, `isItemRequest`/`canWorkWith` → `has_item_request`), `isUsing` for each (`item_lock::is_processing_item`: the adena stack, the shape-shift pair only once both are set), `AdenaDistributionRequest.onTimeout` (never scheduled in Java; the port has none), `AbilityLearnRequest` (a re-entrancy lock, vacuous on one thread), `SayuneRequest` (`findEntry`, `move`'s types and broadcast, `onLogout` — already J, fixed), `ShapeShiftingItemRequest`.

## 10. SchemeBuffer

Left: the scheme buffer NPC (custom 50008, `dist/custom`) has a template but no spawn on the dist, and its 884 lines are HTML pages; only `SchemeBufferSkills.xml` (used by the community board) is ported. Backlog's line kept.

## Item LEASE rules (backlog)

`Item.updateDatabase`'s `(_count == 0) && (_loc != LEASE)` and `LazyItemsUpdate`: no Java code ever puts an item in `ItemLocation.LEASE`, and `LazyItemsUpdate = False` on the dist, so both are unreachable. Backlog line removed.

## Left

- Enchant: down supports (`ENCHT_*_DOWN`) and the attribute-crystal safe scrolls — no such item on the dist; the load-time `ENCHANT_TYPES` check and the log counter (backlog lines kept).
- ItemInfo: the "available" byte in the other `ItemInfo(Item)` rows and the trade-row `writeItem(ItemInfo, count)` variant (network packet files).
- Product: the 60 s restock sweep cadence (`BuyListTaskManager`).
- TeleportHolder: half-price window in UTC.
- SchemeBuffer NPC pages: NPC not spawned.
- AppearanceStone: `isCrafting()` in the busy gate (unreachable, backlog line kept).
