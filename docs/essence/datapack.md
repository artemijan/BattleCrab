# Salvation (p140) -> Essence 10.1 Samurai Crow (p542): datapack, DB schema, config, client

Trees compared:
- **R** = this repo's `dist/` (the Salvation datapack plus Rust-owned files) and `crates/`
- **E** = `/Users/artem/dev/l2/gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow/{dist,java}`, as it is on disk (uncommitted files included)
- **S** = Salvation upstream at `368d1d560b0`. It is used only to tell R's own deviations apart from chronicle changes.

Geodata is out of scope: R ships none, and E ships only `data/geodata/Readme.txt`. File comparisons ignore CRLF and BOM.

## TL;DR

1. **The content has been replaced, not evolved.** `dist/game/data` goes from 20,499 files (224 MB) to 9,254 (124 MB), and only 4,592 paths exist on both sides. Of the ids in R, only 6,299 item ids, 5,986 skill ids and 7,975 NPC ids also exist in E, and only 895, 2,038 and 40 of those shared ids are unchanged. The experience curve changes in 99 of 100 levels, and the cap drops from 110 to 99. Classes go from 155 to 147 and only 95 ids are shared. The new races use ids 192-263, above 255. Every data-driven test and every hard-coded id is suspect.
2. **The XML dialect is still Mobius, and most loaders keep working.** There are **8 breaking format changes** in files Rust already loads: `Recipes.xml` returns to the Interlude shape; `Variations.xml` drops `weaponType` for `itemGroup`; `ensoulFees.xml` changes `crystalType` to `stoneId`; `hennaList.xml` drops `<classId>` (with Rust's current check, nobody could wear a dye); `multisell/items/` is a subdirectory with 818 files that the non-recursive loader never sees; `FourSepulchers.xml` is gone; spawns use cron `respawnPattern`; NPCs use `<fortune>` drops. There are 31 new top-level data files and 32 new XSDs.
3. **Scripts have zero overlap.** E has 311 quests, all driven by `NewQuestData.xml`, and none of them shares a name with a Salvation quest. All 34 Rust quest modules and all 5 Rust instance scripts become dead code. E's handlers add 91 effects, of which Rust handles none.
4. **The DB needs one migration:** 29 new tables, 6 added columns (`characters.deaths/kills`, `clan_data.exp`, `castle.dynamicTreasury`, `heroes.legend_count`, `item_variations.option3`), and 3 column widenings. Seeds change: only Giran and Goddard castles, only Orc Fortress, and Zaken returns.
5. **Config:** `AllowedProtocolRevisions` 140 -> 542 and `ServerListType` Normal -> `Essence`; `server.rs` has no `essence` arm, so this needs a fix. `Custom/AutoPlay.ini` is folded into `General.ini`. There are 15 new ini/xml files, 208 new keys, 107 removed keys and 81 chronicle default changes.
6. **Client:** E's `SystemMessageId.java` has 7,070 ids. Of the 2,291 ids it shares with R's generated table, 1,036 have different names. The vendored dat-schema set has no Essence chronicle file.

---

## 1. File inventory: `dist/game/data` and `dist/login`

### 1.1 Per top-level directory (common = same relative path)

| dir | common | identical | R-only | E-only | R-only KB | E-only KB | R size -> E size |
|---|---|---|---|---|---|---|---|
| (root `*.xml`) | 34 | 5 | 5 | 31 | 123 | 2,770 | |
| buylists/ | 294 | 0 | 599 | 165 | 1,336 | 274 | 4.3 -> 2.0 MB |
| html/ | 1,831 | 831 | 1,872 | 463 | 1,015 | 342 | 15.0 -> 9.4 MB |
| instances/ | 6 | 0 | 169 | 21 | 1,081 | 507 | 1.5 -> 0.6 MB |
| lang/ | 7 | 6 | 0 | 1 | 0 | 0 | |
| mapregion/ | 27 | 18 | 6 | 5 | 4 | 2 | |
| multisell/ | 18 | 2 | 482 | 1,118 | 7,113 | 4,346 | 8.4 -> 7.3 MB |
| residences/ | 52 | 4 | 14 | 0 | 31 | 0 | |
| scripts/ | 1,338 | 441 | 11,436 | 1,841 | 10,401 | 4,288 | 57 -> 16 MB |
| spawns/ | 28 | 0 | 181 | 107 | 4,715 | 4,263 | 6.0 -> 5.1 MB |
| stats/ | 759 | 21 | 1,057 | 850 | 67,751 | 42,318 | 130 -> 79 MB |
| teleporters/ | 66 | 16 | 76 | 24 | 142 | 12 | |
| xsd/ | 91 | 49 | 6 | 32 | 12 | 57 | |
| zones/ | 41 | 20 | 4 | 4 | 43 | 17 | |
| **total** | **4,592** | | **15,907** | **4,662** | | | **224 -> 124 MB** |

### 1.2 Root data files

- **R-only (5):** `AlchemyData.xml`, `ClanMasteryData.xml`, `KrateisCube.xml`, `MonsterBook.xml`, `UndergroundColiseum.xml`. Rust loads none of them.
- **E-only (31).** Rust has no loader for any of these.

| Group | Files |
|---|---|
| Economy and shops | `LimitShop.xml`, `LimitShopClan.xml`, `LimitShopCraft.xml`, `RandomCraftExtractData.xml`, `RandomCraftRewardData.xml`, `EquipmentUpgradeData.xml`, `EquipmentUpgradeNormalData.xml`, `Vip.xml`, `HuntPass.xml` |
| Collections and relics | `CollectionData.xml`, `RelicData.xml`, `RelicCollectionData.xml`, `RelicCouponData.xml` |
| Mini-games and gacha | `MableGameData.xml`, `MagicLampData.xml`, `SubjugationData.xml`, `SubjugationGacha.xml`, `AdenLaboratoryData.xml` |
| Pets and spirits | `PetAcquireList.xml`, `PetExtractData.xml`, `PetTypes.xml`, `ElementalSpiritData.xml` |
| Quests, zones, teleports | `NewQuestData.xml` (383 quests), `MissionLevel.xml`, `TimedHuntingZoneData.xml`, `TeleportListData.xml`, `RaidTeleportListData.xml`, `RaidDropAnnounceData.xml` |
| Misc | `CharacterStylesData.xml`, `EnchantChallengePoints.xml`, `SkillEnchantData.xml` (Essence star-level skill enchant) |

### 1.3 Directory moves and renames

| Area | R (Salvation) | E |
|---|---|---|
| multisell | flat `multisell/*.xml` (498) | `multisell/*.xml` (316) **+ `multisell/items/*.xml` (818)**. 31 R lists moved into `items/` |
| instances | `Bosses/`, `BalthusKnight/`, `CastleDungeon/`, `ChamberOfDelusion/`, `FortressDungeon/`, `Kamaloka/`, `KartiasLabyrinth/`, `MysticTavern/`, `Pailaka*` (175 files) | `DreamDungeon/`, `TimedHunting/` (27 files). `Bosses/LastImperialTomb.xml` -> `LastImperialTomb.xml` |
| spawns | race dirs `DarkElf/`, `Elven/`, `Dwarven/`, `Orc/`; plus `Gracia`, `Innadril`, `Magmeld`, `Rune`, `FantasyIsle`, `Fearon`, `old`, `Others/BalthusKnights` | `*Territory/` (DarkElf, Elven, Dwarven, Orc), `LimitedZones/`, `Catacombs/`, new race villages `CrowVillage/`, `SylphVillage/`, `MotherTreeVillage/`, `WargSettlement/`, `AssassinHideout/`, plus `Prison/`, `Event/`, `Unknown/` |
| skill trees / templates | `4rthClass/`, `Ertheia/`, `BalthusKnights/`, plus ability/alchemy/awakeningSave/dualClass/revelation/subClass/transfer/transform/collect/race trees | `Assassin/`, `BloodRose/`, `DeathKnight/`, `HighElf/`, `Kamael/`, `Samurai/`, `Sylph/`, `Vanguard/`, `Warg/`. **`subPledgeSkillTree.xml` returns**. The ability, alchemy, dualClass, revelation and similar trees are gone |
| stats | | `stats/items/custom/`, `stats/skills/custom/` and `stats/npcs/custom/` exist (Rust already reads `custom/` for all three) |
| teleporters | `town/`, `clanhall/{Rune,Schuttgart}`, `fortress/{Goddard,Innadril,Rune,Schuttgart}` | gone. `castle/Goddard.xml` -> `others/Goddard.xml` |
| residences | `clanHalls/{Rune,Schuttgart}` | gone. 6 of 9 castle files remain |
| html | `krateisCube/`, `undergroundColiseum/` | gone. 185 basename moves, mostly `html/default/*` -> `html/merchant/*` and `html/villagemaster/*` |
| mapregion | `mapregion/hellbound.xml` | -> `zones/hellbound.xml` |

### 1.4 `dist/login`

`login/config` contains `Server.ini`, `Database.ini`, `Network.ini`, `Threads.ini` and `Logging/Monitor`. Its key set is identical to E apart from R's own `Logging.ini`, `Monitor.ini` and the `InternalStatus*` keys. `login/data/servername.xml` and `.xsd` are the same files. E adds only Java launch files (`*.sh`, `*.vbs`, `java.cfg`, `console.cfg`, `log.cfg`, `banned_ip.cfg`), and Rust uses none of them.

---

## 2. Loader-by-loader format check

Method: for each path that a Rust loader reads (`crates/gameserver/src/data/*.rs` plus the `config/*.rs` xml readers), I compared the set of element names and `element@attr` names across all files in R and in E. I then checked the result against E's XSD and E's Java parser (`java/org/l2jmobius/gameserver/data/xml/*.java`). Note that E's Java package layout moved, for example `entity/item/henna/Henna.java` and `mechanics/skill/EffectScope.java`.

- **Breaking** = Rust would misread the data or lose most of it.
- **Additive** = new elements or attributes that Rust ignores, or data that E simply no longer uses.
- **Identical** = byte-identical, or the same shape.

| Rust loader | Path | Verdict | What changes |
|---|---|---|---|
| `recipe_data.rs` | `data/Recipes.xml` | **BREAKING** | It returns to the Interlude shape: `<item id recipeId name craftLevel type successRate><ingredient id count/><production id count/><productionRare/><statUse name value/><altStatChange/>`. Salvation's `<recipe><materials><product><npcFee><stat>` is gone. Recipes go from 1,771 to 594. The parser needs a rewrite, which is roughly the pre-Salvation parser from git history |
| `variation_data.rs` | `stats/augmentation/Variations.xml` | **BREAKING** | `optionGroup@weaponType` (warrior/mage) and `<mineralRange>` are removed. They are replaced by `variation@itemGroup` (keyed by mineralId + itemGroup), `fee@adenaFee` and `<items>`. The parser selects its option kind by `weaponType` (line 232) |
| `ensoul_data.rs` | `stats/ensoul/ensoulFees.xml` | **BREAKING** | `<fee crystalType>` becomes `<fee stoneId>`, and the new `<remove itemId count/>` sets the extraction cost. The parser keys fees on `crystalType` (line 105) |
| `henna_data.rs` | `stats/hennaList.xml` | **BREAKING (semantics)** | All 18,720 `<classId>` entries and `henna@dyeLevel`/`isPremium`/`<duration>` are gone. `henna@patternLevel`, `wear@l2coinfee` and `cancel@l2coinfee_cancel` are new. In E's `Henna.isAllowedClass`, an empty list means "all" and the check is against the class **level** (`_wearClass.contains(player.getPlayerClass().level())`). Rust's `is_allowed_class` does `wear_classes.contains(class_id)`, which with an empty list denies every class. Dyes go from 462 to 578. E also adds `hennaCombinations.xml` and `hennaPatternPotential.xml` |
| `multisell_data.rs` | `data/multisell` | **BREAKING (path)** | The XML shape is unchanged, but 818 lists live in `multisell/items/`, and the loader uses non-recursive `xml_files_in`. E's Java reads `multisell`, `multisell/custom` and `multisell/items` |
| `four_sepulchers_data.rs` | `scripts/ai/areas/ImperialTomb/FourSepulchers/FourSepulchers.xml` | **BREAKING (gone)** | E has no Imperial Tomb area scripts. The loader and its AI become dead code |
| `spawn_data.rs` | `data/spawns` | **BREAKING (semantics)** | `npc@respawnPattern` is a cron expression (53 raid bosses in `RaidbossSpawns.xml`, e.g. `0 1-23/2 * * *`). The loader documents it as not ported ("0 occurrences"). Also new: `territory@shape/rad`, `location@heading`. Removed: `<minions>` (Salvation had 1) |
| `npc_data.rs` | `data/stats/npcs` | **BREAKING (drops)** | `<lucky>` (2,333 blocks) is replaced by `<fortune>` (112 blocks, `DropType.FORTUNE`, `NpcData.java:815`). Also new: `npc@element` (2,075), `acquire@attributeExp` (1,565). Removed: `status@flying`, `status@unique`. Fortune drops would be lost silently |
| `item_data/*` | `data/stats/items` (+`custom/`) | Additive | A new `<not>` condition group (already supported, `item_cond.rs:376`) and `player@active_effect_id`. Unused in E: 15 `player@*` condition attributes (`races`, `SiegeZone`, `instanceId`, `cloakStatus`, …), `skill@type_chance`, and the `set` names `blessed`, `duration`, `element_enabled`, `enchanted`, `equip_reuse_delay`, `isForceEquip`, `is_dragon_weapon`, `use_condition`, … New `set` names: `autouse_type`, `displayId`, `is_immortality_weapon`. E's `items.xsd` is a lax 124-line schema, so check against the Java parser, not the XSD |
| `skill_data/*` | `data/stats/skills` (+`custom/`) | Additive in form, large in content | The effect scopes are unchanged (`effects`, `selfEffects`, `pveEffects`, …, `EffectScope.java`). Skill-level keys are removed: `toggleGroupId`, `attachToggleGroupId`, `isNecessaryToggle`, `canDoubleCast`, `doubleCastSkill`, `replace`, `clanRepConsume`, `famePointConsume`. About 85 new effect-parameter elements (`triggerSkills`, `powerModifier`, `raceModifier`, `skillDelay`, …). `condition@type` and `effect@delay` are new. See §3 for the effect, condition and target names |
| `skill_tree.rs`, `pledge_skill_tree.rs` | `stats/players/skillTrees/**` | Additive | `removeSkill@onlyReplaceByLearn` (551) is new. Unused in E: `preRequisiteSkill`, `skill@row/column/treeId/pointsRequired/learnedByFS/getDualClassLevel`, `skillTree@race/subType`. `subPledgeSkillTree.xml` is back |
| `player_template.rs`, `stat_bonus.rs` | `stats/players/templates/**`, `stats/statBonus.xml` | Additive (removal) | `baseCHA`/`baseLUC` and `<CHA>`/`<LUC>` are gone; Essence has no CHA/LUC. Rust must default them, not require them |
| `experience.rs`, `experience_loss_data.rs`, `karma_loss_data.rs` | `stats/players/*.xml` | Identical shape | `maxLevel`/`maxPetLevel` go from 110 to 99. Values: §3 |
| `initial_equipment.rs`, `initial_shortcut.rs` | `stats/players/*.xml` | Identical shape | Content grows from 93 to 122 nodes and from 34 to 48, for the new classes |
| `enchant_data.rs` | `EnchantItemData.xml`, `EnchantItemGroups.xml` | Additive | `<support>` items are gone (112 -> 0). New: `enchant@safeEnchant` (87), `enchant@randomEnchantChance` (20), `isBlessed` (xsd). `EnchantItemGroups` now has 532 nodes against 51, with per-item `<item itemId>` overrides (158) |
| `enchant_skill_groups.rs` | `EnchantSkillGroups.xml` | Identical shape | It has 481 nodes against 321. E also has `SkillEnchantData.xml` (star levels), which has no loader |
| `option_data.rs` | `stats/augmentation/options` | Additive | New `DefenceTrait`/`AttackTrait` child names: `BOW`, `SWORD`, `BLUNT`, `DAGGER`, `PISTOLS`, `ANOMALY`, `IMPRISON`, `SUPPRESSION`, … New `<type>`, `<slot>`, `<magicType>` params. Gone: `BLEED`, `POISON`, `SHOCK`, `SLEEP`, `AIRBIND`, `DERANGEMENT`. Option ids: 21,419 in E, of which 3,672 are shared with R |
| `pet_data.rs` | `stats/pets` | Additive | `pet@type`, `pet@evolveLevel` (pet evolution). The pet types come from `PetTypes.xml` |
| `transform_data.rs` | `stats/transformations` | Identical in what Rust reads | Templates drop from 174 to 60. The `<levels>`, `<stats>`, `<defense>` and `<additionalSkills>` blocks are gone from the data, and Rust deliberately skips them anyway |
| `armor_set_data.rs` | `stats/armorsets` | Additive | 2 files -> 1. `set@visual` is unused. New in the xsd: `bookSlot`, `slotMask`, `maximumPieces` |
| `instance_data.rs` | `data/instances/**` | Additive | 175 -> 27 templates. `time@eject` and the `TOWN` enum are new. Unused: `parameters`, `minions`, `banned_territory`, `skill`, `reset@time`, `condition@showMessageAndHtml` |
| `zone_data.rs`, `castle_zone_data.rs`, `map_region.rs` | `data/zones`, `zones/respawn.xml`, `data/mapregion` | Additive | New zone types: `FlagPvPZone`, `PrisonZone`, `TimedHuntingZone`, plus `teleportLoc`. `BalthusKnightZone` is gone. 40 of 44 zone files are shared and 19 are identical |
| `castle_siege_guards.rs`, `clan_hall_data.rs` | `residences/**` | Additive | Castles get a `<skills><skill id lvl/>` block. 9 -> 6 castle files and 57 -> 46 clan halls (Rune and Schuttgart removed) |
| `teleporter_data.rs` | `data/teleporters/**` | Additive (removal) | `location@feeId` and `@questZoneId` are unused (Rust already defaults `feeId` to Adena). E adds `TeleportListData.xml` (the Essence teleport UI) |
| `buy_list_data.rs` | `data/buylists` | Additive (removal) | `list@baseTax` is gone |
| `door_data.rs` | `DoorData.xml` | Additive (removal) | `status@isCheckCollision`/`@isStealth` are gone |
| `fishing_data.rs` | `Fishing.xml` | Additive | New `bait@level/timeMax/waitMax`. Unused: `rod@xpMultiplier/spMultiplier/reduceFishingTime` |
| `sayune_data.rs`, `item_auction_data.rs`, `route_data.rs` | | Identical shape | The files are almost empty: Sayune 1 node, ItemAuctions empty, Routes 29 nodes against 2,353 |
| `cubic_data.rs`, `enchant_hp_bonus.rs`, `residence_function_data.rs`, `scheme_buffer.rs`, `sell_buff_data.rs`, `static_object_data.rs`, `category_data.rs`, `action_data.rs`, `admin_data.rs` (`AccessLevels.xml` is byte-identical), `siege_data.rs` (`SiegeSchedule.xml`), `cursed_weapon_data.rs`, `manor_data.rs` (`Seeds.xml`), `hit_condition_bonus.rs`, `BotReportPunishments.xml` | | Identical | Same shape. Content only. Identical files: CursedWeapons, Seeds, hitConditionBonus, AccessLevels, BotReportPunishments |
| `scripts/tvt.rs` | `scripts/custom/events/TeamVsTeam/config.xml` | Identical shape | |
| loginserver `gs_table.rs` | `login/data/servername.xml` | Identical | |
| `htm_cache.rs` | `data/html`, `data/lang` | Additive | `lang/el/ItemNamesLocalisation.xml` is new. All 12 html paths hard-coded in `crates/gameserver/src` exist in E |

**XSDs:**
- 6 are only in R: Alchemy, ClanMastery, ClanShop, KrateisCube, MonsterBook, UndergroundColiseum.
- 32 are only in E, matching §1.2, plus `hennaCombinations`, `hennaPatternPotential` and `ItemNameLocalisation`.
- The biggest real changes are `skills.xsd` (1,638 diff lines), `items.xsd` (407; E's is lax), `Recipes.xsd` (114) and `EnchantItemData.xsd` (87).

---

## 3. Stats data: counts and value churn

Ids are unique `id` attributes on the entity element. "Identical" means the canonical XML of the whole entity is equal.

| Data | files R -> E | ids R -> E | shared ids | of those identical | name changed | R-only / E-only |
|---|---|---|---|---|---|---|
| items | 432 -> 369 (170 common, 0 identical) | 42,210 -> 25,135 | **6,299** | 895 (14%) | 2,042 | 35,911 / 18,836 |
| skills | 248 -> 380 (127 common, 0 identical) | 21,303 -> 23,061 | **5,986** | 2,038 (34%) | 1,916 | 15,317 / 17,075 |
| npcs | 196 -> 156 (143 common, 9 identical) | 14,635 -> 9,886 | **7,975** | **40** | 4,781 | 6,660 / 1,911 |
| augment options | 346 -> 243 | 34,506 -> 21,419 | 3,672 | 2,062 | 928 | 30,834 / 17,747 |
| player templates | 155 -> 147 (88 common) | classes 155 -> 147 | 95 class ids | 2 renamed | | R-only ids 123-191 (4th class, Ertheia, old Kamael); E-only ids 192-263 (Death Knight, Sylph, High Elf, Vanguard, Assassin, Samurai, Blood Rose, Warg, new Kamael) |
| skill trees | 163 -> 154 (94 common) | 32.8k -> 25.9k nodes | | | | Class trees for the 9 new race dirs |
| experience | | 111 -> 100 levels (cap 110 -> 99) | 100 levels | **1** (level 1) | | The curve is rescaled from level 2 on (e.g. lvl 3 `tolevel` 363 -> 4) |

**Effect, condition and target names** (`<effect name>`, `<condition name>` used in skills and items):

| Kind | R distinct | E distinct | E-only | R-only |
|---|---|---|---|---|
| effect names used | 354 | 389 | 94 (Essence systems: `Modify{Assassination,Beast,Death,Light,Wolf}Points`, `SayhaGraceSupport`, `ElementalSpirit*`, `MagicLamp*`, `BonusDropRateLCoin`, `CallSkillBy*`, `TriggerSkillBy{CombatPower,DualRange,MaxHp,Stat,TargetType}`, `WeaponBonus*`, `Static*Speed`, `SummonGuardian/Shadow`, `NewHennaSlot`, `AddHuntingTime`, `VipUp`, …) | 59 (`AirBind`, `CreateItem`, `Crystallize`, `FlipBlock`, `LimitSkill`, `Recovery`, `SummonMulti`, `SummonPoints`, `TrapDetect`, `ClassChange`, `TakeFort*`, …) |
| skill conditions | 95 | 78 | 12 (`*Points` for the new classes, `HasVitalityPoints`, `CanTakeFort`, `OpHasRecallCreature`, `OpInZone`, `NotFeared`, `TargetNotAffectedBySkill`, `CanAddMaxEntranceInzone`) | 29 (`OpCheckClass`, `OpSubjob`, `OpInSiege`, `OpPeacezone`, `CanSummonMulti`, `EquipSigil`, …) |
| targetType | 22 | 23 | `PET`, `RECALL_CREATURE`, `TARGET_OR_SELF` | `FORTRESS_FLAGPOLE`, `MY_MENTOR` |
| affectScope | 21 | 18 | none | `DEAD_PARTY`, `DEAD_UNION`, `SUMMON_EXCEPT_MASTER` |
| abnormalType | 521 | 514 | about 180 | about 190 |
| skill sub-level refs | 3,255 | 4,390 | | E still uses sub-levels, and the enchant route moves to `SkillEnchantData.xml` |

The handler counts are in §4. Rust's skill builder (`crates/gameserver/src/data/skill_data/build/*.rs`, `EFFECT_REGISTRY` in `skill_data/mod.rs`) recognises about 164 of E's effect handler names and **none of the 91 E-only effect handlers**. Unknown effects are recorded in `SkillGaps` rather than failing, so a boot succeeds and reports the gaps.

---

## 4. Scripts (`dist/game/data/scripts`)

| subdir | R java (entries) | E java (entries) | overlap | notes |
|---|---|---|---|---|
| quests | 586 (557 Q-dirs) | 312 (311 Q-dirs) | **0 by name** | E covers Q10001-10164, Q10301-10446, Q10508-10512 and Q19906-19911. 96 numbers collide with S quests, and every collision is a different quest. **All 311 use `NewQuestData.xml`** (984 `getQuestData()` calls). That file has 383 `<quest>` entries, about 72 of them data-only |
| ai/areas | 184 (60) | 49 (27) | 9 (DragonValley, ForestOfTheDead, Giran, OrcBarracks, PlainsOfDion, PrimevalIsle, SilentValley, TalkingIsland, TowerOfInsolence) | E-only (18): AztacanTemple, BeeHive, Cemetery, FieldofMassacre, FrostCastleZone, LandsOfShadow, SelMahumBase, WarTornPlains, Wasteland, … |
| ai/bosses | 49 (30) | 25 (15) | 9 (Antharas, Baium, Balok, Core, Frintezza, LimitBarrier, Orfen, QueenAnt, Zaken) | R-only (21) includes **Valakas** (now `instances/ValakasTemple`) and **Sailren**. E-only (6): ChaoticBosses, Glakias, Kuka, SevenSignsRBs, TowerOfInsolence, Vulcan |
| ai/others | 108 (79) | 69 (54) | 33 | E-only (21): ClassChange, SecondClassChange, ThirdClassChange, GameAssistant, Subjugation, TownGatekeepers, FirstLoginBuffs, OrcFortress, NewSiege, RankingSkillBonuses, … |
| instances | 75 (50) | 42 (14) | **0** | E: ClanDungeon, ContinuedRaidBattle, DreamDungeon, DwellingOfSpirits, GolbergRoom, KelbimFortress, LeonasDungeon, MonsterArena, PaganTemple, QueenAntLair, TimedHunting, TrainingZone, ValakasTemple, WaterTemple |
| events | 20 | 20 | 2 (EveTheFortuneTeller, LetterCollector) | 18 on each side are unique |
| custom | 18 (9) | 17 (10) | 8 (custom/events identical) | R-only: ShadowWeapons. E-only: BankingAutoConvert, NpcLocationInfo |
| village_master | 5 | 17 | 2 (AllianceMaster, ClanMaster) | **The class-change scripts return** (14: `*Change1/2`, FirstClassTransferTalk) |
| vehicles, features | 9, 1 | **absent** | 0 | E has only `ShuttleData.xml` |
| handlers | 807 | 911 | | below |

**Handlers:**

| dir | R | E | delta |
|---|---|---|---|
| skill/effects | 385 | 464 | 373 shared. 12 R-only (`AirBind`, `CreateCommonItem`, `CreateItem`, `CrystalGradeModify`, `Crystallize`, `DispelCaster`, `DragonWeaponDefence`, `FlipBlock`, `LimitSkill`, `Recovery`, `RemoveEquipPenalty`, `TrackLimitedSkill`). **91 E-only** |
| skill/conditions | 122 | 130 | −OpNotInEvent. +9 (`*Points`, CanTakeFort, CanUseHuntingTimeIncreaseItem, HasVitalityPoints, OpHasRecallCreature) |
| skill/targets | 23 (+11 affectobject, +20 affectscope) | 26 (+11, +20) | +Pet, RecallCreature, TargetOrSelf |
| items | 32 | 37 | −EventItem, PaulinasSupportBox. +AddSpiritExp, BlackCoupon, BlessingScrolls, ChallengePointsCoupon, ClassChangeCoupon, LimitedSayha, RelicSummonCoupon |
| bypass/npc | 21 | 26 | +PetExtractWindow, Rebirth, SupportBlessing, SupportMagic (Rust already has `game_loop/npc/support_magic.rs`), UpgradeEquipment |
| dailymissions | 10 | 14 | −CeremonyOfChaos. +EnchantHenna, Monster, PurgeReward, Spirit, UseItem |
| chat | 14 channels, 82 admin, 15 user, 14 voiced | 15, 82, 15, 13 | +ChatUniversal. Admin −GraciaSeeds +AdenLab. Voiced −AutoPlay |
| actions, communityboard, conditions, punishments | 40, 9, 3, 3 | same | no change |

**Rust script modules** (`crates/gameserver/src/scripts/`, with 88 modules; `game_loop/npc/bosses/`):

| Category | Rust | with an E counterpart | **no E counterpart** |
|---|---|---|---|
| Quests `q*.rs` | 34 + `third_class_transfer_quest`, `tutorial`, `quest_common` | **0** | all of them. Q10331, Q10338 and Q10360 match by number only |
| AI | 40 | 20 (baium, castle_chamberlain/services, cave_maiden, clan_hall_*, last_imperial_tomb, mob_behaviours, monument_of_heroes, newbie_guide, oly_*, plains_of_dion, pytan, sin_eater, toma, wyvern_manager, …) | 19: antharas_heart, awakening_master, baby_pets, den_of_evil, dr_chaos_talk, elroki_teleporters, feedable_beasts, forge_of_the_gods, four_sepulchers, frozen_labyrinth, hot_springs, mammons, mysterious_wizard, pagan_keys, pagan_teleporters, primeval_isle, sailren_altar, tunatun, valakas_teleporters |
| Bosses | 9 | 6 (antharas, baium, core, frintezza, orfen, queen_ant) | dr_chaos, sailren, valakas |
| Instances | 5 | 0 | ChamberOfProphecies, EvilIncubator, FortressOfTheDead, HarnakUndergroundRuins, LabyrinthOfBelis |
| Events / custom / village master | 1 / 3 / 2 | 1 / 2 / 2 | shadow_weapons |
| Vehicles (`game_loop/space/boats.rs`) | 1 | 0 | E has no boat scripts |

**E scripts with no Rust port:** quests 311 of 311, ai/areas 44 of 48, ai/bosses 17 of 24, ai/others 40 of 69, instances 42 of 42, events 20 of 20, custom 14 of 17, village_master 14 of 16. That is about **500 classes** in all, plus the `NewQuestData` engine: a loader and the ExQuest* UI packets, none of which exist in Rust.

---

## 5. Database

Sources:
- E's SQL is in **`dist/sql/{game,login}`**: 125 + 4 files, 131 tables, MySQL only. `dist/db_installer/` holds only the installer launcher and its config, not SQL.
- R: `crates/migration` (8 migrations; 104 tables when migrated into scratch SQLite) and 104 entities in `crates/models/src/entity`.

Every table that E's Java queries is defined in E's SQL.

**New in E (29 tables):**

| Group | Tables |
|---|---|
| Character | `character_potens`, `character_purge`, `character_random_craft`, `character_ranking_history`, `character_revenge_history` (no PK), `character_spirits`, `character_surveillances`, `character_gacha_history`, `rebirth_system`, `prisoners`, `achievement_box`, `aden_laboratory` |
| Account | `collections`, `collection_favorites`, `relics`, `relic_collections`, `huntpass`, `mable_game` |
| Items and pets | `black_coupon`, `item_restore` (no PK), `item_transaction_history`, `world_exchange_items`, `enchant_challenge_points`, `enchant_challenge_points_recharges`, `pet_evolves`, `pet_skills` |
| Clan and rankings | `clan_mercenary`, `clan_dungeon_ranking`, `leonas_dungeon_ranking` |

**In R, not in E:**
- `ip_bans`: Rust-only. Keep.
- `underground_coliseum`: a Salvation table. Drop it, or leave it inert.
- R's `accounts` (nullable unique `login`, `is_verified`) and DOUBLE grandboss HP are Rust deviations. Keep both.

**Changed shared tables:**

| Table | E change |
|---|---|
| characters | **+`deaths`, +`kills`** SMALLINT NN=0. `classid`/`base_class` TINYINT -> SMALLINT (class ids up to 263). `maxHp`/`curHp` MEDIUMINT -> INT |
| clan_data | **+`exp`** INT, nullable (`ClanLevelData` exp-based levels) |
| castle | **+`dynamicTreasury`** BIGINT NN=0 |
| heroes | **+`legend_count`** DECIMAL(3,0) NN=0 |
| item_variations | **+`option3`** INT NN=0 |
| character_macroses.commands | VARCHAR 500 -> 1255 |
| pets.name | VARCHAR 16 -> 36 |
| olympiad_nobles(_eom).class_id, olympiad_fights.char*Class | TINYINT -> SMALLINT |
| character/item/clan_variables | New PK `(owner, var)`, because E's Java upserts. This is optional for R, which does delete+insert |
| items, character_skills(_save), character_subclasses, character_shortcuts, buffer_schemes, clan_privs | column-identical |

**Seeds:**
- R seeds only `grandboss_data` (`m20261028_000001_salvation.rs`, `GRAND_BOSSES`). E has 6 active bosses: Queen Ant (moved to 93069,8925,-3904), Core, Orfen (moved to 64418,29467,-3792), Baium, **Zaken 29022 (back)** and Antharas. Valakas, Anakim and Lilith are commented out. Lindvior, Trasken, Beleth, Kelbim and Helios are gone.
- `castle`: only Giran (3) and Goddard (7) are active.
- `fort`: only 122 Orc Fortress. Its `owner` value overflows INT, which is an upstream bug.
- `fort_siege_guards` and `fort_spawnlist`: 0 rows, against Salvation's 3,497 and 350.

**One migration, `m20261101_000001_essence.rs` (done), modelled on the Salvation one:**
- `CREATE TABLE IF NOT EXISTS` for the 29 tables. Decide a PK for `character_revenge_history` and `item_restore`, because SeaORM needs one.
- `ADD COLUMN` for the 6 new columns. SQLite supports this without a rebuild.
- Widen 3 columns, which on SQLite means a table rebuild (`grandboss_real_hp` pattern): macroses.commands, pets.name, and, for Postgres, the class-id columns to smallint.
- Optional: the `*_variables` PKs (dedup first), and drop `underground_coliseum`.
- Upsert the grand-boss seeds.

Follow-up work:
- 29 entity files, registered in `mod.rs` and `prelude.rs`.
- New fields on the `characters`, `clan_data`, `castle`, `heroes` and `item_variations` entities. ActiveModel builders such as `db/queries/character_store.rs` must set them.
- `check(...)` rows in `crates/models/tests/schema_parity.rs`.

---

## 6. Config (`dist/game/config`, `dist/login/config`)


| Group | Files |
|---|---|
| **Rust-owned (keep)** | game: `Dashboard.ini`, `Logging.ini`, `Monitor.ini`, `Security.ini`, `ipconfig.xml` (E ships its own, at `127.0.0.1`; keep R's), `hexid.txt`. login: `Logging.ini`, `Monitor.ini`, and the keys `InternalStatusBindAddress/Port` in `login/config/Server.ini`. The SQLite `Driver`/`URL` values in both `Database.ini` files |
| R-only, dropped by E | `BalthusKnights.ini`, `CeremonyOfChaos.ini`, `UndergroundColiseum.ini`, `GraciaSeeds.ini`, `ClanShop.xml`, `Custom/AutoPlay.ini` |
| E-only (15) | `AchievementBox.ini`, `AdenLaboratory.ini`, `ClanReward.xml` (back from Interlude), `GameAssistant.ini`, `HuntPass.ini`, `MagicLamp.ini`, `OrcFortress.ini`, `Prison.ini`, `RandomCraft.ini`, `RelicSystem.ini`, `WorldExchange.ini`, `Custom/{ClientUiFeatures,Rebirth,Timeline,VipSystem}.ini` |

**Keys:** R has 1,492 in Mobius files, E has 1,591, and 1,380 are common.

- **Moved (7):** `Custom/AutoPlay.ini` to `General.ini`: `EnableAutoPlay` (False -> True), `EnableAutoPotion`, `EnableAutoSkill`, `EnableAutoItem`, `ResumeAutoPlay`, `AssistLeader`, `IgnoredAutoPickItems`.
- **Renamed:** `DaysBeforeJoinAClan` becomes `MinutesBeforeJoinAClan`, and the unit changes.
- **Removed (107):**
  - GrandBoss.ini, 40: all the Salvation bosses plus the **Valakas** window and `ValakasWaitTime`.
  - Player.ini, 13: `ExpertisePenalty`, `DeathPenaltyChance`, `Hardin*`, `AltDualClassWithoutQuest`, `EnableAlterSkills`, `ShowIntroVideo`, …
  - Rates.ini, 10: `Drop*{Min,Max}LevelDifference`, `*MinLevelGapChance` (replaced by `*MaxLevelLowestDifference`), `LuckyChanceMultiplier`, `RateQuestRewardFP`.
  - AutoPlay leftovers: 6. General.ini (Block Checker, Exalted): 5. Feature.ini `ClanContribution*`: 4. Captcha: 4. PremiumSystem henna slot: 3.
  - The 4 files dropped by E: 19.
- **New (208):**
  - Feature.ini, 32: `ClanLevel6-10Cost/Requirement` and `LevelUp*ReputationScore` return, plus `PkPenalty*`.
  - Rebirth, 29. Player.ini, 24: `AltGameCreation*`, `CraftMasterwork*`, `AltSubclassEverywhere`, `MaxNewbieBuffLevel` return, plus pay-resurrect and `*EnchantAnnounce`. Prison, 20. WorldExchange, 11.
  - General.ini, 10: `AutoPlayAttackAction`, `Subjugation*`, `PrivateStoreReview*`.
  - Rates.ini, 10: `LCoin*`, `*MaxLevelLowestDifference`.
  - AllowedPlayerRaces: `AllowDeathKnight`, `AllowSylph`, `AllowHighElf`, `AllowVanguard`, `AllowAssassin`, `AllowSamurai`, `AllowBloodRose`, `AllowWarg`. `AllowErtheia` is removed.
  - GrandBoss.ini: `IntervalOfZakenSpawn`, `Balok*`.

**Changed defaults:** 92 common keys. 81 of them are chronicle changes; the other 11 are R's own values (SQLite URL, GM flags, `RequestServerID`, …). The notable ones:

| Key | R | E |
|---|---|---|
| `AllowedProtocolRevisions` | 140 | **542** |
| `ServerListType` | Normal | **Essence** |
| `MaximumPlayerLevel` / `MaxSubclass` / `MaxSp` | 110 / 3 / 5e10 | 99 / **0** / 1e8 |
| `AltPartyMaxMembers`, `PartyXpCutoffMethod/Level` | 7, level/20 | 9, highfive/15 |
| `StartingVitalityPoints`, `RateVitalityExpMultiplier`, `VitalityMaxItemsAllowed` | 140000, 2, 999 | 35000, 3, 0 |
| `PlayerRateDrop*` | 0 | 5 / 70 / 25 / 5 / 3 |
| `WorldChatMinLevel`, `DelevelMinimum`, `MaxFreeTeleportLevel` | 95, 85, 94 | 20, 9, 75 |
| `AllowManor` / `AllowCursedWeapons` / `AltItemAuctionEnabled` | True | False |
| `AggroDistanceCheckEnabled`/`Range`/`RaidRange` | False/1500/3000 | True/3000/4000 |
| `MaxReputation`/`ReputationIncrease`, `MinimumPKRequiredToDrop` | 500/100, 6 | 0/0, 4 |
| `OlympiadHeroPoints`, `OlympiadRank1-5Points` | 30; 60/50/45/40/30 | 300; 200/80/50/30/15 |
| `SiegeHourList`/`SiegeLength`/`SiegeClanMinLevel` | 16,20/120/5 | 16/60/3 |
| `SellBuffEnable` / `TrainingCampEnable` | True | False |

**Rust config loaders affected:**

| Loader | Effect |
|---|---|
| `config/server.rs` | `parse_server_type` (line 224) lacks `"essence"`, so the value falls back to 0. Fix it |
| `config/auto_play.rs` | Reads `Custom/AutoPlay.ini`, which E removes. Its keys now come from `General.ini` |
| `config/character.rs` | `ExpertisePenalty` is gone. `DaysBeforeJoinAClan` becomes minutes. The returning Interlude keys need reading again |
| `config/rates.rs` | The level-difference drop keys are replaced by `*MaxLevelLowestDifference` |
| `config/grand_boss.rs` | The Valakas keys are gone, and the Zaken window is new |
| `config/feature.rs` | The clan-level cost and reputation keys return |
| `config/general.rs` | Its line 443 comment says `ClanReward.xml` is gone, but E brings it back |
| `custom_misc.rs` | The race keys change |

The files nothing reads (CeremonyOfChaos, UndergroundColiseum, BalthusKnights, GraciaSeeds, ClanShop) can be dropped for free.

---

## 7. HTML, lang, and client-facing data

- **html/**: 3,703 -> 2,294 files. 1,831 paths are shared and 831 of them are identical. The `krateisCube/` and `undergroundColiseum/` dirs are gone. 185 files moved, mostly `default/` -> `merchant/` and `villagemaster/`. **Script html** goes from 10,881 to 1,675 files. All 12 literal html paths in `crates/gameserver/src` exist in E.
- **lang/el**: E adds `ItemNamesLocalisation.xml`, and the other 7 files are the same. E's Java also has `NpcNameLocalisationData` and `SendMessageLocalisationData`.
- **System messages:**
  - E's `java/.../network/SystemMessageId.java` has **7,070** ids.
  - `crates/commons/src/system_messages/generated.rs` has 2,293. 2,291 of them are shared, and **1,036 of those have different names**.
  - `gen-messages` still defaults to `../interlude_classic/java/.../SystemMessageId.java` (`crates/tools/src/cli/gen_messages.rs:15`).
  - The server's hand-kept sm_ids consts need checking against E's ids.
- **Client dat tooling (`crates/tools`):**
  - The CLI defaults are `SystemMsg_Classic-eu.dat` (msg_color, sync_messages) and `NpcName_Classic-eu.dat` (sync_npc). `dat_schema.rs:647` matches `Armorgrp(_Classic(Aden)?)?.dat`.
  - Essence clients use the `_Classic`/`_ClassicAden` file names; E's own `AbstractItemPacket.java:136` cites `PetName_ClassicAden-eu`. So these defaults fit E better than they fit Salvation.
  - However, the vendored schema set `dist/client/structure/structure/*.xml` covers mainline chronicles only (04_scions -> 44_path_of_rogue). **It has no Essence chronicle mapping**, so dat-layout detection on a p542 client is unverified.
  - `dist/client/system` (424 files, `Lineage2Ver413`) is the Salvation-era client, and an Essence client bundle is needed. The same goes for `crates/launcher/src/install.rs` (`client.7z`).

---

## 8. Datapack swap procedure

Run from the repo root. The Rust-owned files are excluded, which also protects them from `--delete`.

```sh
E=/Users/artem/dev/l2/gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow/dist

# 1. game data: full mirror, never geodata
rsync -a --delete --exclude='geodata/' "$E/game/data/" dist/game/data/

# 2. game config: mirror, keeping the Rust-owned files
rsync -a --delete \
  --exclude=Dashboard.ini --exclude=Logging.ini --exclude=Monitor.ini \
  --exclude=Security.ini --exclude=ipconfig.xml --exclude=hexid.txt \
  "$E/game/config/" dist/game/config/

# 3. login: config and data only, keeping the Rust-owned files
rsync -a --delete --exclude=Logging.ini --exclude=Monitor.ini \
  "$E/login/config/" dist/login/config/
rsync -a --delete "$E/login/data/" dist/login/data/
```

Then:
1. Re-apply the R values that step 2 and 3 overwrote:
   - the SQLite `Driver`/`URL` in `game/config/Database.ini` and `login/config/Database.ini`
   - `InternalStatusBindAddress=127.0.0.1` and `InternalStatusPort=7778` in `login/config/Server.ini`
   - any GM/debug values the operator wants
2. Delete `target/dist-snapshots/`. It is keyed by a fingerprint, but do this anyway to avoid stale catalogue snapshots.

**Do not copy:**

| Not copied | Why |
|---|---|
| `game/data/geodata/` | The user supplies geodata separately. E has only a readme there |
| `dist/libs/` (HikariCP, mysql-connector, slf4j) | Java runtime |
| `dist/sql/`, `dist/db_installer/` | Reference only. R owns the schema in `crates/migration` (§5) |
| `game/*.sh`, `*.vbs`, `java.cfg`, `console.cfg`, `log.cfg`, `GameServerTask.sh`, `Search.*`; `login/*.sh`, `*.vbs`, `AccountManager.*`, `GameServerRegister.*`, `banned_ip.cfg`, `java.cfg`, `console.cfg`, `log.cfg` | Java launchers. Rust bans IPs through the `ip_bans` table |
| `game/log/`, `login/log/` | E's Java log files (`error0.log`, `java0.log`, `*.lck`) |
| `../launcher/`, `../java/`, `../bin/`, `build.xml` | Java source and build |
| `dist/images/`, `dist/backup/` | Java splash and icons. R keeps its own `dist/images` (`logo1/2.png`) |
| `dist/client/` | Rust-owned (client tooling input); there is no E counterpart |

Do steps 1 and 2 only after the §2 breaking loaders are fixed, or boot will under-load: recipes, augments, ensoul fees, dyes and the 818 multisells in `items/`. `docs/CUSTOM_DIST_DEVIATIONS.md` is superseded by D8, so there is nothing to re-apply.
