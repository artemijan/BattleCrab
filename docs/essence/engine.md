# Engine / model core: Rust (Salvation p140) → Essence 10.1 Samurai Crow (protocol 542)

Scope: `java/org/l2jmobius/gameserver/**` minus `network/`, plus the skill handler sets (`dist/game/data/scripts/handlers/skill/**`) because they are engine contract. Packets get their own appendix; this one names a packet only where a system depends on it.

- **E** = `/Users/artem/dev/l2/gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow`. The tree on disk is the spec, uncommitted files included.
- **S** = `/Users/artem/dev/l2/gitlab/L2J_Mobius/L2J_Mobius_05.0_Salvation`, working tree.
- **S0** = `368d1d560b0:L2J_Mobius_05.0_Salvation`. This is the revision the Rust port followed, in the old `model/` layout.
- **R** = `crates/gameserver/src`.
- Java paths below are relative to `java/org/l2jmobius/gameserver/` unless they start with `dist/`.

## 0. Headline: this time it is a chronicle change, not drift

S and E sit in the same upstream checkout and share the `entity/`/`mechanics/` layout, so S vs E isolates the chronicle. S0 vs S isolates upstream drift since the port's pin.

| Comparison (engine, excl. `network/`, normalized: no imports/comments/braces/whitespace) | Shared by basename | Changed files | Changed lines | Only in right side |
|---|---|---|---|---|
| S0 → S (upstream drift since the pin) | 1,224 | 271 | 6,237 | 6 |
| **S → E (chronicle)** | 1,181 | 288 | **13,272** | **217 files, 32.1k LOC** |
| S0 → E (what Rust must absorb) | 1,175 | 426 | 19,305 | 223 |

- **Drift is mostly AI and world plumbing.** The biggest drift files are `entity/World.java` (831), `geoengine/pathfinding/NodeBuffer` (390), `ai/CreatureAI` (361), `AttackableAI` (231), `PlayerAI` (225), `Quest` (218) and `SkillCaster` (135). A few skill handlers (Root/Mute/BlockActions raid immunity → `canStart`) are drift too. Rust mirrors none of the package moves.
- **The chronicle delta is big.**
  - The largest chronicle file is `entity/actor/Player.java`, with 2,904 normalized lines.
  - Behind it: `AbnormalVisualEffect` (1,089, additive), `VillageMaster` (516, the Interlude version is back), `Clan` (496), `Inventory` (447), `AbnormalType` (301), `CategoryType` (262), `FortSiege` (245), `DailyResetManager` (236), `Pet` (229), `RecipeData`/`RecipeHolder` (146+121, the old model is back), `PlayerClass` (120), `AutoUseTaskManager` (101) and `Formulas` (96).
- **Essence is not a superset of Salvation.** It drops the GoD layer and goes back to a Classic-style four-tier class tree with cap 99. In its place it puts about 30 client-window systems (collections, relics, world exchange, spirits, …). Several Interlude-era things that the port deleted in S9 come back.
- **Network is even larger:** 1,489 packet files in E against 991 in S. See the protocol appendix.

### 0.1 Files only in S (gone in E)
BalthusKnights (config, manager, zone), CeremonyOfChaos, GraciaSeeds, UndergroundColiseum (8), Krateis Cube (6), Block Checker (3), Alchemy, ClanMastery, ClanShop, MonsterBook (3), `AbilityLearnRequest`, `script/Faction`, `config/custom/AutoPlayConfig`, `ConditionMaximumVitalityPoints`, the `OnItem{AttributeAdd,EnchantAdd,SoulCrystalAdd}` events, `VariationWeaponType`, and `item/Henna` (moved to `entity/item/henna/`).

### 0.2 Files only in E (217), by subsystem
| Subsystem | Main files |
|---|---|
| Config (13) | `config/{AchievementBox,AdenLaboratory,GameAssistant,HuntPass,MagicLamp,OrcFortress,Prison,RandomCraft,RelicSystem,VipSystem,WorldExchange}Config`, `config/custom/{ClientUiFeatures,Timeline}Config` |
| Data loaders (33) | `data/xml/{AdenLaboratory,CharacterStyles,ClanReward,Collection,ElementalSpirit,EnchantChallengePoint,EquipmentUpgrade(Normal),HennaCombination,HennaPatternPotential,HuntPass,LimitShop(Clan/Craft),MableGame,MagicLamp,MissionLevel,NewQuest,PetAcquireList,PetExtract,PetType,RaidDropAnnounce,RaidTeleportList,RandomCraft,Relic(Collection/Coupon),SkillEnchant,Subjugation(Gacha),TeleportList,TimedHuntingZone,Vip}Data` |
| Managers (24) | `managers/{AdenLaboratory,BattleWithBalok,DamageMeter,MagicLamp,PrivateStoreHistory,PurgeRanking,RankingPower,Rank,Recipe,RevengeHistory,SharedTeleport,Timeline,Treasure,WorldExchange}Manager`, `managers/events/*` (10), `mechanics/vip/VipManager`, `mechanics/prison/PrisonManager` |
| Player state | `entity/actor/holders/player/{ElementalSpirit,HuntPass,ChallengePoint*,PlayerCollectionData,PlayerRelic*,RankingHistory*,AchievementBox*,CombatPowerHolder,ClientSettings,PlayerPurgeHolder,MissionLevelPlayerDataHolder}`, `itemcontainer/{GachaWarehouse,ItemPenalty,PlayerRandomCraft}` |
| Returned Interlude/Classic code | `instance/VillageMaster{DElf,Dwarf,Fighter,Mystic,Orc,Priest}`, `clan/{ClanRewardBonus,enums/ClanRewardType}`, `item/recipe/{RecipeList,RecipeItemInfo,ManufactureItem}`, `managers/RecipeManager`, `enums/MissionResetType` |
| Skill model | `mechanics/skill/{AmmunitionSkillList,enums/SoulType,holders/SkillEnchantHolder}`, `data/xml/SkillEnchantData`, `holders/creature/DelayedPumpHolder` |
| New quest engine | `mechanics/script/newquestdata/*` (7), `QuestDialogType`, `data/xml/NewQuestData` |
| Instances/zones | `instance/{Guardian,Shadow}`, `zone/type/{TimedHuntingZone,PrisonZone}` |

## 1. Classes, races and progression

### 1.1 PlayerClass and Race
| | S | E |
|---|---|---|
| `entity/actor/enums/player/PlayerClass.java` entries | 155 | **147** |
| Id range | 0–191 | 0–118, 125–127, 130, 131, 134, 192–263 (gaps 212–216, 229–235, 244–246, 255–259) |
| Removed (60) | — | old Kamael 123, 124, 128, 129, 132, 133, 135, 136; awakened 139–146 and 148–181; Ertheia 182–189; Balthus 190–191 |
| Added (52) | — | see below |
| Tiers | 1st/2nd/3rd/awakened, plus Ertheia and dual | 4 tiers (base → 1st → 2nd → 3rd), derived by `level()` from the parent chain (PlayerClass.java:369–377). No awakened tier |

| Added line | Ids | Race / gender |
|---|---|---|
| Kamael, now one base | KAMAEL_SOLDIER 192 → TROOPER 125 / SOUL_FINDER 193 / WARDER 126 → … SOUL_BREAKER 194, SOUL_HOUND 195. 130 ARBALESTER is renamed SOUL_RANGER | KAMAEL |
| Death Knight (`DEATH_KIGHT_*` in Java) | 196–199 Human, 200–203 Elf, 204–207 Dark Elf | male only |
| Sylph | 208–211 (SYLPH_GUNNER → STORM_BLASTER) | SYLPH |
| Vanguard | 217–220 (ORC_LANCER → VANGUARD_RIDER) | ORC, male |
| Assassin | 221–224 male, 225–228 female | HUMAN / DARK_ELF |
| High Elf | ELEMENT_WEAVER 236–239 (mage, female), DIVINE_TEMPLAR 240–243 (male) | HIGH_ELF |
| Warg | 247–250 | HUMAN, male |
| Blood Rose | 251–254 | DARK_ELF, female |
| **Samurai** | ASHIGARU 260 → HATAMOTO 261 → RONIN 262 → SAMURAI 263 | KAMAEL, male |

- **Race** (`entity/actor/enums/creature/Race.java:55–60`): ordinals 0–25 are kept, ERTHEIA=6 included. E adds `UNK_26..29`, `SYLPH`=30 and `HIGH_ELF`=31.
- **Class gear rules** are hard-coded in `Player.canUseEquipment` (E `Player.java:6975–7060`):
  - no shield for DK, Sylph, Vanguard, Assassin, Weaver or Samurai;
  - pistols only for Sylph, pole only for Vanguard, dagger only for Assassin, fists only for Warg;
  - no sigil for Templar.
- **Per-class resource pools:** Death (`Player.java:13638`), Beast (13718), Assassination (13745), Light (13772) and Wolf (13799) points. Each comes with Modify* effects and conditions (§3).

### 1.2 CategoryType
`data/enums/CategoryType.java` goes from 286 groups to **44**, and `dist/game/data/CategoryData.xml` from 218 groups to 44.
- **Added (10):** `DEATH_KNIGHT_ALL_CLASS`, `SYLPH_ALL_CLASS`, `VANGUARD_ALL_CLASS`, `ASSASSIN_ALL_CLASS`, `HIGH_ELF_{WEAVER,TEMPLAR,ALL_CLASS}`, `WARG_ALL_CLASS`, `BLOOD_ROSE_ALL_CLASS`, `SAMURAI_ALL_CLASS`.
- **Removed (252):** every `ERTHEIA_*`, `FIFTH_/SIXTH_CLASS_GROUP`, the awakening `*_CATEGORY` roles, `SUBCLASS_*`, `DIVISION_*`, `APM_*`, Balthus and `KAMAEL_*_CLASS_GROUP`.
- **Kept (34):** FIGHTER/MAGE/WIZARD/CLERIC/ATTACKER groups, FIRST..FOURTH_CLASS_GROUP, the pet, strider and wyvern groups, and SUB_GROUP_*.

### 1.3 Class transfer: a UI packet replaces the quests
| Aspect | Rust today (S8, PLAN_SALVATION.md:448–) | E |
|---|---|---|
| Mechanism | Quest and instance chain: Q10331/Q10360/Q10341–6/Q10338 plus AwakeningMaster | `ExRequestClassChange` 0x167 (`network/clientpackets/classchange/ExRequestClassChange.java`) |
| Gate | Quest completion | Target in `getNextClasses()`. Level ≥18 for 1st→2nd, ≥38 for 2nd→3rd, ≥76 for 3rd→4th tier |
| Alarm | — | `ExRequestClassChangeVerifying` 0x168. The 1st change needs one of the 11 race tutorial quests (Q10009…Q10144); the 2nd needs level 40; the 3rd needs 76. It sends `ExClassChangeSetAlarm`. `ai/others/{SecondClassChange,ThirdClassChange}.java` push it on level-up and login |
| Rewards | Quest rewards | Item packs hard-coded per class in `ExRequestClassChange` (Aden weapon, Moon set, gift box 93496/93497). The 3rd change also upgrades the elemental spirits and sets Assassination points to 1 |
| Re-class | none | `ExClassChange` 0x2CB → `OnPlayerClassChangeRequest` → `ai/others/ClassChange/PlayerClassChange.java` (coupon 103209, peace zone, skill extraction) and `handlers/items/ClassChangeCoupon.java` |
| ClassMaster | — | `dist/game/config/ClassMaster.xml` ships `classChangeEnabled="false"`. Custom, off |
| Village master | S: `VillageMaster.java` 301 lines, no subclass | Interlude-style `VillageMaster.java` (1,355 lines) plus 6 race subclasses |
| Subclass / dual / awakening / abilities | Partly ported (`R/game_loop/character/subclass.rs:45,408`) | **Dead by default.** `MaxSubclass = 0` (`dist/game/config/Player.ini:407`) and the subclass button is commented out (`html/villagemaster/30109.htm:4`). There is no Raina and no `ability/` or `awakening/` packet dir. Noble status comes only from custom code or admin |

### 1.4 Level cap, experience, templates and creation
| Item | Rust / S | E |
|---|---|---|
| `dist/game/data/stats/players/experience.xml` | maxLevel 110, maxPetLevel 110, 111 rows | **99/99**, 100 rows. **Every row differs** (lvl 20: 835,862 → 8,359; lvl 40: 8,342,182 → 227,379; lvl 85: 5.43e9 → 2.72e9). Each row has a `trainingRate` |
| `MaximumPlayerLevel` | 110 | 99 (`Player.ini:402`) |
| `ExperienceData.java` | — | only `byte`→`int`; no logic change |
| Templates (`stats/players/templates`) | 155: 1st–4rthClass, Ertheia, BalthusKnights | 147: StartingClass, 1st–3rdClass, Kamael, DeathKnight, Sylph, Vanguard, Assassin, HighElf, Warg, BloodRose, Samurai. **No `baseLUC`/`baseCHA`**. 99 `lvlUpgainData` levels. Lower base stats (Human Fighter STR 88 → 40). New spawn points (Samurai at 148746,214133) |
| `initialEquipment.xml` | 13 bases | 22 bases (0, 10, 18, 25, 31, 38, 44, 49, 53, 192, 196, 200, 204, 208, 217, 221, 225, 236, 240, 247, 251, 260). Contents changed |
| `initialShortcuts.xml` | — | +236, +251, −183 |
| `CharacterCreate.java` | Race from the client (0–6), Ertheia female-only | **The client race int is ignored**; the race comes from the template, which must be `level()==0`. Face 0–4; hair 0–8 male, 0–11 female; per-line gender rules (lines 135–350); 8 new `AllowedPlayerRaces.ini` flags |
| `NewCharacter.java` | 13 | 10 classic bases, with 192 replacing 123/124 (lines 41–50) |

### 1.5 Rust touchpoints
| R location | Today | For E |
|---|---|---|
| `enums.rs:24–50` (+ test 524–541) | Race 0–25 | + UNK_26–29, SYLPH=30, HIGH_ELF=31 |
| `model/class_names.rs:29–33, 35–200` | `MAGE_CLASS_IDS` and a name table up to 189 | Rebuild from E's 147 entries (the mage list gains 236–239) |
| `data/player_template.rs:24–38, 108` | `CREATABLE_CLASSES` = 13 S bases | The 22 E bases; race comes from the class |
| `game_loop/client/lobby.rs:58, 113–133` | S face/hair/race/gender checks | E rules plus 8 allow flags (`config/custom_misc.rs:98`) |
| `data/experience.rs:39` | `DIST_PLAYER_MAXIMUM_LEVEL = 111` | 100 |
| `config/character.rs:780, 1105, 1256` | `MaxSubclass` 5, `MaximumPlayerLevel` 90 (defaults) | 0 / 99 |
| `SIXTH_CLASS_GROUP` users: `network/enter_world.rs:388`, `game_loop/stats/basic_property.rs:71`, `game_loop/space/sayune.rs:56,128` | awakened checks | The category is gone; remove the checks (Sayune also leaves, §4.3) |
| `scripts/{q10331,q10360,q10338,q10751–3,third_class_transfer_quest,awakening_master,harnak_underground_ruins}.rs` | S8 class chain | Obsolete. They use removed categories and `ERTHEIA=6` (`awakening_master.rs:59`) |
| `game_loop/character/subclass.rs:408` `set_class_id` | quest-driven | Reuse it for the 0x167 handler |
| — | — | New: `getNextClasses`, packets 0x167/0x168/0x2CB, the alarm listeners, the reward table, `canUseEquipment` rules and 5 point pools |

**Effort: 8–12 dev-days** (skill trees and UserInfo wire excluded).

## 2. Stats and formulas (S0 → E)

### 2.1 `Stat` enum (`mechanics/stats/Stat.java`)
- **Counts:** S0 186, E 241, Rust 127 variants (`R/model/stats.rs:73`).
- **Removed:** `STAT_CHA`, `STAT_LUC` (with `BaseStat` CHA/LUC) and `DRAGON_WEAPON_DEFENCE`. Rust has all three (`stats.rs:27–28, 280`).
- **Added: 58.** Only `ADD_MAX_PHYSICAL_SKILL_CRITICAL_RATE` is drift; the rest are Essence-only.
  - **Combat:**
    - `SOULSHOT_RESISTANCE`, `SPIRITSHOT_RESISTANCE`
    - `AREA_OF_EFFECT_DAMAGE_MODIFY`/`_DEFENCE`/`_DEFENCE_ADD`
    - `DEFENCE_PHYSICAL_SKILL_CRITICAL_RATE`/`_ADD`
    - `ACCURACY_BONUS`
    - `ARMOR_BONUS_{PHYSICAL,MAGICAL}_DEFENCE`
    - `WEAPON_BONUS_{PHYSICAL,MAGIC}_ATTACK` (+`_MULTIPIER`, sic)
    - `STATIC_SPEED`, `STATIC_{PHYSICAL,MAGICAL}_ATTACK_SPEED`
    - `MAGIC_ATTACK_BY_PHYSICAL_ATTACK`, `MAGIC_CRITICAL_RATE_BY_CRITICAL_RATE`
    - 12 `ELEMENTAL_SPIRIT_*`
    - `WEAPON_ATTACK_ANGLE_BONUS`, `IGNORE_REDUCE_DAMAGE`, `REFLECT_DEBUFF_RATE`
    - `{,SHIELD_}DEFENCE_IGNORE_REMOVAL(_ADD)`, `CHARGING_SKILL_POWER`
  - **Economy:**
    - `ACTIVE_BONUS_EXP`, `BONUS_EXP_{BUFFS,PASSIVES,PET}`, `VITALITY_SKILLS`
    - `LAMP_BONUS_EXP`, `LAMP_BONUS_BUFFS_COUNT`, `MAGIC_LAMP_EXP_RATE`
    - `BONUS_DROP_RATE_LCOIN`, `RESURRECTION_FEE_MODIFIER`
    - `ADDITIONAL_POTION_{HP,MP,CP}_PER`, `ELIXIR_USAGE_LIMIT`, `FEED_MODIFY`, `BEAST_POINTS_ADD`
    - `HENNA_SLOTS_AVAILABLE`, `ARTIFACT_SLOTS`, `COMBAT_POWER`
- **No new finalizer class.**
- **`TraitType`** adds `PISTOLS`, `ANOMALY`, `SUPPRESSION`, `IMPRISON`, `FEAR`, `SILENCE` and `INFECTION`.

### 2.2 Finalizers (`mechanics/stats/finalizers/`) and `IStatFunction`
Unchanged: Attribute, MpVampiricChance, PCriticalRate, PRange, RandomDamage, Regen{CP,HP,MP}, ShieldDefence(Rate), VampiricChance.

| Finalizer | S0 (what Rust has) | E |
|---|---|---|
| MaxHp/MaxCp/MaxMp | `base·CON(MEN)·CHA` | `base·CON` / `base·MEN`. The dragon-weapon HP-limit lift is removed |
| PAttack | `(base+ench)·STR·lvlMod·CHA` | `((base + WEAPON_BONUS_PATK)·mul(WEAPON_BONUS_PATK_MULTIPIER) + ench)·STR·lvlMod`. The weapon terms apply only with a weapon |
| MAttack | `base·(INT·lvlMod·CHA)^2.2072` | `((base + WB_MATK)·mul(WB_MATK_MUL))·(INT·lvlMod)^2.2072 + (mul(MAGIC_ATTACK_BY_PHYSICAL_ATTACK) − 1)·pAtk` |
| PDef/MDef | `…·CHA` | No CHA. Each armor or jewel slot adds `ARMOR_BONUS_*_DEFENCE/5` |
| PAtkSpd/MAtkSpd/Speed | `·DEX·CHA` / `·WIT·CHA` | Returns `STATIC_*` early when > 0. No CHA |
| MCritRate | `base·WIT·10` | `+ (mul(MAGIC_CRITICAL_RATE_BY_CRITICAL_RATE) − 1)·critHit` |
| PSkillCritRate | `base·STR`, cap `MaxPSkillCritRate` | `base·STR·10`, cap `MAX_PSKILLCRIT_RATE + ADD_MAX_PHYSICAL_SKILL_CRITICAL_RATE` |
| PAccuracy | `√DEX·5 + lvl + steps(>69…>97) + weapon + gloves` | `weaponPlusBase + gloves + ACCURACY_BONUS`. **The DEX and level terms are gone**; Essence gives accuracy through skills |
| MAccuracy | `… + √WIT·3 + lvl·2` | `weaponPlusBase + gloves + ACCURACY_BONUS` |
| PEvasion/MEvasion | DEX/WIT and level formula | `weaponPlusBase + helm` |
| ShotsBonus | `1 + ench·0.7/100` | per grade per enchant level /100: D/C 0.4, B 0.7, A 1.4, S 1.6. The Iss exception is gone |
| BaseStat | template + set + henna | `+ PlayerVariables.STAT_{STR..WIT}` (the `ExSetStatusBonus` points) |

**Enchant tables** (`IStatFunction`) are rewritten. The R and blessed arms are gone, which makes `calcEnchantBodyPart` dead on Essence gear (it is gated on `CrystalType.R`). `e` is the enchant level and `x = max(0, e−3)`.
- **P.Def:** S `7e+14x`; A `4e+5x`; else `e+3x`.
- **M.Def** (new separate table): S `5e+10x`; A `3e+4x`.
- **M.Atk:** S `10e+20x`; A `6e+12x + frost·18·max(0,e−7)`; B/C/D `3e+3x`.
- **P.Atk:** S bow/2H/1H `31/19/15·e + 62/38/30·x`; A `16/12/10·e + 32/24/20·x + frost·k`; B/C/D `8/5/4·e + 8/5/4·x`.
- **Immortality weapons** are flat (P.Atk 128/96/80, M.Atk 55/50 per level).
- `frost` = 1 for Frost Lord weapons (ids 95725–95737, 96751–96763) at +8 and above, else 0.

**Data:** `dist/game/data/stats/statBonus.xml` is new (no CHA/LUC, every value changed: STR 40 goes 0.716 → 1.2, STR 80 goes 1.216 → 2.91). `enchantHPBonus.xml` has new tiers.

### 2.3 `Formulas.java` (E `mechanics/stats/Formulas.java` vs S0 `model/stats/Formulas.java`)
| Method | S0 | E | Origin |
|---|---|---|---|
| `calcAutoAttackDamage` | `ss = (blessed ? 2.15 : 2) + SB/100` | `(blessed ? **4** : 2) + SB/100 − tgt.SOULSHOT_RESISTANCE/100` (Formulas.java:1459–1464) | E |
| `calcMagicDam` | `4 or 2 + SB/100` | `4 or 2 + (SB/100 − tgt.SPIRITSHOT_RESISTANCE(default **1**)/100)` | E |
| `calcMagicDam`, AoE | — | when the skill is negative with `affectLimit > 0`: `dmg *= max(mul(AOE_MODIFY) − AOE_DEFENCE, 0.01); dmg −= AOE_DEFENCE_ADD` | E |
| `calcManaDam` / `calcSpiritshotBonus` | `2 + SB/100` | `− SPIRITSHOT_RESISTANCE/100` | E |
| `calcCrit`, magic | `min(rate,320)`, `clamp(final·bal, 30, MAX)` | both × `(baseRate/100 + 1)` | drift |
| `calcCrit`, physical skill | `rate·statBonus` | `((rate − DEF_PSKILL_CRIT_ADD)·statBonus)·(1 − min(0.8, DEF_PSKILL_CRIT − 1))` | E |
| `calcEffectSuccess` | `activateRate == −1 or > 99` lands before the trait check | lands only when `traitMod > 0` | drift |
| `calcEffectAbnormalTime` | mastery ×2 | non-static skills: `time = time·target.getMultipliedAbnormalTime(id) + getAddedAbnormalTime(id)`, then mastery | E |
| `calcCancelSuccess` (new) | — | `rate + (casterLvl − tgtLvl)·2 + RESIST_DISPEL_BUFF(1) > Rnd(100)` | drift |
| PvP trait bonus | `max(0.05, dragonDef·(1 + pvpAtk − pvpDef))` | `max(0.05, 1 + pvpAtk − pvpDef)` | E |
| `calcSpiritElementalCrit` (new) | — | `min(spiritCrit·10, 380) > Rnd(1000)` | E |
| `calcSpiritElementalDamage` (new) | — | see below | E |
| Physical skill, blow, shield, attack cancel, regen, reuse/cast time, fall, attribute | — | unchanged apart from `Math.clamp` and SM ids | — |

**`calcSpiritElementalDamage`.** It runs on every non-reflected player hit, after the PvE-taken multipliers (`E/entity/actor/Creature.java:5311–5313`).
- Attack: `atk = spiritAtk − tgt.spiritDef(type) + Rnd(−2,6)`.
- PvP: `clamp((atk·1.3 + base·0.03·atk)/ln(max(atk,5)), 0, 2295)`. A crit multiplies by `1 + (Rnd(13,20) + cd)/100`.
- PvE:
  - Start from `|atk·0.8|`, multiplied by 1.3 when the spirit type is superior to the target's, 1 when they match, else 1.1.
  - `bonus` is 1.3 when superior, else 1.1.
  - A crit adds `|(40 + (9.2 + atk·0.048)·cd)·bonus + Rnd(−10,30)|`.
  - The result is `(dmg + base)·bonus / ln(20 + base + dmg)`.

### 2.4 Exp, SP, vitality (Sayha's Grace)
| Item | S0 | E |
|---|---|---|
| `PlayerStat.MAX_VITALITY_POINTS` | 140,000 | **3,500,000** (`PlayerStat.java:72`) |
| `getVitalityExpBonus` | `points>0 ? getMul(VITALITY_EXP_RATE, RateVitalityExpMultiplier) : 1` | `points>0 ? getValue(VITALITY_EXP_RATE, rate)`, else `LimitedSayhaGraceEndTime > now ? RateLimitedSayhaGraceExpMultiplier : 1` |
| `Attackable.calculateExpAndSp` | `|diff| < 11`; level 85+ penalty ladder ×0.97…0.03 | `charLvl − mobLvl > 14` gives 0, otherwise the full share |
| `Attackable.getVitalityPoints` | `lvl<85 ? exp/1000·gap : exp/consume·gap`, min 1 | `max((int)(exp/consume·max(gap,1)), lvl<40 ? 5 : 100)` |
| Kill hook | consume vitality | skipped while `SayhaGraceSupportEndTime > now`. Also feeds Magic Lamp exp, clan hunting points, Hunt Pass and achievement-box points (party path too) |
| Fishing | rod multipliers (`FishingData`) | ×1.5 with skill 21484 |
| `getExpBonusMultiplier` | `1 + (vit−1) + BONUS_EXP/100` | same; 268 `ExpModify` and 240 `SpModify` skill uses now feed it. `BonusExpType` {VITALITY, BUFFS, PASSIVE} goes to `ExUserBoostStat` |
| Rates.ini | `RateVitalityExpMultiplier=2`, `MonsterExpMaxLevelDifference=11` | `=3`, `+RateLimitedSayhaGraceExpMultiplier=2`, the level-difference key is gone, `VitalityMaxItemsAllowed` 999 → 0 |

### 2.5 CreatureStat / PlayableStat / PlayerStat
- **Types:** level `byte`→`int`, and `getMaxHp`/`getMaxRecoverableHp` return `long`. Rust holds max HP as `i32` (`R/model/max_vitals.rs:17`).
- **Cast range** is `castRange + MAGIC_ATTACK_RANGE`, no longer `getValue(MAGIC_ATTACK_RANGE, castRange)`.
- **`recalculateStats`** pumps `DelayedPumpHolder` effects last, treats Guardian like a summon, and keeps armor P./M.Def type maps that send `ExUserInfoAdd{P,M}Defend` when they change.
- **`PlayableStat`:** the attack angle adds `WEAPON_ATTACK_ANGLE_BONUS`, and level-up gives clan reputation once per new level.
- **`PlayerStat`:** spirit getters and `getArtifactSlots`. Teleport-skill reuse gets +20–60 s at Einhasad Overseeing level 6–10.

### 2.6 Rust touchpoints
| Change | R site |
|---|---|
| Drop CHA/LUC/DragonWeaponDefence; add about 30 combat stats | `model/stats.rs:27–28, 73, 280, 638`; `data/stat_bonus.rs:104` |
| CHA out of the finalizers | `model/player_stats.rs:310, 364, 371, 380, 394, 416, 422`; `model/max_vitals.rs:39–50, 120` |
| Accuracy/evasion rewrite | `model/player_stats.rs:492–516` (and `hi_level_step`) |
| STATIC_*, weapon/armor bonus, mAtkByPAtk, mCritByPCrit, PSkillCrit ×10 | `model/player_stats.rs`, `model/stat_finalize.rs` |
| Enchant tables, ShotsBonus by grade | `model/enchant_bonus.rs:24–130, 238–247, 277–280` |
| Blessed SS 4, shot resistances, AoE | `model/formulas/physical.rs:238`, `model/formulas/magic.rs:44–100` |
| Crit changes | `model/formulas/magic.rs:258–279`, `model/formulas/physical.rs:270` |
| `traitMod > 0` before the auto-land | `model/formulas/land_rate.rs:110–124` |
| PvP dragon defence removed | `game_loop/skills/effects/traits.rs:300–312` |
| Abnormal-time mul/add | `game_loop/skills/effects/mod.rs:228` |
| Exp gap > 14 cutoff. Rust's current table matches neither revision | `model/formulas/progression.rs:7–19`; `game_loop/combat/death/rewards.rs:269, 358` |
| Vitality 3.5M, Sayha limited/support, floor 5/100 | `model/mod.rs:52`; `config/rates.rs:231`; `game_loop/character/vitality.rs:60–80, 224–240` |

**Effort: about 10 dev-days**, including 2.5 for re-baselining:
- **`crates/tools/tests/formula_parity.rs`:** about 11 of its 25 tests.
- **Unit tests:** all of `enchant_bonus.rs` and `progression.rs`, about 6 vitality tests and about 6 physical/magic tests.
- **Hand-checked numbers:** `e2e_create` STATS (3, 52, 599) and `user_info_packet`.
- **Total:** about 30 goldens, each re-derived from Java, not from Rust output.

## 3. Skills

### 3.1 Effect handlers (`handlers/EffectMasterHandler.java` registrations)
| Set | Count |
|---|---|
| S0 / S / E | 381 / 383 / **460** |
| Rust registry: the `match xml_name` arms in `R/data/skill_data/build/{aggro,control,damage,dispel,gathering,stats,summoning,support,ticks,traits,triggers,utility}.rs` plus `EFFECT_REGISTRY` (`data/skill_data/mod.rs:69`). Unknown names go to `SkillGaps` (`build/effect.rs:179`) | **228** |
| E added vs S0 / removed | **+91 / −12** (no renames this time) |
| E names Rust lacks | **234** (the 91 new plus 143 of Salvation backlog) |
| E XML effect declarations Rust would drop | 4,319 of 26,489 (16%) across 168 names. Most are Salvation backlog: `StatUp` 908, `ReplaceSkillBySkill` 381, `ExpModify` 268, `RealDamageResist` 250, `SpModify` 240, `TriggerSkillBySkillDamage` 222, `ShotsBonus` 127, `SummonAgathion` 103 |

- **Removed in E (none is used by E XML):** `AirBind`, `CreateCommonItem`, `CreateItem`, `CrystalGradeModify`, `Crystallize`, `DispelCaster`, `DragonWeaponDefence`, `FlipBlock`, `LimitSkill`, `Recovery`, `RemoveEquipPenalty` and `TrackLimitedSkill`.
- **Dead Rust arms:** `DragonWeaponDefence` and `Recovery`.

| New in E, by theme (uses in E XML) | Names |
|---|---|
| Class-resource points (11) | `Modify{Death,Light,Wolf,Beast,Assassination}Points(Max)`, `ModifyCraftPoints` 15, `ModifyMagicLampPoints` 2 |
| Triggers (13) | `TriggerSkillByCombatPower` 63, `TriggerSkillByStat` 62, `TriggerSkillByDualRange` 34, `ComboSkill` 30, `CombatPower` 21, `CallSkillOnEnemyDeath` 5, `TriggerSkillBy{MaxHp,TargetType,TripleRange}`, `CallSkillBy{EnemyRace,Kill}`, `TriggerHealPercentBySkill`, `ReuseSkillIdByDamage` |
| Stat bonuses (≈35, mostly plain stat mods) | `DefencePhysicalSkillCriticalRate` 87, `AreaOfEffectDamageDefence` 67, `StatAddForMp` 33, `AdditionalPhysicalDamage` 28, `{Soul,Spirit}shotResistance` 15+15, `AreaOfEffectDamageModify` 15, `WeaponBonus*` 19, `ArmorBonus*` 11, `SkillBonusRange` 9, `StatAddForStat` 9, `*DefenceIgnoreRemoval` 10, `Static*`, `Exceeding*AttackSpeed`, `AccuracyBonus`, `MagicalAttackByPhysicalAttack`, `MagicCriticalRateByCriticalRate`, `TwoHandedStance`, `ChargingSkillPower`, `BlockFrontalRangedDamage`, `AdditionalPotion{Hp,Mp,Cp}Per` |
| Elemental spirit (3) | `ElementalSpiritAttack` 16, `ElementalSpiritDefense` 4, `SpiritExpModify` 7 |
| Sayha / VIP / economy (12) | `AddHuntingTime` 31, `MagicLampExpRate` 17, `SayhaGraceSupport` 14, `VipUp` 6, `ResurrectionFeeModifier` 6, `TeleportToTeleportLocation` 3, `BonusDropRateLCoin`, `ElixirUsageLimit`, `NewHennaSlot`, `ArtifactSlot`, `GiveHonorCoins`, `PartyHuntingBonusXp` |
| Pets / summons / guardians (11) | `AssistOwnerCast` 86, `ExpModifyPet` 5, `AssistOwnerAttack` 4, `SummonGuardian` 4, `UnsummonGuardiansOnExit` 3, `GivePetXp` 3, `FeedModify`, `SummonShadow`, `ShadowBlast`, `ServitorShareSkills`, `UnsummonCubic` |
| Control / misc (7) | `DispelBySkillId` 36, `BlockRush`, `PullToTarget`, `DisarmShield`, `PhysicalDamageByTargets`, `DamageEnabledByClass`, `AbnormalTimeChangeBySkillId` |

**Shared handlers whose behaviour changes.** 120 shared handler files differ; the ones that matter are below.

| Handler (normalized diff lines) | Change in E | Rust site |
|---|---|---|
| `PhysicalDamage` 52, `EnergyDamage` 38 | P.Def ignore through `DEFENCE_IGNORE_REMOVAL[_ADD]`, shield ignore through `SHIELD_DEFENCE_IGNORE_REMOVAL[_ADD]`; `repeatCount`/`chanceToRepeat`; SS resistance; the AoE modifiers | `build/damage.rs:163`, `game_loop/combat` |
| `MagicalDamage` 43 | `abnormalType`/`abnormalModifier`, repeat | `build/damage.rs` |
| `PhysicalSoulDamage` 49, `MagicalSoulDamage` 22, `SoulBlow` 12, `FocusSouls`/`SoulEating` 8 | Souls split into LIGHT/SHADOW (`SoulType`), two spends, new SM. **`Skill.soulMaxConsumeCount` is gone**: E reads `lightSoulMaxConsume`/`shadowSoulMaxConsume` (`mechanics/skill/Skill.java:356–357`). No E skill XML sets them, though 9 files still carry the dead `soulMaxConsumeCount`. Rust reads that at `build/mod.rs:273`, so Rust would spend souls where E spends none | `game_loop/skills/effects/souls` |
| `CallSkill` 66 | `targetCheckSkillId/Level`, `isAffectedBySkillId`, `isNotAffectedBySkillId`, `checkAbnormalType` | `build/triggers.rs` |
| `TriggerSkillByDamageDealt` 50 | `renewDuration`, `onlyMagicSkill`, `onlyPhysicalSkill`; rolls only when chance < 100 | `skills::cast::trigger` |
| `TriggerSkillByMagicType` 12, `TriggerSkillByHpPercent` 36 | `allowBadSkills`/`allowGoodSkills`; `is(Not)AffectedBySkillId` | same |
| `KnockBack` 83 | per-class Heavy Hit table removed; `chance` param | `build/control.rs` |
| `AbsorbDamage` 28 | `hits` (breaks after N), `casterHpMod` | — |
| `ReplaceSkillBySkill` 118 | enchant carry-over (`SkillEnchantData.addReplacedSkillEnchant`); any playable; MODE_CHANGE/Kamael transforms | unported (381 uses) |
| `SummonNpc` 105 | `summonOnTarget`, `skills`/`skillDelay` | `build/summoning.rs` |
| `DispelBySlot` 15, `DispelByCategory` 30 | `STAT_SKILL*`/`POWER_STAT` treated as one slot group | `build/dispel.rs` |
| `Heal`, `Hp` | `POTION_MASTERY` multiplier; crit M.Atk keys on S80/S84 | `model/formulas/heal.rs` |
| `Escape` 19 | blocked for prisoners; Training Zone instance 228 | — |
| `Root`, `Mute`, `BlockActions`, `PhysicalMute`, `Distrust`, `Hide`, `DispelAll` | raid immunity → `canStart`; cancel-return | **drift** (already in S) |

### 3.2 Conditions, targets, scopes, enums
| Set | S0 → E | Notes / Rust |
|---|---|---|
| Skill conditions | 122 → 130. +`{Assassination,Beast,Death,Light,Wolf}Points`, `CanTakeFort`, `CanUseHuntingTimeIncreaseItem`, `HasVitalityPoints`, `OpHasRecallCreature`; −`OpNotInEvent` | Rust 85 arms (`data/skill_data/mod.rs:1090`); lacks 45 of E's. `TargetRace` takes a list; `RemainHpPer` gets SUMMON; `SoulSaved` gets a `type` |
| TargetType | 21 → 24: +`PET` (23 uses), `TARGET_OR_SELF` (18), `RECALL_CREATURE` (1) | Rust 21 (`build/mod.rs:394`) |
| AffectScope | 21 → 21 | **Rust bug:** it matches `BALAKAS_SCOPE` (`build/mod.rs:173`) while S and E use `VALAKAS_SCOPE` (3 uses in E) |
| AffectObject | 12 → 12 | Rust lacks `NOE` (0 uses) |
| AbnormalType | 550 → 707 (+216/−59) | Adds `ELEMENTAL_*`, `SAYHA_GRACE`, `KAMAEL_TRANSFORM`, `POWER_STAT`, `PROVOKE`, `IMPRISON`, `MAGIC_LAMP_RATE`, … Removes the `ARCHER/WIZARD/SUMMON_BUFF1-4` and SAYHA jewel families. Client ids: 324 → 302 non-`-1`; the 11 `SYNERGY_*` become `-1`. Rust keeps the type as a `String` (`model/skill/mod.rs:178`), but the id table (`model/skill/abnormal.rs:252`, 309 rows) is tested against **interlude_classic** (`abnormal.rs:592`), not S. Regenerate it from E |
| AbnormalVisualEffect | 234 → 1,305 names | **Additive.** The 227 shared names keep their ids; 7 renames at the same id. Max id 10176 still fits `i16`. Rust's table (`abnormal.rs:17`) has 206 names, and 249 of the 319 that E skills use are missing |
| CommonSkill | 42 → 80 (+48/−10) | The 32 shared ids are unchanged. +`POTION_MASTERY`, `*_INCREASE_BONUS_1-3`, `FLAG_*`, the 4 lamps, `TELEPORT`/`MY_TELEPORT`, `ABILITY_OF_LIGHT/DARKNESS`. −`SHILENS_BREATH`, `LUCKY_CLOVER`, the child/frog/native transforms |
| EffectFlag / EffectType / TraitType | 38→40 / 41→43 / 64→71 | +`BLOCK_RUSH`, `REFLECT_DEBUFF`; +`DUAL_RANGE` (SkillCaster short-circuits on it), `VITALITY_POINT_UP`; +7 traits (§2.1) |

### 3.3 Skill model
| Item | Finding |
|---|---|
| Skill XML | E has 373 files with 23,058 `<skill>`; S0 has 249 with 21,300. **Only 5,982 skill ids are shared**, so this is effectively a new datapack |
| Sub-levels | The parser is unchanged (`data/xml/SkillData.java`, 36-line diff). E uses sub-levels **1001–1003** (enchant stars, 4,390 attrs); S used the 1001–1020/2001–2020/3001–3020 routes. Rust already keys `(id, level, sub)` (`data/skill_data/mod.rs:526`, `model/skill/mod.rs:293`) |
| Star skill enchant (new) | `data/xml/SkillEnchantData.java` (159 lines) and `SkillEnchantData.xml`: 117 skills, 5 stars, `expMax` 900,000, 1M adena fee, chances 70/50/30/10/5, charge items per star. Charge exp is kept in `PlayerVariables SKILL_ENCHANT_STAR_<n>`. Packets `newskillenchant/RequestExSkillEnchant{Info,Charge}`, `ExSkillEnchantInfo`, `RequestExSpExtract*`. `RequestExEnchantSkill` uses `getChanceEnchantMap` (sub − 1000) |
| `Skill.java` fields | +`lightSoulMaxConsume`, `shadowSoulMaxConsume`, `alternateAllySkillId`, `alternateEnemySkillId` (Player resolves these, `Player.java:9941`); −`soulMaxConsumeCount` |
| AmmunitionSkillList (new) | Arrows, bolts and elemental orbs carry passives. They are added on equip and removed by `removeAmmunitionSkills` (`Player.java:6930–6971`) |
| SkillCaster | 1,309 → 1,517 lines. `TIME_DISTORTION` adds 30 s reuse; per-class `SKILL_REUSE_MULTIPLIERS`; the `MAGIC_ATTACK_RANGE` bonus; the `DUAL_RANGE` short-circuit; light/shadow spend; raid heal/buff block configs |
| Skill trees (`stats/players/skillTrees`) | 163 files (28,370 `<skill>`) → 154 (20,375). Kept: 147 class trees plus fishing, GM, hero, noble, pledge, subPledge. **Gone:** ability, alchemy, awakeningSave, collect, dualClass, race, revelation, subClass, transfer and transform trees. `SkillTreeData` drops the awaken/race/revelation logic, and `cleanSkillUponAwakening` becomes `cleanSkillUponChangeClass` |

**Effort: about 36 dev-days Essence-specific.**
- Stat-style effects 3.
- New triggers 4.
- Damage-handler drift 2.
- Light/shadow souls 2.
- Param drift 3.
- Class-resource points 3.
- Dispel/rush/pull/guardian/assist 4.
- Economy hooks 2.
- Conditions 2.
- Targets and VALAKAS 1.
- Enum regeneration 1.5.
- Star enchant 4.
- Ammunition 1.
- Skill trees 2.
- SkillCaster 2.
- Plus 10–15 days if the 143-name Salvation backlog is to close (`StatUp` alone has 908 uses).

## 4. Player and world systems

### 4.1 What EnterWorld forces
These are **ungated** in E `network/clientpackets/EnterWorld.java` (EW), so they decide what is "core":
- `ExEnchantChallengePointInfo` (EW:480)
- `ExConnectedTimeAndGettableReward` and `ExOneDayReceiveRewardList` (EW:744–745)
- `restoreAutoShortcuts`/`restoreAutoSettings` (EW:753–754)
- `ExItemAnnounceSetting` (EW:759)
- `ExVitalityEffectInfo` (EW:800)
- spirits at level 40+ (EW:824)
- 7× `ExCollectionInfo` plus `ExCollectionActiveEvent` (EW:830–835)
- `ExSubjugationSidebar` (EW:837)
- `ItemDeletionInfo` (EW:846)
- the world-exchange sell alarm (EW:873)

Whether the client hangs without them is unverified (it needs a live 542 client). They are UI-state packets, so an empty stub is a safe first step.

### 4.2 Systems Essence adds or changes
Size in dev-days. The LOC is non-network Java; c/s is the number of client/server packet files in `network/{client,server}packets/<dir>`.

| System | Java evidence | Core? | DB (`dist/sql/game`) | Rust today | Size |
|---|---|---|---|---|---|
| **Auto-play / auto-use** (native panel) | `taskmanagers/AutoUseTaskManager` (803 lines; S 613), `AutoPlayTaskManager` (462); `autoplay/` 2c/3s, opcodes 0x173/0x179. Config is now in `General.ini` | CORE (EW:753) | shortcuts, variables | Loops yes, packets no: `game_loop/automation/play.rs:1–7` ("no packets"), `use_items.rs`, `potions.rs`, the voiced `.play` | M 3–4 |
| Vitality / Sayha | `PlayerStat`, `ExVitalityEffectInfo` | CORE | `vitality_points` | Yes: `game_loop/character/vitality.rs`, `network/enter_world.rs:610` | S 1 (numbers, §2.4) |
| **Pets, Essence model** | `PetAcquireList`, `PetTypeData`, `PetExtractData`, `PetEvolveHolder`; `pet/` 10c/11s (2.5k LOC); `Pet.java` 229-line diff | CORE (`PetSummonInfo`/`ExPetInfo`) | `pet_evolves`, `pet_skills`, `pets` | Old model, `game_loop/servitor/*` (3.8k LOC); `servitor/evolve.rs` is NPC evolution | L 6–8 |
| Teleport list / shared teleport | `TeleportListData`, `RaidTeleportListData`, `SharedTeleportManager`; `teleports/` 9c/5s | CORE (`ExRequestTeleport`) | variables | No | M 3 |
| New quests | `NewQuestData`, `script/newquestdata/*` (577 LOC); `quest/` 8c/6s | CORE (Essence questing) | `character_quests` | No | M 5 (engine only) |
| Daily missions + MissionLevel | `DailyMissionData`, 14 handlers in `scripts/handlers/dailymissions`, `MissionLevel` (519); `dailymission/` 6c/3s | CORE (EW:744) | `character_daily_rewards` | No (`game_loop/upkeep/daily_tasks.rs:7–9`) | M 5 |
| Collections | `CollectionData`, `PlayerCollectionData` (691); `collection/` 8c/11s | CORE (EW:830) | `collections`, `collection_favorites` | No | M 4 |
| Subjugation (purge) | `SubjugationData`, `SubjugationGacha`, `PurgeRankingManager`; `subjugation/` 4c/5s | CORE (EW:837) | `character_purge` | No | M 3–4 |
| Enchant challenge points | `EnchantChallengePointData`, `ChallengePoint` (583) | CORE (EW:480) | `enchant_challenge_points(_recharges)` | No | M 3 |
| Elemental spirits | `ElementalSpiritData` plus holders (1.1k); `elementalspirits/` 9c/13s | CORE from level 40 | `character_spirits` | No | L 5–6 (+ §2.3 damage) |
| Timed hunting zones | `TimedHuntingZoneData`, `zone/type/TimedHuntingZone`, `instances/TimedHunting`; 15 zones | CORE (the Essence levelling path) | variables | No | M 4 |
| Limit shop (L-Coin shop and craft) | `LimitShop{,Craft,Clan}Data` (1.2k); `limitshop/` 3c/4s | CORE (replaces the html shops) | variables, `account_gsdata` | No | M 4 |
| Henna potential | `HennaPatternPotentialData`, `HennaCombinationData`, `entity/item/henna/*`; `newhenna/` 10c/9s | CORE-ish (`HennaInfo` changes shape) | `character_potens` | Salvation henna (`game_loop/character/henna.rs`) | M 4 |
| World exchange | `WorldExchangeManager` (1.1k); `worldexchange/` 7c/8s | CORE-ish (alarm ungated; on) | `world_exchange_items` | No (`commerce/item_auction.rs` is a different system) | L 5–6 |
| Relics | 15 files (1.75k); `relics/` 14c/17s | optional, **on** | `relics`, `relic_collections` | No | L 7–8 |
| Aden laboratory | `AdenLaboratoryManager` (1.3k); `adenlab/` 11c/13s | optional, **on** (EW:425) | `aden_laboratory` | No | L 6 |
| Random craft | `RandomCraftData`, `PlayerRandomCraft` (900); 5c/6s | optional, **on** | `character_random_craft` | No | M 3 |
| Achievement box | holders (748); `steadybox/` 4c, `achievementbox/` 4s | optional, **on** (EW:820) | `achievement_box` | No | M 3 |
| Prison | `mechanics/prison/*` (749), `PrisonZone`; 2c/4s | optional, **on** | `prisoners` | GM jail only (`game_loop/moderation/punishment.rs:3–22`) | M 3 |
| Orc fortress | `OrcFortressConfig`, script `ai/others/OrcFortress` | optional, **on** | — | No | S 1–2 |
| Ranking | `RankManager`, `RankingPowerManager` (1.7k); `ranking/` 14c/14s | optional | `character_ranking_history` | No (`network/server_packets/clan.rs:266`) | M 4–5 |
| Damage meter | `DamageMeterManager` (1.0k) | optional | — | No | M 3 |
| Hunt pass | `HuntPassData`, `HuntPass` (528); 5c/3s | optional, off | `huntpass` | No | M 3 |
| VIP | `mechanics/vip/*`, `VipData` (500); 2c/2s | optional, off | `account_gsdata` | No | S 2 |
| Magic lamp | `MagicLampManager` (542); 2c/2s | optional, off | variables | No | S 1–2 |
| Training camp | `TrainingHolder`; 1c/2s (also in S) | optional, off | variables | No | S 1–2 |
| Attendance | `AttendanceRewardData`; 3c/5s (also in S) | optional, off | `account_gsdata` | No | S 2 |
| Captcha | `CaptchaManager` (131; S 523), `mechanics/captcha/*` | optional, off | — | No | S 1–2 |
| Store / revenge history | `PrivateStoreHistoryManager`, `RevengeHistoryManager` | optional | `item_transaction_history`, `character_revenge_history` | No | S 2 each |
| Clan reward (pledge bonus) **back** | `ClanRewardData`, `ClanRewardType` {MEMBERS_ONLINE, HUNTING_MONSTERS}; `pledgebonus/` 3c/4s; `config/ClanReward.xml` | optional | `clan_variables` | Removed in S9 (`config/general.rs:440–443`) | S 2 |
| Mable game, gacha, Balok, cross events, etc. | `MableGameData`, `managers/events/*`, `BattleWithBalokManager` | optional | `mable_game`, `character_gacha_history` | No | S each |
| Character styles / client settings | `CharacterStylesData`; `characterstyle/`, `settings/` | `ExItemAnnounceSetting` is CORE | variables | No | S 2 |

**Totals.** CORE is about 50–60 days over 14 systems, plus about 5 days of EnterWorld stubs. OPTIONAL is about 50–60 days, about 30 of them for systems the dist ships switched on.

### 4.3 What happens to Salvation features Rust already has
| Rust feature | In E | Action |
|---|---|---|
| Ensoul (S10 parts 1–2, multisell) | Kept (`data/xml/EnsoulData`, `ensoul/` 2c/4s, `stats/ensoul/*`) | Keep; re-check the data and packets |
| Agathions (37-slot paperdoll, S5) | Kept (`AgathionData`; EW re-equips at 853–857) | Keep. Check E's `Inventory` (447-line diff) for slot layout changes in the protocol appendix |
| Recipe model (`RecipeHolder`, `game_loop/commerce/crafting.rs:14`) | **Reverted** to Interlude's `RecipeList` plus `RecipeManager` (`managers/RecipeManager.java`); `RecipeHolder` is a single ingredient line again. `AltGameCreation*`/`CraftMasterwork*` keys are back | Restore the `interlude`-branch model (`model/player_load.rs:482` still names `RecipeList`) |
| Race village masters (deleted in S9) | **Back**, plus subclass code (config-dead) | Restore the village-master verbs from `interlude`; subclass stays off |
| Classic clan reward / hunting points (S9) | **Back** | Re-add (§4.2) |
| Clan level by `ClanLevelData` | Kept, but `Feature.ini` regains `ClanLevel6–10Cost/Requirement` and `LevelUp*ReputationScore` (24 keys) | Check which one E's `Clan.java` (496-line diff) actually uses before porting |
| Clan mastery, clan shop, development points (S10 plan) | **Gone** | Drop from the plan |
| Clan contribution | Kept; `pledgeV3/` replaces `pledgeV2`, plus `pledgedonation/` | Retarget the S10 pledge-V2 work at V3 |
| Dual class, awakening, ability points, noble level (S8) | Vestigial or absent (no `isAwakened`, no `ability/`/`awakening/` dirs) | Remove the S8 chain (§1.5); drop `AbilityMaxPoints` reads |
| Sayune zones (S7) | Only `SIXTH_CLASS_GROUP` could jump, and that group is gone | Inert; verify the zone data and delete it if absent |
| Soul handling (S7 slice B) | Souls split into light/shadow (§3.1) | Rework |
| CHA/LUC (S5/S6) | Removed everywhere | Delete |
| Auto-play (`config/auto_play.rs`, `.play` voiced) | Native packets; Salvation's `voiced/AutoPlay.java` is gone, `voiced/AutoPotion.java` is kept | Keep the loops, replace the front end |
| Monster book, CoC, UC, Balthus, Krateis, Block Checker, Alchemy | Gone (only `RequestAlchemySkillList` survives) | Never ported in Rust; drop the TODO notes (`daily_tasks.rs:7–9`) |

## 5. Config

E has 1,531 keys in 76 .ini files; S has 1,470. Rust reads 730 key literals through `PropertiesParser::get_*` (585 call sites in `R/config/*.rs`). Keys built with `format!` (`FloodProtector{stem}*`, `IntervalOf{name}Spawn`, `PvpAmount{i}`) are not in that count.

### 5.1 Files
| Change | Files (`dist/game/config/`) |
|---|---|
| New in E | `AchievementBox`, `AdenLaboratory`, `GameAssistant` (1 key: html window), `HuntPass`, `MagicLamp`, `OrcFortress`, `Prison`, `RandomCraft`, `RelicSystem`, `WorldExchange`; `Custom/{ClientUiFeatures,Timeline,VipSystem,Rebirth}.ini`; `ClanReward.xml` |
| Gone in E | `BalthusKnights`, `CeremonyOfChaos`, `GraciaSeeds`, `UndergroundColiseum`, `Custom/AutoPlay.ini`, `ClanShop.xml` (`ClanReward.xml` is a different file, not its rename) |
| Rust-only, stay | `Dashboard`, `Logging`, `Monitor`, `Security` |
| Note | The repo's dist is older than S's working tree. S and E both have `BankingAutoConvert*`, `AccountWidePremium`, `DisableRaidBoss{Buff,Heal}FromPlayers`, `NpcSpeedsWithoutStatBonus`, `FlagPlayerOn*Attack`, `CraftingInCombat` |

### 5.2 Keys (E vs S)
| File | E/S keys | +/−/value | Notable |
|---|---|---|---|
| General | 138/126 | +17/−5/~7 | **The auto-play block moved here** (`GeneralConfig.java:338–350`); `EnableAutoPetPotion`, `AutoPlayAttackAction`, `PrivateStoreReview*`, `ShareLocationLcoinCost`, `Subjugation*`. `WorldChatMinLevel` 95→20; Manor, cursed weapons and item auction off |
| Player | 195/185 | +24/−14/~28 | **`MaximumPlayerLevel` 110→99**, `MaxSp` 5e10→1e8, `StartingVitalityPoints` 140000→35000, `MaxSubclass` 3→0, `AltPartyMaxMembers` 7→9, `BlowRateChanceLimit` 80→100, `DelevelMinimum` 85→9. Added: resurrect-by-payment (7), enchant announce (4), `AltGameCreation*`, `CraftMasterwork*`. Removed: `Hardin*` (7), `ExpertisePenalty`, `DeathPenaltyChance`, `ShowIntroVideo`. `DaysBeforeJoinAClan` → `MinutesBeforeJoinAClan` (the unit changes) |
| Rates | 67/68 | +10/−11/~9 | **Renamed and remodelled:** `{DropItem,DropAdena}{Min,Max}LevelDifference` and `*MinLevelGapChance` → `*MaxLevelLowestDifference`. LCoin drop (5), `BlessingChance`, `RateLimitedSayhaGraceExpMultiplier`. `RateVitalityExpMultiplier` 2→3, `BossDropMinLevel` 85→40 |
| Feature | 107/79 | +32/−4 | Clan level 6–10 cost (10), `LevelUp*ReputationScore` (14), PK penalty (4); −`ClanContribution*` (4) |
| GrandBoss | 18/55 | +4/−41 | Every 90+ boss is gone, Valakas and Beleth too; +Zaken, +`Balok*` |
| Olympiad | 37/36 | ~9 | Rank points 60/50/45/40/30 → 200/80/50/30/15; Hero 30→300 |
| PVP / Siege | small | | `ReputationIncrease`/`MaxReputation` → 0; `SiegeLength` 120→60; `SiegeClanMinLevel` 5→3 |
| Server | | ~2 | `AllowedProtocolRevisions` 140→**542** |
| Custom | | | `AllowedPlayerRaces` +8 races, −Ertheia; PremiumSystem −3 premium-henna keys |

### 5.3 Rust loaders against E
| Loader | Breaks |
|---|---|
| `config/auto_play.rs` | Opens `Custom/AutoPlay.ini` (:11), which is gone. 7 keys moved to General.ini (`EnableAutoPlay` :80, `EnableAutoPotion` :46, `EnableAutoSkill` :82, `EnableAutoItem` :83, `ResumeAutoPlay` :84, `AssistLeader` :85, `IgnoredAutoPickItems` :89). 4 are gone (`AutoPlayPremium` :86, `DisabledSkillIds` :87, `DisabledItemIds` :88, `AutoPlayLoginMessage` :90). `ShortRange`/`LongRange` are hard-coded 600/1400 (`AutoPlayTaskManager.java:304`) |
| `config/auto_potions.rs` | Fine: `Custom/AutoPotions.ini` is unchanged. It now overlaps the native `EnableAutoPotion`; decide whether `.apon` stays |
| `config/rates.rs:300, 344–349` | The 7 level-gap drop keys are renamed and the model changes |
| `config/character.rs:1074, 1170` | `ExpertisePenalty` is gone; `DaysBeforeJoinAClan` → `MinutesBeforeJoinAClan` |
| `config/grand_boss.rs:98–99` | Valakas keys are gone |
| `config/community_board.rs:150` | `DelevelRemoveAbilities` is gone |
| `config/custom_misc.rs:85` | `AllowErtheia` is gone; 8 allow flags are new |

Each of these falls back to its default silently. 76 Rust-read keys keep their names but change default values (mostly Player, Rates and Olympiad). E keys that Rust does not read, in files it already loads: Feature 58, Player 33, Network 30, GrandBoss ~17, General 13, Rates 10.

New config classes, with Java key counts: AchievementBox 4, AdenLaboratory 6, GameAssistant 1, HuntPass 5, MagicLamp 3, OrcFortress 2, Prison 18, RandomCraft 4, RelicSystem 7, WorldExchange 11, VipSystem 4, ClientUiFeatures 2, Timeline 6. Under the port's "a parsed key needs a reader" rule, each class lands with its system, not up front.

## 6. Milestones and effort (engine only; protocol, datapack content and quests excluded)

| # | Milestone | Content | Depends on | Dev-days |
|---|---|---|---|---|
| E0 | Spec, datapack swap, config layout | E dist in; `AllowedProtocolRevisions` 542; General.ini auto-play keys; the Rates/Player/Feature renames; drop the 4 dead ini files; the default-value audit (76 keys) | protocol login | 3–4 |
| E1 | Classes, races, levels | 147-class table, Race 30/31, 22 creatable bases, create rules, cap 99 and the new exp table, templates without CHA/LUC, CategoryType 44 | E0 | 4–5 |
| E2 | Removals | S8 awakening/Ertheia/Balthus chain and SIXTH_CLASS checks, Sayune, CHA/LUC, DragonWeaponDefence, dual class/abilities, clan mastery/shop plan, Crystallize/CreateItem/LimitSkill effects | E1 | 3–4 |
| E3 | Stats and combat | 58 Stat keys, finalizers, statBonus, enchant/shot tables, Formulas deltas, exp gap and vitality 3.5M/Sayha, the ~30 goldens re-derived from Java | E1 | 10 |
| E4 | EnterWorld completeness | Stubs for the ungated packets of §4.1, so a 542 client can enter and idle | protocol | 5 |
| E5 | Class transfer | `ExRequestClassChange`/Verifying/`ExClassChange`, rewards, alarms, `canUseEquipment`, the 5 class-point pools | E1, E3 | 4–6 |
| E6 | Skills | Effect deltas (+91/−12), param drift, light/shadow souls, conditions/targets, `VALAKAS_SCOPE`, the regenerated enums, ammunition skills, skill trees, SkillCaster drift | E3 | 25–30 |
| E7 | Star skill enchant | `SkillEnchantData`, sub-levels 1001–1003, charge exp, packets | E6 | 4 |
| E8 | Core systems | Auto-play front end, Essence pets, teleport list, daily missions and mission level, collections, subjugation, enchant challenge points, timed hunting zones, limit shop, henna potential, spirits (with the §2.3 damage), world exchange, new-quest engine | E4, E6 | 50–60 |
| E9 | Restorations | `RecipeList` crafting model, race village masters, clan reward / hunting points, clan level config keys | E0 | 5–7 |
| E10 | Optional systems that ship switched on | Relics, Aden lab, random craft, achievement box, prison, orc fortress | E8 | 25–30 |
| E11 | Optional systems that ship off | Ranking, damage meter, hunt pass, VIP, magic lamp, training camp, attendance, captcha, store/revenge history, mable/gacha/events | E8 | 25–30 |
| — | Salvation backlog (optional) | The 143 effect names Rust never ported (`StatUp` 908 uses, `ReplaceSkillBySkill` 381, …) | E6 | 10–15 |

**Engine-core total (E0–E9): about 115–135 dev-days (23–27 weeks).** All optional systems add about 50–60 more. Compare 10–15 weeks for Salvation: the difference is the Essence client systems (E8), not the combat core.

**Order rationale.**
- E1–E3 change constants that everything reads.
- E4 makes a 542 client usable early.
- E5 is the only way to progress past level 18, so it must land before any levelling content.
- E8 comes before the optional systems because EnterWorld and the client UI assume these systems exist.

**Biggest risks.**
- The datapack shares only 5,982 skill ids, so every skill-driven test needs a new baseline.
- The skill trees are new.
- The CORE judgement in §4.1 is untested against a real 542 client.
