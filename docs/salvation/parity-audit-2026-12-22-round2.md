# Parity audit, second round (2026-12-22)

Read-only comparison with Java at 368d1d560b0. Severity: V visible in ordinary play, M minor, J Java's own bug.

## Status, 2026-12-23

The fourth parity pass (cec82f15a) fixed most of the findings below; each
was re-checked against the code on 2026-12-23. Of 125 numbered findings
(plus one unnumbered, pets 5), 101 are fixed, 11 of them Java bugs the port
does not copy. What is **not** fixed:

- **Java bugs still copied** (to fix, per the quirks rule): skill learning
  6 (a learned skill's shortcut loses its enchant); skill enchant 8 (items
  taken before the SP check), 9 (no step check at +0), 10 (`<=` roll, raw
  fail level on a CHANGE failure); hennas 4 (expiry overflows), 5 (a timed
  dye never comes off online), 6 (premium time left wraps); clan halls 3.10
  (cancelling the top bid refunds nobody).
- **Skill learning:** 7 is half done (the login path still counts upgrades
  as new skills in the notice); 8, auto-got skills bump shortcut levels
  every time (kept as the sane behaviour, not decided); 9, the port-only
  clan skill learn path is still there.
- **Crafting 4:** a crafted item, or a compound result, into a full
  inventory is not dropped on the ground.
- **Augmentation 6:** the item's unequip update goes out before the result
  packet.
- **Pets:** 1.1 summon-type byte (kept until checked in the client); 1.4
  buffs not kept across unsummon; 1.7 attack-speed multiplier fixed at 1.0;
  1.8 no ±100 spawn offset; 1.9 restore at EnterWorld, not on the first
  action; 1.10 a servitor saved in its last seconds gets a full lifetime;
  1.12 no pet-inventory message and flag on unsummon; 2.9 no passive
  sidestep; 3.12 no pet weight penalty; 4.1 first upkeep at 240 s, not
  235 s; 4.2 transfer-damage rounding in floats; 5, a dead summon's hate
  is not handed to the owner.
- **Chat:** 1.12 snoop mirrors only one direction; 1.14 a bad type or empty
  text is dropped, not disconnected (deliberate); 1.15 voiced commands run
  before the item-link publish and the say filter.
- **Clan halls:** 3.22 banishing has no random offset; 3.8's dates are UTC
  (the hosts run in UTC).

# Parity audit 2: skill learning, skill enchant, hennas

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port = `/Users/artem/dev/l2/l2r/crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (copied, or one the port should not copy).
Data files `EnchantSkillGroups.xml` and `CategoryData.xml` are byte-identical on both sides.

## 1. Skill learning

1. **V: `<removeSkill>` on learn only drops the book entry.** Java `RequestAcquireSkill.checkPlayerSkill` calls `player.removeSkill(skillToRemove, true)`, which stops the skill's effects and deletes every SKILL shortcut holding it (`Player.removeSkill`, 3080-3259 excepted). Port `game_loop/skills/acquire.rs:386` does `book.0.remove(&id)` only, though `skills::remove_player_skill` + `shortcuts::remove_skill_shortcuts` exist and are used by the awakening clean-up. Effect: after learning an awakened skill that replaces an old one, the old skill's icon stays on the bar (the `ShortcutInit` that follows re-sends it) and a running buff/toggle of it stays on.
2. **V/J: race skill tree is not granted by `rewardSkills`.** Java `Player.rewardSkills` adds every `raceSkillTree` entry with `getLevel() >= getLevel` (all are 85) on each level-up, login, class change and subclass switch, awakened or not. Port `game_loop/combat/death/progression.rs:664` (`reward_skills`) and `client/lobby.rs:679` never touch the race tree; the only grants are `scripts/awakening_master.rs:228` and `scripts/hardin.rs:194`. Effect: a level 85+ character that has not awakened has the race skills in Java and not in the port (the data comment says "awakened only", so the non-awakened grant is Java's quirk). Any character that reaches 85 without going through those two scripts also lacks them; I did not check whether the Ertheia fourth-class path grants them elsewhere.
3. **M: `SkillList.lastLearnedSkillId` is never set.** Java `giveSkill` calls `sendSkillList(skill.getId())`, which writes that id as the packet's last int. Port `acquire.rs:426` calls `admin::refresh_skill_list`, whose packet (`helpers/send.rs:111`) has no such input, so it is always 0. Effect: the client gets no "this one is new" marker after a learn.
4. **M: `Folk.showSkillList` misses the `hasReplacedSkill` filter.** Java `getAvailableSkills` skips a skill a `ReplaceSkillBySkill` swapped out. Port `acquire.rs:213` calls `available_skills` and sends it unfiltered (the filter is applied only in `enter_world::acquire_skill_list` and `reward_skills`). Effect: with a replacement active, the NPC list offers the original skill at level 1.
5. **M: learning a new level of an enchanted skill.** Java looks up `getSkill(id, level, existingSubLevel)` and silently refuses if that variant does not exist. Port `acquire.rs:559` checks `skill_data.get(id, level)` only and keeps `SkillEnchants` as is. Effect: a level-up of an enchanted skill whose enchanted variant is missing at the new level succeeds in the port and is refused in Java.
6. **J (copied): the shortcut loses its enchant on a learn.** Java `giveSkill` calls `updateShortcuts(_id, _level, 0)` while the skill keeps its sub-level; port `acquire.rs:418` passes 0 too. Effect: the bar slot shows the unenchanted skill until re-registered.
7. **M: auto-learn notice counts differently (`AutoLearnSkills = true` only).** Java `giveAvailableSkills` counts skills whose previous level was 0 and sends `ShortcutInit` + "You have learned N new skills." only when that count is > 0. Port `progression.rs:722` counts every distinct granted id, upgrades included, and sends both whenever anything was granted.
8. **M: auto-get grants update shortcuts.** Java `giveAvailableAutoGetSkills` is `addSkill(skill, true)` with no `updateShortcuts` (that runs only under `AUTO_LEARN_SKILLS`). Port `progression.rs` (`reward_skills`) and `lobby.rs:679` bump matching shortcut levels always. The port's behaviour is the sane one; listed as a deviation.
9. **M: PLEDGE learn path exists only in the port.** Java `RequestAcquireSkill.runImpl` has no `case PLEDGE` (falls to the warning default) and no script or html emits `learn_clan_skills`; clan skills come from `RequestExPledgeMasterySet`. Port routes PLEDGE at `acquire.rs:509` to `clans/ranks.rs:222` (before the casting/transform gates) and answers a `learn_clan_skills` bypass at `client/bypass.rs:554`. `pledgeSkillTree.xml` has 0 non-residence entries, so the list is always empty; reachable only with a hand-made bypass.
10. **M: auto-get filters not ported.** Java `getAvailableAutoGetSkills` filters by `getRaces()`, by the awakened test (`isCurrentClassSkillNoParent` / `isAwakenSaveSkill` for an unknown skill) and by known skills' `<removeSkill>` lists. Port `data/skill_tree.rs:802` (`auto_get_skills`) filters by level only. For Tyrr Duelist every ancestor/common auto-get skill is on the awakening-save list, so nothing differs there; other classes not checked.

## 2. Skill enchant

1. **V: wrong class gate.** Java `RequestExEnchantSkill` and `RequestExEnchantSkillInfo` require `CategoryType.SIXTH_CLASS_GROUP` (awakened, 148-181, 188, 189). Port `game_loop/skills/enchant.rs:64` (`may_enchant`) requires `FOURTH_CLASS_GROUP` (88-118, 131-136, 186, 187). Effect: awakened characters get no answer to the enchant window or the enchant request; third-class characters can enchant.
2. **V: item cost from +2 on.** Java checks `getInventoryItemCount(holder.getId(), 0) < holder.getCount()` for every required item on every step and destroys each holder's own item (codex + adena at every level in `EnchantSkillGroups.xml`). Port `enchant.rs:252` runs the has-items check only when `cur_sub <= 1001`, and `enchant.rs:273` charges item 57 with each holder's count once `cur_sub + 1 >= 1002`. Effect: from the second step the codex is neither required nor taken (1 adena is charged in its place) and a missing item fails silently instead of `YOU_DO_NOT_HAVE_ALL_OF_THE_ITEMS_NEEDED_TO_ENCHANT_THAT_SKILL`. The module header attributes this to Java; the pinned revision has no such branch.
3. **V: the window is not refreshed after the attempt.** Java ends `runImpl` with `ExEnchantSkillInfo(id, level, sub, sub)` and `ExEnchantSkillInfoDetail(type, id, level, min(sub + 1, MAX_ENCHANT_LEVEL))` after `sendSkillList()`, then `updateShortcuts`. Port `enchant.rs:412` sends the skill list and the shortcut update and neither info packet. Effect: the enchant window keeps showing the step and cost from before the attempt.
4. **V: cooldown is dropped instead of carried.** Java reads `getSkillRemainingReuseTime(skill.getReuseHashCode())` and, if > 0, `addTimeStamp(enchantedSkill, reuse)` on success, on NORMAL failure and on CHANGE failure. Port `enchant.rs:368` removes the reuse entry whenever the sub-level changes (the comment says Java orphans it). Effect: enchanting a skill on cooldown makes it castable at once.
5. **M: consumed-item messages missing.** Java destroys with `sendMessage = true`: `S1_DISAPPEARED` / `S2_S1_S_DISAPPEARED` for the codex and the adena message for the fee. Port uses `take_items` alone (no `send_disappeared`).
6. **M: `RequestExEnchantSkillInfoDetail` is narrower.** Java has no class gate, accepts any enum ordinal including UNTRAIN, and sends the 4-field header even when no holder exists for `sub % 1000`. Port `enchant.rs:148` drops UNTRAIN and returns nothing without a cost row.
7. **M: IMMORTAL failure message.** Java sends a failure message only for NORMAL and BLESSED; port `enchant.rs:387` also sends "will remain unchanged" for IMMORTAL. Unreachable on this data (no IMMORTAL chance row, so 100, and the roll is `<= chance`).
8. **J (copied): items are taken before the SP check.** Java consumes the ingredients, then returns on `getSp() < cost` with `YOU_DO_NOT_HAVE_ENOUGH_SP_TO_ENCHANT_THAT_SKILL`; port `enchant.rs:283` does the same. Effect: codex and adena lost with no attempt.
9. **J (copied): no step validation for an unenchanted skill.** Java validates `_skillSubLevel` only when `skill.getSubLevel() > 0`; port the same (`cur_sub > 0`). Effect: a crafted request can take a +0 skill straight to any existing sub-level for that one step's cost and chance.
10. **J (copied): `Rnd.get(100) <= chance`**, one point more than the listed chance; and CHANGE failure sets the raw `enchantFailLevel` as the sub-level. Both as in Java; CHANGE cannot fail on this data.

## 3. Hennas

1. **V: awakened classes have no dye slots.** Java `Player.getHennaEmptySlots` uses `getPlayerClass().level()` (parent depth: 1 gives 2 slots, > 1 gives 3; an awakened class is depth 4). Port `game_loop/character/henna.rs:92` uses `helpers::class_level` (`helpers/lookup.rs:54`), which maps SECOND/THIRD/FOURTH_CLASS_GROUP to 1/2/3 and everything else, including all of SIXTH_CLASS_GROUP, to 0. Effect: an awakened character gets `NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL` for every regular dye, `HennaInfo` reports 3 slots used (`3 - 0`), and the premium dye is refused at `henna.rs:236` (`class_level > 1`). Ertheia: Marauder/Cloud Breaker (184/185) are depth 1 in Java (2 slots) and 2 in the port (3 slots); 188/189 are 3 in Java and 0 in the port. The other callers of the same helper (`clans/membership.rs:125`, `admin/olympiad.rs:72`, `events/underground_coliseum.rs:344`) are outside this audit.
2. **M: no "disappeared" message for the dyes.** Java `RequestHennaEquip` destroys the dyes with `sendMessage = true` (`S2_S1_S_DISAPPEARED` / `S1_DISAPPEARED`). Port `henna.rs:290` removes them from the inventory with no message.
3. **M: unknown dye id in the info requests.** Java `RequestHennaItemInfo` and `RequestHennaItemRemoveInfo` answer `ActionFailed`; port `henna.rs:168` and `:196` return nothing.
4. **J (copied): timed-dye expiry overflows.** Java `addHenna` computes `henna.getDuration() * 60000` in `int`; port `henna.rs:375` uses `wrapping_mul`. Effect: a dye longer than 35791 minutes gets an expiry in the past and is dropped by the next restore (login or class switch).
5. **J (copied): a timed dye never comes off while online.** Java schedules `HennaDurationTask` with the absolute expiry time as the delay; the port keeps no task at all (module header). Effect: removal happens only at the next `restoreHenna`.
6. **J (copied): premium time left wraps.** Java casts the remaining milliseconds to `int` before dividing by 1000; port `henna.rs:568` does the same. Effect: wrong time shown past about 24.8 days.
7. **J (not copied): `HennaEquipList` count.** Java writes `_hennaEquipList.size()` and then only the dyes the player holds; port `server_packets/henna.rs` writes the number of lines actually sent.

## Compared and found matching

- `RequestAcquireSkill`: casting / transformed-or-mounted gates and messages, the level/id sanity check, the trainer gate, same-level and skipped-level checks, `getSkillLearn` per type, and the branches CLASS, FISHING, COLLECT, TRANSFORM (quest gate), TRANSFER, SUBCLASS, DUALCLASS (list variables), ALCHEMY, REVELATION (level 85 + sixth group, two-skill limit, variables). REVELATION_DUALCLASS differs only by the documented F93.
- `checkPlayerSkill`: order and comparisons of level, dual-class level, SP, Divine Inspiration waiver, prerequisites (Onyx Beast message), item check and consumption, SP deduction.
- `giveSkill` packet order: earned message, item list, shortcut update, `ShortcutInit`, `ExBasicActionList`, skill list + `AcquireSkillList`, list re-show, `ExStorageMaxCount` for 1368-1372, AvantGarde's re-show.
- `RequestAcquireSkillInfo` branches and the packets `AcquireSkillInfo`, `ExAcquireSkillInfo`, `ExAcquirableSkillListByClass`, `AcquireSkillList` (field order and widths).
- `Folk.showSkillList` (Tolonis branch, the three empty-list messages), `Fisherman.showFishSkillList`, `AvantGarde.showTransformSkillList`, sub/dual/revelation/alchemy/transfer list openers, and `getAvailable*Skills` for fishing, transform, collect, alchemy, transfer, revelation, subclass, dualclass, class (`getAvailableSkills` + `getNextAvailableSkills`, apart from 1.4).
- SUBPLEDGE: the tree is empty on this dist; the squad-skill buttons answer "no other skills" on both sides.
- Enchant: sub-level step validation, the SP cost and chance sources, NORMAL / BLESSED / CHANGE failure outcomes and messages, `ExEnchantSkillResult`, `broadcastUserInfo` + skill list, the busy-state gates of `isAllowedToEnchantSkills`, the flood gate, and the layouts of `ExEnchantSkillInfo` and `ExEnchantSkillInfoDetail`.
- Henna: `RequestHennaEquip` order (premium branch, slot check, class / count / adena, `addHenna`, then consumption, `HennaEquipList`, message, illegal-action report), `RequestHennaRemove`, `addHenna` slot choice with `PremiumHennaSlot*` keys, `removeHenna` (fee rule for slot 4, dye refund and message, variable removal, skills), `restoreHenna` slot filing, the class-change removal of dyes the new class may not wear, per-class-index storage on a subclass switch, stat bonus with no per-stat cap (only the base-stat clamp), and all five packet layouts.

## Not covered

- Persistence of removed/learned skills and of dye rows in the DB layer (`db/`), beyond the in-memory components.
- `Player.checkPlayerSkills` / `deacreaseSkillLevel` against `delevel_skill_changes`.
- `getAllAvailableSkills` (the `AutoLearnSkills = true` loop with `removeSkills`) against `all_available_skills`, beyond 1.7.
- Hero / noble / GM skill grants, residential skills, clan-skill social-class gating, `regiveTemporarySkills`.
- Whether Java's enchant route values equal the port's `enchant_routes` starts (the packet arithmetic was compared, not the data feeding it).
- 1.10 for classes other than Tyrr Duelist; the Ertheia race-skill path in 1.2.
- `ExAlchemySkillList` contents and the scripts that open the lists (Trandon, Monk of Chaos, Healer Trainer, Alchemist Manager) beyond which function they call.


# Parity audit 2: crafting, augmentation, attributes (+ crystallize, compound)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (paths below are under `java/org/l2jmobius/gameserver/` or `dist/game/data/scripts/`).
Port = `/Users/artem/dev/l2/l2r/crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (copied, or deliberately fixed in the port).

## 1. Crafting

1. **V — Manufacture setup window never shows the previous recipe/price list.**
   Java `RecipeShopManageList(seller, …)` fills the right-hand list whenever `seller.hasManufactureShop()` (`_manufactureItems` non-empty; never cleared on close/quit), so re-opening the setup shows the last shop.
   Port `active_store_items` (`game_loop/commerce/crafting.rs:1265`) returns empty unless `store_type == MANUFACTURE`, and both callers set the store type to 0 just before (`open_manage` crafting.rs:353-359; `handle_store_action` `game_loop/commerce/private_store.rs:199-221`). The list is always empty; the dwarf re-enters every recipe and price each time.

2. **V — `/generalmanufacture` (action 51) opens the dwarven book for a dwarf; a dwarf cannot open a common-recipe workshop.**
   Java `RequestActionUse.runImpl` case 51 sends `new RecipeShopManageList(player, false)`: common book, type field 1, list filtered to common recipes. Its only checks are `isAlikeDead`, `isSellingBuffs` (ActionFailed), close store, stand.
   Port `general_manufacture` (`game_loop/client/actions.rs:345-351`) calls `crafting::open_manage`, which picks the book by `craft_skill_level(172) > 0` (crafting.rs:365) and also applies `RequestRecipeShopManageList`'s refusals (NO_RECIPES_HAVE_BEEN_REGISTERED, casting, combat, no-store zone) that Java's action 51 does not have; `isSellingBuffs` is not checked. The port carries a `SKIP(census)` comment on this.

3. **M — Type field of `RecipeShopManageList` for a crafter without Create Item (action 37 / `RequestRecipeShopManageList`).**
   Java passes `isDwarven = true` always: writes `!_isDwarven` = 0, sends the common book when `getCreateItemLevel() == 0`, and filters the shop list to dwarven recipes. Port (crafting.rs:364-378, `network/server_packets/recipe.rs:68`) writes 1 and filters to common recipes.

4. **M — Crafted item with a full inventory.**
   Java `Player.addItem` (called by `RecipeHolder.doCraft`): if `!validateCapacity(0)` after the add and the item is dropable (and not a merged stack), the item is dropped on the ground. Port `give_crafted` (crafting.rs:1076) → `add_inventory_item_tracked` (`game_loop/character/inventory.rs:330`) has no capacity check; the product always lands in the bag. Same applies to the compound reward below.

5. **M — `RequestRecipeShopManagePrev`.**
   Java: `isAlikeDead()` (includes fake death) → ActionFailed; `calculateDistance2D(target) > 250` → ActionFailed; then sends `RecipeShopSellList` even if the target has no shop. Port (crafting.rs:1305-1317): `is_dead` only, no distance check, and silently sends nothing when the target is not in manufacture mode.

6. **M — Non-stackable material needed more than once.** Java `Player.destroyItemByItemId` puts only the first instance in the `InventoryUpdate` (client keeps ghosts of the others); port sends every removed instance (crafting.rs:1006-1010). J, port is the correct one.

## 2. Augmentation

1. **V — An augmented item can be dropped on the ground.**
   Java `Item.isDropable()` returns `ALT_ALLOW_AUGMENT_TRADE` (False in Player.ini) for an augmented item, so `RequestDropItem` refuses with THE_AUGMENTED_ITEM_CANNOT_BE_DISCARDED.
   Port `handle_request_drop_item` (`game_loop/items/ground_items.rs:569`) uses `template.is_dropable()` only (`data/item_data/template.rs:458`, comment says the augmented leg is not modelled); the augmented message at ground_items.rs:612 fires only when some other refusal applies. Result: drop it, another player picks it up — the no-trade rule for augmented weapons is bypassed. (Java's same method also refuses items with a visual id / transmog; the port does not check those either.)

2. **M — Augmented items scatter on a karma death.**
   Java `Player.onDieDropItem` skips `!itemDrop.isDropable()` (augmented ⇒ false). Port `game_loop/combat/death/rewards.rs:1353` checks `!t.is_dropable()` on the template only, so a PK's augmented weapon can drop.

3. **M — `AltAllowAugmentDestroy = False` is not honoured by `RequestDestroyItem`.**
   Java uses `Item.isDestroyable()` (augmented ⇒ config). Port `game_loop/items/handlers.rs:467` uses `template.is_destroyable()`. No effect at the shipped value (True).

4. **M — Code default of `AltAllowAugmentTrade`.** Java `PlayerConfig` default `false`; port `config/character.rs:843` default `true`. Player.ini sets False in both, so only a missing key differs.

5. **J — `RequestRefineCancel` not-enough-adena.** Java sends YOU_DO_NOT_HAVE_ENOUGH_ADENA twice (once from `reduceAdena(…, true)`, once explicitly) around the failure packet; port sends it once (`game_loop/items/augment.rs:460`, noted as F133).

6. **M — Packet order in `RequestRefine` / `RequestRefineCancel`.** Java collects the unequipped items and the target into one `InventoryUpdate` sent after `ExVariationResult` / `ExVariationCancelResult`; `RequestRefineCancel` does not broadcast user info after the unequip. Port (`augment.rs:349-372`, `464-470`) unequips through `unequip_if_worn` (own update) before the result packet. Same end state.

## 3. Attributes

1. **J (fixed in port) — second element on a weapon.** Java `RequestExEnchantItemAttribute`: the weapon branch tests `oldElement.getType() != elementToAdd` on the holder fetched *by* `elementToAdd`, so it never fires; a fire weapon accepts water stones. Port refuses with ANOTHER_ELEMENTAL_POWER_HAS_ALREADY_BEEN_ADDED… (`game_loop/items/attributes.rs:282-289`, F102).

2. **J (fixed in port) — removal messages for weapons.** Java `RequestExRemoveItemAttribute` adds no attribute parameter to S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED / S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED for weapons; port adds the element (`attributes.rs:513-521`, F98).

3. **J (fixed in port) — `ExShowBaseAttributeCancelWindow` prices.** Java's packet has its own table covering only S/S80/S84 held in a field, so R-grade rows show the previous row's price; port quotes the real removal price (`attributes.rs:431-455`, F97).

4. **J (fixed in port) — `RequestChangeAttributeItem`.** Java destroys one of whatever item id the client names before looking at the weapon and never validates crystal/grade/element; `ExChangeAttributeInfo` sends object id 0. Port validates first and sends the id (`attributes.rs:647-723`, F99/F100).

No unintended differences found in this area.

## Extra: item compound

1. **V — Wrong chat line for the compound result.**
   Java `RequestNewEnchantTry`: `player.addItem(ItemProcessType.REWARD, id, count, null, true)` → "You have obtained $s1." (30) / "You have obtained $s2 $s1." (29).
   Port `game_loop/items/compound.rs:300` uses `give_item_with_earned_message` (`game_loop/character/inventory.rs:543-558`) → "You have earned $s1." (54) / "You have earned $s2 $s1(s)." (53).

2. **J — Failure packet on the store/trade refusals.** Java sends `ExEnchantOneFail` in PushTwo, RemoveOne, RemoveTwo and Try (copy-paste); port sends each handler's own failure packet (`compound.rs`, `refused(…, fail)` callers at lines ~126, ~172, ~262).

## Compared and found matching

- `RequestRecipeBookOpen`, `OpenDwarfRecipeBook`/`OpenCommonRecipeBook` effects, `RequestRecipeBookDestroy` (book choice, shortcut removal, resend), `RecipeBookItemList`.
- `Recipes` item handler: order of checks, level `>` / limit `>=`, `DwarfRecipeLimit`/`CommonRecipeLimit` (50/50) + RECIPE_DWARVEN/RECIPE_COMMON, messages, consume without message. Create Item skill level == `CreateItem` effect value (1..15).
- `RequestRecipeItemMakeSelf` and `RequestRecipeShopMakeItem`: check order, `CraftingEnabled`, 250 range + instance, price equality, adena check and transfer, `checkNecessaryStats` (`<=` on `(int)` MP; only CUR_MP exists in Recipes.xml), `checkNecessaryIngredients`, offerings maths (no recipe uses `maxOffering`), `tryLuck || rate + bonus + CRAFT_RATE > Rnd(100)`, CRAFTING_CRITICAL roll and double give, `getRandomProduct`, all six manufacturer/customer messages and parameter order, DISAPPEARED / OBTAINED messages, final `RecipeItemMakeInfo` / `RecipeShopItemInfo`. There are no crafting-rate/masterwork config keys in this Java revision.
- `RequestRecipeShopListSet` (null list handling, `MAX_ITEM_IN_PACKET`, per-line checks, duplicate keeps last price), `RequestRecipeShopMessageSet` (29), `RequestRecipeShopManageQuit`, `RequestRecipeShopMakeInfo`, `RecipeShopSellList`, `RecipeShopMsg`, `RecipeItemMakeInfo`, `RecipeShopItemInfo` layouts.
- `AbstractRefinePacket.isValid` chain (all four overloads, message ids and silent refusals), `RequestConfirmTargetItem`, `RequestConfirmRefinerItem`, `RequestConfirmGemStone`, `RequestRefine` (failure packets/messages, mage vs warrior group, consume 1 stone + fee), `RequestConfirmCancelItem`, `RequestRefineCancel`, `Augment` bypass, all six variation server packets, `VariationData` fee/cancel-fee lookup and the category → option weighted roll (`>=`, subtract, retry). `AugmentationBlackList`, `AltAllowAugmentPvPItems` read and used the same way. Trade / private store / mail / pet transfer / warehouse go through one `is_tradeable` that honours `AltAllowAugmentTrade`; NPC sell honours it too.
- `EnchantAttribute` handler, `RequestExEnchantItemAttribute` (cancel paths, store/trade refusals, 48168/48169 rule, armor takes the opposite element, armor 3-element cap, opposite-element punishment, limit clamp, per-stone loop and early stop, success/fail messages for +0 / +N weapon / armor, result packet, user info then inventory update), `ElementalAttributeData` (20/5/6, WEAPON_VALUES, ARMOR_VALUES, max levels 3/3/6/6/9/12, chance row/column, sub-S grade and ENERGY always succeed), all 60 `AttributeSystem.ini` keys and defaults, `AttributeSystem.ini` and `ElementalAttributeData.xml` byte-identical to Java's, `RequestExRemoveItemAttribute` prices (S 50k/40k … R99 3.2M/2.56M, below S free) and order, `ChangeAttributeCrystal`, `SendChangeAttributeTargetItem`, `RequestChangeAttributeCancel`.
- Crystallize: `RequestCrystallizeEstimate`, `RequestCrystallizeItem`, `RequestCrystallizeItemCancel` (in-crystallize flag, skill 248 level per grade, `AltAllowAugmentDestroy`, unequip line, reward rolls `<`, messages), `ItemCrystallizationData` template scaling and base-crystal rule.
- Compound: PushOne/PushTwo/RemoveOne/RemoveTwo/Close/RetryToPutItems/Try flow, same-item rule, `random <= chance`, success/failure reward.

## Not reached

- What each augment option does when equipped (`Options.apply/remove` vs `game_loop/stats/options.rs`): only skimmed; instant option effects, reuse-timestamp restore (`SkillCoolTime`), and the subclass-change `removeBonus` were not compared.
- Whether Variations.xml contains option ids missing from OptionData (Java skips them at load, port keeps them) or the same option twice in one category (Java's map keeps one, port's list counts both).
- `canManufacture` / `canPerformTransaction` flood protectors on the recipe packets.
- `ItemTemplate.getCrystalCount(enchant)` bonus table vs `crystal_count_at`; `ExGetCrystalizingEstimation` layout.
- `CombinationItemsData` loading, compound server packet layouts, `destroy_with_message`.
- Attribute effect on stats (AttributeFinalizer, attack/defence values in combat), `ExChangeAttributeItemList`/`ExChangeAttributeInfo` layouts, enchant's interaction with augment/attributes, NPC sell list (`ExBuySellList`) filtering of augmented items against Java.


# Parity audit 2 — pets and servitors (shots excluded)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Rust paths are under
`/Users/artem/dev/l2/l2r/crates/gameserver/src/`. Severity: V = visible in ordinary play,
M = minor/edge, J = Java's own bug. Every item below was read on both sides.

## 1. Summoning, spawn packets, restore, save

1. **V — `PetSummonInfo` summon-type byte is inverted.** Java `Servitor.getSummonType()` returns 1, `Pet.getSummonType()` returns 2 (`PetSummonInfo.writeImpl` first byte). Port writes 1 for a pet, 2 for a servitor (`game_loop/servitor/mod.rs:386`; the same claim is repeated in `network/server_packets/party.rs:35`). Client picks pet-vs-servitor window from this byte. Confirm on the client before changing.
2. **V — a pet put back in its collar comes out again at next login.** Java `Pet.storeMe` writes `restore = _restoreSummon`, which is false after `onSpawn` and only set true by `Player.deleteMe` (logout); `CharSummonTable._pets` is removed otherwise. Port `sync_pet_row` always writes `restore: cfg.restore_pet_on_reconnect` (`servitor/pet.rs:105`), and it is called from `unsummon_pet`, mount, death, name change; nothing ever clears it (grep: no `restore = false`). `restore_pet_on_login` (`servitor/restore.rs:24`) then re-summons the first row with `restore`.
3. **V — owner's buffs are not copied onto a new servitor.** Java `effects/Summon.instant` and `SummonMulti.instant`: every owner buff that is not negative, not a transformation and `isSharedWithSummon` is applied to the servitor with the same remaining time. Port `spawn_servitor` (`servitor/mod.rs:238`) does not.
4. **V — servitor/pet buffs are not kept across unsummon → re-summon.** Java `Summon.unSummon` → `storeEffect(true)` into `SummonEffectTable` (+ `character_summon_skills_save` / `character_pet_skills_save`), `Summon.onSpawn` → `restoreEffects()` when `SummonStoreSkillCooltime`; applies on every spawn, keyed by owner/classIndex/referenceSkill (servitor) or collar (pet). `Summon.doDie` stores them only under Noblesse. Port keeps servitor buffs only in the logout row (`servitor/restore.rs` `summon_row` / `restore_servitor_state`); a mid-session re-summon starts bare, and a pet's buffs are never stored at all (`PetRow` has no buffs).
5. **V — no `PetDelete` on unsummon/decay.** Java `Summon.unSummon` and `deleteMe` send `PetDelete(summonType, objectId)` to the owner. Port `unsummon` (`servitor/mod.rs:300`) only despawns (`DeleteObject`); no `PET_DELETE` writer exists in the crate. Pet/servitor status window is not told to close.
6. **M — packets missing at spawn/update.** Java `Summon.onSpawn` → `updateAndBroadcastStatus(0)` = `PetSummonInfo`, `PetStatusUpdate`, `ExPetInfo`/`SummonInfo`, then `RelationChanged` to owner and each viewer, `ExPartyPetWindowAdd` to the party; `updateAndBroadcastStatus` also sends `ExPartyPetWindowUpdate`, unsummon sends `ExPartyPetWindowDelete`. Port sends `PetSummonInfo` + `SummonInfo` only; `PetStatusUpdate`, the three `ExPartyPetWindow*` and summon `RelationChanged` have no writer. Party members do not see a summon appear/disappear/change HP until a full party window is resent.
7. **M — `PetSummonInfo` field values** (`servitor/mod.rs:370-510` vs `PetSummonInfo.writeImpl`): pvp flag and reputation are the owner's in Java, 0/0 in the port (`:422`); weapon/armor are the pet's paperdoll ids in Java (`Pet.getWeapon/getArmor`), 0/0 in the port (`:402`); status mask in Java is 0x01 betrayed, 0x04 only if running, 0x08 attack stance, 0x20 `isMountable()`, port is always `0x02|0x04` plus 0x10 dead (`:505`); swim speeds 0; attack-speed multiplier fixed 1.0; team 0. Servitor lifetime pair: Java sends milliseconds (`lifeTime*1000`, `-1/-1` when no lifetime), port seconds (`0/0`); same for `SetSummonRemainTime` (`servitor/lifetime.rs:185`).
8. **M — servitor spawn point.** Java `Summon` constructor: owner position ± `Rnd(-100,100)` on x and y, geo-validated. Port: exactly the owner's position (`servitor/mod.rs:247`).
9. **M — restore timing and the pet+servitor case.** Java restores in `Player.onActionRequest`, i.e. at the first move/action/skill/item use while spawn-protected, and the pet line is `!hasSummon()` after the servitor was restored, so a player who had both gets only the servitor (J). If the 600 s protection runs out with no action, nothing is restored (J). Port restores both at enter-world (`client/lobby.rs:1005-1006`).
10. **M — `restoreServitor` lifetime.** Java `setLifeTimeRemaining(time)` unconditionally (`time = max(0, remaining)`); port only when `remaining_secs > 0` (`servitor/restore.rs:222`), so a servitor saved in its last 5 s comes back with a full lifetime.
11. **M — collar enchant on summon.** Java `SummonPet.instant` / `restorePet`: `collar.setEnchantLevel(pet.getLevel())` at every summon. Port `summon_pet` (`servitor/pet.rs:127`) syncs the collar only on level-up (`servitor/exp.rs`).
12. **M — pet inventory flag on unsummon.** Java `Summon.unSummon`: non-empty pet inventory → `owner.setPetInvItems(true)` + `THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS…`. Port: no message, no flag (id not referenced anywhere).

## 2. Control (RequestActionUse)

1. **V — "Ride" action never mounts.** Java `actions/user/Ride` → `player.mountPlayer(player.getPet())`: mounts a mountable pet, else dismounts. Port `ride` (`client/actions.rs:361`) returns at once unless already mounted, so the pet-bar Mount button does nothing; only the `/mount` user command mounts (`client/user_commands.rs:707`).
2. **V — `Summon.canAttack` is not ported.** Java `PetAttack`/`ServitorAttack` call `canAttack(target, ctrlPressed)` then `doAttack`: refuses target == self/owner; `PASSIVE_SUMMONS` ids (12564, 12621, 14702–14736) → ActionFailed; pet more than 20 levels above owner → `YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL`; siege friend message; peace zone → `YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE`; locked target → `FAILED_TO_CHANGE_ENMITY`; non-auto-attackable non-NPC without Ctrl → `INVALID_TARGET` and the summon walks to it; doors only for `SIEGE_WEAPON`. Port `summon_attack` (`servitor/ai.rs:83`) checks only the Olympiad hold and the 3000 range, then `force_attack_target`; `ctrlPressed` is not passed to the handlers at all (`client/actions.rs:149-160`). A pet can be ordered onto an unflagged player without Ctrl, onto its owner, and Sin Eater/baby pets accept attack orders. Java also sends the summon back to follow when `!GeoEngine.canMoveToTarget`; port has no such leg.
3. **V — summon does not return after the kill.** Java `SummonAI.thinkAttack`: target lost/dead → `if (_startFollow) setFollowStatus(true)`. Port sets `following = false` on the attack order (`servitor/ai.rs:105`) and nothing sets it back when the target dies (only Stop `:140`, the >3000 refusal `:98`, the servitor leash `lifetime.rs:199`, pickup end); `servitor_follow_tick` returns on `!following`. The summon stands at the corpse; a pet has no leash tick at all.
4. **V — summons do not teleport with the owner.** Java `Player.onTeleported`: pet and every servitor `teleToLocation(owner)`, follow re-armed, `updateAndBroadcastStatus(0)`; `Player.doRevive` in a peace zone teleports them too. Port `teleport_player`/`on_teleported` (`combat/death/restart.rs:547`) has no summon step; the summon walks from the old spot (servitor) or, having `following=false`, stays.
5. **V — ordered skill refusals are silent, and the cast does not walk into range.** Java `Summon.useMagic`: no target → `YOUR_TARGET_CANNOT_BE_FOUND`; reuse → `THAT_PET_SERVITOR_SKILL_CANNOT_BE_USED_BECAUSE_IT_IS_RECHARGING`; `NOT_ENOUGH_MP`; `NOT_ENOUGH_HP`; non-forced on a player who is not auto-attackable → `INVALID_TARGET`; then `Intention.CAST` → `SummonAI.thinkCast` → `maybeMoveToPawn(target, range)`. Port `use_servitor_skill`/`use_pet_skill` (`servitor/ai.rs:559`, `:484`) → `npc::cast::cast_ordered_by_owner` (`npc/cast.rs:203`) returns false with no message on any refusal; the only message is `INVALID_TARGET` for a missing target (`ai.rs:603`, Java sends `YOUR_TARGET_CANNOT_BE_FOUND`); `forceUse = SELF || ctrl` and `shift` (dontMove) are not passed.
6. **M — Stop/Hold lose the stay state.** Java keeps two things: `_startFollow` (the Hold toggle) and the current intention. `cancelAction()` = `setIntention(ACTIVE)` only if `!isMovementDisabled()`, which follows only when `_startFollow`; `notifyFollowStatusChange` flips `_startFollow` and applies it only in ACTIVE/FOLLOW/IDLE/MOVE_TO/PICK_UP. Port has one `following` flag: `summon_stop` always sets it true (`servitor/ai.rs:140`, no movement-disabled check), so a servitor on Hold starts following after Stop; a Hold pressed mid-attack inverts the post-fight outcome (`:147`); `end_pickup` always sets it true (`servitor/pet.rs:471`) where Java restores the saved value.
7. **M — owner death.** Java `Player.doDie`: every non-betrayed servitor `cancelAction()` (betrayed → `YOUR_PET_SERVITOR_IS_UNRESPONSIVE…`). Port `combat/death/player_death.rs` has no servitor step; they keep fighting.
8. **M — `PetSkillUse` check order.** Java returns silently first when the owner has no target, then pet/hunger/betray/level. Port checks pet → hunger → betray first (`servitor/ai.rs:365-400`), so a player with no target and no pet gets `YOU_DO_NOT_HAVE_A_PET`.
9. **M — passive stance sidestep.** Java `SummonAI.avoidAttack` + `run()`: attacked non-defending summon within 140 of its owner steps to a random point 70 from the owner. Port skips it (documented at `combat/damage.rs:617`).
10. **M — `/mount` gates** (`client/user_commands.rs:707` vs `Player.mountPlayer`/`mount(Summon)`): missing `pet.isHungry()` → `YOU_CAN_NEITHER_MOUNT_NOR_DISMOUNT_WHILE_HUNGRY`, `pet.isRooted()`, owner betrayed, cursed weapon, item 9819 ("You cannot mount a steed while holding a flag."). Siege gate: Java allows a castle lord on a Strider and otherwise says "You cannot mount during a siege."; port refuses everyone silently (`admin/mounts.rs:96`). Java `setMount(pet.getId(), pet.getLevel())`; port sets `mount_level` to the rider's level (`admin/mounts.rs:139`). The `/mount` dismount branch skips the NO_LANDING and hungry checks the `Ride` action has.
11. **M — leash.** Java `Servitor.run`: `> 2000` → `setIntention(FOLLOW, owner)` without touching the follow status; port also sets `following = true` (`servitor/lifetime.rs:199`).

## 3. Pets

1. **V — pets with several food ids have no food.** Java `PetDataTable`: `food` is split on `;` (`PetData.getFood()` is a set); 12 species use lists — Striders 12526–12528, 16038–16040, 16068 (`5169;5168;6316`) and Great Wolf/Fenrir 16025, 16030, 16037, 16041, 16042 (`9668;14818;2515`). Port parses the value as one integer (`data/pet_data.rs:352`), so `food_item_id = 0`: the pet window refuses their food (`servitor/feeding.rs:576`), they never auto-eat, and at 0 hunger they hit the `food_id == 0` branch and are unsummoned on the spot (`feeding.rs:156`). Mount food for those species reads the same field.
2. **V — `FeedTask` logic differs** (`Pet.FeedTask.run` vs `servitor/feeding.rs:76`). Java, after burning food: if `_curFed <= 0` → 30 % per 10 s tick: `YOUR_PET_IS_TIRED_OF_STARVING_AND_HAS_LEFT_YOU` + `unSummon` (pet 16050 first takes `Rnd(1,6)` off the owner's PK count), else `YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS` and return — a pet at 0 never auto-eats. Species with no food: hungry → `YOUR_PET_IS_VERY_HUNGRY_PLEASE_BE_CAREFUL`. Otherwise hungry + food → `YOUR_PET_WAS_HUNGRY_SO_IT_ATE_S1` then the handler. Port: a pet at 0 with food eats (`:125`); at 0 without food it never leaves unless the species has no food id, then leaves at once with `THE_PET_IS_NOW_LEAVING` (`:156`), otherwise the "starving" line; hungry without food sends `THERE_IS_NOT_MUCH_TIME_REMAINING_UNTIL_THE_PET_LEAVES` (`:172`), which Java never sends. None of Java's three messages above is referenced in the port.
3. **V — no speed or attack-speed penalty.** Java `Pet.getRunSpeed/getWalkSpeed/getMovementSpeedMultiplier` × 0.5 when `isUncontrollable()`; `PetStat.getPAtkSpd/getMAtkSpd` halved when `isHungry()`; `Pet.setCurrentFed` sends `ExChangeNpcState(…, 0x64)` at 0 and `0x65` on leaving 0. Port `recalculate_pet_stats` (`servitor/stats.rs`) reads neither state; no `ExChangeNpcState` in `servitor/`.
4. **V — pickup has no messages, no party split, no herb use** (`Pet.doPickupItem` vs `servitor/pet.rs:486`). Java sends `YOUR_PET_PICKED_UP_S1_ADENA` / `_S1_S2` / `_S2_S1_S` / `_S1`; gives the item to `party.distributeItem` when the owner's party is not finders-keepers (capacity is checked only otherwise); uses and destroys `hasExImmediateEffect` items; refuses cursed weapons with `YOU_HAVE_FAILED_TO_PICK_UP_S1`; other-owner refusal uses the Adena / count variants. Port puts everything in the pet bag with no message, always checks capacity, has no cursed-weapon or herb branch, and one refusal text. `RequestPetGetItem`: Java also refuses on `pet.isControlBlocked()`.
5. **V — pet equip messages.** Java `RequestPetUseItem.useItem`: `YOUR_PET_PUT_ON_S1` / `YOUR_PET_TOOK_OFF_S1`. Port `equip_pet_item` (`servitor/pet.rs:324`) sends neither. Feeding by hand: Java `PetFood.useFood` broadcasts `MagicSkillUse(pet, pet, skill)`; port applies the feed with no packet (`feeding.rs:580-600`).
6. **M — pet level-up does not refill HP/MP.** Java `PlayableStat.addLevel`: on increase `setCurrentHp(getMaxHp())`, `setCurrentMp(getMaxMp())`. Port `level_up_pet` → `recalculate_pet_stats` keeps the HP/MP fraction (`servitor/stats.rs`, comment says Java does not refill).
7. **M — death penalty cannot de-level.** Java `Pet.deathPenalty` → `addExp(-lost)` → `PlayableStat.addExp` recomputes the level from exp (down to the species minimum), and `restoreExp` can bring it back. Port clamps at the current level's floor (`servitor/death.rs:77`).
8. **M — death penalty zone test.** Java `Pet.doDie`: `!owner.isInDuel() && (!isInsideZone(PVP) || isInsideZone(SIEGE))`. Port tests the duel only (`servitor/death.rs:26`), so an arena death costs exp.
9. **M — exp share with a dead pet.** Java `PlayerStat.addExpAndSp`: the owner's award is multiplied by `ownerExpTaken/100` whenever a pet is within `ALT_PARTY_RANGE`, dead or not; only the pet's gain is skipped. Port returns ratio 1.0 for a dead pet (`servitor/exp.rs:42`; its own comment says the opposite). Range is a constant 1500 (`exp.rs:18`) instead of `AltPartyRange` (default 1500), Java compares `<`.
10. **M — pet SP and message.** Java `Pet.addExpAndSp` passes exp only (`PetStat.addExpAndSp(double)`); pets never gain SP. Port adds SP × rate (`servitor/exp.rs:112`). `YOUR_PET_GAINED_S1_XP` is `addLong` in Java, `SmParam::Int(gained as i32)` in the port (`exp.rs:118`).
11. **M — decay** (`Pet.deleteMe` vs `servitor/death.rs:124`). Java moves the `Item` objects to the owner (`transferItemsToOwner`, enchant etc. intact) and `destroyControlItem` sends `S1_DISAPPEARED` + `InventoryUpdate` + `broadcastUserInfo`. Port re-creates items from `(item_id, count)` only (`death.rs:155`, enchant/attributes lost), sends no update for them, and no `S1_DISAPPEARED` for the collar.
12. **M — pet weight penalty.** Java `Pet.refreshOverloaded` (from `updateAndBroadcastStatus`): skill 4270 level 1–4 at 50/66.6/80/100 % load, off in diet mode. No call site for a pet found in the port (4270 is referenced only in the player weight code); not read further.

## 4. Servitors

1. **M — upkeep fires 5 s later.** Java `Servitor.onSpawn` schedules `run()` at delay 0, period 5000; `_consumeItemIntervalRemaining -= 5000` from the first run, so the first charge is at 235 s (55 s for a siege weapon). Port: first tick at 5 s, charge at `tick >= spawn + 240 s` (`servitor/mod.rs:271`, `lifetime.rs:139`). Lifetime expiry matches for the shipped values (30/1200/3600 s); the remain-time bar is one tick (5 s) ahead in Java.
2. **M — transfer damage rounding.** Java `PlayerStatus.reduceHp`: `((int) amount * (int) percent) / 100` integer division, capped at `(int) hp - 1`. Port divides as f64 and caps at `hp - 1.0` (`combat/damage.rs:929-935`); under 1 HP per hit.
3. **J (matches by absence) — exp "penalty".** Java `Attackable.calculateRewards` multiplies exp by the servitor's `expMultiplier` only when it is `> 1`; the datapack ships 0.1/0.7/0.85, so it never applies. Port has no exp multiplier. Same result.
4. Items 1.3 and 1.4 above (master buffs on spawn, buffs across re-summon) are the servitor-specific visible gaps.

## 5. Rewards, karma, flagging

No difference found in what I read: summon damage counted for the owner and range measured from the owner (`combat/death/rewards.rs:88-130` vs `Attackable.calculateRewards`), flagging through the owner (`combat/pvp.rs:350` vs `Player.updatePvPStatus(target)`), `onPlayerKill` including the summon karma formula and "PK count only for a player victim" (`combat/pvp.rs:761-905`). Not ported and not verified beyond one grep: `Summon.doDie` handing the dead summon's damage/hate on nearby mobs over to the owner (`target.addDamageHate(owner, info.getDamage(), info.getHate())`) — no equivalent found.

## Compared and matching

- `CanSummon`, `CanSummonMulti` (order, `== 1 && points == 0`, `> 4`, points cap), `CanSummonPet` messages and order, `SummonItems` guards (`skills/conditions.rs:382-615,1107,1472`, `items/etc_item.rs:293`); spawn-protection leg is unreachable through `UseItem`/`RequestMagicSkillUse` in Java because both call `onActionRequest` first.
- `Summon` unsummons existing servitors first; `SummonMulti` point check; 240/60 s consume interval; `lifeTime <= 0` = no expiry.
- `SummonPet`: already-have-pet/mounted message, collar ownership recheck, Sin Eater level, min level, sync level, exp floor on restore, dead-at-restore, spawn at +50/+100, `PetItemList`.
- `UnsummonPet` chain (including Java's wrong hunger message on betrayal), `UnsummonServitor`, `ServitorMode`, `ServitorMove`/`PetMove`, betrayal handling per handler.
- `RequestGiveItemToPet` (all refusals, order, capacity and weight messages), `RequestGetItemFromPet` (documented F131 deviation), `RequestPetUseItem` gates (for_npc, dead, reuse, condition, isConditionAttached), `RequestChangePetName` (documented F127 fix).
- `Pet.deathPenalty` formula and `restoreExp`; corpse time 7 s and collar destruction on decay.
- `Servitor.run` messages and order; servitor restore by re-casting the skill; `storeEffect` filter list for the logout row.
- `PetStat.addExpAndSp` uncontrollable guard, `PetXpRate`/`SinEaterXpRate`, level cap at max pet level − 1.

## Not reached

- `SummonInfo`/`ExPetInfo` field-by-field (what other players see), `PetItemList`/`PetInventoryUpdate` layouts.
- `Summon.sendDamageMessage` / `reduceCurrentHp` messages (`combat/damage_message.rs`).
- `ServitorShare` numbers, `RebalanceHPSummon`, `SacrificeSummon`, `TeleportToSummon`, `Unsummon` (Erase) chance formula.
- Pet resurrection flow (`Player.reviveRequest`/`reviveAnswer` for a pet, `Pet.doRevive` restarting the feed) and `resurrect.rs`.
- Target rules for clicking a summon (`PetClick`/`SummonClick`), `Summon.isAutoAttackable`, `isInvul` while the owner is spawn-protected.
- Pet evolve (`servitor/evolve.rs`), tamed beasts, baby-pet/Sin Eater scripts, `SummonAI.thinkCast` return-to-attack (`_lastAttack`).
- Subclass change unsummon (`Player.setActiveClass`), Olympiad entry/observer unsummons were located in the port but not compared line by line.
- Shots (out of scope by instruction), including the two shots-per-hit bytes in `PetSummonInfo`.


# Parity audit 2 — chat, friends/block list, clan halls

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port paths are relative to `crates/gameserver/src`.
Java chat handlers live in `dist/game/data/scripts/handlers/chat/channels/` (not `chathandlers/`).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug.

## 1. Chat

1. **V — Alliance chat never delivers.** Java `ChatAlliance.onChat`: no clan or `allyId == 0` -> `YOU_ARE_NOT_IN_AN_ALLIANCE`, otherwise `clan.broadcastToOnlineAllyMembers(CreatureSay)`. Port `game_loop/social/chat/mod.rs:632` always answers `YOU_ARE_NOT_IN_AN_ALLIANCE` and broadcasts nothing.
2. **V — Shout/Trade region test is narrower.** Java `ChatShout`/`ChatTrade` compare `MapRegionData.getMapRegionLocId` (several regions share one locId: 910 x2, 911 x3, 917 x3, 1222 x3, 1537 x4, 2259 x4 ...). Port `chat/mod.rs:496` compares the region *name*, so players in two regions with the same locId no longer hear each other.
3. **V — Shout/Trade/General ignore the instance.** Java shout/trade require `player.getInstanceId() == activeChar.getInstanceId()`; `ChatGeneral` goes through `World.forEachVisibleObjectInRange`, which requires the same instance world and uses `calculateDistance3D <= 1250`. Port `chat/mod.rs:380-413` (general) and `:471-498` (shout/trade) have no instance check, and general uses `distance_2d` (`:411`). Players in an instance and outside it hear each other; height is ignored.
4. **V — Party, clan and command-channel chat skip the block list.** Java `AbstractPlayerGroup.broadcastCreatureSay(cs, broadcaster)` (party and CC) and `Clan.broadcastCSToOnlineMembers` skip members for whom `BlockList.isBlocked(member, broadcaster)`. Port `party/mod.rs:221 party_say`, `party/command_channel.rs:84 broadcast_to_cc`, and `chat/mod.rs:616` (`broadcast_to_clan`) send to everyone. A blocked player's party/clan/CC lines still reach the blocker.
5. **M — Chat ban can be bypassed with a leading ".".** Java `Say2` lets a `.`-prefixed line of a banned player through, but every handler re-checks `isChatBanned() && BAN_CHAT_CHANNELS.contains(type)` (General after the voiced lookup fails, Shout, Trade, Whisper, Hero, World) and refuses with SM 966. Port `chat/mod.rs:141` skips the ban for `.`-text and has no later check (the comments at `:667` and `:774` call the handler check dead code; it is not for `.`-text). A banned player can talk in General/Shout/Trade/Whisper/Hero/World by starting the line with ".".
6. **M — Wrong chat-ban message id.** Java `Say2` sends `CHATTING_IS_CURRENTLY_PROHIBITED_IF_YOU_TRY_TO_CHAT_BEFORE_..._S1_SEC` (966). Port `chat/mod.rs:154` sends `CHATTING_IS_CURRENTLY_PROHIBITED` (147).
7. **M — Jailed players keep party/clan/alliance/CC/party-room/petition chat.** Java `ChatParty`, `ChatClan`, `ChatAlliance`, `ChatPartyRoomAll`, `ChatPartyRoomCommander`, `ChatPartyMatchRoom`, `ChatPetition`: `JAIL_DISABLE_CHAT && isJailed() && !isGM()` -> SM 147, return (`JailDisableChat = True`). Port has only the `Say2` four-channel gate (`chat/mod.rs:213`) and the comment there says party/clan stay open.
8. **M — Whisper receiver checks missing.** Java `ChatWhisper`, in order after finding the receiver: receiver jailed and sender not GM -> `"Player is in jail."`; `receiver.isChatBanned()` -> `THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE`; receiver client null/detached (offline shop) -> `"Player is in offline mode."`. Port `chat/mod.rs:502-557` has none; an offline trader is "not online" (`find_player_by_name` only scans live clients, `party/mod.rs:36`), a jailed or chat-banned receiver gets the PM.
9. **M — Silence mode and message refusal are one flag.** Java has two: `_silenceMode` (GM `//silence`, startup silence) makes a whisper answer `THAT_PLAYER_IS_NOT_ONLINE` and blocks nothing else; `_messageRefusal` (`RequestBlock` ALLBLOCK) is the `isBlockAll()` half of `isBlocked`. Port uses `AdminFlags.silence` for both (`chat/block_list.rs:47`, `admin/flags.rs:132`), so a silenced GM answers "message refusal mode" and also stops hearing general/shout/trade/hero/world, and refuses trade/party/friend invites.
10. **M — `MinimumChatLevel` gate placement** (inert at the shipped 0). Java checks it inside each handler: General after the voiced-command lookup, Shout after ban/jail, Whisper only after the receiver is resolved and with the exemption `activeChar.getWhisperers().contains(receiver)` (may answer a whisper). Port `chat/mod.rs:181` checks up front for all three, before voiced commands, with no whisperers exemption; `receiver.getWhisperers().add(sender)` is not kept.
11. **M — Petition chat outside a consultation.** Java `ChatPetition`: `YOU_ARE_CURRENTLY_NOT_IN_A_PETITION_CHAT`. Port `chat/mod.rs:233` drops the line silently (`send_active_petition_message` returns false, result unused). Port also routes petition before LOG_CHAT / item-link publish / say filter, Java after.
12. **M — Snoop mirrors the wrong direction.** Java `CreatureSay.runImpl(player)` calls `player.broadcastSnoop` for every *receiver* of a line and sends the listener both the `CreatureSay` and the `Snoop`. Port `chat/mod.rs:264` mirrors only what the snooped player *says*, `Snoop` packet only.
13. **M — Global-scope flood gate missing.** Java Shout/Trade with `GlobalChat/TradeChat = GLOBAL`: non-GM must pass `canUseGlobalChat()` or gets `"Do not spam shout channel."` / `"Do not spam trade channel."`. Port `chat/mod.rs:449-498` has no gate (shipped config is `ON`, so inert).
14. **M — Invalid type / empty text.** Java sends `ActionFailed` and disconnects. Port logs and drops (`chat/mod.rs:63-78`, stated as deliberate).
15. **M — Voiced commands run before item-link publish and the say filter** (`chat/mod.rs:283-350` vs `:357`, `:364`); Java runs both in `Say2` before `ChatGeneral`. Only matters for a `.`-line carrying a link.

## 2. Friends and block list

1. **V — Offline names are shown lower-cased.** Java `CharInfoTable.getNameById` returns the stored name. Port `mail/store.rs:72 char_name_by_id` reads the key of `char_ids_by_name`, which is filled with `to_lowercase()` (`db/queries/character_load.rs:48`, `mail/store.rs:53`). Affects the `BlockListPacket` rows and `S1_HAS_BEEN_ADDED_TO/REMOVED_FROM_YOUR_IGNORE_LIST` for any blocked character that is offline (`chat/block_list.rs:148`, `:188`, `:207`).
2. **V — Block-all toggle does not refresh the icon.** Java `Player.setMessageRefusal` sends `EtcStatusUpdate` (mask bit 1). Port `chat/block_list.rs:220 set_block_all` sets the flag and sends only the system message.
3. **M — Unblock refusals.** Java `RequestBlock` runs the same pre-checks for UNBLOCK as for BLOCK: unknown name -> `YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST`, target access level > 0 -> `YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM`, self -> silent. Port `chat/block_list.rs:169` answers `THAT_IS_AN_INCORRECT_TARGET` for all three.
4. **M — Mail to a player in block-all mode.** Java `RequestSendPost` uses static `BlockList.isInBlockList(ownerId, targetId)`, which for an *online* owner is `isBlocked` (block-all OR list). Port `mail/send.rs:218` reads the list only (its comment claims Java does the same), so mail reaches an online player in message-refusal mode instead of `C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1`.
5. **M — Friend memo survives deletion in memory.** Java `RequestFriendDel` calls `CharInfoTable.removeFriendMemo(player, id)`. Port `social/friends.rs:372-420` does not clear `FriendMemos`, so re-adding the friend in the same session shows the old memo.
6. **M — `YOU_HAVE_BLOCKED_C1` uses the typed name.** Java uses `friend.getName()`; port `social/friends.rs:212` uses the packet's string (case as typed).
7. **J — `ExFriendDetailInfo` last-access for an online friend.** Java writes `(int) System.currentTimeMillis()`; port writes 0 (`social/friends.rs:617`, marked F123). Not copied.

## 3. Clan halls

### Auction (`ai/others/ClanHallAuctioneer`, `ClanHallAuction`, `ClanHallAuctionManager`)

1. **V — Clan level 2 instead of 4.** Java `processBidBypass`, `cancelBid`, `cancel`, `my_auction`: `!isClanLeader() || clan.getLevel() < 4` -> `YOU_CAN_PARTICIPATE_IN_THE_CLAN_HALL_AUCTION_IF_YOUR_CLAN_LEVEL_IS_4_OR_ABOVE_...`. Port `clans/hall_auction.rs:23 MIN_CLAN_LEVEL = 2`.
2. **V — Any clan member can cancel the clan's bid.** Java `cancelBid`/`cancel` require clan leader and level 4. Port `scripts/clan_hall_auctioneer.rs:99` and `:126` check only that the player has a clan. Cancelling forfeits the escrowed adena.
3. **V — "map", "my_auction" and "rebid" buttons do nothing.** Java: `map` -> `ClanHallAuctioneer-map.html` with `%MAP%` (npc param `fnAgitMap`) and `%TOWN_NAME%`; `my_auction` -> `ClanHallAuctioneer-bidInfo.html` (own bid, count, end time); `rebid` -> `ClanHallAuctioneer-bid2.html` if `hasAccess(HALL_AUCTION)`. Port `scripts/clan_hall_auctioneer.rs:72` sends all three back to the main page.
4. **V — Refusals and results are invented HTML pages instead of system messages.** Java sends, with no window: `YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_PARTICIPATE_IN_AN_AUCTION` (no clan), `YOU_ALREADY_HAVE_A_CLAN_HALL_SO_YOU_CANNOT_BID`, `SINCE_YOU_HAVE_ALREADY_SUBMITTED_A_BID_...`, `YOU_HAVE_REGISTERED_FOR_A_CLAN_HALL_AUCTION` (sent first on every bid with an amount, before validation), `THE_HIGHEST_BID_IS_OVER_999_9_BILLION_...`, `YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE_CURRENTLY_BEING_BID`, `THERE_IS_NOT_ENOUGH_ADENA_IN_THE_CLAN_HALL_WAREHOUSE`, `YOUR_BID_HAS_BEEN_SUCCESSFULLY_PLACED`, `THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR`, `YOU_HAVE_CANCELED_YOUR_BID`, `THERE_ARE_NO_CLAN_HALLS_UP_FOR_AUCTION`. Port `scripts/clan_hall_auctioneer.rs:78-136`, `:318-335` shows a one-line "Clan Hall Auction: ..." window with its own English text for each.
5. **V — Outbid leader is not told.** Java: the previous highest bidder's online clan leader gets `YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA`. Port `clans/hall_auction.rs:201-207` refunds silently.
6. **V — Auction close time.** Java `ClanHallAuctionManager`: ends every Wednesday 11:00, restarts Wednesday 19:00 over the then-free auctionable halls; no auction exists in between. Port `clans/hall_auction.rs:422 schedule_weekly_close` arms `boot + 7 days` on every start (`net/db_events.rs:420`), so a server restarted more often than weekly never finalizes an auction, and the end date shown moves with each restart. The port comment calls this a documented divergence.
7. **M — Check order and the bid form.** Java: no clan -> leader/level -> already owns a hall -> bidding elsewhere -> (bid == 0) form. Port: leader -> clan -> form (no ownership / elsewhere check before showing it, `scripts/clan_hall_auctioneer.rs:89`) -> hall unavailable -> level -> owns -> elsewhere.
8. **M — List and date formats.** Java list: 8 halls per page with pager, end date `dd/MM/yyyy`; info/bid pages `%auctionEnd%` = `dd/MM/yyyy HH hour mm minutes`, system time zone. Port `scripts/clan_hall_auctioneer.rs:142-166`, `:295`: all halls on one page, `%pages%` empty, every date `dd/MM/yyyy HH:mm` in UTC. Bidder list (Java 10 per page) is also unpaged.
9. **M — Overdue rent after a restart.** Java `ClanHall.setOwner` on load: `failDays > 0 ? (failDays > 8 ? now : paidUntil + (failDays + 1) days) : paidUntil`. Port `clans/hall_auction.rs:328 arm_lease_check` fires immediately whenever `paid_until` is past, so each restart re-broadcasts the "pay by tomorrow" message and shifts the daily retry to boot time.
10. **J — Cancelling the top bid.** Java `removeBid` gives no refund, and the next-highest clan (already refunded when outbid) then wins the hall for nothing. Port copies this (`clans/hall_auction.rs:231`, stated in the module header).

### Ownership and rent

11. **V — A dissolved clan keeps its hall.** Java `ClanTable.destroyClan`: `ClanHallData.getClanHallByClan(clan)` -> `hall.setOwner(null)` (functions removed, hall back to auction). Port `clans/mod.rs:422 destroy_clan` does not touch `world.clan_halls`; the hall stays owned by a clan id that no longer exists.
12. **V — Overdue page at the manager.** Java `ClanHallManager.onFirstTalk`: owner with `getCostFailDay() != 0` gets `ClanHallManager-02.html` with `%costFailDayLeft%` = `8 - failDays`. Port `scripts/clan_hall_manager.rs:62` always shows `-01`.
13. **M — Login reminder.** Java `EnterWorld`: clan hall with `getCostFailDay() > 0` and id < 186 -> `PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_..._BY_S1_TOMORROW` with the lease. Port sends that message only from the lease task (`clans/hall_auction.rs:380`).

### Manager console (`ai/others/ClanHallManager`)

14. **V — Three of the five main-menu buttons return to the main menu.** `ClanHallManager-01.html` posts bare `useFunctions`, `warehouse`, `manageFunctions`. Java: `useFunctions` -> `-09.html` with `%hpFunction%`/`%mpFunction%`/`%resFunction%`; `warehouse` -> `-10.html` with `%lease%` and `%payDate%`; `manageFunctions` -> `-11.html`. Port `scripts/clan_hall_manager.rs:232` (useFunctions, no token), `:121` (warehouse, unknown verb), `:308` (manageFunctions, no token) all return `-01`.
15. **V — Function menus are sent with raw placeholders, so a function cannot be bought or removed through the dialog.** Java `selectFunction <id> <lv>` fills `%funcId%`, `%funcLv%`, `%funcCost%` in `funcConfirm<id>.html` (or shows `manageFuncAlreadySet.html` with `%funcEffect%` when that level is active, and requires id 1..8 and an existing template); `removeFunction confirm <TYPE>` fills `%FUNC_TYPE%`; `recovery`/`other`/`decor` fill `%<X>recovery%`, `%<X>price%`, `%<X>expire%`, `%<X>deactive%` via `getFunctionInfo` (the Deactivate link is one of them). Port `scripts/clan_hall_manager.rs:297-307` returns the files untouched; the OK button then posts `setFunction %funcId% %funcLv%`, which fails to parse and lands on `-01` (`:267`). No code in the crate replaces these tokens.
16. **V — S-grade halls get the B-grade recovery page.** Java picks `manageFuncRecoverySGrade.html` when `clanHall.getGrade() == GRADE_S`. Port `scripts/clan_hall_manager.rs:301` always returns the B-grade file.
17. **V — Decorations are never shown.** Java sends `AgitDecoInfo` on `onCreatureSee` of a manager, to all visible players after set/remove function (`updateVisualEffects`), and to the clan when a function lapses unpaid (`ResidenceFunction.onFunctionExpiration`). The port has no `AgitDecoInfo` packet (no match in the crate).
18. **V — Seven hall buffs are refused.** Java `ALLOWED_BUFFS` also has 15374, 15375, 15376, 15377, 15380, 15381, 15382 (the Melody/Harmony buffs, present in `funcBuffs_1..4.html`). Port `clans/hall_function.rs:24` lists only 4342-4360; those buttons return the main page.
19. **V — Buying a function does not update the buyer's inventory window.** Java `takeItems(player, costId, count)` (inventory update + system message). Port `clans/hall_function.rs:162` calls `Inventory::remove_item` directly; I did not find a client update on this path.
20. **M — `setFunction` refusal order.** Java: template missing or not enough items -> `-noAdena.html`; then already active -> no reply. Port `clans/hall_function.rs:134-160`: missing template -> `-01`; already active -> `-01`; not enough -> `-noAdena`.
21. **M — Disallowed buff / bad verb.** Java returns no page; port returns `-01` (`scripts/clan_hall_manager.rs:198`, `:232`). Java `index` while rent is overdue returns no page; port `-01`.
22. **M — Banish.** Java `ResidenceZone.banishForeigners` -> `teleToLocation(banishLoc, true)` (random offset). Port `clans/hall_auction.rs:124-151` teleports to the exact point.
23. **J — Hall HP/MP regen.** Java `RegenHPFinalizer`/`RegenMPFinalizer`: `baseValue *= func.getValue()` with data values 200..1000 (HP) and 500..3000 (MP), i.e. x200..x3000. Port `stats/regen.rs:233`, `:236` uses `value / 100` (x2..x30). Not copied.
24. **J — Changing a function's level.** Java `AbstractResidence.addFunction`: upserts the row, then in `finally` calls `removeFunction(old)`, which deletes the row for that id; the new level works until restart and is then gone. Port `clans/hall_function.rs:171 set_function` keeps the row. Not copied.

### Door manager (`ai/others/ClanHallDoorManager`)

25. **V — Placeholders not filled.** Java `onFirstTalk`: `-01.html` gets `%ownerClanName%`; `-03.html` gets `%ownerName%` (leader) and `%ownerClanName%`. Port `scripts/clan_hall_door_manager.rs:48-58` returns the file names only.

## Compared and found matching

- `Say2`: 105 / 500 length caps and GM exemption, L2Walker check, cursed-weapon gate (order and message), Olympiad gate, the four-channel jail gate and its literal text, `parseAndPublishItem`, say filter position relative to delivery.
- `ChatGeneral` voiced-command set against `MasterHandler` (Castle/Clan handlers are commented out upstream; Banking/Online/Premium/AutoPlay/AutoPotion/ChatAdmin gates), listener-side block filter, visible name.
- `ChatTrade` literal level 20 with no GM exemption; Shout two-way vs Trade one-way block test in the region branch.
- `ChatWhisper` block refusal message, `->name` echo, relation mask bits and GM level omission (`CreatureSay` player constructor).
- `ChatWorld`: gate order (level, jail, quota, reuse), messages, `isNotBlocked` direction, counter and `ExWorldChatCnt`.
- `ChatHeroVoice`: hero-or-GM gate, flood message text, listener-side block filter.
- `ChatPartyRoomCommander` / `ChatPartyRoomAll` speaker conditions; `ChatPartyMatchRoom` audience.
- `RequestFriendInvite` (check order and all messages), `RequestAnswerFriendInvite` (packet read, messages and their order, both `FriendAddRequestResult`), `RequestFriendDel` messages and both `FriendRemove`, `RequestFriendList`, `RequestSendFriendMsg` (300 cap, receiver-side list test), `RequestExFriendListExtended` (`ALLOW_MAIL` gate), memo 50-char cap.
- Packet layouts: `L2FriendList`, `FriendList`, `FriendStatus`, `FriendAddRequest`, `FriendAddRequestResult`, `FriendRemove`, `L2FriendSay`, `ExFriendDetailInfo`, `BlockListPacket`.
- `RequestBlock` BLOCK path order and messages, `BlockList.addToBlockList` (friend check, "Already in ignore list.", notice to the blocked player), ALLBLOCK/ALLUNBLOCK messages; block checks in `TradeRequest` and `RequestJoinParty` (position and message).
- Auction: `getHighestBid` floor, `bid < highest` comparison, `checkForClanBid`, escrow/refund of the previous highest, `finalizeAuctions`, `%myBidRemain%` = bid x 9.
- Rent: first due date +7 days, `adena < lease`, `getCostFailDay() > 8` revoke with its message, daily retry and message, +7 days on payment, `setOwner(null)` clearing functions.
- Manager: NPC list (minus 33360), `ClanAccess` ordinals 11/12/14/15 for door/functions/banish/manage, `manageDoors` pages, `expel` confirm flow, teleport level guard, item buylist id, buff MP and reuse tests, function purchase from the player's inventory and renewal from the clan warehouse.
- Door manager: NPC list, owner + token + `HALL_OPEN_DOOR` condition, page numbers.

## Not covered

- User commands (`handlers/chat/commands/user/*`) and the internals of the voiced handlers (`.offline`, `.premium`, auto-play, banking texts).
- Faction-specific chat and `ChatRandomizer` (faction system is off), fake-player whisper branch (off).
- `FriendsBoard` community-board page, post-friend contacts (`contacts.rs`), mentoring.
- Friend online/offline notification ordering inside EnterWorld / logout beyond the packets sent.
- Provisional halls and the 33360 manager branch (`ClanHallManager-01b/11b`, zone-based `Npc.getClanHall()`), `AdminClanHall`.
- `ClanHallData` loading, hall teleport list contents and fees (`TeleportHolder.doTeleport`), hall door click rules, `ClanHallZone` flag users, `ExShowAgitInfo` layout, restart-to-clan-hall location and the EXP restore arithmetic.
- Persistence SQL shapes for friends, blocks, bids and functions.


