# Parity audit 8: skill, NPC and item templates

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Port line numbers are those before the fixes (fab8bfb43).

Units (managers/data batch 1 of `coverage/core-managers-data.md`): `SkillData`, `NpcData`, `ItemData`, `PlayerTemplateData`, `ExperienceData`, `ExperienceLossData`, `KarmaLossData`, `HitConditionBonusData`, `CategoryType`, `CategoryData`, `ClassListData`, `ArmorSetData`, `ArmorSet`, `EnchantItemHPBonusData`, `CubicData`, `TransformData`, `InitialEquipmentData`, `InitialShortcutData`. Where a loader omission only mattered through a consumer (the falling height, breath, cubic targets, transform skills, item flags, skill tags), the consumer was fixed with it.

## SkillData

1. **V: a skill with no `<targetType>` became an unhandled type, not SELF.** Java `Skill.java:278` `getEnum("targetType", …, SELF)`; port `data/skill_data/build/mod.rs:125` made it `TargetType::Other`, refused as INVALID_TARGET. 3,385 active skills lack the tag (mostly item skills: appearance stones 13494…, event items). **F** default `Self_`.
2. **V: enchant routes declared only in a condition were never built.** Java `SkillData.java:226-290` counts the `(level, sub)` keys of condition params too; port `declared_sub_ranges` did not (Berserker 10274 route 2, Hurricane Rush 10267 route 3, Giant Barrier 10279 route 2; 1,680 instances in all). **F** `finalize_skill` builds Java's exact instance set from `declared_levels`; routes registered as `addRouteForSkill` does.
3. **M: `<skill fromLevel>` ignored.** Java `SkillData.java:224` (`fromLevel` 1, `toLevel` 0); port `parse.rs:208` always started at 1 (invented levels 1–100 of 11836, level 1 of the D-grade elixirs 22043/22044/26027/26028). **F**.
4. **M: levels declared past `toLevel` not built.** Java builds every level an effect range or enchant row declares (Bison Spirit Totem 292 levels 6–9, 10009 12–13, 30017 5–7) and counts them in `_maxSkillLevels`; port looped `1..=toLevel`. **F** `declared_levels` and a `max_levels` map.
5. **M: no fallback for a level above the highest.** Java `getSkill` answers it with the highest level (`SkillData.java:1339-1358`); port returned `None` (item/NPC skills 35107, 35115 at 6–10 of 5, 26216 at 2–4 of 1 went missing). **F** `get`/`get_enchanted` fall back; `max_level` is a map lookup instead of a scan.
6. **M: an exactly keyed param row brings its effect in.** Java `matchesLevelAndSubLevel` (`SkillData.java:400-421`) accepts an effect whose params key `(level, sub)` regardless of its range and rejects half-open ranges (Rush Impact 793's `MagicalDefence`, 11560's `ManaHeal`). **F** `ParsedEffect::applies_at`.
7. **M: `SkillDurationList` skipped enchanted instances.** Java applies it in the constructor (`Skill.java:246`). **F** (off by default).
8. **M: `castRange`/`effectRange` defaulted to 0, Java -1** (`Skill.java:240-241`). **F** in the loader after checking the consumers (they gate on `> 0` or add collision radii as Java does).
9. **M: the duration-list toggle exemption.** Java exempts only operate type `T`; the port exempted T, TG and AU. **F** `Skill.operate_code`, only `"T"` exempt.
10. **J (Java's intent kept): `SkillDurationList` at level 140.** Java's `< 140` leaves exactly 140 out; the port includes it.
11. **J (Java's intent kept): `channelingTickInterval`.** Java casts before multiplying (`(long) getFloat(…, 2000f) * 1000`: 5.8 → 5000 ms, default 2,000,000 ms); the port gives 5800 ms. No channeling skill lacks the tag.
12. **J (left): `<affectScope>NONE`.** Java handles no NONE (nothing affected); the port maps it to SINGLE for the 11 weapon special-ability bleeds etc. the datapack clearly means to land.
13. **V: constructor fields never read.**
    - `abnormalInstant` (53 herbs): **F** an herb hides the buff it overrides (`ActiveBuff.in_use`; no stats, no icon, timer runs) and gives it back when nothing in use holds the type (`unhide_buffs`, Java `EffectList.addActive`); herbs cast instantly (`etc_item.rs`, `pet_items.rs`).
    - `irreplaceableBuff`: **F** own field; an overriding buff hides it, a lower irreplaceable one lands hidden.
    - `subordinationAbnormalType` (208): **F** same type and subordination from different casters stack (`ActiveBuff.effector_oid`).
    - `removedOnAnyActionExceptMove` (23, Celestial Shield 1418 …): **F** `effects::stop_effects_on_action`, from the auto-attack and from casting (unless `without_action`).
    - `famePointConsume`, `clanRepConsume`: **F** checked in `cast/request.rs`, paid in `cast/start.rs` with the consumed messages (sm 2327, 3639, 3640, checked against Java).
14. **M: tags never read.** `blockActionUseSkill` (152) and `displayInList`: **F** refused by `use_magic_on`, left out of the skill list. `isHidingMessages` (tag, or operate P/A5/A6/TG): **F** gates `YOU_USE_S1`. `minPledgeClass`: J, left (only 3628/3629 set it, neither a clan skill; the port's `add_clan_skill` rank check is what Java means). `canDoubleCast`: no `DoubleCast` effect on this dist, left. `attachSkillList`: its only consumer is Java's `AutoUseTaskManager`, which the port's auto-use does not have; left.

## NpcData

1. **V: fake-player templates were loaded.** Java `NpcData.java:614` skips `<fakePlayer>` templates when `EnableFakePlayers = False` (this dist); the port loaded Evi 80000 and 81001–81009, so `spawns/Others/FakePlayers.xml` put a Folk "Evi" in Giran. **F** the template is dropped at the tag.
2. **V: a skill id listed twice in `<skillList>` applied twice.** Java `skills.put(id, …)` keeps the last; port `npc_data.rs:802` kept both (41 templates, e.g. 18799–18803 4410 at 10 and 8, both P.Atk passives stacked). **F**.
3. **V: `<ai><skill minChance maxChance>` not read.** Java `NpcData.java:468-471` (defaults 7/15); the port looked for attributes on `<ai>` that no file has (Antharas 29066–29068, Behemoth 29069 `maxChance="25"` rolled with 15; 32656 `0`; 18863 `100`). **F**.
4. **V: `<status flying>` not read.** Java `setFlying(template.isFlying())` (55 templates): NpcInfo SWIM_OR_FLY=2 and the flying block, drops straight to the killer, no random spawn offset. **F** `NpcTemplate.flying`, used in `server_packets/npc.rs`, `combat/death/rewards.rs`, `npc/mod.rs` (spawn Z exemption: not reached).
5. **M: `undying` default.** Java defaults it to "not Monster/RaidBoss/GrandBoss" (`NpcTemplate.java:182`); port false (a Chest or event monster without the attribute could be made champion). **F**.
6. **M: absent base stats were a player's 40/21/30/20/43/25.** Java 0 (`CreatureTemplate.java:60-65`); 15 custom templates have an empty `<stats>`. **F**.
7. **M: drop groups not sorted.** Java `group.sortByChance()` (stable, ascending); the group roll sums in order (Halisha 29047). **F**.
8. **M: fractional `attackSpeed` truncated.** Java a double (Jermann 3471 303.6, 3472 364.32). **F** `base_p_atk_spd: f64`.
9. **J (no effect): `hitTime` stored from the `<stats>` node** (`NpcData.java:347`); no reader on either side. Left.
10. **J (no effect): `<abnormalResist magical>` vs Java's `magic`.** Java always gets 10, and no finalizer reads the template value; the port reads only buffs. Left.

## ItemData

1. **V: shields never got `ArmorType::Shield`.** Java `Armor.set` makes a non-accessory `L_HAND` armor with type NONE a SHIELD; none declares it. Every shield check (`EquipShield` passives, `has_shield`) failed. **F** `item_data/parse.rs`.
2. **V: `<capsuled_items>` `minEnchant`/`maxEnchant` dropped** (203 entries, e.g. the +7 shirts of 23087). **F** loader, and `etc_item.rs` `extract_item` rolls `Rnd.get(min, max)` per created instance (Java `ExtractableItems`).
3. **V: `reduced_mp_consume` misread.** Java parses "chance,count"; the 26 bows using it loaded 0. **F** `chance_count`, shared with `reduced_soulshot`.
4. **V: `isAttackWeapon` not ported** (25 items: corroded rods, combat/territory flags). **F** loader and `combat/attack.rs`: a non-GM is refused with sm 1472 (rod) or 2066 and ActionFailed, after the LOS check (Java `Creature.doAttack` ~1190).
5. **V: `useWeaponSkillsOnly` not ported** (19 items). **F** loader and `cast/request.rs` (Java `SkillCaster.checkUseConditions` 1121–1144, sm 2067).
6. **M: `auto_destroy_time` not read** (Fiery Demon Blood 9849, 10 s). **F** loader and `ground_items.rs` (`ItemsAutoDestroyTaskManager` prefers it).
7. **M: ranged weapon without `reuse_delay` gets 1500 in Java** (119 of 1102). **F**.
8. **M: Armor TYPE2 test used bit-ANDs** where Java compares nine whole values. **F** (no item affected).
9. **M: weapon-only keys read for every kind** (`soulshots`/`spiritshots` filled for 125 etc items, `mp_consume`, `damage_range`, `reduced_*`, `is_dragon_weapon`, `change_weaponId`; `is_infinite` etc only). **F**.
10. **M: booleans case-sensitive, set values untrimmed** (Java `Boolean.parseBoolean`, `parseBeanSet` trims). **F** `flag()`/`number()` helpers replace ~40 copied blocks; no data affected.
11. **M: an item with only `sDef`/`rShld` stats got no `ItemStats` entry.** **F** (none on this dist).
12. **J (left): duplicate id 48133** in two files; Java keeps whichever its hash set puts last, the port the sorted-order one every time.
13. **M (kept): quest items are not depositable.** Java's template says depositable, but `Item.isAvailable` drops TYPE2_QUEST from deposit lists; same outcome, comment corrected.
14. **M (left): item `<skill subLevel>`** (26 lines) not kept by `ItemSkill`; belongs with skill sub-level work.

## PlayerTemplateData

1. **V: `<baseSafeFall>` ignored, every class fell at 333.** Java `PlayerTemplate.java` reads `set.getInt("baseSafeFall", 333)` and `Player.isFalling` tests `deltaZ <= getBaseTemplate().getSafeFallHeight()`. Every Salvation template declares it (180 Dwarf … 500 Kamael). Port `data/player_template.rs` never read it and `game_loop/space/falling.rs:51` used a constant 333 behind a comment written for Interlude's `stats/chars`. Effect: a Dwarf took no damage from drops of 181–333, a Kamael took damage from 334–500. **F** `PlayerTemplate.base_safe_fall` (default 333), read per class; `falling::safe_fall_height` takes the base template's (`Player::base_template_class`, Java `getBaseTemplate`), 333 only without a template.
2. **V: `<baseBreath>` ignored, and the breath stat scaled the wrong base.** Salvation `Player.startWaterTask` is `60000 × getValue(BREATH, getBaseTemplate().getBaseBreath()) / 100`: `Stat.BREATH` is a percentage whose base is the class's 80–150. Port `game_loop/space/water.rs:65` computed `getValue(BREATH, 60000)` (Interlude's formula). Effect: every class held its breath 60 s (Java 48–90 s), and Boost Breath's `DIFF 180` added 0.18 s instead of 108 s. **F** `PlayerTemplate.base_breath` (default 100); `water::breath_ms` is Java's formula over the base template's value.
3. **M: max HP/MP/CP tables kept as doubles.** Java stores them as `float[]` (`setUpgainValue`: `_baseHp[level] = (float) value`), the regen tables as `double[]`, and the "generate missing levels" loop reads the floats back. Port kept the XML's doubles (`2134.65` instead of `2134.6499…`), which can move a truncated max HP by one. **F** `as_float` on the three tables and in the extrapolation.

Not changed: Java's `baseMDef` sum and the `LFINGER` slot read `baseMDefrfinger` twice (no `lfinger`); every template has `lfinger == rfinger`, so the port's sum of the five is the same number. `physicalAbnormalResist`/`magicAbnormalResist` (15 for some races) and `baseRndDam` are read into Java's template map but no finalizer reads them back (`Stat.defaultValue` with an empty base ignores the template), so the port's not reading them matches.

## ExperienceData, ExperienceLossData, KarmaLossData

No findings. `MAX_LEVEL = min(maxLevel + 1, PLAYER_MAXIMUM_LEVEL)`, pet level `min(maxPetLevel + 1, MAX_LEVEL + 1)`, rows above either bound skipped, `getExpForLevel` past the cap answers the cap's row; the two loss tables are filled with 1 and skip `level >= PLAYER_MAXIMUM_LEVEL`, and a lookup past the end answers the last slot.

## HitConditionBonusData

No findings. All six values are in the file (`rain` is read by neither side); the bonus sums the height (±50), night and position terms and floors at 0.

## CategoryData, CategoryType

No findings. The 218 categories in `CategoryData.xml` are all `CategoryType` constants (no unknown name is dropped by Java's `findByName`), no name repeats (Java's `put` would replace, the port merges), and the 68 constants without a row answer false on both sides. Every category name the port's code queries is a `CategoryType` constant.

## ClassListData

No findings. Java reads `parentClassId` too, but its only consumers use `getClassName()`.

## ArmorSet, ArmorSetData

No findings. `minimumPieces` (0), a skill's `minimumPieces` defaulting to the set's, `minimumEnchant` (0), `optional`, `visual`, `<stats>`; the first file to claim an id wins (sorted file order); the item→sets index covers required and optional items. `getSetEnchant` (the five armour slots, the lowest enchant of a complete set), `getPieceCount` and `PaperdollCache.getBaseStatValue` (each complete set's stats once) match `game_loop/items/armor_sets.rs`. Java skips an item id missing from ItemData; none is missing.

## EnchantItemHPBonusData

1. **J (left): `getOlyEnchantLevel` never caps.** Java `getHPBonus` reads `item.getOlyEnchantLevel()`, meant to cap an olympiad fighter's armour at `OlympiadArmorEnchantLimit`; `Item.asPlayer()` is `WorldObject`'s `null`, so it always returns the raw enchant. The limit is `-1` (off) on this dist, so the port's raw `enchant_level` (`model/max_vitals.rs:118`) gives Java's number either way. Doing what Java means needs the olympiad state in `calc_max_hp`; left while the limit is off.

Otherwise matching: the `S80` row given twice (the second wins), `getCrystalTypePlus`, `min(enchant, len) - 1`, the 1.5 full-armour factor truncated to int, and `MaxHpFinalizer`'s armour-only, no-jewellery filter.

## CubicData

1. **V: a cubic skill's `target` attribute was read as `targetType`.** Java `CubicSkill` reads `set.getEnum("target", …, TARGET)`; 89 skills set it. Port `data/cubic_data.rs` looked for `targetType` on the skill, so every `BY_SKILL` cubic fell back to TARGET: Fire Bless (24), the Miracle of Fairy (17) and the Cubic Cure of 10/11 were cast on the owner's target instead of the owner. **F** reads `target`.
2. **M: `targetDebuff` not read.** Java `CubicSkill.validateConditions` refuses a target without a debuff when it is set (16 skills, the Cubic Cures). **F** `CubicSkill.target_debuff`, checked in `game_loop/skills/cubic.rs` through the `getDebuffCount() > 0` test now shared with `MagicalDamage` (`instant::has_debuff`).
3. **J: skill-level `<conditions>` never registered; the port lifted them to the template.** 110 `<skill>` elements carry their own `<conditions>` (the Life Cubic's three heals at 60–90 / 30–60 / 0–30 % HP; cubic 10's debuffs with hp/range). Java `parseSkills` looks for `conditions` on the `<skills>` node, so none is registered and the heals fire at any HP. The port wrote them onto the template, the last one winning (the Life Cubic healed only targets at ≤30 %, and cubic 10's cure inherited the debuffs' range/hp gate). **F** what Java means: the conditions stay on their skill (`CubicSkill.hp_condition/range/health_percent`), `HealthCondition` is strict at both ends, and the heal path is Java's `actionHeal` (one trigger roll walked over every skill, each with its own success roll and conditions, heal chance `1 − hp share`).
4. **M: `<hp type="LESSER">` read as GREATER.** Java's enum value is `LESSER`; the port tested `"LESS"`. No row on this dist uses it. **F**.

Not changed here (the cubic runtime, `model/cubic/Cubic.java`, is a separate unit): Java tests `<hp>` and `<range>` on the **target** (`HpCondition`, `RangeCondition` 2D), the port on the owner and in 3D; skill reuse (`hasSkillReuse`/`addTimeStamp`); `canUseOnStaticObjects`.

## TransformData

1. **V: `normal_attackable` not read.** Java `Transform` reads `set.getInt("normal_attackable", 1) == 1`, and `Creature.doAutoAttack` sends ActionFailed for a transform that cannot attack. 73 templates set 0, among them the Rabbit (105), the attendance mount (20008), Kamael's form (260) and the awakened mounts (129–136). Port never read it: those forms swung. **F** `Transform.can_attack`; `game_loop/combat/attack.rs` refuses with ActionFailed.
2. **V: `<additionalSkills>` not read.** Java grants each row on transform once `level >= minLevel` and on every level-up after (`Transform.onLevelUp`, from `PlayerStat.addLevel`). 60 templates carry them: the knight stances 312–315 have 212–254 rows (Vanguard's Aggression is 18 from `<skills>` and rises to 40 by level from these rows), the summoner forms 219–221 25 each, Kamael's 260 18. Port parsed none, so a stance or form kept its level-1 skills. **F** `TransformTemplate.additional_skills`, `skills_at(level)` (the `<skills>`, then the rows reached, later rows overriding) used by `apply_transform_state`; `admin::transforms::on_transform_level_up` called from `add_level`; untransform and the cursed-weapon path remove every id the template can grant (`all_skill_ids`), and the persistence filter includes them.
3. **V: a learned skill that is also a transform skill is lost.** (Found here; the transform runtime.) 72 learnable ids appear in transform `<skills>` (Aggression 28, the cubic summons 10/22/33/67, Holy Weapon 1043, …) and 12 more only in `<additionalSkills>`. The port puts transform skills into the ordinary skill book, removes the template's ids on untransform and filters every `is_transform_skill` id out of every save and of the login load, so a character that learned one loses it at the next login, and on untransform. Java keeps them apart (`_transformSkills`). **F** `TransformGrantedSkills` (`model/components/skills.rs`) records, per granted id, the level the book held before (Java `_transformSkills`): untransform puts it back or removes the id, a save writes the pre-transform level (no row if none), and `TransformData::forget_learnable` (from `GameData::load_from_with`, over `all_learnable_skill_ids`) narrows `is_transform_skill` to ids no tree teaches, so the login filter drops only old rows of pure transform skills (Dissonance 5437). Java refuses `RequestAcquireSkill` while transformed, so a learned level cannot change under a transform except by an auto-get grant on level-up (not covered).

The module header's reachability census (2 reachable forms) was Interlude's; about 111 Salvation forms are reachable through class skills. Corrected. `<stats>` and the level rows' hp/mp/cp/regen are read by no Java finalizer (`BaseStatFinalizer` and `MaxHpFinalizer` read the player template), `levelMod`, `<defense>`/`<magicDefense>` were ported with F273; `is_visual`, `spawn_height`, `setName`/`setTitle` have no reader or no row.

## InitialEquipmentData, InitialShortcutData

No findings. Equipment: `id`, `count`, `equipped` (false). Shortcuts: global and per-class lists (no class repeats), `shortcutLevel`/`characterType` (0), macros skipped when `enabled="false"` (one), command parameters per type, command text (no entities in the file).

## Compared and found matching

- SkillData: value parsing (scalars, `<value level>`, ranged rows, `base`/`index`/`subIndex`), the expression evaluator (`skill_expr.rs`: precedence, unary minus, double results with `getInt` truncation), effect/condition scopes and gate defaults, and the constructor defaults listed in the fork notes: `isMagic`, `trait`, `staticReuse`, mp/hp/item consume, `mpPerChanneling`, abnormal level/type/time/visual, hit/cool/cancel times, `reuseDelayGroup` -1, `affectScope` SINGLE, `affectObject` ALL, `affectRange`, `fanRange`, `affectLimit`, `magicLevel`, `lvlBonusRate`, `activateRate` -1, `nextAction`, `basicProperty`, `canBeDispelled`, `isSharedWithSummon`, `toggleGroupId`; no duplicate skill ids.
- NpcData: identity fields (`displayId`, `level` 85, `type`), `<race>`, `<equipment>`, `<acquire>`, `<mpReward>`, vitals/attack/defence (crit 4, range 40, speeds 300/333), attributes, speeds (≤0 → 0.1), the `<status>` flags, `corpseTime`, `exCrtEffect`, `<ai>` type/ranges/aggression, clan lists, `<shots>`, collision, parameters and minions, drop/lucky/spoil lists, the duplicate 23790 (later wins), the custom directory.
- ItemData: the `ItemTemplate.set` keys and defaults (weight, equip reuse ×1000, duration/time -1, price, crystal type/count, tradable/dropable/destroyable/sellable, freightable, element/enchant flags, ensoul slots, olympiad/event restrictions, `for_npc`, appearance, blessed, immediate effects, default action, reuse, shared group, commission type), hero/PvP ranges, crystal counts, body-part names, `<stats>`, `<skills>` defaults, capsule chances, `<conditions>` messages.
- The small loaders: see their sections above.

## Not reached

- The cubic runtime (`model/cubic/Cubic.java`): `<hp>`/`<range>` conditions on the target in 2D, skill reuse, `canUseOnStaticObjects`.
- NPC: spawn Z correction for flying NPCs (`Spawn.java:429`), NPC water state, `<sex>`, `<parameters><location>`, AI skill categorisation (`npc_ai_skills.rs`), the NPC multi-target sweep; a repeated skill id whose later level is missing from SkillData (Java would keep the earlier).
- Skills: per-effect-handler and condition-handler param shapes; NPC buff stacking (`apply_buff_to_npc` has no abnormal-type stacking); the same skill from two casters (the buff list is keyed by skill id); the hide/unhide messages; `//reload` and `CustomSkillsLoad`.
- Items: a value Java fails to parse drops the item in Java, the port takes defaults (every value on this dist parses).
- `RandomDamageFinalizer` and the other finalizers that read `baseRndDam` etc.: other units.
- Transforms: an auto-get skill raised by a level-up while transformed is put back to its pre-transform level on untransform.
- EnchantItemHPBonus: the olympiad armour cap (off on this dist).

## New tests

- `data::player_template`: `safe_fall_and_breath_come_from_each_template` (and the float table values in `loads_every_salvation_template_up_to_the_cap`).
- `game_loop::tests::falling_tests::the_safe_height_is_the_base_class_template_value`; `water_tests::the_breath_base_is_the_base_class_template_value` (and `the_breath_stat_extends_the_gauge` updated to Java's formula).
- `data::cubic_data`: `skill_targets_and_conditions_stay_on_the_skill`.
- `data::transform_data`: `additional_skills_and_normal_attackable_load`; `game_loop::tests::admin_tests::transforms`: `a_learned_skill_shared_with_a_transform_survives_it`, `login_drops_only_transform_only_rows`.
- `data::skill_data::tests`: `skill_from_level_starts_the_level_range`, `a_level_above_the_highest_answers_with_the_highest`, `a_skill_without_target_type_targets_self`, `enchant_routes_declared_by_a_condition_are_built`, `levels_declared_past_to_level_are_built`, `an_exactly_keyed_param_row_carries_its_effect`, `stacking_cost_and_list_tags_load_with_java_defaults`.
- `game_loop::tests::abnormal_tests::stacking`: `an_herb_parks_the_buff_it_overrides_and_gives_it_back`, `without_the_herb_flag_the_higher_level_replaces`, `a_lower_irreplaceable_buff_lands_hidden`, `subordinate_poisons_from_two_casters_stack`, `a_cast_ends_the_buffs_removed_on_any_action`, `a_cast_pays_its_fame_and_refuses_without_it`, `the_skill_list_leaves_out_blocked_and_unlisted_skills`.
- `data::npc_data::tests::template_defaults_follow_java_rules`; `network::server_packets::npc::tests::npc_info_carries_the_flying_state`.
- `data::item_data::tests`: `shields_and_jewellery_take_java_armor_types`, `weapon_pairs_and_ranged_reuse_follow_weapon_set`, `weapon_use_flags_and_auto_destroy_time`, `capsuled_items_keep_enchant_range`; `items_tests::granting::a_capsule_enchant_range_is_rolled_per_instance`, `items_tests::ground::an_item_auto_destroy_time_overrides_the_config_delay`, `melee_variants_tests::a_non_attack_weapon_cannot_swing`, `melee_variants_tests::a_weapon_skills_only_weapon_refuses_other_skills`.
