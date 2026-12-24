# Parity audit 2026-12-24, round 23 backlog: Items and Data/datapack

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (read with `git show`): `model/actor/Player.java` (`addAdena`, `destroyItemByItemId`, `restore`, recipe book), `model/item/instance/Item.java` (`dropMe`, `giveSkillsToOwner`/`removeSkillsFromOwner`, `applyVisualSetSkills`), `model/itemcontainer/{Inventory,PlayerInventory,PlayerFreight}.java`, `managers/{ItemManager,CursedWeaponsManager,ItemsOnGroundManager}.java`, `taskmanagers/{ItemsAutoDestroyTaskManager,BuyListTaskManager,ItemLifeTimeTaskManager,ItemAppearanceTaskManager}.java`, `model/actor/templates/NpcTemplate.java` (`calculateGroupDrops`, `calculateUngroupedDrops`), `model/CursedWeapon.java`, `model/actor/stat/{PlayableStat,PetStat}.java`, `network/clientpackets/{RequestDropItem,RequestPackageSend,MultiSellChoose,alchemy/RequestAlchemyTryMixCube}.java`, `data/xml/{ItemData,PetSkillData,VariationData,RecipeData,ClanHallData,NpcData,SkillData,EnchantSkillGroupsData}.java`, `data/sql/PetNameTable.java`, `model/residences/{ClanHallAuction,AbstractResidence}.java`, `model/actor/holders/player/BlockList.java`, `network/clientpackets/friend/*`.

Port = `crates/gameserver/src`: `game_loop/{character/{inventory,player_info,subclass},items/{ground_items,equip,item_skills,cursed_weapon,life_time,appearance,alchemy,item_lock},commerce/{warehouse,shop,crafting,multisell,offline_trade},activities/{fishing,monster_race},client/{flood,lobby,shortcuts},combat/death/rewards,servitor/{exp,pet_name},net/db_events}`, `data/{item_data,pet_skill_data,variation_data,recipe_data,mod}.rs`, `db/commands/{residences,commerce,mod}.rs`, `model/{inventory,components/commerce,player_load,skill/traits}.rs`, `network/server_packets/{char_info,system_message}.rs`, `scheduler.rs`.

Legend: **F** fixed (with a test where the behaviour is reachable), **C** compared and matching, **Left:** not done, with the reason. Tests: `game_loop/tests/round23_backlog_items_data_tests.rs`.

## Items

1. **Freight to an offline recipient refused after the fact.** Java's `new PlayerFreight(objectId)` restores the recipient's rows before `validateCapacity`. **F** opening the send window for an offline recipient (`RequestPackageSendableItemList`) reads their `FREIGHT` rows ahead (`DbCommand::LoadFreightPreview` → `FreightPreview` on the sender); `RequestPackageSend` counts the held rows and the stacks they already hold, so a full freight is refused before the items and fee move. The DB-side check and `on_freight_refused` stay as the fallback when the preview has not arrived.
2. **Fishing CharInfo bob.** **F** `CharInfoState` carries `is_fishing` and the last bob location; a failed cast stores zeros (Java stores `null`). Test `char_info_keeps_the_last_bob`.
3. **addAdena messages.** **F** the adena give path earns what fits under `MaxAdena`, says "failed to earn" when nothing fits and "exceeded your out-of-pocket adena limit" when the purse ends full; the monster-race payout likewise. Test `adena_past_the_cap_earns_what_fits_then_fails`.
4. **Recipe book register/unregister/DB.** **C** for the writes (memory-first flush of the same rows, `unregisterRecipeList` matches). **F** the book is Java's sorted map: `RecipeBook::register` keeps ids sorted with no repeats (load, learn, subclass swap). Test `the_recipe_book_stays_sorted`.
5. **addItem(Item) cursed/combat branches, ancient adena.** **F** picking up a cursed weapon now says "You have obtained $s1" before the activation. **C** the combat-flag branch; `addAncientAdena`/`reduceAncientAdena` have no caller in Java.
6. **restoreRecipeBook split, pet inventory restore.** **C**: Java splits by the stored `type`; the port classifies by RecipeData, the same for every row the port writes (Java NPEs on an unknown recipe, the port drops it). The pet bag gates read the owner's `PetInventory` as `havePetInvItems` does.
7. **add_item_dropping_overflow drop protection.** **C**: every caller (craft, premium, compound) is Java's `addItem(itemId)` → four-argument `dropItem`, protect `false`. The backlog line was wrong.
8. **Toss DropItem carried state.** **F** `spawn_ground_item_carrying` sets `GroundItem.carried` before the `DropItem` broadcast; `drop_item_from_player` takes it as a parameter (`set_carried` removed).
9. **Worn item drop.** **F** `unequip_recording` + `broadcastUserInfo` + full `ItemList`, as Java's `unEquipItemInSlot` path.
10. **Flood gate before the dead check.** **F** the `DropItem` flood gate moved into the handler after the dead check; the dispatcher table no longer charges it.
11. **ItemLifeTime.** **F** the sweep runs on Java's 1 s beat (was 60 s), so a stamp is late by under a second; a pet bag is swept too (J, fixed: Java's `endOfLife` never reaches it). **C** clan warehouse and mail: Java's task never reaches them either.
12. **ItemAppearance.** **F** an online owner's warehoused item loses an expired look on the sweep (was: next load). Left: Java sends `UserInfo(APPEARANCE)`; the port has no masked UserInfo writer and sends the whole one (backlog line rewritten).
13. **ItemsAutoDestroy 5 s beat.** **F** decay fires on the first 5 s sweep after the deadline (`scheduler::next_sweep_tick`), at spawn and at restore. Test `sweeps_meet_a_deadline_on_their_beat`; `items_tests/ground.rs` and `ground_persistence_tests.rs` moved to the beat.
14. **BuyList restock 60 s beat.** **F** restock fires on the first sweep (1 s first, 60 s period) after the deadline; `shop_stock_tests.rs` moved to the beat.
15. **reloadEquippedItems on a subclass switch.** **F** `items::reload_equipped_items`: item skills re-notified (unequip then equip per worn item, so the new expertise is honoured and ON_EQUIP/ON_UNEQUIP skills re-fire), options, enchant options, ensoul by grade, shots uncharged, armor sets, equip-slot refresh. Left: the bracelet (talisman slot) and bow/crossbow/rod listeners are not re-run (backlog line rewritten).
16. **Arrows/bolts double-click.** **F** `is_worn_by_use` includes lures, arrows and bolts; `may_equip` adds Java's same-grade gate for the held bow/crossbow; the left-hand equip keeps the bow with its arrows. Test `arrows_are_worn_by_use`.
17. **Hero item at login.** **F** `unwear_hero_items_at_restore`: a non-GM non-hero's worn hero item loads in the bag (login and offline-trader restore). Test `a_non_hero_s_hero_item_is_unworn_at_login`.
18. **destroyItemByItemId non-stackable.** **F** a multi-count destroy with too few unworn copies destroys nothing (`INCORRECT_ITEM_COUNT_2`). Test `a_short_non_stackable_destroy_takes_nothing`.
19. **WeaponType.ETC.** **F** `WeaponType::Etc` with its own trait. Test `etc_weapons_keep_their_type`.
20. **setEnchantLevel agathion swap / clearArmorSetEnchant.** **C**: `agathion::on_enchant_change` runs on enchant success and the admin path; a blessed failure unequips first; the armor-set enchant is computed live, so there is no cache to clear.
21. **Rune passives.** **C**: all 158 `ENCHT_ATTR_RUNE` items with skills carry `NORMAL` skills only (no `ON_ENCHANT`), and `sync_rune_skills` gives and takes them as `giveSkillsToOwner`/`removeSkillsFromOwner` + `applyItemSkills` do, passive conditions through `refresh_conditioned_passives`.
22. **applyVisualSetSkills.** **C** in effect, kept: the port re-derives the set skills as an equip does; Java adds every listed level once the minimum is met (J, fixed comment in `appearance.rs`).
23. **Item.dropMe geodata clamp.** **F** `spawn_ground_item_carrying` runs `getValidLocation` from the dropper for every drop with a dropper (cursed weapons, quest drops, scripts, block checker); the NPC and player paths no longer do it themselves.
24. **CursedWeaponsManager.controlPlayers.** **F** at boot each weapon that is not activated sends `DbCommand::ControlCursedWeaponHolder`: the first holder found loses the item and gets the weapon's stored reputation/pk-kills (plus the curse's skill rows), and the weapon row is dropped.
25. **drop_time -1 for an NPC drop.** **F** only `isProtected()` stores -1: a player drop when `DestroyPlayerDroppedItem` is off (or an equipable one without `DestroyEquipableItem`) and a cursed weapon; an NPC drop keeps its stamp. Test `an_npc_drop_keeps_its_stamp`.
26. **pets row on every collar destroy.** **F** the two destroy funnels (`destroy_item_by_id`, `destroy_item_by_object_id`) drop the `pets` row and the owner's pet record for each collar they take whole.
27. **J: drop roll.** **F** (J, fixed): a group's x1 lines share one draw (a roulette); custom rates keep one draw per line. The grouped occurrence test no longer multiplies the per-id rate in again. Also **F** (M) the adena per-id chance cap at 100. `drop_parity_tests`' transcription follows the fix.
28. **J: duplicate item 48133.** **F** a rule on purpose: the first file in name order defines an id; 48133 is the agathion of `48100-48199.xml`, as its neighbours there. Test `the_duplicate_item_is_the_agathion`.
29. **PetSkillData missing skill.** **F** a row whose skill (level 1 for a growing row) SkillData lacks is skipped with Java's log line.
30. **Pet names.** **F** `[\p{L}\p{Nd}]` (Java `isLetterOrDigit`) instead of `char::is_alphanumeric`.
31. **Missing pet level row.** **F** to what Java does: `PetStat.getExpForLevel` logs and rethrows, so `addExp` stops with the exp set and the level untouched (round 14's "returns 0" was a misreading).
32. **Shot disarm when a shot leaves the bag.** **F** the bag notes `(object id, item id)` of each removal, so the shortcut funnel finds the shot's id and disarms its auto-use.
33. **Alchemy cube.** **F** a line count outside 1–4 runs on to `FAIL_ITEM_WRONG`; an item count outside 1–10000 ends silently after the busy and skill checks (Java's `null` list); the Air Stone count is Java's float product with a saturating `(int)` cast, the bonus multiply wraps, and a negative price total is refused.
34. **ExMultiSellResult count.** **F** `(int) addedItem.getCount()`, the stack after the add (the last instance for a non-stackable); the acquisition message tests the same stack count.
35. **CursedWeapon.increaseKills UserInfo.** **F** `UserInfo` to the wielder alone, before the stage-up.

## Data/datapack

36. **Skill and henna persistence.** **C**: the flush writes each class index's skills and hennas whole (`character_skills`, `character_hennas`), the rows Java's `storeSkill`/`removeSkill`/henna writes leave; item, transform and cursed skills are not in the stored book.
37. **Enchant route starts.** **C**: Java's `addRouteForSkill` on each built `subLevel % 1000 == 1`, keyed by `(id, level)`; the port's `(first, last)` ranges start at the same sub-levels.
38. **Variations.xml.** **F** `VariationData::load_checked` drops option ids OptionData lacks (boot and `//reload variation`); a repeated option in a category is one entry with the later chance.
39. **Friends, blocks, clan hall bids and functions SQL.** **F** removing a clan's bid deletes every row of the clan (`WHERE clanId=?`). **C** the friend pair insert/delete (relation-blind delete kept), block insert/delete (`relation=1`), memo update, `residence_functions` upsert/delete. Kept: the port's friend/block insert ignores a duplicate key where Java's plain `INSERT` fails.
40. **fishingSkillTree.xml.** **C**: the dist file is Java's byte for byte; its `skill`/`item`/`race` elements go through the shared skill-tree parser.
41. **NpcData `<sex>`, `<parameters><location>`, repeated skill id.** **C** `<location>`: no NPC template on the dist uses it (instance templates do, in their own loader). **C** `<sex>`: Java's only reader is `Transform.getTemplate` for a transformed NPC, which the port does not model. Left: a repeated skill id whose later level SkillData lacks (Java keeps the earlier); all 41 repeated ids on the dist have both levels (backlog line rewritten).
42. **Stored Z on load.** **F** `lobby::snap_restored_z`: `GeoEngine.getHeight(x, y, z)` before the character is placed (login and offline-trader restore).
43. **EnchantSkillHolder item order.** **C**: Java's `HashSet<ItemHolder>` uses identity hashes (`ItemHolder` overrides `equals` only), so its order changes run to run; file order is one of its orders.
44. **Recipe item 5008.** **F** `getRecipeByItemId` follows Java's `HashMap` order (bucket `id & (capacity-1)`, then first insertion): 5008 teaches 138, as Java meets it; `recipe_lookups_match_the_dist` updated.
45. **ClanHallData unknown door.** **F** a hall's door list keeps only doors DoorData has. Test `clan_hall_doors_exist`.

## Left

- §12: masked `UserInfo(APPEARANCE)` needs a masked UserInfo writer (network-wide).
- §15: bracelet and bow/crossbow/rod listeners not re-run on a subclass switch.
- §41: NpcData repeated skill id with a missing later level; no dist case.
- §1: a send made before the freight preview arrives still falls back to the after-the-fact refusal.
- Quest `takeItems` on a non-stackable: Java clamps to the first instance (already J-fixed by the quest code; noted, not changed here).
