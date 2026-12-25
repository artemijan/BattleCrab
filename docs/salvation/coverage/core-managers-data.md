# Coverage census: core managers and data

Part: `java/org/l2jmobius/gameserver/managers/` (all, with `events/` and `games/`) and `java/org/l2jmobius/gameserver/data/` (`xml/`, `sql/`, `enums/`, `holders/` and the three top-level tables) of L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`. One of seven census parts. Date: 2026-12-23.

Method: every Java file listed with `git ls-tree` at `368d1d560b0` and its lines counted with `git show … | wc -l`. Status from the audit trail: `docs/salvation/parity-audit-*.md` (rounds 1–5), `docs/salvation/parity-checked.md`, the F-list and slices of `docs/PLAN_SALVATION.md`, `docs/SCOPE.md`; the port location from a grep of `crates/` for the Java class name (doc comments name their Java source). Port paths are under `crates/gameserver/src/` unless they say otherwise.

- **audited**: a parity-audit round compared it (or, for a loader, compared the data it loads).
- **partial**: an audit or an F-entry covered part of it (a method, a path, or only its consumer); the note says what is missing. An F-entry (a Java bug found and fixed while porting) counts here, not as a full audit.
- **ported, not audited**: the port has it; nothing compared it with Java after the port (a PLAN slice written from the Java source is not an audit).
- **not ported**: no port code. None in this part.
- **n/a**: not needed: off by this dist's config, dead code in Java, or architecturally not applicable.

Loaders are often marked partial because an audit of the feature compared what they feed, not the parse itself (attribute defaults, skipped rows, duplicate keys).

## Summary

| Status | Units | Java lines |
|---|---|---|
| audited | 45 | 12,812 |
| partial | 43 | 10,936 |
| ported, not audited | 56 | 16,343 |
| n/a | 18 | 2,692 |
| not ported | 0 | 0 |
| **total** | **162** | **42,783** |

Audited share, partial counted as half, n/a left out: **46.2% of units** (144 units) and **45.6% of lines** (40,091 lines).

By package (cells: units (lines)):

| Package | Units | Lines | audited | partial | ported, not audited | n/a |
|---|---|---|---|---|---|---|
| `managers/` | 45 | 15,236 | 11 (4,082) | 13 (5,311) | 17 (4,998) | 4 (845) |
| `managers/events/` | 2 | 158 | 0 (0) | 2 (158) | 0 (0) | 0 (0) |
| `managers/games/` | 4 | 2,363 | 0 (0) | 2 (911) | 2 (1,452) | 0 (0) |
| `data/` | 3 | 1,269 | 0 (0) | 0 (0) | 3 (1,269) | 0 (0) |
| `data/enums/` | 3 | 437 | 1 (70) | 1 (333) | 0 (0) | 1 (34) |
| `data/holders/` | 30 | 3,177 | 9 (957) | 7 (902) | 10 (1,048) | 4 (270) |
| `data/sql/` | 10 | 3,072 | 3 (925) | 4 (882) | 2 (848) | 1 (417) |
| `data/xml/` | 65 | 17,071 | 21 (6,778) | 14 (2,439) | 22 (6,728) | 8 (1,126) |

## Full table

### `managers/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| AirShipManager.java | 347 | audited | `game_loop/space/clan_airships.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §3: matching; F55 stands) |
| AntiFeedManager.java | 327 | audited | `game_loop/client/lobby.rs`, `game_loop/events/tvt.rs`, `config/dualbox.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §11; Left: `AntiFeedManager.check` and the per-IP registries unported, `AntiFeedEnable = False` and every dualbox cap 0 on this dist) |
| BalthusKnightManager.java | 121 | audited | `scripts/ai/others/balthus_knights/balthus_npcs.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §5: matching; Left: removeDragonWeapons has no Java caller) |
| BoatManager.java | 198 | audited | `game_loop/space/boats.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §3: broadcast radius fixed; Left: J Rune dock lock / busy wait not ported) |
| CaptchaManager.java | 522 | ported, not audited | `game_loop/moderation/captcha/` | off on this dist (`Custom/Captcha.ini`); PLAN line ~3050 |
| CastleManager.java | 287 | audited | `model/castle.rs`, `game_loop/combat/pvp.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §1: offline circlet removal fixed; Left: truncated nearest-castle distance, concurrent siege dates (backlog)) |
| CastleManorManager.java | 928 | audited | `game_loop/manor/`, `data/manor_data.rs` | parity-audit-2026-12-23-round4-manor.md §1–4 |
| ClanEntryManager.java | 480 | audited | `game_loop/clans/recruit.rs`, `db/queries/clans.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §6: boot delete of orphan recruit rows fixed) |
| ClanHallAuctionManager.java | 146 | audited | `game_loop/clans/hall_auction.rs` | parity-audit-2026-12-22-round2.md (chat/friends/clan halls) §3 Auction |
| CoupleManager.java | 153 | n/a | — | Wedding: `Custom/Wedding.ini` off; PLAN D7 / "Stay out" |
| CursedWeaponsManager.java | 389 | audited | `game_loop/items/cursed_weapon.rs`, `data/cursed_weapon_data.rs`, `game_loop/admin/cursed_weapons.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §7): saveData, activate kill tally, glow level, second-weapon endOfLife fixed; drop gating/protection left |
| CustomMailManager.java | 143 | audited | `game_loop/mail/custom.rs`, `config/custom_misc.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §8: offline shops receive, one instance per non-stackable count; disabled on this dist) |
| DailyResetManager.java | 610 | audited | `game_loop/upkeep/daily_tasks.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §12: boot catch-up and the 30-minute Olympiad save fixed; Left: UTC clock (backlog)) |
| DatabaseIdManager.java | 294 | audited | `db/commands/mod.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §9: cleanup order, offline-play tables, the reference resets, `cleanTimestamps`; Left: wedding rows, id reuse) |
| DatabaseSpawnManager.java | 656 | audited | `game_loop/npc/bosses/boss_respawn.rs` | round11 world-data §2 (respawn from death, decay skip, window floor); admin add/delete spawn not reached |
| DuelManager.java | 246 | audited | `game_loop/combat/duel.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §11: ExDuelUpdateUserInfo on status updates fixed; Left: MP-only updates also sent) |
| FakePlayerChatManager.java | 205 | n/a | game_loop/npc/fake_player.rs, data/fake_player_data.rs | fake players off (`FakePlayers.ini`); ported behind `EnableFakePlayers`, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| FortManager.java | 176 | audited | `model/fort.rs`, `world.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §1: matching) |
| FortSiegeManager.java | 363 | audited | `data/fort_data.rs`, `game_loop/fort/` | parity-audit-2026-12-23-round3.md (sieges) — fortress registration, combat flags; F260 |
| GlobalVariablesManager.java | 136 | audited | `game_loop/upkeep/global_vars.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §10: matching) |
| GraciaSeedsManager.java | 248 | audited | `scripts/ai/others/energy_seeds.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §5: matching; F235 stands) |
| GrandBossManager.java | 280 | audited | `game_loop/npc/bosses/grand_boss.rs` | parity-audit-2026-12-23-round5-bosses-a.md §0 |
| HandysBlockCheckerManager.java | 385 | audited | `game_loop/events/block_checker.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §6: matching; F49–F53 stand) |
| IdManager.java | 205 | audited | `db/mod.rs`, `db/boot.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §9: next-id seed covers clans, ground items, mail; Left: freed-id reuse, monotonic counter kept) |
| InstanceManager.java | 792 | audited | `game_loop/space/instances.rs`, `data/instance_data.rs` | round1 C "Instances" (runtime); round11 world-data §6 (XML template parser, instance door HP quirk kept as J) |
| ItemAuctionManager.java | 169 | audited | `model/item_auction.rs`, `game_loop/items/item_auction.rs` | parity-audit-2026-12-23-round4-auction.md §2–5 |
| ItemCommissionManager.java | 566 | audited | `game_loop/commerce/commission.rs` | parity-audit-2026-12-23-round4-auction.md §1; F113, F115 |
| ItemManager.java | 253 | audited | `game_loop/character/inventory.rs`, `game_loop/items/ground_items.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §7): drop protection merged with owner, quest-script drops, pet rows left |
| ItemsOnGroundManager.java | 261 | audited | `game_loop/items/ground_items.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §7): fresh ids on restore, recycle step fixed |
| MailManager.java | 303 | audited | `game_loop/mail/` | parity-audit-2026-12-22.md B "Mail"; parity-checked "Economy" |
| MatchingRoomManager.java | 183 | audited | `game_loop/party/rooms.rs`, `model/matching_room.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §10: matching (F-fixes kept)) |
| MentorManager.java | 284 | audited | `model/mentoring.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §9: matching; Left: mentee list order) |
| PcCafePointsManager.java | 157 | ported, not audited | `game_loop/character/pc_cafe.rs` | PC Café off by config (SCOPE.md) though ported |
| PetitionManager.java | 460 | audited | `game_loop/moderation/petition.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §2: visible GM, 800-char answer, GM pages, missing responder) |
| PrecautionaryRestartManager.java | 200 | n/a | — | `PrecautionaryRestartEnabled = False`; keys carried only (config/server.rs) |
| PremiumManager.java | 238 | audited | `game_loop/admin/premium.rs`, `db/queries/account.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §7: login drops an expired row, expiry task; disabled on this dist) |
| PunishmentManager.java | 203 | audited | `game_loop/moderation/punishment.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §3: ban access levels, one per type, expired rows skipped) |
| ScriptManager.java | 287 | n/a | — | runtime script loading is architecturally n/a (SCOPE.md); scripts compiled in, registry in game_loop/quests |
| SellBuffsManager.java | 519 | audited | `game_loop/commerce/sell_buffs.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §5: the three menus, buy order, title) |
| ServerRestartManager.java | 156 | audited | `game_loop/upkeep/restart.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §10: login notice; disabled on this dist) |
| SiegeGuardManager.java | 424 | audited | `data/castle_siege_guards.rs` | parity-audit-2026-12-23-round3.md §4 |
| SiegeManager.java | 335 | audited | `data/siege_data.rs`, `model/siege.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §2: siege skills compared; Left: AttackerRespawn not read (0 on dist)) |
| WalkingManager.java | 519 | audited | `game_loop/npc/walkers.rs`, `data/route_data.rs` | round11 world-data §5 (start, 3000 teleport, conveyor, route-finished per lap, arrival chat) |
| ZoneBuildManager.java | 215 | audited | `game_loop/admin/zone_build.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §10: matching; F162 stands) |
| ZoneManager.java | 867 | partial | `data/zone_data.rs`, `game_loop/space/zones.rs` | round11 world-data §4 (file loading, `enabled="false"`, krateis/ctf/ssq loaded); `territory_war_hq.xml` HQ zones left; zone types are other census parts |

### `managers/events/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| EventDropManager.java | 109 | audited | `game_loop/events/long_time_event.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §9: event-drop auto-loot fixed; Left: last attacker not tracked) |
| EventShrineManager.java | 49 | audited | `game_loop/events/long_time_event.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §9: matching; F262 stands) |

### `managers/games/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| BlockCheckerManager.java | 814 | audited | `game_loop/events/block_checker.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §6: matching; Left: the carrying girl does not respawn) |
| KrateisCubeManager.java | 542 | audited | `game_loop/events/krateis_cube.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §7: matching; F263 stands) |
| MonsterRaceManager.java | 638 | audited | `game_loop/activities/monster_race.rs`, `model/monster_race.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §8: winning lane, system messages, start sounds fixed; Left: history stores lanes not indexes) |
| UndergroundColiseumManager.java | 369 | audited | `game_loop/events/underground_coliseum.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §7: matching; F264 stands) |

### `data/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| BotReportTable.java | 634 | audited | `game_loop/moderation/bot_report.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §1: zone and Olympiad gates, starting exp, cooldown minutes) |
| SchemeBufferTable.java | 485 | audited | `data/scheme_buffer.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §4: highest priced level; Left: the custom `SchemeBuffer` NPC, not spawned on this dist) |
| SpawnTable.java | 150 | audited | `data/spawn_data.rs`, `world.rs` | round11 world-data (matching; removeSpawn notify quirk inert) |

### `data/enums/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| CategoryType.java | 333 | audited, round 8 | `data/category_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| CrystallizationType.java | 70 | audited | `data/item_crystallization.rs` | round2 (crafting/augment/attributes) "Compared and found matching": crystallize |
| StatType.java | 34 | n/a | — | unused in Java (no reference outside its own file) |

### `data/holders/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| AccessLevel.java | 217 | audited | `data/admin_data.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §0: matching) |
| AccessRight.java | 119 | audited | `data/admin_data.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §0: matching) |
| ActionDataHolder.java | 73 | audited | `data/action_data.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §0: matching) |
| ArmorSet.java | 189 | audited, round 8 | `data/armor_set_data.rs`, `game_loop/items/armor_sets.rs` | parity-audit-2026-12-23-round8-templates.md |
| ClanMasteryHolder.java | 93 | audited | `data/clan_mastery_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §7: matching) |
| ClanShopProductHolder.java | 70 | audited | `data/clan_shop_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §7: matching) |
| CrystallizationDataHolder.java | 47 | audited | `data/item_crystallization.rs` | round2 crystallize (`ItemCrystallizationData` template scaling) |
| ElementalItemHolder.java | 63 | audited | `data/elemental_attribute_data.rs` | round2 §3 Attributes |
| EnchantSkillHolder.java | 87 | audited | `game_loop/skills/enchant.rs` | round2 (skill learning/enchant) §2 |
| FakePlayerChatHolder.java | 64 | n/a | data/fake_player_data.rs | fake players off; ported, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| InstanceReenterTimeHolder.java | 64 | audited | `data/instance_data.rs` | round1 C "Instances" (re-entry lockout) |
| LuckyGameDataHolder.java | 104 | n/a | — | Lucky Game off by config (SCOPE.md) |
| MonsterBookCardHolder.java | 69 | audited | `data/monster_book.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching) |
| MonsterBookRewardHolder.java | 60 | audited | `data/monster_book.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching) |
| MultisellEntryHolder.java | 71 | audited | `data/multisell_data.rs` | round1 B "NPC shops" (multisell) |
| MultisellListHolder.java | 105 | audited | `data/multisell_data.rs` | round1 B "NPC shops" (multisell, list with no `<npcs>`) |
| NpcRoutesHolder.java | 72 | audited | `data/route_data.rs` | round11 world-data (matching) |
| PetData.java | 274 | audited | `data/pet_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §1: hungry_limit/load defaults fixed) |
| PetLevelData.java | 231 | audited | `data/pet_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §1: fractional exp rows, float bases fixed; slowFly/fastFly unread (no reader)) |
| PreparedMultisellListHolder.java | 118 | audited | `data/multisell_data.rs`, `game_loop/commerce/multisell.rs` | round1 B multisell (enchant carry-over, product enchant) |
| PunishmentHolder.java | 107 | audited | `model/punishment.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §3) |
| RangeAbilityPointsHolder.java | 58 | n/a | — | unused in Java |
| RangeChanceHolder.java | 58 | audited | `data/enchant_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §3) |
| RecipeHolder.java | 344 | audited | `data/recipe_data.rs`, `game_loop/commerce/crafting.rs` | round2 (crafting/augment) §1 Crafting |
| SayuneEntry.java | 101 | audited | `data/sayune_data.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §4: matching) |
| SellBuffHolder.java | 48 | audited | `game_loop/commerce/sell_buffs.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §5: matching) |
| SpawnHolder.java | 76 | audited | `scripts/ai/bosses/anakim_and_lilith.rs`, `scripts/ai/bosses/helios.rs` | round11 world-data (matching) |
| StringStringHolder.java | 46 | audited | `data/instance_data.rs` | round11 world-data (matching) |
| TrainingHolder.java | 105 | audited | `game_loop/character/training_camp.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching; F121 stands) |
| WarpedSpaceHolder.java | 44 | n/a | — | unused in Java |

### `data/sql/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| AnnouncementsTable.java | 171 | audited | `game_loop/upkeep/announcements.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §10: matching; F272 stands) |
| CharInfoTable.java | 500 | audited | `db/character.rs`, `world.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §4: matching) |
| CharSummonTable.java | 278 | audited | `game_loop/servitor/restore.rs` | round2 pets §1 (restore, save) |
| ClanTable.java | 553 | audited | `game_loop/clans/` | round1 C "Clan" (create, war); round2 clan halls 3.11 (destroyClan) |
| CrestTable.java | 218 | audited | `game_loop/clans/crests.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §5: boot clean-up (unused rows, unknown type, missing crest ids) fixed) |
| OfflinePlayTable.java | 417 | n/a | — | offline play off (`OfflinePlay.ini`); SCOPE.md |
| OfflineTraderTable.java | 630 | audited | `game_loop/commerce/offline_trade.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §6: buff shops stored and restored, restored shops sit and wear the marker) |
| PartyMatchingHistoryTable.java | 114 | audited | `model/matching_room.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §10: matching (F125 kept)) |
| PetNameTable.java | 97 | audited | `game_loop/servitor/pet_name.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §3: case-insensitive name check fixed; Left: Unicode digit classes) |
| SummonEffectTable.java | 94 | audited | `model/components/summons.rs` | round2 pets §1.4 (buffs across unsummon) |

### `data/xml/`

| Java file | Lines | Status | Port | Audit ref / note |
|---|---|---|---|---|
| ActionData.java | 123 | audited | `data/action_data.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §0: summon `MagicSkillUse` action id) |
| AdminData.java | 338 | audited | `data/admin_data.rs` | round16 (parity-audit-2026-12-24-round16-admin-services.md §0: matching; F159 is the `//commands` handler) |
| AgathionData.java | 151 | audited | `data/agathion_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5) |
| AlchemyData.java | 135 | audited | `data/alchemy_data.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching; Left: category not kept, unread) |
| AppearanceItemData.java | 174 | audited | `data/appearance_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5): magic look preferred (J, fixed) |
| ArmorSetData.java | 224 | audited, round 8 | `data/armor_set_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| AttendanceRewardData.java | 108 | n/a | — | VIP attendance off by config (SCOPE.md) |
| BeautyShopData.java | 169 | audited | `data/beauty_shop.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching; F153 stands) |
| BuyListData.java | 184 | audited | `data/buy_list_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5): repeated item lines merged |
| CastleData.java | 153 | audited | `data/castle_siege_guards.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §1: matching) |
| CategoryData.java | 127 | audited, round 8 | `data/category_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| ClanHallData.java | 245 | audited | `data/clan_hall_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §8: name/type defaults fixed; Left: unknown door ids kept) |
| ClanLevelData.java | 124 | audited | `data/clan_level_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §7: matching) |
| ClanMasteryData.java | 140 | audited | `data/clan_mastery_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §7: matching) |
| ClanShopData.java | 112 | audited | `data/clan_shop_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §7: matching) |
| ClassListData.java | 110 | audited, round 8 | `data/class_list_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| CombinationItemsData.java | 136 | audited | `data/combination_items.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5) |
| CubicData.java | 153 | audited, round 8 | `data/cubic_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| DailyMissionData.java | 151 | audited | `data/daily_mission_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §13: matching) |
| DoorData.java | 296 | audited | `data/door_data.rs` | round11 world-data §3 (collision radius, isCheckCollision) |
| DynamicExpRateData.java | 128 | n/a | — | every row of `config/DynamicExpRates.xml` is 1/1, so Java's `_enabled` is false |
| ElementalAttributeData.java | 241 | audited | `data/elemental_attribute_data.rs` | round2 §3 Attributes ("ElementalAttributeData (20/5/6 …)") |
| EnchantItemData.java | 181 | audited | `data/enchant_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §3) |
| EnchantItemGroupsData.java | 263 | audited | `data/enchant_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §3) |
| EnchantItemHPBonusData.java | 117 | audited, round 8 | `data/enchant_hp_bonus.rs` | parity-audit-2026-12-23-round8-templates.md |
| EnchantItemOptionsData.java | 167 | audited | `data/enchant_item_options.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §3) |
| EnchantSkillGroupsData.java | 169 | audited | `data/enchant_skill_groups.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §2) |
| EnsoulData.java | 241 | audited | `data/ensoul_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5) |
| ExperienceData.java | 160 | audited, round 8 | `data/experience.rs` | parity-audit-2026-12-23-round8-templates.md |
| ExperienceLossData.java | 96 | audited, round 8 | `data/experience_loss_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| FakePlayerData.java | 125 | n/a | data/fake_player_data.rs, data/npc_data.rs | fake players off; the name map and its `CharacterCreate` / `RequestCharacterNameCreatable` refusals ported with `EnableFakePlayers`, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`); ids, talkable set and every other name lookup, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| FenceData.java | 317 | audited | `data/fence_data.rs`, `game_loop/space/fences.rs` | F267; round11 world-data (matching) |
| FishingData.java | 249 | audited | `data/fishing_data.rs` | round4 fishing "Compared and found matching": Fishing.xml parsing |
| HennaData.java | 191 | audited | `data/henna_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §2) |
| HitConditionBonusData.java | 167 | audited, round 8 | `data/hit_condition_bonus.rs` | parity-audit-2026-12-23-round8-templates.md |
| InitialEquipmentData.java | 98 | audited, round 8 | `data/initial_equipment.rs` | parity-audit-2026-12-23-round8-templates.md |
| InitialShortcutData.java | 329 | audited, round 8 | `data/initial_shortcut.rs` | parity-audit-2026-12-23-round8-templates.md |
| ItemCrystallizationData.java | 253 | audited | `data/item_crystallization.rs` | round2 crystallize |
| ItemData.java | 284 | audited, round 8 | `data/item_data/` | parity-audit-2026-12-23-round8-templates.md |
| KarmaLossData.java | 97 | audited, round 8 | `data/karma_loss_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| LuckyGameData.java | 136 | n/a | — | Lucky Game off by config |
| MapRegionData.java | 840 | audited | `data/map_region.rs` | round1 A "Resurrection and restart" (restart points); round2 chat 1.2 (locId) |
| MonsterBookData.java | 139 | audited | `data/monster_book.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §10: matching; F261 stands) |
| MultisellData.java | 330 | audited | `data/multisell_data.rs` | round1 B "NPC shops" (multisell) |
| NpcData.java | 979 | audited, round 8 | `data/npc_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| NpcNameLocalisationData.java | 139 | n/a | — | `MultiLangEnable = False` |
| OptionData.java | 193 | audited | `data/option_data.rs`, `game_loop/stats/options.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §4): passive skills granted; unmapped option effects left |
| PetDataTable.java | 250 | audited | `data/pet_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §1: matching) |
| PetSkillData.java | 237 | audited | `data/pet_skill_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §2: matching; Left: load-time skill-existence filter) |
| PlayerTemplateData.java | 241 | audited, round 8 | `data/player_template.rs` | parity-audit-2026-12-23-round8-templates.md |
| PrimeShopData.java | 164 | n/a | — | Prime Shop off by config |
| RecipeData.java | 178 | audited | `data/recipe_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5) |
| ResidenceFunctionsData.java | 125 | audited | `data/residence_function_data.rs` | round14 (parity-audit-2026-12-24-round14-pets-clans-daily.md §8: matching) |
| SayuneData.java | 119 | audited | `data/sayune_data.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §4: matching) |
| SecondaryAuthData.java | 167 | n/a | config/secondary_auth.rs | secondary password off by config; loader ported, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| SendMessageLocalisationData.java | 159 | n/a | — | `MultiLangEnable = False` |
| ShuttleData.java | 216 | audited | `data/shuttle_data.rs`, `game_loop/space/shuttles.rs` | round15 (parity-audit-2026-12-24-round15-residences-minigames-seasonal.md §3: matching; F266 stands) |
| SiegeScheduleData.java | 129 | audited | `data/siege_data.rs` | round3 §1 "lifecycle and schedule" |
| SkillData.java | 1406 | audited, round 8 | `data/skill_data/` | parity-audit-2026-12-23-round8-templates.md |
| SkillTreeData.java | 2096 | audited | `data/skill_tree.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §1): getAllAvailableSkills ported, noble removal cancels effects |
| SpawnData.java | 829 | audited | `data/spawn_data.rs` | round11 world-data §1 (territory spawn point geodata checks, centroid); admin XML writing not reached |
| StaticObjectData.java | 114 | audited | `data/static_object_data.rs` | round11 world-data (matching) |
| TeleporterData.java | 148 | audited | `data/teleporter_data.rs` | round13 (parity-audit-2026-12-23-round13-skill-trees-item-data.md §5): lists merged across files |
| TransformData.java | 247 | audited, round 8 | `data/transform_data.rs` | parity-audit-2026-12-23-round8-templates.md |
| VariationData.java | 264 | audited | `data/variation_data.rs` | round2 §2 Augmentation (fee lookup, option roll) |
## Suggested next audits

Every `ported, not audited` and `partial` unit of this part is in exactly one batch; `*` marks a unit that is partial now. "After" is this part's audited share once the batch and those before it are audited in full (units / lines, n/a left out; 37.5% / 36.8% when the table was made, 46.2% / 45.6% after round 13 audited batch 3). Batch 5 takes the part to 84%, batch 6 past 90%.

| # | Batch | Units | Java lines | After (units / lines) |
|---|---|---|---|---|
| 1 | Templates every fight reads | 18 | 5,357 | 49.0% / 49.4% |
| 2 | World: spawns, zones, doors, walkers, instances | 12 | 4,734 | 55.9% / 58.1% |
| 3 | Skill trees, enchanting, item systems (audited, round 13) | 18 | 5,433 | 64.6% / 66.9% |
| 4 | Pets, clans, social, daily reset (audited, round 14) | 21 | 4,784 | 73.6% / 74.4% |
| 5 | Residences, vehicles, minigames, seasonal systems (audited, round 15) | 24 | 5,884 | 84.0% / 84.2% |
| 6 | Admin, moderation, services, infrastructure (audited, round 16) | 22 | 5,841 | 98.6% / 98.3% |
| 7 | Off on this dist (only if the config is turned on) | 2 | 679 | 100.0% / 100.0% |

### 1. Templates every fight reads (18 units, 5,357 lines)

Loader rules for skills, NPCs, items and player templates: attribute defaults, skipped or merged rows, the skill level/sub-level expression evaluator, `<fakePlayer>`/`<lucky>`/`<shots>` NPC blocks, item `<conditions>` with `msgId`. Mostly not visible as a single bug, but every combat number rests on them.

Units: `SkillData` (1406), `NpcData` (979), `ItemData` (284), `PlayerTemplateData` (241), `ExperienceData*` (160), `ExperienceLossData` (96), `KarmaLossData` (97), `HitConditionBonusData` (167), `CategoryType*` (333), `CategoryData*` (127), `ClassListData` (110), `ArmorSetData` (224), `ArmorSet` (189), `EnchantItemHPBonusData` (117), `CubicData` (153), `TransformData` (247), `InitialEquipmentData` (98), `InitialShortcutData` (329)

### 2. World: spawns, zones, doors, walkers, instances (12 units, 4,734 lines)

What is in the world and where: spawn groups (`locations`, `minions`, `banned_territory`, `spawnByDefault`), raid respawn timing and storage, zone loading and lookups, door flags, walker routes, and the instance XML template parser (175 templates; the instance flow itself was audited in round 1).

Units: `SpawnData` (829), `SpawnTable` (150), `DatabaseSpawnManager` (656), `ZoneManager*` (867), `DoorData` (296), `WalkingManager*` (519), `NpcRoutesHolder` (72), `StaticObjectData` (114), `FenceData*` (317), `SpawnHolder` (76), `StringStringHolder` (46), `InstanceManager*` (792)

### 3. Skill trees, enchanting, item systems (18 units, 5,433 lines) — audited, round 13

Done: `parity-audit-2026-12-23-round13-skill-trees-item-data.md`.

Close the "partial" gaps round 1–2 left: skill-tree grants round 2 did not cover (`getAllAvailableSkills`, hero/noble/GM/residential), enchant route data, loader parses behind enchant, augment, crafting, buylists and teleporters, plus item create/destroy, saved ground items and cursed weapons.

Units: `SkillTreeData*` (2096), `EnchantSkillGroupsData*` (169), `HennaData*` (191), `EnchantItemData*` (181), `EnchantItemGroupsData*` (263), `RangeChanceHolder*` (58), `EnchantItemOptionsData` (167), `OptionData*` (193), `RecipeData*` (178), `BuyListData*` (184), `TeleporterData*` (148), `CombinationItemsData*` (136), `AgathionData` (151), `AppearanceItemData` (174), `EnsoulData` (241), `ItemManager` (253), `ItemsOnGroundManager` (261), `CursedWeaponsManager` (389)

### 4. Pets, clans, social, daily reset (21 units, 4,784 lines)

Pet templates and pet skills, offline name/id lookups, crests, the clan recruitment board, clan levels/mastery/shop, clan hall data and functions, mentoring, party rooms, duels and the 06:30 daily reset with its missions (PLAN notes known gaps there).

Units: `PetData*` (274), `PetLevelData*` (231), `PetDataTable*` (250), `PetSkillData` (237), `PetNameTable*` (97), `CharInfoTable*` (500), `CrestTable` (218), `ClanEntryManager` (480), `ClanLevelData` (124), `ClanMasteryData*` (140), `ClanMasteryHolder*` (93), `ClanShopData*` (112), `ClanShopProductHolder*` (70), `ClanHallData*` (245), `ResidenceFunctionsData*` (125), `MentorManager*` (284), `MatchingRoomManager` (183), `PartyMatchingHistoryTable*` (114), `DuelManager*` (246), `DailyResetManager*` (610), `DailyMissionData*` (151)

### 5. Residences, vehicles, minigames, seasonal systems (24 units, 5,884 lines)

Castle/fort registries and siege skills, vehicles (airships, ferries, lifts, Sayune), Gracia seeds and Balthus, the arena minigames (Block Checker, Krateis, Coliseum, Monster Race), the seasonal event frame, Monster Book, alchemy and the Beauty Shop. Mostly F-entries today; an audit would compare the whole manager.

Units: `CastleManager*` (287), `CastleData*` (153), `FortManager*` (176), `SiegeManager*` (335), `AirShipManager*` (347), `BoatManager` (198), `ShuttleData*` (216), `SayuneData` (119), `SayuneEntry` (101), `GraciaSeedsManager*` (248), `BalthusKnightManager` (121), `HandysBlockCheckerManager*` (385), `BlockCheckerManager` (814), `KrateisCubeManager*` (542), `UndergroundColiseumManager*` (369), `MonsterRaceManager` (638), `EventDropManager*` (109), `EventShrineManager*` (49), `TrainingHolder*` (105), `MonsterBookData*` (139), `MonsterBookCardHolder*` (69), `MonsterBookRewardHolder*` (60), `AlchemyData*` (135), `BeautyShopData*` (169)

### 6. Admin, moderation, services, infrastructure (22 units, 5,841 lines)

GM and moderation (access levels, admin command rights, bot reports, petitions, punishments), announcements, scheme buffer, sell buffs, offline trade, premium, custom mail, id management and restarts.

Units: `AdminData` (338), `AccessLevel` (217), `AccessRight` (119), `ActionData` (123), `ActionDataHolder` (73), `BotReportTable` (634), `PetitionManager` (460), `PunishmentManager` (203), `PunishmentHolder` (107), `AnnouncementsTable*` (171), `SchemeBufferTable` (485), `SellBuffsManager` (519), `SellBuffHolder` (48), `OfflineTraderTable` (630), `PremiumManager` (238), `CustomMailManager` (143), `GlobalVariablesManager` (136), `IdManager` (205), `DatabaseIdManager` (294), `ServerRestartManager` (156), `ZoneBuildManager*` (215), `AntiFeedManager` (327)

### 7. Off on this dist (only if the config is turned on) (2 units, 679 lines)

Ported but off on this dist; audit only if `Custom/Captcha.ini` or the PC Café is turned on.

Units: `CaptchaManager` (522), `PcCafePointsManager` (157)
