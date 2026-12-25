# Coverage census: core handlers, AI, task managers and the rest

Part: under `java/org/l2jmobius/gameserver/`, the packages `handler/`, `ai/`, `taskmanagers/`, `geoengine/`, `cache/`, `communitybbs/`, `scripting/`, `security/`, `ui/`, `util/`, `config/` and the classes directly in `gameserver/`; plus everything in `java/org/l2jmobius/` outside `gameserver/` (`commons/`, `log/`, `loginserver/`, `tools/`). Six other censuses cover the rest of the Java tree.

Method (2026-12-23): every Java file of the part was listed with `git ls-tree` at L2J_Mobius `368d1d560b0`, folder `L2J_Mobius_05.0_Salvation`, and its lines counted with `git show … | wc -l`. Each was then looked up in the port's audit trail (`docs/PLAN_SALVATION.md`, `docs/salvation/parity-checked.md`, every `docs/salvation/parity-audit-*.md`, `config-keys.md`, `protocol.md`, `engine.md`, `docs/SCOPE.md`) and its class name grepped across `crates/**/*.rs`. For config classes, the keys each class reads were matched against the string literals in the Rust sources. Nothing was built or run.

Statuses: **audited**: a parity audit compared it. **partial**: some of it was audited. **ported, not audited**: the port has it but no audit compared it. **not ported**: no port code. **n/a**: not needed by design. A "ported" verdict comes from a name or behaviour match in the code; it says nothing about correctness. Port paths are relative to `crates/gameserver/src/` unless they start with `crates/`.

Caveat on the `handler/` package: in Salvation the 35 files here are only the registries and their interfaces. The handlers themselves (`actions/`, `bypass/`, `chat/`, `items/`, `punishments/`, `dailymissions/`, `skill/` …) are datapack scripts under `dist/game/data/scripts/handlers/` and belong to another census.

## Summary

| Status | Units | Java lines |
|---|---:|---:|
| audited | 54 | 9157 |
| partial | 48 | 6531 |
| ported, not audited | 98 | 22947 |
| not ported | 1 | 169 |
| n/a | 132 | 20910 |
| **total** | **333** | **59714** |

Audited share, partial counted as half, n/a left out: **38.8% of units** and **32.0% of lines**.

By package (units / lines):

| Package | audited | partial | ported, not audited | not ported | n/a | % audited (units / lines) |
|---|---|---|---|---|---|---|
| gameserver (top-level classes) | — | 1 / 827 | 2 / 1135 | — | — | 17% / 21% |
| gameserver/ai | 1 / 82 | 3 / 2259 | 11 / 3707 | 1 / 169 | — | 16% / 19% |
| gameserver/cache | — | 1 / 207 | 1 / 131 | — | 1 / 46 | 25% / 31% |
| gameserver/communitybbs | — | — | — | — | 8 / 1455 | all n/a |
| gameserver/config | 44 / 5066 | — | — | — | 20 / 1685 | 100% / 100% |
| gameserver/geoengine | — | — | 15 / 3375 | — | — | 0% / 0% |
| gameserver/handler | 2 / 326 | 3 / 219 | 13 / 1185 | — | 17 / 678 | 19% / 25% |
| gameserver/scripting | 1 / 31 | — | — | — | 5 / 852 | 100% / 100% |
| gameserver/security | — | — | — | — | 1 / 284 | all n/a |
| gameserver/taskmanagers | — | 1 / 133 | 20 / 3410 | — | — | 2% / 2% |
| gameserver/ui | — | — | — | — | 4 / 1578 | all n/a |
| gameserver/util | — | — | 13 / 4707 | — | 5 / 846 | 0% / 0% |
| commons | 3 / 2119 | — | 3 / 1166 | — | 39 / 7260 | 50% / 65% |
| log | — | — | — | — | 26 / 1137 | all n/a |
| loginserver | 3 / 1533 | 39 / 2886 | 20 / 4131 | — | 2 / 433 | 36% / 35% |
| tools | — | — | — | — | 4 / 4656 | all n/a |

## Full table

### gameserver (top-level classes)

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/GameServer.java` | 543 | audited, round 15 | `main.rs`, `game_loop/boot.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §10. Left: boot order not compared manager by manager |
| `gameserver/LoginServerThread.java` | 827 | audited, round 15 | `loginlink.rs`, `loginlink/packets.rs`, `game_loop/net/session.rs`, `config/hexid.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §2. temp-ban/mail/change-password callers ported, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`). Left: setClientTracert |
| `gameserver/Shutdown.java` | 592 | audited, round 15 | `game_loop.rs` (`Shutdown`), `game_loop/upkeep/restart.rs`, `scheduler.rs` (`ServerShutdownTick`), `game_loop/admin/world_cmds.rs`, `game_loop/boot.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §1. Left: exit codes, precautionary restart, DB backup |

### gameserver/ai

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/ai/AbstractAI.java` | 774 | audited, round 7 | `game_loop/combat/intent.rs`, `game_loop/combat/intent/{ai_target,chase}.rs`, `game_loop/npc/ai/intentions.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/Action.java` | 84 | audited, round 7 | `game_loop/npc/ai/intentions.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/AirShipAI.java` | 172 | audited, round 15 | `game_loop/space/airships.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §4 |
| `gameserver/ai/AttackableAI.java` | 1599 | audited, round 7 | `game_loop/npc/ai/{think,hate,faction,perception,tactics,movement}.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/BoatAI.java` | 180 | audited, round 15 | `game_loop/space/boats.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §3. Left: boot heading (BoatManager), scripts' PlaySound |
| `gameserver/ai/CreatureAI.java` | 1369 | audited, round 7 | `game_loop/combat/intent.rs`, `game_loop/combat/intent/{ai_target,chase,interact}.rs`, `game_loop/character/sit_stand.rs`, `game_loop/npc/ai/` | parity-audit-2026-12-23-round7-monster-ai.md (the NPC side); parity-checked.md "Movement and actions" (arrival sit, ready-to-act deferral); player thinkCast/thinkPickUp/thinkInteract not reached |
| `gameserver/ai/DistrustAI.java` | 67 | audited, round 7 | `game_loop/npc/ai/think.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/DoorAI.java` | 169 | ported, round 7 | `game_loop/siege/doors.rs::call_defenders` (from `combat/intent/door.rs::apply_door_damage`) | `onActionAttacked`: visible `Defender`s within their clan-help range get 15 aggression on the attacker; the empty intention handlers need nothing; test `a_struck_door_calls_defenders_in_clan_help_range` |
| `gameserver/ai/DoppelgangerAI.java` | 286 | audited, round 10 | `game_loop/npc/doppelganger.rs`, `game_loop/npc/ai/follow.rs` | parity-audit-2026-12-23-round10-player-ai.md §4 (moveToPawn random point + MoveToLocation) |
| `gameserver/ai/FriendlyNpcAI.java` | 233 | audited, round 7 | `game_loop/npc/ai/friendly.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/Intention.java` | 54 | audited, round 7 | `game_loop/npc/ai/intentions.rs`, `game_loop/servitor/ai.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/ai/NextAction.java` | 82 | audited | `game_loop/character/sit_stand.rs`, `game_loop/combat/intent.rs` | parity-checked.md "Movement and actions": deferred skill/move/equip after a cast or attack (fixed 2026-12-22) |
| `gameserver/ai/PlayableAI.java` | 116 | audited, round 10 | `game_loop/combat/intent.rs`, `game_loop/combat/pvp.rs`, `game_loop/skills/cast/request.rs` | parity-audit-2026-12-23-round10-player-ai.md §1.1, §2.1 (cursed-weapon pair on attack and cast) |
| `gameserver/ai/PlayerAI.java` | 441 | audited, round 10 | `game_loop/combat/intent.rs`, `game_loop/combat/intent/interact.rs`, `game_loop/combat/target.rs`, `game_loop/combat/damage/npc_receive.rs` | parity-audit-2026-12-23-round10-player-ai.md §1-§3 (attack intention gates, thinkPickUp/thinkInteract disabled gate, queued-skill soulshot, servitors defend the owner); J kept: static-object arrival, second INTERACT click |
| `gameserver/ai/ShuttleAI.java` | 142 | audited, round 15 | `game_loop/space/shuttles.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §5 |
| `gameserver/ai/SummonAI.java` | 449 | audited, round 10 | `game_loop/servitor/ai.rs`, `game_loop/combat/damage.rs` | parity-audit-2026-12-23-round10-player-ai.md §3 (allServitorsDefend/defendAttack, follow range and 3000 give-up, _lastAttack matching); parity-audit-2026-12-22-round2.md pets §2 |

### gameserver/cache

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/cache/HtmCache.java` | 207 | audited, round 14 | `main.rs`, `config/general.rs`, `data/htm_cache.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §6; Left: a dangling `<!--` is dropped, `data/lang` encoding skip |
| `gameserver/cache/PaperdollCache.java` | 131 | audited, round 12 | `game_loop/items/armor_sets.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §4 (set stat sums, max set enchant: matching) |
| `gameserver/cache/RelationCache.java` | 46 | n/a | `game_loop/combat/pvp.rs:613` | packet de-dup cache; the port skips it on purpose (comment at the call site) |

### gameserver/communitybbs

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/communitybbs/BB/Forum.java` | 260 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/BB/Post.java` | 258 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/BB/Topic.java` | 151 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/Manager/BaseBBSManager.java` | 83 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/Manager/ForumsBBSManager.java` | 174 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/Manager/PostBBSManager.java` | 191 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/Manager/TopicBBSManager.java` | 311 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |
| `gameserver/communitybbs/TopicConstructorType.java` | 27 | n/a | — | old BBS forum tables (`forums`/`topic`/`posts`); `tools/tests/persistence_census.rs`: "this dist's board is the custom one"; no Salvation board handler reaches the Topic/Post managers (`community_board.rs:186`) |

### gameserver/config

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/config/AttendanceRewardsConfig.java` | 52 | n/a | — | VIP attendance off by config (SCOPE.md "Measured, and correctly out of scope"); no reader |
| `gameserver/config/AttributeSystemConfig.java` | 169 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/BalthusKnightsConfig.java` | 44 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/CeremonyOfChaosConfig.java` | 133 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/ConfigLoader.java` | 145 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; loader order; the audit dumped every class it loads |
| `gameserver/config/DevelopmentConfig.java` | 70 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `LogServerLoadTimes` unread |
| `gameserver/config/FeatureConfig.java` | 209 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `FestivalOfDarknessWin` unread |
| `gameserver/config/FloodProtectorConfig.java` | 111 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; keys built at run time; checked by hand |
| `gameserver/config/GeneralConfig.java` | 338 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `ExaltedForGlory/HonorItemMax` unread |
| `gameserver/config/GeoEngineConfig.java` | 67 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `AvoidObstructedPathNodes`, `PathnodePath` unread |
| `gameserver/config/GraciaSeedsConfig.java` | 44 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/GrandBossConfig.java` | 146 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/IdManagerConfig.java` | 52 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; BitSet sizing keys n/a (config-keys.md) |
| `gameserver/config/NpcConfig.java` | 191 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `DmgPenaltyForLvLDifferences`, `CritDmgPenaltyForLvLDifferences` unread |
| `gameserver/config/OlympiadConfig.java` | 200 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/PlayerConfig.java` | 541 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `EnableFameSystem`, `ShowEffectMessagesOnLogin`, `ShowIntroVideo` unread |
| `gameserver/config/PvpConfig.java` | 88 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `AnnounceGainakSiege` unread |
| `gameserver/config/RatesConfig.java` | 265 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/ServerConfig.java` | 548 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; HWID keys and `PrecautionaryRestart*` unread |
| `gameserver/config/TrainingCampConfig.java` | 54 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/UndergroundColiseumConfig.java` | 50 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/AllowedPlayerRacesConfig.java` | 54 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/AutoPlayConfig.java` | 97 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; `LongRange`/`ShortRange` unread (auto-play off on this dist) |
| `gameserver/config/custom/AutoPotionsConfig.java` | 82 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/BankingConfig.java` | 46 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/BossAnnouncementsConfig.java` | 75 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/CancelReturnConfig.java` | 50 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/CaptchaConfig.java` | 60 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/ChampionMonstersConfig.java` | 96 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/ChatModerationConfig.java` | 42 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/ClassBalanceConfig.java` | 636 | n/a | — | every multiplier list is empty on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/CommunityBoardConfig.java` | 99 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/CustomDepositableItemsConfig.java` | 44 | n/a | — | off on this dist; config-keys.md: at False it does not change `isDepositable` |
| `gameserver/config/custom/CustomMailManagerConfig.java` | 44 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/DelevelManagerConfig.java` | 50 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; 3 of 5 keys unread (feature off) |
| `gameserver/config/custom/DualboxCheckConfig.java` | 90 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value; offline-play caps unread |
| `gameserver/config/custom/FactionSystemConfig.java` | 76 | n/a | config/custom_misc.rs | Custom feature off on this dist; all 15 keys read: the faction guards, round 45 (`parity-audit-2026-12-24-round45-backlog-npc.md`); the rest (manager, bases, colours, chat, balance, start), round 46 (`parity-audit-2026-12-24-round46-backlog-faction.md`) |
| `gameserver/config/custom/FakePlayersConfig.java` | 62 | n/a | config/custom_misc.rs | Custom feature off on this dist; `EnableFakePlayers` (round 41) and `FakePlayerChat` (round 42, `parity-audit-2026-12-24-round42-backlog-fake.md`) read; the AI/kill/shot keys too, round 43 (`parity-audit-2026-12-24-round43-backlog-fake.md`); the loot keys act since round 44 (`parity-audit-2026-12-24-round44-backlog-npc.md`) |
| `gameserver/config/custom/FindPvpConfig.java` | 42 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/FreeMountsConfig.java` | 44 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/MerchantZeroSellPriceConfig.java` | 42 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/MultilingualSupportConfig.java` | 72 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/NoblessMasterConfig.java` | 54 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/NpcStatMultipliersConfig.java` | 106 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/OfflinePlayConfig.java` | 70 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/OfflineTradeConfig.java` | 81 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/OnlineInfoConfig.java` | 42 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/PasswordChangeConfig.java` | 42 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/PremiumSystemConfig.java` | 172 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/PrivateStoreRangeConfig.java` | 44 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/PvpAnnounceConfig.java` | 48 | n/a | config/custom_misc.rs | Custom feature off on this dist; all four keys read, round 44 (`parity-audit-2026-12-24-round44-backlog-npc.md`) |
| `gameserver/config/custom/PvpRewardItemConfig.java` | 60 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/PvpTitleColorConfig.java` | 72 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/RandomSpawnsConfig.java` | 59 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/SayuneForAllConfig.java` | 42 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/SchemeBufferConfig.java` | 46 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/ScreenWelcomeMessageConfig.java` | 46 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/SellBuffsConfig.java` | 52 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/ServerTimeConfig.java` | 42 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/StartingLocationConfig.java` | 48 | n/a | config/custom_misc.rs | Custom feature off on this dist; all four keys read, `CharacterCreate.initNewChar` uses them, round 47 (`parity-audit-2026-12-24-round47-backlog-tail.md`) |
| `gameserver/config/custom/StartingTitleConfig.java` | 44 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/TransmogConfig.java` | 61 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |
| `gameserver/config/custom/WalkerBotProtectionConfig.java` | 42 | audited | `config/` | config-keys.md "Value-parity audit (2026-10-28)": every shipped key compared value by value |
| `gameserver/config/custom/WeddingConfig.java` | 58 | n/a | — | Custom feature off on this dist, no Rust reader; SCOPE.md "Mobius Custom/*.ini" |

### gameserver/geoengine

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/geoengine/GeoEngine.java` | 856 | audited, round 12 | `geo.rs`, `geo/worker.rs`, `main.rs` | parity-audit-2026-12-23-round12-geodata.md §1 (NW anti-corner cut, 40-unit rise, AvoidObstructedPathNodes, isCompletelyBlocked, pathfinding off without regions); `reloadRegion` not ported |
| `gameserver/geoengine/geodata/Cell.java` | 48 | audited, round 12 | `geo.rs` | parity-audit-2026-12-23-round12-geodata.md |
| `gameserver/geoengine/geodata/IBlock.java` | 48 | audited, round 12 | `geo/region.rs` | parity-audit-2026-12-23-round12-geodata.md |
| `gameserver/geoengine/geodata/IRegion.java` | 57 | audited, round 12 | `geo/region.rs` | parity-audit-2026-12-23-round12-geodata.md |
| `gameserver/geoengine/geodata/blocks/ComplexBlock.java` | 144 | audited, round 12 | `geo/region.rs` | parity-audit-2026-12-23-round12-geodata.md §2 |
| `gameserver/geoengine/geodata/blocks/FlatBlock.java` | 86 | audited, round 12 | `geo/region.rs` | parity-audit-2026-12-23-round12-geodata.md §2 |
| `gameserver/geoengine/geodata/blocks/MultilayerBlock.java` | 316 | audited, round 12 | `geo/region.rs` | parity-audit-2026-12-23-round12-geodata.md §2.1 (floor over 1000 above → next lower) |
| `gameserver/geoengine/geodata/regions/NullRegion.java` | 77 | audited, round 12 | `geo.rs` | parity-audit-2026-12-23-round12-geodata.md |
| `gameserver/geoengine/geodata/regions/Region.java` | 225 | audited, round 12 | `geo/region.rs`, `geo.rs` | parity-audit-2026-12-23-round12-geodata.md §2; J not copied: flat→complex height truncation at runtime |
| `gameserver/geoengine/pathfinding/GeoLocation.java` | 162 | audited, round 12 | `geo/path.rs` | parity-audit-2026-12-23-round12-geodata.md §4 |
| `gameserver/geoengine/pathfinding/GeoNode.java` | 207 | audited, round 12 | `geo/path.rs` | parity-audit-2026-12-23-round12-geodata.md §4 |
| `gameserver/geoengine/pathfinding/NodeBuffer.java` | 356 | audited, round 12 | `geo/path.rs` | parity-audit-2026-12-23-round12-geodata.md §4.1 (A* with Java's PriorityQueue order, 7000 polls) |
| `gameserver/geoengine/pathfinding/PathFinding.java` | 392 | audited, round 12 | `geo/path.rs`, `config/geoengine.rs` | parity-audit-2026-12-23-round12-geodata.md §4 |
| `gameserver/geoengine/util/GridLineIterator2D.java` | 168 | audited, round 12 | `geo/line.rs` | parity-audit-2026-12-23-round12-geodata.md §3.1 (even-delta rounding) |
| `gameserver/geoengine/util/GridLineIterator3D.java` | 233 | audited, round 12 | `geo/line.rs` | parity-audit-2026-12-23-round12-geodata.md §3.2 |

### gameserver/handler

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/handler/AbstractDailyMissionHandler.java` | 207 | audited, round 12 | `game_loop/clans/mission.rs`, `db/queries/character_load.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §6 (status, progress, reward, persistence: matching; F14/F117 kept fixed) |
| `gameserver/handler/ActionClickHandler.java` | 80 | audited, round 14 | `game_loop/client/actions.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/ActionShiftHandler.java` | 79 | audited, round 14 | `game_loop/client/actions.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/ActionUserHandler.java` | 66 | audited, round 14 | `game_loop/client/actions.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 (registry); round2 pets §2 for the summon actions |
| `gameserver/handler/AdminCommandHandler.java` | 163 | audited, round 14 | `game_loop/admin.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4; Left: case-insensitive lookup (deliberate) |
| `gameserver/handler/AffectObjectHandler.java` | 69 | audited, round 14 | `game_loop/skills/affect.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/AffectScopeHandler.java` | 69 | audited, round 14 | `game_loop/skills/affect.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/BypassHandler.java` | 79 | audited, round 14 | `game_loop/client/bypass.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/ChatHandler.java` | 91 | audited | `game_loop/social/chat.rs` | parity-audit-2026-12-22-round2.md §1 Chat (Say2 → per-channel dispatch) |
| `gameserver/handler/CommunityBoardHandler.java` | 235 | audited | `game_loop/community_board.rs` | parity-audit-2026-12-22.md C "Community board"; parity-checked.md "Community board: routing … matches" |
| `gameserver/handler/ConditionHandler.java` | 70 | n/a | — | PLAN R14: Java registers the factories but nothing asks for one; dead in Java |
| `gameserver/handler/DailyMissionHandler.java` | 69 | audited, round 12 | `game_loop/clans/mission.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §6 (registry: `MissionHandler` enum) |
| `gameserver/handler/EffectHandler.java` | 70 | audited, round 14 | `model/skill/effects.rs`, `game_loop/skills/effects/` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 (registry only) |
| `gameserver/handler/IActionClickHandler.java` | 36 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IActionShiftHandler.java` | 36 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IActionUserHandler.java` | 28 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IAdminCommandHandler.java` | 40 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IAffectObjectHandler.java` | 36 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IAffectScopeHandler.java` | 34 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IBypassHandler.java` | 45 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IChatHandler.java` | 42 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IHandler.java` | 33 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IItemHandler.java` | 43 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IParseBoardHandler.java` | 44 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IPunishmentHandler.java` | 36 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/ITargetTypeHandler.java` | 32 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IUserCommandHandler.java` | 44 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IVoicedCommandHandler.java` | 41 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/IWriteBoardHandler.java` | 38 | n/a | — | Java interface; the port dispatches with `match` |
| `gameserver/handler/ItemHandler.java` | 97 | audited, round 12 | `game_loop/items/etc_item.rs`, `data/item_data/parse.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §5.1 (handler only on EtcItem, fixed) |
| `gameserver/handler/PunishmentHandler.java` | 69 | audited, round 14 | `game_loop/moderation/punishment.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/SkillConditionHandler.java` | 70 | audited, round 14 | `game_loop/skills/conditions.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 (registry only) |
| `gameserver/handler/TargetHandler.java` | 69 | audited, round 14 | `game_loop/skills/cast/target.rs`, `model/skill/target.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/UserCommandHandler.java` | 74 | audited, round 14 | `game_loop/client/user_commands.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 |
| `gameserver/handler/VoicedCommandHandler.java` | 74 | audited, round 14 | `game_loop/social/chat.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §4 (registry); handler internals are the voiced scripts' |

### gameserver/scripting

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/scripting/ScriptEngine.java` | 223 | n/a | — | runtime Java script loader; scripts are compiled in (SCOPE.md "Dropped by decision", JAVA_TO_RUST_CHALLENGES.md #3) |
| `gameserver/scripting/annotations/Disabled.java` | 31 | audited | `scripts.rs`, `scripts/ai/areas/den_of_evil.rs` | parity-audit-2026-12-23-round5-bosses-b.md §2: `@Disabled` scripts are not registered (LimitBarrier removed; DenOfEvil zone part left out) |
| `gameserver/scripting/engine/ScriptClassData.java` | 150 | n/a | — | runtime Java script loader; scripts are compiled in (SCOPE.md "Dropped by decision", JAVA_TO_RUST_CHALLENGES.md #3) |
| `gameserver/scripting/engine/ScriptClassLoader.java` | 62 | n/a | — | runtime Java script loader; scripts are compiled in (SCOPE.md "Dropped by decision", JAVA_TO_RUST_CHALLENGES.md #3) |
| `gameserver/scripting/engine/ScriptExecutor.java` | 227 | n/a | — | runtime Java script loader; scripts are compiled in (SCOPE.md "Dropped by decision", JAVA_TO_RUST_CHALLENGES.md #3) |
| `gameserver/scripting/engine/ScriptFileManager.java` | 190 | n/a | — | runtime Java script loader; scripts are compiled in (SCOPE.md "Dropped by decision", JAVA_TO_RUST_CHALLENGES.md #3) |

### gameserver/security

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/security/SecondaryPasswordAuth.java` | 284 | n/a | game_loop/client/secondary_auth.rs | secondary password off by config; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |

### gameserver/taskmanagers

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/taskmanagers/AttackStanceTaskManager.java` | 170 | audited, round 10 | `game_loop/combat.rs`, `game_loop/net/session.rs` | parity-audit-2026-12-23-round10-player-ai.md §5 (summons AutoAttackStart/Stop with the owner) |
| `gameserver/taskmanagers/AttackableThinkTaskManager.java` | 132 | audited, round 7 | `game_loop/npc/ai.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/taskmanagers/AutoPlayTaskManager.java` | 423 | audited, round 14 | `game_loop/automation/play.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §1; Left: FOLLOW on the leader, servitor assist |
| `gameserver/taskmanagers/AutoPotionTaskManager.java` | 160 | audited, round 14 | `game_loop/automation/potions.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §3 |
| `gameserver/taskmanagers/AutoUseTaskManager.java` | 607 | audited, round 14 | `game_loop/automation/use_items.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §2; Left: attach skills, servitor/pet skills, the auto-action loop |
| `gameserver/taskmanagers/BuyListTaskManager.java` | 136 | audited, round 12 | `game_loop/commerce/shop.rs`, `scheduler.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.5 (boot restart J, fixed already) |
| `gameserver/taskmanagers/CreatureAttackTaskManager.java` | 262 | audited, round 10 | `game_loop/combat.rs`, `scheduler.rs` | parity-audit-2026-12-23-round10-player-ai.md §6 (matching) |
| `gameserver/taskmanagers/CreatureFollowTaskManager.java` | 185 | audited, round 10 | `game_loop/npc/ai/follow.rs`, `game_loop/servitor/ai.rs`, `game_loop/combat/intent/chase.rs` | parity-audit-2026-12-23-round10-player-ai.md §3.3 (summon follow), §6 |
| `gameserver/taskmanagers/CreatureSeeTaskManager.java` | 79 | audited, round 7 | `game_loop/quests/dispatch.rs`, `scheduler.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/taskmanagers/DecayTaskManager.java` | 179 | audited, round 10 | `game_loop/combat/death.rs`, `scheduler.rs` | parity-audit-2026-12-23-round10-player-ai.md §6 (matching); player branches off or not ported |
| `gameserver/taskmanagers/GameTimeTaskManager.java` | 131 | audited, round 10 | `game_loop/upkeep/game_time.rs` | parity-audit-2026-12-23-round10-player-ai.md §6.1: left, UTC anchor vs Java local midnight |
| `gameserver/taskmanagers/ItemAppearanceTaskManager.java` | 96 | audited, round 12 | `game_loop/items/appearance.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.3 |
| `gameserver/taskmanagers/ItemLifeTimeTaskManager.java` | 96 | audited, round 12 | `game_loop/items/life_time.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.1 |
| `gameserver/taskmanagers/ItemManaTaskManager.java` | 101 | audited, round 12 | `game_loop/items/item_mana.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.2 (stuck `_consumingMana`, J, fixed) |
| `gameserver/taskmanagers/ItemsAutoDestroyTaskManager.java` | 106 | audited, round 12 | `game_loop/items/ground_items.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.4 (player-drop herb gate, fixed) |
| `gameserver/taskmanagers/MessageDeletionTaskManager.java` | 133 | audited, round 12 | `game_loop/mail/expiry.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.6; parity-checked.md "Mail: … expired system mail" (round 1) |
| `gameserver/taskmanagers/MovementTaskManager.java` | 157 | audited, round 10 | `game_loop.rs` | parity-audit-2026-12-23-round10-player-ai.md §6 (matching) |
| `gameserver/taskmanagers/PlayerAutoSaveTaskManager.java` | 105 | audited, round 12 | `game_loop/net/persistence.rs`, `world.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §3.7 |
| `gameserver/taskmanagers/PvpFlagTaskManager.java` | 94 | audited, round 10 | `game_loop/combat/pvp.rs` | parity-audit-2026-12-23-round10-player-ai.md §5 (matching) |
| `gameserver/taskmanagers/RandomAnimationTaskManager.java` | 95 | audited, round 7 | `game_loop/npc/ai.rs` | parity-audit-2026-12-23-round7-monster-ai.md |
| `gameserver/taskmanagers/RespawnTaskManager.java` | 96 | audited, round 10 | `game_loop/npc/death.rs`, `game_loop/combat/death.rs` | parity-audit-2026-12-23-round10-player-ai.md §6 (matching) |

### gameserver/ui

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/ui/AboutFrame.java` | 151 | n/a | — | Swing GUI (SCOPE.md "Dropped by decision") |
| `gameserver/ui/Gui.java` | 416 | n/a | — | Swing GUI (SCOPE.md "Dropped by decision") |
| `gameserver/ui/LogPanel.java` | 845 | n/a | — | Swing GUI (SCOPE.md "Dropped by decision") |
| `gameserver/ui/SystemPanel.java` | 166 | n/a | — | Swing GUI (SCOPE.md "Dropped by decision") |

### gameserver/util

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `gameserver/util/ArrayUtil.java` | 112 | n/a | — | generic array helpers; Rust std |
| `gameserver/util/Broadcast.java` | 252 | partial | `game_loop/net/broadcast.rs` | parity-audit-2026-12-23-round10-player-ai.md §6.3 (visible-object set); radius and targeting variants not traced |
| `gameserver/util/DDSConverter.java` | 414 | audited, round 15 | `game_loop/moderation/captcha/image.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §9; captcha off on this dist |
| `gameserver/util/DocumentBase.java` | 1464 | audited, round 12 | `data/item_cond.rs`, `game_loop/items/conditions.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §1 (every dist `<conditions>` element and attribute parsed; test guards it) |
| `gameserver/util/DocumentItem.java` | 300 | audited, round 12 | `data/item_data/parse.rs`, `data/item_cond.rs` | parity-audit-2026-12-23-round12-item-conditions-timers.md §2 (talisman `subLevel` left) |
| `gameserver/util/FloodProtectorAction.java` | 282 | audited, round 14 | `game_loop/client/flood.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §5; Left: log prefix text |
| `gameserver/util/FloodProtectorSettings.java` | 95 | audited, round 14 | `config/flood_protector.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §5 |
| `gameserver/util/FloodProtectors.java` | 145 | audited, round 14 | `game_loop/client/flood.rs`, `session.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §5; Left: gates charge before handler checks |
| `gameserver/util/FormatUtil.java` | 47 | n/a | — | number formatting helper |
| `gameserver/util/GMAudit.java` | 127 | audited, round 14 | `crates/commons/src/audit.rs`, `game_loop/admin.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §6 |
| `gameserver/util/GeoUtils.java` | 319 | audited, round 12 | `game_loop/admin/debug_draw.rs`, `geo.rs` | parity-audit-2026-12-23-round12-geodata.md §2.3 (grid arrows at the drawn z); `debug2DLine`/`debug3DLine` have no Java caller |
| `gameserver/util/HtmlUtil.java` | 483 | audited, round 14 | `game_loop/community_board.rs`, `game_loop/npc/view.rs` | parity-audit-2026-12-24-round14-automation-handlers-flood.md §6; Left: html action registry |
| `gameserver/util/LocationUtil.java` | 211 | audited, round 10 | `game_loop/space/distance.rs`, `game_loop/commerce/private_store.rs` | parity-audit-2026-12-23-round10-player-ai.md §6.4 (matching) |
| `gameserver/util/Locator.java` | 308 | n/a | — | classpath locator for the script engine |
| `gameserver/util/MapUtil.java` | 66 | n/a | — | generic map helpers; Rust std |
| `gameserver/util/MathUtil.java` | 418 | audited, round 10 | `game_loop/space/distance.rs`, `model/formulas/` | parity-audit-2026-12-23-round10-player-ai.md §6.4; clamp calls transcribed in `tools/tests/formula_parity.rs` |
| `gameserver/util/PolygonTerritory.java` | 197 | audited, round 15 | `game_loop/npc/spawn.rs` (`polygon_territory_point`), `scripts/ai/bosses/tiat/seed_of_destruction.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §8; only user: Tiat `Stage1` spawn zones |
| `gameserver/util/PrimeCapacityAllocator.java` | 313 | n/a | — | IdManager BitSet sizing; config-keys.md: the port's id counter has none |

### commons

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `commons/config/DatabaseConfig.java` | 60 | n/a | `crates/commons/src/db.rs` | the port's own DB layer (DATABASE.md) |
| `commons/config/InterfaceConfig.java` | 49 | n/a | — | GUI switches |
| `commons/config/ThreadConfig.java` | 74 | n/a | `crates/commons/src/config.rs` | Java thread pools; the port is tokio + one game thread (THREADING_MODEL.md) |
| `commons/crypt/BlowfishEngine.java` | 1468 | audited | `crates/commons/src/crypt/` | `crates/commons/tests/golden_vectors.rs` (byte vectors dumped from Java); protocol.md §4 |
| `commons/crypt/NewCrypt.java` | 240 | audited | `crates/commons/src/crypt/` | `crates/commons/tests/golden_vectors.rs` (byte vectors dumped from Java); protocol.md §4 |
| `commons/database/DatabaseBackup.java` | 105 | n/a | `crates/commons/src/db.rs` | the port's own DB layer (SQLite/PostgreSQL, DATABASE.md) |
| `commons/database/DatabaseFactory.java` | 290 | n/a | `crates/commons/src/db.rs` | the port's own DB layer (SQLite/PostgreSQL, DATABASE.md) |
| `commons/network/Buffer.java` | 83 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/Client.java` | 439 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/Connection.java` | 256 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ConnectionConfig.java` | 110 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ConnectionManager.java` | 162 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/PacketExecutor.java` | 87 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/PacketHandler.java` | 38 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ReadHandler.java` | 161 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ReadableBuffer.java` | 116 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ReadablePacket.java` | 232 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/ResourcePool.java` | 257 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/WritableBuffer.java` | 173 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/WritablePacket.java` | 171 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/WriteHandler.java` | 70 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/base/BaseReadablePacket.java` | 212 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/base/BaseWritablePacket.java` | 289 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/ArrayPacketBuffer.java` | 311 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/BufferPool.java` | 171 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/DynamicPacketBuffer.java` | 489 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/InternalWritableBuffer.java` | 98 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/MMOThreadFactory.java` | 107 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/network/internal/SinglePacketBuffer.java` | 154 | n/a | `crates/commons/src/network/` | Java NIO framework; the port uses tokio (THREADING_MODEL.md) |
| `commons/threads/ThreadPool.java` | 302 | n/a | `scheduler.rs` | Java thread pools (THREADING_MODEL.md) |
| `commons/threads/ThreadPriority.java` | 101 | n/a | `scheduler.rs` | Java thread pools (THREADING_MODEL.md) |
| `commons/threads/ThreadProvider.java` | 93 | n/a | `scheduler.rs` | Java thread pools (THREADING_MODEL.md) |
| `commons/time/SchedulingPattern.java` | 744 | audited, round 15 | `crates/commons/src/cron.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §6. Left: UTC instead of the server zone |
| `commons/time/TimeUtil.java` | 267 | audited, round 15 | `crates/commons/src/util.rs`, `crates/commons/src/config.rs`, `data/spawn_data.rs` | parity-audit-2026-12-24-round15-lifecycle-vehicles §7. Left: date formatters, getNextTime not compared |
| `commons/ui/DarkTheme.java` | 61 | n/a | — | Swing GUI |
| `commons/ui/LineLimitListener.java` | 170 | n/a | — | Swing GUI |
| `commons/ui/SplashScreen.java` | 84 | n/a | — | Swing GUI |
| `commons/util/ConfigReader.java` | 411 | audited | `crates/commons/src/config.rs` | config-keys.md value-parity audit: Java `Properties` parse rules (trailing whitespace, bool/int fallbacks) |
| `commons/util/DeadlockWatcher.java` | 195 | n/a | — | JVM thread deadlock monitor |
| `commons/util/HexUtil.java` | 50 | n/a | — | hex dump helper |
| `commons/util/IXmlReader.java` | 738 | n/a | `data/` | XML reader base; each loader is someone else's unit |
| `commons/util/Rnd.java` | 139 | n/a | `world.rs` (rng) | RNG; random streams cannot match Java's |
| `commons/util/StringUtil.java` | 503 | n/a | — | string helpers; Rust std |
| `commons/util/Subnet.java` | 155 | ported, not audited | `crates/loginserver/src/gs_table.rs`, `main.rs` | server-address subnet matching |
| `commons/util/TraceUtil.java` | 60 | n/a | — | stack-trace helper |

### log

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `log/ServerLogManager.java` | 41 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/AuditFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/ChatFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/EnchantItemFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/EnchantSkillFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/ErrorFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/GMAuditFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/filter/ItemFilter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/AccountingFormatter.java` | 118 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/AuditFormatter.java` | 52 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/ChatLogFormatter.java` | 53 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/ConsoleLogFormatter.java` | 55 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/EnchantFormatter.java` | 92 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/FileLogFormatter.java` | 44 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/GMAuditFormatter.java` | 33 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/ItemLogFormatter.java` | 73 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/formatter/OlympiadFormatter.java` | 57 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/AccountingLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/AuditLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/ChatLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/EnchantItemLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/EnchantSkillLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/ErrorLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/GMAuditLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/ItemLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |
| `log/handler/OlympiadLogHandler.java` | 32 | n/a | `crates/commons/src/logging.rs` | java.util.logging filters/formatters/handlers; the port logs through tracing (LOGGING.md) |

### loginserver

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `loginserver/FloodProtectorListener.java` | 227 | ported, not audited | `crates/loginserver/src/net_flood.rs` |  |
| `loginserver/GameServerListener.java` | 147 | ported, not audited | `crates/loginserver/src/gs_link.rs` |  |
| `loginserver/GameServerTable.java` | 749 | ported, not audited | `crates/loginserver/src/gs_table.rs` |  |
| `loginserver/GameServerThread.java` | 557 | ported, not audited | `crates/loginserver/src/gs_link/connection.rs` |  |
| `loginserver/HackingException.java` | 46 | ported, not audited | `crates/loginserver/src/gs_link/` |  |
| `loginserver/LoginController.java` | 647 | ported, not audited | `crates/loginserver/src/controller.rs` | auth, auto-create, bans, failed-login counters |
| `loginserver/LoginServer.java` | 403 | ported, not audited | `crates/loginserver/src/main.rs` |  |
| `loginserver/SessionKey.java` | 170 | ported, not audited | `crates/loginserver/src/session.rs`, `session.rs` |  |
| `loginserver/config/LoginConfig.java` | 95 | ported, not audited | `crates/loginserver/src/config.rs` | all 20 keys read |
| `loginserver/crypt/BlowfishEngine.java` | 1267 | audited | `crates/commons/src/crypt/` | `crates/commons/tests/golden_vectors.rs` (vectors dumped from Java `loginserver/crypt`); protocol.md §4 |
| `loginserver/crypt/NewCrypt.java` | 174 | audited | `crates/commons/src/crypt/` | `crates/commons/tests/golden_vectors.rs` (vectors dumped from Java `loginserver/crypt`); protocol.md §4 |
| `loginserver/enums/AccountKickedReason.java` | 41 | ported, not audited | `crates/loginserver/src/enums.rs` |  |
| `loginserver/enums/LoginFailReason.java` | 77 | ported, not audited | `crates/loginserver/src/enums.rs` |  |
| `loginserver/enums/LoginResult.java` | 30 | ported, not audited | `crates/loginserver/src/enums.rs` |  |
| `loginserver/enums/PlayFailReason.java` | 76 | ported, not audited | `crates/loginserver/src/enums.rs` |  |
| `loginserver/model/data/AccountInfo.java` | 130 | ported, not audited | `crates/loginserver/src/controller.rs` |  |
| `loginserver/network/ConnectionState.java` | 31 | ported, not audited | `crates/loginserver/src/network/` |  |
| `loginserver/network/GameServerPacketHandler.java` | 168 | ported, not audited | `crates/loginserver/src/gs_link/` |  |
| `loginserver/network/LoginClient.java` | 314 | ported, not audited | `crates/loginserver/src/network/client_connection.rs` |  |
| `loginserver/network/LoginClientPackets.java` | 92 | ported, not audited | `crates/loginserver/src/network/` |  |
| `loginserver/network/LoginEncryption.java` | 171 | partial | `crates/loginserver/src/network/encryption.rs` | protocol.md §4: algorithmically identical to Interlude; golden vectors cover the ciphers, not the checksum/XOR framing as such |
| `loginserver/network/LoginPacketHandler.java` | 77 | ported, not audited | `crates/loginserver/src/network/` |  |
| `loginserver/network/LoginServerPackets.java` | 54 | ported, not audited | `crates/loginserver/src/gs_link/` |  |
| `loginserver/network/ScrambledKeyPair.java` | 92 | audited | `crates/commons/src/crypt/` | `crates/commons/tests/golden_vectors.rs` (vectors dumped from Java `loginserver/crypt`); protocol.md §4 |
| `loginserver/network/clientpackets/AuthGameGuard.java` | 101 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/LoginClientPacket.java` | 75 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestAuthLogin.java` | 185 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestCmdLogin.java` | 162 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestPIAgreement.java` | 42 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestPIAgreementCheck.java` | 47 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestServerList.java` | 68 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/clientpackets/RequestServerLogin.java` | 89 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/gameserverpackets/BlowFishKey.java` | 132 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/ChangeAccessLevel.java` | 42 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/ChangePassword.java` | 168 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/GameServerAuth.java` | 211 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/PlayerAuthRequest.java` | 66 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/PlayerInGame.java` | 39 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/PlayerLogout.java` | 39 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/PlayerTracert.java` | 44 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/ReplyCharacters.java` | 45 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/RequestTempBan.java` | 74 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/gameserverpackets/ServerStatus.java` | 110 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/AuthResponse.java` | 33 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/ChangePasswordResponse.java` | 32 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/InitLS.java` | 34 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/KickPlayer.java` | 31 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/LoginServerFail.java` | 39 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/PlayerAuthResponse.java` | 32 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/loginserverpackets/RequestCharacters.java` | 31 | partial | `crates/loginserver/src/gs_link/` | protocol.md §4: GS-LS link "hardening/refactor only, same wire"; behaviour not audited |
| `loginserver/network/serverpackets/AccountKicked.java` | 41 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/GGAuth.java` | 48 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/Init.java` | 78 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/LoginFail.java` | 45 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/LoginOk.java` | 79 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/LoginOtpFail.java` | 32 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/LoginServerPacket.java` | 47 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/PIAgreementAck.java` | 43 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/PIAgreementCheck.java` | 43 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/PlayFail.java` | 45 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/PlayOk.java` | 67 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/network/serverpackets/ServerList.java` | 176 | partial | `crates/loginserver/src/network/` | protocol.md §4: zero wire changes from the Interlude Java the port was built from; behaviour not audited |
| `loginserver/ui/AboutFrame.java` | 121 | n/a | — | Swing GUI |
| `loginserver/ui/Gui.java` | 312 | n/a | — | Swing GUI |

### tools

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `tools/AccountManager.java` | 1678 | n/a | — | Java tools tree not ported (SCOPE.md "Dropped by decision") |
| `tools/DatabaseInstaller.java` | 1149 | n/a | — | Java tools tree not ported (SCOPE.md "Dropped by decision") |
| `tools/GameServerRegister.java` | 821 | n/a | — | Java tools tree not ported (SCOPE.md "Dropped by decision") |
| `tools/Search.java` | 1008 | n/a | — | Java tools tree not ported (SCOPE.md "Dropped by decision") |

## Suggested next audits

Batches of the units still open (partial, ported-not-audited, not ported), highest gameplay impact first. "After" is this part's audited share, by units / lines, once that batch and the ones above it are done.

### B1. Monster and NPC AI (11 units, 4655 Java lines; after: 44% / 42%)

What every fight with a monster runs on: think tick, aggro, faction call, leash, casting, door defence.

`ai/AttackableAI.java` (1599), `ai/CreatureAI.java` (1369, partial), `ai/AbstractAI.java` (774), `ai/Action.java` (84), `ai/Intention.java` (54), `ai/DistrustAI.java` (67), `ai/FriendlyNpcAI.java` (233), `ai/DoorAI.java` (169, not ported), `taskmanagers/AttackableThinkTaskManager.java` (132), `taskmanagers/RandomAnimationTaskManager.java` (95), `taskmanagers/CreatureSeeTaskManager.java` (79).

### B2. Player and summon AI, combat timers, broadcast and range helpers (15 units, 3447 Java lines; after: 51% / 50%)

The player side of the same loop: attack/cast/pick-up intentions, stance and flag timers, decay and respawn, who sees what.

`ai/PlayerAI.java` (441, partial), `ai/PlayableAI.java` (116), `ai/SummonAI.java` (449, partial), `ai/DoppelgangerAI.java` (286), `taskmanagers/CreatureAttackTaskManager.java` (262), `taskmanagers/CreatureFollowTaskManager.java` (185), `taskmanagers/AttackStanceTaskManager.java` (170), `taskmanagers/PvpFlagTaskManager.java` (94), `taskmanagers/MovementTaskManager.java` (157), `taskmanagers/DecayTaskManager.java` (179), `taskmanagers/RespawnTaskManager.java` (96), `taskmanagers/GameTimeTaskManager.java` (131), `util/MathUtil.java` (418), `util/LocationUtil.java` (211), `util/Broadcast.java` (252).

### B3. Item conditions, item timers, daily missions (13 units, 3041 Java lines; after: 57% / 58%) — audited, round 12

Item and armour-set conditions decide what can be worn and what bonuses apply; timed items, shop restock, autosave, missions.

`util/DocumentBase.java` (1464), `util/DocumentItem.java` (300), `cache/PaperdollCache.java` (131), `taskmanagers/ItemAppearanceTaskManager.java` (96), `taskmanagers/ItemLifeTimeTaskManager.java` (96), `taskmanagers/ItemManaTaskManager.java` (101), `taskmanagers/ItemsAutoDestroyTaskManager.java` (106), `taskmanagers/BuyListTaskManager.java` (136), `taskmanagers/MessageDeletionTaskManager.java` (133, partial), `taskmanagers/PlayerAutoSaveTaskManager.java` (105), `handler/ItemHandler.java` (97), `handler/AbstractDailyMissionHandler.java` (207), `handler/DailyMissionHandler.java` (69).

### B4. Automation, handler dispatch, flood protection, HTML (22 units, 3560 Java lines; after: 67% / 66%) — audited, round 14

parity-audit-2026-12-24-round14-automation-handlers-flood.md.

Auto-use/auto-potion, the registries in front of every action/bypass/admin/user command, flood gates, page building.

`taskmanagers/AutoUseTaskManager.java` (607), `taskmanagers/AutoPlayTaskManager.java` (423), `taskmanagers/AutoPotionTaskManager.java` (160), `handler/ActionClickHandler.java` (80), `handler/ActionShiftHandler.java` (79), `handler/ActionUserHandler.java` (66, partial), `handler/AdminCommandHandler.java` (163), `handler/BypassHandler.java` (79, partial), `handler/UserCommandHandler.java` (74), `handler/VoicedCommandHandler.java` (74, partial), `handler/PunishmentHandler.java` (69), `handler/TargetHandler.java` (69), `handler/AffectScopeHandler.java` (69), `handler/AffectObjectHandler.java` (69), `handler/EffectHandler.java` (70), `handler/SkillConditionHandler.java` (70), `util/FloodProtectorAction.java` (282), `util/FloodProtectorSettings.java` (95), `util/FloodProtectors.java` (145), `util/HtmlUtil.java` (483), `cache/HtmCache.java` (207, partial), `util/GMAudit.java` (127).

### B5. Server lifecycle, login link, vehicles, schedules (10 units, 4078 Java lines; after: 72% / 76%) — audited, round 15

Boot, shutdown/restart countdown, the game server side of the login link, ferries/airships/shuttles, cron and duration parsing.

`GameServer.java` (543), `Shutdown.java` (592), `LoginServerThread.java` (827, partial), `ai/BoatAI.java` (180), `ai/AirShipAI.java` (172), `ai/ShuttleAI.java` (142), `commons/time/SchedulingPattern.java` (744), `commons/time/TimeUtil.java` (267), `util/PolygonTerritory.java` (197), `util/DDSConverter.java` (414).

### B6. Geodata engine (16 units, 3694 Java lines; after: 80% / 85%) — audited, round 12

parity-audit-2026-12-23-round12-geodata.md.

Line of sight, heights, path-finding; lower until the user's own geodata is in (PLAN D5).

All 15 files of `geoengine/`, plus `util/GeoUtils.java`.

### B7. Login server logic (22 units, 4457 Java lines; after: 91% / 97%)

Account login, bans, server list, the GS link handling; wire already matches (protocol.md §4).

`login: FloodProtectorListener.java` (227), `login: GameServerListener.java` (147), `login: GameServerTable.java` (749), `login: GameServerThread.java` (557), `login: HackingException.java` (46), `login: LoginController.java` (647), `login: LoginServer.java` (403), `login: SessionKey.java` (170), `login: config/LoginConfig.java` (95), `login: enums/AccountKickedReason.java` (41), `login: enums/LoginFailReason.java` (77), `login: enums/LoginResult.java` (30), `login: enums/PlayFailReason.java` (76), `login: model/data/AccountInfo.java` (130), `login: network/ConnectionState.java` (31), `login: network/GameServerPacketHandler.java` (168), `login: network/LoginClient.java` (314), `login: network/LoginClientPackets.java` (92), `login: network/LoginEncryption.java` (171, partial), `login: network/LoginPacketHandler.java` (77), `login: network/LoginServerPackets.java` (54), `commons/util/Subnet.java` (155).

### B8. Login and GS-link packets (38 units, 2715 Java lines; after: 100% / 100%)

Packet read/run bodies (refusal paths, field checks); wire layout already matches (protocol.md §4).

All of `loginserver/network/clientpackets/`, `serverpackets/`, `gameserverpackets/` and `loginserverpackets/`.

Notes for whoever runs them:

- B1 first: `AttackableAI` (1,599 lines) is the biggest unaudited file in this part, and `DoorAI` looks like a real gap: in Java a door that is hit calls the visible `Defender`s within their clan-help range onto the attacker. The port has no such call.
- B2 finishes `SummonAI`, which round 2 left half done ("Not reached": `thinkCast` return-to-attack).
- B3's `DocumentBase` (1,464 lines) is Java's `<cond>` parser for items and armour sets. A missed condition there changes what a player can equip and which set bonuses apply.
- In B4 most registries are a few lines each. The parts with logic are `AdminCommandHandler.onCommand` (access, confirm, GM audit), `BypassHandler`, `CommunityBoardHandler` (already audited), `AutoUseTaskManager` (607 lines) and `FloodProtectorAction` (punishment and logging).
- B6 can wait: Salvation ships no geodata (PLAN D5), so the engine has nothing to run on until the user's geodata is in.
- B7 and B8 only matter if the Rust login server is used in production in place of Java's.
- B1 to B5 together are about 18,800 Java lines. The part passes 90% by lines after B7 (B6 alone reaches 85%), and by units only after B7 too, because the login packets are many small files.
