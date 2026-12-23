# Parity audit 13: skill trees, enchanting, item systems; talisman sub-levels (managers/data batch 3)

Java = L2J_Mobius 368d1d560b0, under `java/org/l2jmobius/gameserver/`: `data/xml/SkillTreeData.java` (2096), `EnchantSkillGroupsData.java` (169), `HennaData.java` (191), `EnchantItemData.java` (181), `EnchantItemGroupsData.java` (263), `data/holders/RangeChanceHolder.java` (58), `data/xml/EnchantItemOptionsData.java` (167), `OptionData.java` (193), `RecipeData.java` (178), `BuyListData.java` (184), `TeleporterData.java` (148), `CombinationItemsData.java` (136), `AgathionData.java` (151), `AppearanceItemData.java` (174), `EnsoulData.java` (241), `managers/ItemManager.java` (253), `ItemsOnGroundManager.java` (261), `CursedWeaponsManager.java` (389). Read alongside, for the callers and the models: `model/actor/Player.java` (`rewardSkills`, `giveAvailableSkills`, `setHero`, `setNobleLevel`, `removeSkill`), `model/itemcontainer/Inventory.java` (`ItemSkillsListener`), `model/item/holders/ItemSkillHolder.java`, `model/skill/holders/SkillHolder.java`, `util/DocumentItem.java` (`<skill subLevel>`), `model/options/Options.java`, `model/item/enchant/EnchantScroll.java`, `model/actor/holders/player/CursedWeapon.java`, `network/clientpackets/EnterWorld.java` (GM skills). Port = `crates/gameserver/src`: `data/skill_tree.rs`, `data/item_data/{template,parse}.rs`, `data/{enchant_skill_groups,henna_data,enchant_data,enchant_item_options,option_data,recipe_data,buy_list_data,teleporter_data,combination_items,agathion_data,appearance_data,ensoul_data,cursed_weapon_data}.rs`, `game_loop/items/{item_skills,ground_items,cursed_weapon}.rs`, `game_loop/stats/{options,passive_skills}.rs`, `game_loop/admin/{hero,cursed_weapons}.rs`, `game_loop/combat/death/progression.rs`, `game_loop/client/lobby.rs`, `model/components/skills.rs`, `model/equip_conditions.rs`, `model/cursed_weapon.rs`, `network/enter_world.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was run; it was compiled with `cargo clippy --all-targets -D warnings`. New tests, all in `game_loop/tests/round13_skill_tree_item_data_tests.rs`: loaders against the dist (`a_talisman_line_keeps_its_sub_level`, `a_buy_list_lists_a_repeated_item_once`, `teleport_lists_of_one_npc_merge_across_files`, `recipe_lookups_match_the_dist`, `a_magic_blunt_gets_the_magic_look`, `enchant_skill_group_rows_match_the_dist`, `henna_440_takes_its_last_declaration`, `agathion_skills_follow_the_enchant`, `the_cursed_glow_level_has_no_offset`), and game-loop tests (`auto_learn_applies_remove_skills_and_stops_at_a_book`, `a_talisman_pumps_its_own_variant`, `an_option_passive_skill_is_granted_and_pumps`, `a_dropped_cursed_weapon_is_not_saved_as_held`, `the_next_wielder_inherits_the_kill_tally`, `a_second_cursed_weapon_picked_up_disappears_with_an_announce`, `a_restored_ground_item_does_not_take_an_npc_s_id`, `a_protected_row_decays_once_player_drops_do`, `losing_nobless_ends_its_running_buffs`).

## 1. `SkillTreeData`

Round 2 compared `getAvailable*Skills`. This pass compared the loader (`parseDocument`), the hero/noble/GM grants, `getAllAvailableSkills` and `getAvailableResidentialSkills`.

Compared and matching: the `type` switch and the per-block puts (class tree by `classId`, common tree without one, transfer/race/revelation per block, the `_parentClassMap` first-wins put, `_removeSkillCache` from every `<removeSkill>` not `onlyReplaceByLearn`, Java's stale `playerClass` for a block without `classId`); the child elements (`item`, `preRequisiteSkill`, `race`, `residenceId`, `socialClass`, `removeSkill`); `getHeroSkillTree` granted on the base class only and removed with `cancelEffect` otherwise; `getNobleSkillAutoGetTree` on, `getNobleSkillTree` off (the port tells the 8 `autoGet` rows from the 13 Exalted `learnedByFS` rows by `DUAL_CLASS_SKILLS`, which on this dist is exactly the same split); `addSkills(gm, aura)` at enter-world under `GMGiveSpecialSkills`/`GMGiveSpecialAuraSkills`, not stored; `isHeroSkill`/`isGMSkill` for persistence; residential skills by residence id. No tree on the dist declares a skill id twice, so the `HashMap` keying of the flat trees changes nothing.

1. **M (config off), F (test): `getAllAvailableSkills` was a max-level shortcut.** The `AutoLearnSkills` path (`rewardSkills` → `giveAvailableSkills(AUTO_LEARN_FS_SKILLS, true, AUTO_LEARN_SKILLS_WITHOUT_ITEMS)`) took the highest reachable level per id of the whole complete tree. Java seeds a holder with the known skills `isSkillAllowed` keeps and repeats the private `getAvailableSkills` against it until nothing new comes back: the awakened filter (an awakened class does not get its parents' skills back), `isRemoveSkill`, `hasReplacedSkill`, the forgotten-scroll and book switches per level (a book level in the middle stops the chain without `AutoLearnSkillsWithoutItems`), Divine Inspiration, and every learned entry's `<removeSkill>` taking the skill out of the holder and off the player (`player.removeSkill(skill)`, stored, shortcuts deleted). Now `SkillTreeData::auto_learn_skills` does that loop over the shared core of `available_skills` (`available_with`), and both callers (`reward_skills`, the enter-world bundle) apply the removals. `all_available_skills` stays for `addSubClass`'s complete-tree loop, which is what it matches. Test `auto_learn_applies_remove_skills_and_stops_at_a_book`. `AutoLearnSkills = False` on this dist.
2. **M, F (test): losing nobless left its buffs running.** `setNobleLevel(0)` removes the tree with `removeSkill(skill, false, true)`, whose `cancelEffect` stops what a known skill landed. The port dropped the book entries only, so a running Noblesse Blessing or song stayed. Now it removes through `remove_player_skill`, as `set_hero` already did. Test `losing_nobless_ends_its_running_buffs`.
3. **M kept: the toggle and sub-level lines of `giveAvailableSkills`.** Java stops a running non-necessary toggle it is about to replace and keeps an enchanted skill's sub-level on a level-up; the port's book keeps the sub-level in `SkillEnchants` (so it is kept), and no auto-learned toggle on this dist is running at that point. Not changed.

## 2. `EnchantSkillGroupsData`, `HennaData`

Compared and matching (`EnchantSkillGroups.xml`): one row per level, last wins; `enchantFailLevel` 0 for 1–10 and 10 for 11–20; SP, chance and items by type (NORMAL 80, BLESSED 80, CHANGE 60, IMMORTAL 20 tags; IMMORTAL has items only); the absent defaults applied at the consumer (SP 0, chance 100, no items); `MAX_ENCHANT_LEVEL` = 20 rows; lookup by `sub % 1000`. Test `enchant_skill_group_rows_match_the_dist`.

1. **M kept: route order.** Java keeps route starts in a `HashSet<Integer>` (bucket order 2001, 4001, 1001, 3001); the port sends them ascending in `ExEnchantSkillInfo`. Only the order of the client's route list.
2. **M kept: required-item order.** `EnchantSkillHolder._requiredItems` is a `HashSet` of `ItemHolder`s with no `hashCode`, so its order is arbitrary; the port keeps file order.

Compared and matching (`hennaList.xml`, byte-identical to Java's): all attribute defaults (stats 0, duration -1, `isPremium` false); 462 elements, 461 ids, dye 440 twice with the last kept; the 21 premium dyes with no `<stats>`; the 147 `<skill>` pairs; class lists. Java's `getInt` on a missing `<wear>`/`<cancel>` would throw where the port reads 0; every henna has both. Test `henna_440_takes_its_last_declaration`.

## 3. `EnchantItemData`, `EnchantItemGroupsData`, `RangeChanceHolder`, `EnchantItemOptionsData`

Compared and matching: scroll defaults (`minEnchant` 0, `maxEnchant` 127, `safeEnchant` 0, `randomEnchantMin` 1, `randomEnchantMax` = min, `bonusRate` 0, `scrollGroupId` 0, `targetGrade` NONE); duplicate scroll/support ids last-wins; inclusive ranges with the last-row fallback; rate items in document order with the slot/`magicWeapon`/item-id test; every `slot` name the dist uses; the max-ceiling rules (30/30/30 here); the `finalChance` formula and the random step; `EnchantItemOptions.xml` (82 elements, 71 ids merged, the first options line per level kept, an unknown option abandoning the rest of the item).

1. **M, F: `safeEnchant` against an empty group.** `EnchantScroll.getChance` tests `safeEnchant` before reading the group's chance, so a group with no rows still gives 100 under it; the port returned -1 first. No empty group on the dist.
2. **M kept: per-item `altScrollGroupId`.** Java maps each scroll item to its own group; the port keeps the scroll's group. The dist has no `altScrollGroupId` and one scroll group.
3. **M kept: the load-time item-type check.** Java skips a scroll or support whose item is missing or not an enchant type; all 250 scrolls and 100 supports on the dist pass it.
4. **M kept:** `magicWeapon` compared case-sensitively (Java `parseBoolean` ignores case); the dist writes lowercase. The `EnchantItemOptionsData` log counter counts a line Java skips (log only). J, not copied: Java never resets `_maxWeaponEnchant` & co. on reload.

## 4. `OptionData`, `Options.apply`/`remove`

Compared and matching: 346 files, 34506 options, no duplicate ids; every active/passive/trigger skill reference resolves; trigger chance and type; triggers keyed by the triggered skill's id; actives granted with `store = false`; removal unconditional (Java's quirk, kept); `<mode>` DIFF unless PER; `StatUp` default STR.

1. **V, F (test): option passive skills were half applied.** `Options.apply` grants `_passiveSkill` with `addSkill(skill, false)`, like the actives: the skill is known, shows in the skill list, pumps every effect kind it has under its own conditions, and `remove` takes it with `cancelEffect`. The port folded only the `StatModifier` effects of passive-typed skills into the option's buff, ignored their conditions, never listed them, and dropped three that are A2 (13700 from rollable options 32586–32588; 28009 and 28013 from cloak options 40974/40981). On this dist 1597 rollable augment options and 312 enchant options carry passive skills (642 skills; effects lost included `DefenceTrait`, `AttackTrait`, `TriggerSkillByDamageReceived`, `MagicMpCost`, `VampiricAttack`, `DamageShield`). Now they go into `OptionSkills` and the conditioned passive pump, as ensoul passives already did; their pump buff is removed with the option. Test `an_option_passive_skill_is_granted_and_pumps`.
2. **V left: option effects the option loader does not map.** `option_data.rs` builds only `StatUp` and the effects in the shared stat table; `DefenceTrait`, `DefenceAttribute`, `AttackTrait`, `CriticalDamage`, `PhysicalSkillCriticalDamage` and `Speed` are dropped (1295 rollable options, 65 enchant options such as the +5 elemental defence of 24855). The skill builder handles all of them; the fix is to build an option's `<effects>` through it and apply traits as buffs do. It is a change to the shared effect builder's entry points, owned by the stat-effects batch this round; left for its own pass.

## 5. `RecipeData`, `BuyListData`, `TeleporterData`, `CombinationItemsData`, `AgathionData`, `AppearanceItemData`, `EnsoulData`

1. **V, F (test): a repeated buy-list line listed the item twice.** `ProductList._products` is a `LinkedHashMap` by item id; the port pushed every line (129 duplicate lines in 30 files, e.g. 3006300 item 5589), so the item showed twice in `ExBuySellList`/`ShopPreviewList`. Now a repeated line replaces the first in place. Test `a_buy_list_lists_a_repeated_item_once`.
2. **V, F (test): an npc's teleport lists were replaced, not merged, across files.** `registerTeleportList` does `computeIfAbsent(npcId).putAll(lists)`. The port's `insert` replaced the npc's whole map: Lias 34265 lost `return_to_aden`, and Minerva 30836's two NORMAL lists collided. Now merged (a same-named list taking the later file's). Test `teleport_lists_of_one_npc_merge_across_files`.
3. **V, J kept fixed: `<npcs>` aliases.** Java registers the aliases when it reaches `<npcs>`, with the lists parsed so far, and every dist file puts `<npcs>` first, so all 16 alias blocks (Chamberlain of Darkness 36657, the Snow teleporters 4317–4323, …) can teleport nowhere. The port files them at `</npc>`; now documented and pinned by the same test.
4. **M, J, F (test): appearance visual pick.** Java keeps a stone's visuals in a `HashSet` of identity-hashed holders, so which of two fitting looks wins changes per run. Ten FIXED stones list a plain one-handed blunt look before a magical one (46268: 46384 / 46386), and the port always gave the plain one. Now a visual that names a magic type is tried first. Test `a_magic_blunt_gets_the_magic_look`.
5. **M kept: recipe item 5008.** Taught by recipes 138 and 436 (a datapack typo; 138 asks for the scroll itself as material). Java's `findAny` over its `HashMap` meets 138; the port keeps the last, 436, the craftable one. Pinned by `recipe_lookups_match_the_dist`; the `Recipes.xml` line goes on the to-fix list.
6. **M kept: teleport half-price window.** Java reads the server's local time; the port reads UTC. Same when the server runs in UTC.
7. **M kept: datapack quirk.** `ensoulFees.xml` declares grade C twice; Java's `put` keeps the second, which has only the first fee. The port matches and documents it.

Compared and matching: recipe defaults and the 124 duplicate ids (last wins); buy-list price fallback, minutes restock, `baseTax` order, custom dir after main; teleporter defaults (`feeId` 57, `feeCount` 0, `npcStringId` -1), first-wins duplicate list names within one npc; `CombinationItems.xml` (855 items, one reward per type); `AgathionData` (3390 lines, 380 ids, both early returns; test `agathion_skills_follow_the_enchant`); appearance grade defaults by `targetType`, child elements, `lifeTime` days, duplicate stone ids; ensoul fees (742 options, 104 stones).

## 6. Talisman sub-levels (carry-over from round 12)

1. **V, F (test): 26 talismans gave the level-1 base effect.** Java's item `<skill>` carries `subLevel` (`DocumentItem` → `ItemSkillHolder(id, level, subLevel, …)`, `SkillHolder.getSkill` = `SkillData.getSkill(id, level, subLevel)`), and `addSkill` stores that instance, so Talisman - Abundance (21364) at 2001–9004 pumps its variant (Tactics resistances, Morale crits, Physique HP/MP/CP, the high-grade P./M. Def. lines). The port dropped `subLevel` at the parse and keyed every grant by id → level. Now:
   - `ItemSkill` keeps `sub_level`; a `NORMAL` line with one is also kept whole in `typed_skills`, read by `ItemTemplate::normal_sub_level`, so `item_skills` (and every fixture that builds it) is unchanged;
   - the item listener (`item_skills.rs`) resolves every holder with `get_enchanted(id, level, sub)` and grants through `OptionSkills::grant`;
   - `OptionSkills` has a second map, id → sub-level, kept in step by `grant` and the listener's removal;
   - the passive pump (`conditioned_passive_buffs`, `holds_passive_gated_on`), the toggle check and `SkillList` (which now writes an option grant's sub-level) resolve option grants at their sub-level.

   Test `a_talisman_pumps_its_own_variant` (Lv. 1 High-grade: P. Def. +971, no P. Atk. +154). The skill data already built every `(21364, 1, sub)` instance; no skill-parser change was needed.

## 7. `ItemManager`, `ItemsOnGroundManager`, `CursedWeaponsManager`

### 7.1 `CursedWeapon` / `CursedWeaponsManager`

1. **V, F (test): a dropped weapon was saved as held.** `saveData` deletes the row and writes it back only while `_isActivated`. The port upserted whatever the state, from a wielder's death drop and from the shutdown `saveData` (which also skipped inactive weapons): a weapon on the ground at shutdown came back activated for char 0, and a dead wielder's row re-cursed them at the next login with no item. Now `save_data` removes the row when not activated and `save_all` covers every weapon. Deleting the row at a wielder's drop is better than Java, which leaves it until shutdown and re-curses after a crash. Test `a_dropped_cursed_weapon_is_not_saved_as_held`.
2. **V, F (test): `activate` zeroed the kill tally.** Java's `activate` never touches `_nbKills`, so the next wielder of a dropped weapon inherits the count and the skill stage. Test `the_next_wielder_inherits_the_kill_tally`.
3. **V, F (test): the glow level was one stage high.** `getLevel()` (the `UserInfo`/`CharInfo` byte) is `nbKills > stageKills * maxLevel ? maxLevel : nbKills / stageKills`, no `1 +`. Test `the_cursed_glow_level_has_no_offset`.
4. **V, F (test): a cursed player picking up a second weapon.** Java's `setPlayer` + `endOfLife` removes the row and announces `S1_HAS_DISAPPEARED`; the port only reset. Now it runs `end_of_life`. Test `a_second_cursed_weapon_picked_up_disappears_with_an_announce`.
5. **V left: drop gating and placement.** Java's `checkDrop` excludes Defender/Guard/GrandBoss/FeedableBeast/FortCommander and not the killer, and rolls for the reward recipient; the port refuses a cursed killer and every raid boss (pinned by `cursed_killer_gets_no_drop`, `raid_kill_drops_nothing`). Java's drops go through `dropItem` (scatter, instance, 15 s protection for the player or the dead wielder); the port spawns at the exact spot with no protection and checks the cursed branch before the pickup gates. Both need the drop-protection rework of §7.3.1.
6. **M left:** no mounted check in `activate`; `controlPlayers` at boot (stray holders' reputation reset) not ported; the region message uses the monster's coordinates.

### 7.2 `ItemsOnGroundManager`

1. **V (config off), F (test): restored items took stale ids.** Java's ids are persistent; the port's ground and NPC ids restart from `FIRST_NPC_OBJECT_ID` every boot, and `restore_from_db` spawned under the stored id, replacing whatever held it (or being replaced by the next NPC). Now each row takes a fresh id. Test `a_restored_ground_item_does_not_take_an_npc_s_id`. `SaveDroppedItem = False` on this dist.
2. **M, F (test): the recycle step.** With `DestroyPlayerDroppedItem` on, `load` restamps protected rows (`drop_time = -1`), equipable ones only with `DestroyEquipableItem`. Test `a_protected_row_decays_once_player_drops_do`.
3. **M left:** the port stores -1 for an NPC drop whose decay is not armed (Java keeps a real stamp), so a config change between restarts differs. Kept as documented: instance items and the fort flag are not saved; a row with a missing template is skipped.

### 7.3 `ItemManager`

1. **M left: two loot protections folded into one.** Java has `ownerId` (CC-aware `isInLooterParty`) and, for every NPC drop, `DropProtection` (15 s, killer's party only, plain `S1` message). The port has one owner check, CC-aware from the start, so a CC member outside the killer's party loots an ordinary drop at once.
2. **M left:** quest-script drops (`QuestCtx::drop_item_from_npc`) skip `Npc.dropItem` (protection, scatter, geo); the `pets` row is deleted on three destroy paths only; no `ON_ITEM_CREATE` (Q10766/Q10767 check on talk).

Compared and matching: raid loot rights for the CC leader, the 15 s non-raid lock, auto-loot order, owner reset on pickup, the fail messages.

## 8. Left

1. **V: unmapped option effects** (§4.2).
2. **V: cursed-weapon drop gating, placement and protection** (§7.1.5).
3. **M: the single loot protection, quest-script drops, pet rows** (§7.3).
4. **M: the rest** of §1.3, §2, §3.2–4, §5.5–7, §7.1.6, §7.2.3.

## 9. Performance

- `OptionSkills::sub_level` is one extra `HashMap` lookup per option grant in the passive pump and the skill list; the second map holds only talisman grants (empty for nearly every player).
- `ItemTemplate::normal_sub_level` scans `typed_skills` (0–3 entries) per `NORMAL` line, on equip and unequip only.
- `notify_unequiped` now clones the other item's template rather than its pair list (equip-time only).
- `auto_learn_skills` repeats the complete-tree scan until it converges (a few rounds); it runs only with `AutoLearnSkills` on, at level-up, login and class change.
- The buy-list parse checks for a repeated item per line (lists of at most a few hundred lines, load-time only).
