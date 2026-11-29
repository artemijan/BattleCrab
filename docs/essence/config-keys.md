# Essence config keys without a consumer

Part of [PLAN_ESSENCE.md](../PLAN_ESSENCE.md), E1. Each key below ships in the
Essence dist but has no Salvation counterpart, and the Rust port does not act
on it yet. Every entry names the milestone that owns its consumer. When a key
gets its consumer, delete its row.

The list was produced by comparing the dist's ini keys against Salvation's and
against the string literals in `crates/`, then checking each key's reader and
users in Essence Java. Keys that Rust reads through a `format!` pattern
(`IntervalOf{name}Spawn`, the flood protectors, the siege towers) count as
read.

## Read, but nothing acts on them yet

| File | Keys | Java users | Owner |
|---|---|---|---|
| `Custom/AllowedPlayerRaces.ini` | `AllowDeathKnight`, `AllowVanguard`, `AllowAssassin`, `AllowWarg`, `AllowBloodRose`, `AllowSamurai` | `CharacterCreate`, by category after the race `switch` | E3 |
| `General.ini` | `EnableAutoPetPotion` | `ExRequestActivateAutoShortcut`, `AutoUseTaskManager` | E9 (auto-play) |
| `General.ini` | `AutoPlayAttackAction` | `AutoPlayTaskManager` | E9 (auto-play) |

Until E9 replaces it, the auto-play loops still hang off Salvation's `.play`
voiced command. Essence has no such command, and `EnableAutoPlay` now ships
True.

## Not read

| File | Keys | Shipped | Java users | Owner |
|---|---|---|---|---|
| `AchievementBox.ini` | all 4 | on | achievement box | E10 |
| `AdenLaboratory.ini` | all 6 | on | Aden lab | E10 |
| `OrcFortress.ini` | all 2 | on | orc fortress | E10 |
| `Prison.ini` | all 19 | — | prison | E10 |
| `RandomCraft.ini` | all 4 | on | random craft | E10 |
| `RelicSystem.ini` | all 8 | on | relics | E10 |
| `WorldExchange.ini` | all 11 | on | world exchange | E9 |
| `HuntPass.ini` | all 5 | off | hunt pass | E11 |
| `MagicLamp.ini` | all 3 | off | magic lamp | E11 |
| `GameAssistant.ini` | `GameAssistantEnabled` | on | `ExOpenHtml` | E11 |
| `AttendanceRewards.ini` | `VipOnlyAttendanceRewards`, `AttendanceRewardsLoop`, `AttendanceRewardsMatchRealDays`, `AttendanceCycleStartDay`, `RewardLCoinCheck` | | attendance | E11 |
| `Custom/VipSystem.ini` | all 4 | off | VIP | E11 |
| `Custom/PremiumSystem.ini` | `AccountWidePremium`, `PcCafeOnlyVip` | | `PremiumManager`, `PcCafePointsManager` | E11 |
| `Custom/ClientUiFeatures.ini` | `ClientUiFeatureFlags`, `DamageMeterStopDelay` | | `EnterWorld`, `DamageMeterManager` | E11 (damage meter) |
| `Custom/Banking.ini` | `BankingAutoConvert`, `BankingAutoConvertAdenaLimit` | off | `custom/BankingAutoConvert` | E11 |
| `Custom/Rebirth.ini` | all 29 | off | `RebirthManager`, `Player` | E11 |
| `Custom/Timeline.ini` | all 6 | **on** | `GameServer`: a timeline HTTP service | E11; decide whether it stays Rust-side like the dashboard |
| `General.ini` | `PrivateStoreReviewLimit`, `PrivateStoreReviewCacheTime` | | `PrivateStoreHistoryManager` | E11 (store history) |
| `General.ini` | `SubjugationTopicHeader`, `SubjugationTopicBody` | | `PurgeRankingManager` | E9 (subjugation) |
| `General.ini` | `ShareLocationLcoinCost`, `TeleportShareLocationLcoinCost` | | `ExShowSharingLocationUi`, chat channels | E9 (shared teleport) |
| `General.ini` | `BlueTeamAbnormalEffect`, `RedTeamAbnormalEffect` | empty | event teams | E12 |
| `GrandBoss.ini` | `IntervalOfZakenSpawn`, `RandomOfZakenSpawn` | | Zaken's respawn window | E2 (grand-boss set) |
| `GrandBoss.ini` | `BalokTime`, `BalokPointsPerMonster` | | Balok event | E11 |
| `GrandBoss.ini` | `DisableRaidBossHealFromPlayers`, `DisableRaidBossBuffFromPlayers` | false | `SkillCaster` | E7 |
| `Feature.ini` | `LevelUp20And25ReputationScore` … `LevelUp91PlusReputationScore`, `LevelObtainedReputationScoreMultiplier` (15) | | `PlayableStat`: clan reputation on level-up | E8 (clan reward) |
| `Feature.ini` | `ClanWarKillMessage` | false | `ClanWar` | E8 |
| `Feature.ini` | `PkPenaltyList`, `PkPenaltyMinimumCount`, `PkPenaltyRestoreAdenaCost`, `PkPenaltyRestoreLCoinCost` | | `World` | E5 |
| `Feature.ini` | `GiranDayEffect`, `GiranNightEffect` | | `ai/areas/Giran/GiranZoneEffect` (`ExChangeClientEffectInfo`) | E12 |
| `Siege.ini` | `Relic` | Giran, Goddard | castle relic NPCs | E8 |
| `NPC.ini` | `NpcSpeedsWithoutStatBonus` | | `MAttackSpeedFinalizer` | E5 |
| `Olympiad.ini` | `OlympiadHideNames` | | `ExCharInfo`, `Player`, the stadium zone | E4 (`ExCharInfo`) |
| `PVP.ini` | `FlagPlayerOnRaidAttack`, `FlagPlayerOnChampionAttack`, `FlagPlayerOnSummonPetRaidChampionAttack` | | `Creature`, `SkillCaster` | E5 |
| `Player.ini` | `EnabledResurrectByPay`, `MaxFreeResurrectionsByDay`, `FirstResurrectItemID`, `FirstResurrectList`, `SecondResurrectItemID`, `SecondResurrectList` | on | `Die`, `RequestRestartPoint` | E4 (`Die` rewrite) |
| `Player.ini` | `MinimumArmorEnchantAnnounce`, `MinimumWeaponEnchantAnnounce`, `MaximumArmorEnchantAnnounce`, `MaximumWeaponEnchantAnnounce` | | `RequestEnchantItem`, `RequestBlessOptionEnchant` | E5 (enchant) |
| `Player.ini` | `TeleportWhilePlayerInCombat` | | `ExRequestTeleport`, `Quest` | E9 (teleport list) |
| `Player.ini` | `EnableFirstLoginBuffs` | | `CharacterCreate`, `FirstLoginBuffs` | E3 |
| `Player.ini` | `MaxNewbieBuffLevel` | | `NewbieGuide`, `SupportMagic` | E12 |
| `Player.ini` | `AltSubclassEverywhere` | | `VillageMaster` | none: subclass stays config-dead (E3) |
| `Rates.ini` | `RateLimitedSayhaGraceExpMultiplier` | | `PlayerStat` | E5 |
| `Rates.ini` | `LCoinDropEnable`, `LCoinDropChance`, `LCoinMinimumMonsterLevel`, `LCoinMinDropQuantity`, `LCoinMaxDropQuantity` | off | L-Coin drop | E9 (limit shop) |
| `Rates.ini` | `BlessingChance` | | `RequestBlessOptionEnchant` | E11 |

## Read by Essence Java, used by nothing

These need no consumer. Essence's `PlayerConfig`/`FeatureConfig` parse them
and nothing reads the result.

| File | Keys |
|---|---|
| `Player.ini` | `AbilityMaxPoints`, `AbilityPointsResetAdena` |
| `Feature.ini` | `ClanLevel6Cost` … `ClanLevel10Cost`, `ClanLevel6Requirement` … `ClanLevel10Requirement` |
