# Coverage census: `scripts/handlers/`

**Part:** `dist/game/data/scripts/handlers/` of L2J_Mobius Salvation
(`368d1d560b0`, `L2J_Mobius_05.0_Salvation`): 807 Java files, 80,278 lines.
Effect handlers, skill conditions, target / affect-scope / affect-object
handlers, admin, user and voiced commands, chat channels, bypass and
community-board handlers, click and shift-click actions, player actions, item
handlers, daily missions, punishments, the NPC conditions and the master
handlers. **Date:** 2026-12-23. Read-only census; no code was changed.

**Method.**
- Java file list and line counts from `git ls-tree` / `git show … | wc -l` at
  `368d1d560b0`. One unit = one Java file.
- **Port side, skill handlers:** each effect name, skill-condition name
  (class name minus `SkillCondition`, as `SkillConditionMasterHandler`
  registers it) and target / affect-scope / affect-object enum name was looked
  up as a string literal in the port's skill parser
  (`crates/gameserver/src/data/skill_data/`). The file it sits in gives the
  family and the port location. Every name with no parser arm was then looked
  up in the port's dist XML (`dist/game/data`): none of them is named by any
  skill, item or augment option, so they are **n/a**.
- **Port side, other handlers:** each class name grepped across
  `crates/gameserver/src` (doc comments name their Java source), then checked
  at the dispatch point (`client/actions.rs`, `client/bypass.rs`,
  `client/user_commands.rs`, `social/chat.rs`, `items/etc_item.rs`,
  `combat/target.rs`, `admin/`). Optional handlers were checked against the
  dist's `config/Custom/*.ini` defaults and `MasterHandler`'s gates.
- **Audit side:** every class name (and, for skill handlers, its XML name)
  grepped in `docs/salvation/parity-audit-*.md` and `parity-checked.md`, and
  each hit read in context. A unit counts as **audited** only when it sits in
  a finding or a "Compared and found matching" list; a mention in a
  "Not reached" / "Not covered" list leaves it **ported, not audited** (noted).
  **partial** = an audit compared one part of the file (the note says which).
  `PLAN_SALVATION.md` slices (S7 effect slices, R14a/R14b) describe port work
  against Java, not an after-the-fact audit; they are cited as notes only and
  do not count as audited.
- Port paths are relative to `crates/gameserver/src/`.

**Audit references.**

| Ref | File |
|---|---|
| R1 | `parity-audit-2026-12-22.md` (core loop, economy, group and town) |
| R2 | `parity-audit-2026-12-22-round2.md` (skills, crafting, pets, chat/clan halls) |
| R3 | `parity-audit-2026-12-23-round3.md` (sieges, Olympiad) |
| R4 auction / fishing / manor | `parity-audit-2026-12-23-round4-*.md` |
| PC | `parity-checked.md` |
| PLAN | `docs/PLAN_SALVATION.md` (R14a / R14b: handlers with no name match) |

## Summary

| Status | Units | Java lines |
|---|---:|---:|
| audited | 114 | 12151 |
| partial | 14 | 3033 |
| ported, not audited | 611 | 60358 |
| not ported | 8 | 433 |
| n/a | 60 | 4303 |
| **total** | **807** | **80278** |

**Audited: 16.2% of units** and **18.0% of lines** (partial counted as half, n/a left out).

By directory:

| Directory | Units | Lines | audited | partial | ported, not audited | not ported | n/a | % audited (units / lines) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| (top level) | 5 | 1410 | 0 | 1 | 3 | 0 | 1 | 12% / 27% |
| actions/click | 10 | 893 | 10 | 0 | 0 | 0 | 0 | 100% / 100% |
| actions/shiftclick | 6 | 517 | 1 | 0 | 0 | 5 | 0 | 17% / 44% |
| actions/user | 24 | 1741 | 22 | 0 | 0 | 2 | 0 | 92% / 96% |
| bypass/communityboard | 9 | 1759 | 5 | 0 | 4 | 0 | 0 | 56% / 87% |
| bypass/npc | 21 | 2813 | 8 | 1 | 10 | 1 | 1 | 42% / 30% |
| chat/channels | 14 | 1327 | 13 | 0 | 0 | 0 | 1 | 100% / 100% |
| chat/commands/admin | 82 | 21356 | 1 | 0 | 80 | 0 | 1 | 1% / 0% |
| chat/commands/user | 15 | 1213 | 3 | 0 | 12 | 0 | 0 | 20% / 19% |
| chat/commands/voiced | 14 | 2470 | 0 | 6 | 2 | 0 | 6 | 38% / 45% |
| conditions | 3 | 143 | 0 | 0 | 0 | 0 | 3 | 0% / 0% |
| dailymissions | 10 | 951 | 0 | 1 | 9 | 0 | 0 | 5% / 5% |
| items | 32 | 3872 | 30 | 0 | 0 | 0 | 2 | 100% / 100% |
| punishments | 3 | 603 | 0 | 2 | 1 | 0 | 0 | 33% / 40% |
| skill/conditions | 122 | 6589 | 5 | 0 | 91 | 0 | 26 | 5% / 8% |
| skill/effects | 385 | 28159 | 15 | 3 | 348 | 0 | 19 | 5% / 6% |
| skill/targets (incl. affectobject, affectscope) | 52 | 4462 | 1 | 0 | 51 | 0 | 0 | 2% / 3% |

## Full table

### (top level)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `ConditionMasterHandler.java` | 36 | n/a | - | Registers the three `conditions/` factories; nothing in Java ever asks `ConditionHandler` for one (PLAN R14a) |
| `DailyMissionMasterHandler.java` | 55 | audited, round 13 | data/daily_mission_data.rs | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): the ten names match `MissionHandler::from_name`; an unknown name is no handler on both sides |
| `EffectMasterHandler.java` | 422 | audited, round 13 | data/skill_data/build/*.rs, data/option_data.rs | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): every dist effect name (skills and augment options) is registered in Java and built by the port; options now go through the skill effect builder (F); `AttackTrait`/`DefenceTrait` options left |
| `MasterHandler.java` | 740 | audited, round 13 | game_loop/social/chat.rs (voiced gates), the dispatch points | R2 chat "Compared": the voiced-command set and its config gates; round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): the other 13 registration lists against this census (every class registered once; no class implements two handler interfaces; the eight "not ported" units are the only ones missing) |
| `SkillConditionMasterHandler.java` | 157 | audited, round 13 | data/skill_data/conditions.rs (condition parser) | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): every dist condition name is registered in Java and parsed by the port |

### actions/click

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `actions/click/ArtefactClick.java` | 69 | audited, round 10 | game_loop/combat/target.rs (generic NPC branch) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/DecoyClick.java` | 50 | audited, round 10 | game_loop/combat/target.rs (generic NPC branch) | `parity-audit-2026-12-23-round10-item-click-handlers.md` §4 (locked target) and "Not reached" (no reachable decoy) |
| `actions/click/DoorClick.java` | 109 | audited, round 10 | game_loop/combat/target.rs, combat/target/doors.rs, combat/intent.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/ItemClick.java` | 61 | audited, round 10 | game_loop/combat/target.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/NpcClick.java` | 155 | audited, round 10 | game_loop/combat/target.rs, combat/target/npc_chat.rs, combat/intent.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/PetClick.java` | 95 | audited, round 10 | game_loop/combat/target.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/PlayerClick.java` | 121 | audited, round 10 | game_loop/combat/target.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/StaticObjectClick.java` | 89 | audited, round 10 | game_loop/combat/target/doors.rs (`read_static_object`) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/SummonClick.java` | 94 | audited, round 10 | game_loop/combat/target.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/click/TrapClick.java` | 50 | audited, round 10 | game_loop/combat/target.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |

### actions/shiftclick

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `actions/shiftclick/DoorShiftClick.java` | 83 | audited, round 21 | game_loop/admin/shift_click.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §1: re-click `ValidateLocation` fixed; `doorinfo.htm` fill matches |
| `actions/shiftclick/ItemShiftClick.java` | 49 | audited, round 21 | game_loop/admin/shift_click.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §2: matches |
| `actions/shiftclick/NpcShiftClick.java` | 225 | audited, round 10 | game_loop/admin/npc_info.rs, game_loop/npc/view.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/shiftclick/PlayerShiftClick.java` | 54 | audited, round 21 | game_loop/admin/shift_click.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §2: matches |
| `actions/shiftclick/StaticObjectShiftClick.java` | 53 | audited, round 21 | game_loop/admin/shift_click.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §1: re-click `ValidateLocation` fixed |
| `actions/shiftclick/SummonShiftClick.java` | 53 | audited, round 21 | game_loop/admin/shift_click.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §2: matches |

### actions/user

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `actions/user/AirshipAction.java` | 77 | audited, round 10 | game_loop/space/clan_airships.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/BotReport.java` | 43 | audited, round 10 | game_loop/moderation/bot_report.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/InstanceZoneInfo.java` | 35 | audited, round 21 | game_loop/client/actions.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §3: matches |
| `actions/user/PetAttack.java` | 75 | audited | game_loop/servitor/ai.rs | R2 pets §2.2 (`Summon.canAttack`) |
| `actions/user/PetHold.java` | 55 | audited | game_loop/servitor/ai.rs | R2 pets §2.6 (Stop/Hold state) |
| `actions/user/PetMove.java` | 56 | audited | game_loop/servitor/ai.rs | R2 pets "Compared and matching" |
| `actions/user/PetSkillUse.java` | 80 | audited | game_loop/servitor/ai.rs | R2 pets §2.8 |
| `actions/user/PetStop.java` | 54 | audited | game_loop/servitor/ai.rs | R2 pets §2.6 |
| `actions/user/PrivateStore.java` | 124 | audited, round 10 | game_loop/client/actions.rs, commerce/private_store.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/Ride.java` | 34 | audited | game_loop/client/actions.rs, admin/mounts.rs | R2 pets §2.1 |
| `actions/user/RunWalk.java` | 45 | audited, round 10 | game_loop/client/actions.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/ServitorAttack.java` | 66 | audited | game_loop/servitor/ai.rs | R2 pets §2.2 |
| `actions/user/ServitorHold.java` | 51 | audited | game_loop/servitor/ai.rs | R2 pets §2.6 |
| `actions/user/ServitorMode.java` | 71 | audited | game_loop/servitor/ai.rs | R2 pets "Compared and matching" |
| `actions/user/ServitorMove.java` | 59 | audited | game_loop/servitor/ai.rs | R2 pets "Compared and matching" |
| `actions/user/ServitorSkillUse.java` | 65 | audited | game_loop/servitor/ai.rs | R2 pets §2.5 (`Summon.useMagic` refusals) |
| `actions/user/ServitorStop.java` | 50 | audited | game_loop/servitor/ai.rs | R2 pets §2.6 |
| `actions/user/SitStand.java` | 92 | audited, round 10 | game_loop/character/sit_stand.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/SocialAction.java` | 358 | audited, round 10 | game_loop/client/actions.rs (`social_action`) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/TacticalSignTarget.java` | 41 | audited, round 10 | game_loop/party/tactical.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/TacticalSignUse.java` | 41 | audited, round 10 | game_loop/party/tactical.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `actions/user/TeleportBookmark.java` | 33 | audited, round 21 | game_loop/client/actions.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §3: matches (empty body) |
| `actions/user/UnsummonPet.java` | 64 | audited | game_loop/servitor/ai.rs | R2 pets "Compared and matching" |
| `actions/user/UnsummonServitor.java` | 72 | audited | game_loop/servitor/ai.rs | R2 pets "Compared and matching" |

### bypass/communityboard

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `bypass/communityboard/ClanBoard.java` | 322 | audited | game_loop/community_board/clan.rs | R1 §C Community board; PC "clan list, clan home, notice pages" |
| `bypass/communityboard/DropSearchBoard.java` | 469 | audited | game_loop/community_board/drop_search.rs | R1 §C Community board; PC "drop chance format", NPC trace |
| `bypass/communityboard/FavoriteBoard.java` | 146 | audited | game_loop/community_board/favorites.rs | PC "Community board: … favourites" |
| `bypass/communityboard/FriendsBoard.java` | 60 | audited, round 12 | game_loop/community_board.rs, home.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §3: `_friendblocklist`, the titles and the router fixed |
| `bypass/communityboard/HomeBoard.java` | 409 | audited | game_loop/community_board/home.rs, util.rs, merchant.rs | R1 §C; PC "routing, refusal texts, buffs, heal"; siege/fake-death/karma gates fixed |
| `bypass/communityboard/HomepageBoard.java` | 47 | audited, round 12 | game_loop/community_board.rs, game_loop/community_board/favorites.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §3: matches |
| `bypass/communityboard/MailBoard.java` | 57 | audited, round 12 | game_loop/community_board.rs, game_loop/community_board/home.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §3: the router and the title fixed |
| `bypass/communityboard/MemoBoard.java` | 58 | audited, round 12 | game_loop/community_board.rs, game_loop/community_board/home.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §3: title fixed; `_bbstopics` is HomeBoard's in Java |
| `bypass/communityboard/RegionBoard.java` | 191 | audited | game_loop/community_board/clan.rs | R1 §C; PC "region … pages" |

### bypass/npc

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `bypass/npc/Augment.java` | 75 | audited | game_loop/client/bypass.rs, items/augment.rs | R2 crafting "Compared": `Augment` bypass |
| `bypass/npc/Buy.java` | 72 | audited | game_loop/commerce/shop.rs | R1 §B NPC shops; PC "NPC buy, sell, refund" |
| `bypass/npc/ChatLink.java` | 74 | audited, round 12 | game_loop/client/bypass.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: matches |
| `bypass/npc/ClanWarehouse.java` | 143 | audited | game_loop/commerce/warehouse.rs | R1 §B Warehouse; PC "clan warehouse refusals and view privilege" |
| `bypass/npc/EnsoulWindow.java` | 67 | audited, round 12 | game_loop/client/bypass.rs, items/ensoul.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: matches |
| `bypass/npc/FindPvP.java` | 161 | n/a | - | `EnableFindPvP = False` (Custom/FindPvP.ini); not ported |
| `bypass/npc/Freight.java` | 93 | audited | game_loop/commerce/warehouse.rs | R1 §B Warehouse; PC Freight rows |
| `bypass/npc/ItemAuctionLink.java` | 139 | audited | game_loop/items/item_auction.rs | R4 auction §4 |
| `bypass/npc/Link.java` | 142 | audited, round 12 | game_loop/client/bypass.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: the tutorial route added |
| `bypass/npc/Multisell.java` | 77 | audited | game_loop/commerce/multisell.rs | R1 §B NPC shops; PC Multisell rows |
| `bypass/npc/NpcViewMod.java` | 633 | audited, round 12 | game_loop/npc/view.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: scope, page and id parsing, empty lists fixed |
| `bypass/npc/Observation.java` | 182 | audited, round 12 | game_loop/space/observation.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: the fee and the event line fixed |
| `bypass/npc/PlayerHelp.java` | 83 | audited, round 12 | game_loop/client/bypass.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: bad item id, missing page fixed |
| `bypass/npc/PrivateWarehouse.java` | 107 | audited | game_loop/commerce/warehouse.rs | R1 §B Warehouse; PC "Warehouse deposit and withdraw packets", empty warehouse |
| `bypass/npc/ReleaseAttribute.java` | 52 | audited, round 12 | game_loop/client/bypass.rs, items/attributes.rs | R2 crafting "Compared" (prices); Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: the window, matches |
| `bypass/npc/ScriptLink.java` | 358 | audited, round 12 | game_loop/quests/dispatch.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: a restartable completed quest is offered again |
| `bypass/npc/SkillList.java` | 52 | audited | game_loop/skills/acquire.rs | R2 skills §1 and "Compared": `Folk.showSkillList` |
| `bypass/npc/TerritoryStatus.java` | 86 | audited, round 12 | game_loop/client/bypass.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: matches |
| `bypass/npc/TutorialClose.java` | 48 | audited, round 12 | game_loop/client/bypass.rs, quests/dispatch.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: the bare bypass and the tutorial route fixed |
| `bypass/npc/VoiceCommand.java` | 73 | audited, round 21 | game_loop/client/bypass.rs (`voice_command`) | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §3: matches |
| `bypass/npc/Wear.java` | 96 | audited, round 12 | game_loop/client/bypass.rs, commerce/shop.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §4: matches |

### chat/channels

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `chat/channels/ChatAlliance.java` | 69 | audited | game_loop/social/chat.rs | R2 chat §1.1, §1.7 |
| `chat/channels/ChatClan.java` | 66 | audited | game_loop/social/chat.rs | R2 chat §1.4, §1.7 |
| `chat/channels/ChatGeneral.java` | 131 | audited | game_loop/social/chat.rs | R2 chat §1.3, "Compared" |
| `chat/channels/ChatHeroVoice.java` | 99 | audited | game_loop/social/chat/channels.rs | R2 chat "Compared" |
| `chat/channels/ChatParty.java` | 66 | audited | game_loop/social/chat.rs, party.rs | R2 chat §1.4, §1.7 |
| `chat/channels/ChatPartyMatchRoom.java` | 87 | audited | game_loop/social/chat.rs | R2 chat "Compared" |
| `chat/channels/ChatPartyRoomAll.java` | 63 | audited | game_loop/social/chat.rs | R2 chat "Compared" |
| `chat/channels/ChatPartyRoomCommander.java` | 63 | audited | game_loop/social/chat.rs | R2 chat "Compared" |
| `chat/channels/ChatPetition.java` | 67 | audited | game_loop/social/chat.rs | R2 chat §1.11 |
| `chat/channels/ChatRandomizer.java` | 55 | n/a | game_loop/character/good_evil.rs | Faction chat; `EnableFactionSystem = False`; ported round 46 (`parity-audit-2026-12-24-round46-backlog-faction.md`) |
| `chat/channels/ChatShout.java` | 133 | audited | game_loop/social/chat.rs | R2 chat §1.2, §1.13 |
| `chat/channels/ChatTrade.java` | 133 | audited | game_loop/social/chat.rs | R2 chat §1.2, "Compared" |
| `chat/channels/ChatWhisper.java` | 149 | audited | game_loop/social/chat.rs | R2 chat §1.8, "Compared" |
| `chat/channels/ChatWorld.java` | 146 | audited | game_loop/social/chat/channels.rs | R2 chat "Compared" |

### chat/commands/admin

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `chat/commands/admin/AdminAdmin.java` | 529 | audited, round 18 | game_loop/admin.rs, flags.rs, menu.rs, gm_util.rs, hero.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §11: diet off (J), tradeoff, worldchat, checkolympiad fixed |
| `chat/commands/admin/AdminAnnouncements.java` | 559 | audited, round 20 | game_loop/admin/announcements.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §10: matching |
| `chat/commands/admin/AdminAugment.java` | 125 | audited, round 19 | game_loop/admin/items.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §7: matching |
| `chat/commands/admin/AdminBuffs.java` | 601 | audited, round 19 | game_loop/admin/skills.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §2: buff target/level, stopbuff/stopallbuffs/viewblockedeffects by object id, switch_gm_buffs fixed |
| `chat/commands/admin/AdminCamera.java` | 94 | audited, round 19 | game_loop/admin/effects.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §10: matching (R14b F160 kept) |
| `chat/commands/admin/AdminCastle.java` | 264 | audited, round 21 | game_loop/admin/castle.rs, siege/capture.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-residences-clans.md`) §1: setOwner/takeCastle through Castle.setOwner/removeOwner, siege roster refusals to the target, removeAttacker J fixed |
| `chat/commands/admin/AdminChangeAccessLevel.java` | 144 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5: Java replies and offline/banned paths fixed |
| `chat/commands/admin/AdminClan.java` | 223 | audited, round 21 | game_loop/admin/pledge.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-residences-clans.md`) §5: getPlayer lookup, claninfo fields, changeleader lines and academy check |
| `chat/commands/admin/AdminClanHall.java` | 321 | audited, round 21 | game_loop/admin/clan_hall.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-residences-clans.md`) §3: rewritten on Java's list/detail pages and actions |
| `chat/commands/admin/AdminCreateItem.java` | 439 | audited, round 19 | game_loop/admin/items.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §7: enchant token, give_item_to_all, create_coin fixed (J) |
| `chat/commands/admin/AdminCursedWeapons.java` | 238 | audited, round 21 | game_loop/admin/cursed_weapons.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §4: cursed target takes the stage bonus, Java lookup lines, no panel redraw. Left: refused dismount, `//cw_reload` state restore |
| `chat/commands/admin/AdminDebug.java` | 420 | audited, round 20 | game_loop/admin/debug_draw.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §5: value is on/off, movement refusal while moving |
| `chat/commands/admin/AdminDelete.java` | 197 | audited, round 20 | game_loop/admin/spawn.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §2: range form, Java lines, `//delete_group` added |
| `chat/commands/admin/AdminDestroyItems.java` | 68 | audited, round 19 | game_loop/admin/items.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §7: port-only lines removed |
| `chat/commands/admin/AdminDisconnect.java` | 80 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5: self refusal, silent no target fixed |
| `chat/commands/admin/AdminDoorControl.java` | 240 | audited, round 20 | game_loop/admin/world_cmds.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §5: silent door commands, `//showdoors` draws |
| `chat/commands/admin/AdminEditChar.java` | 1768 | audited, round 18 | game_loop/admin/editchar.rs, character.rs, vitals.rs, hero.rs, moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §1–2, §6: Java html and setter gates fixed. Left: petinfo race/AI, setclass skill reset |
| `chat/commands/admin/AdminEffects.java` | 799 | audited, round 19 | game_loop/admin/effects.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §3: para/bighead/setteam targets and silence, setinvis, ave_abnormal lines fixed; Left: NPC invisibility, AVE radius players only |
| `chat/commands/admin/AdminElement.java` | 196 | audited, round 19 | game_loop/admin/character.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §7: matching (J: null attribute shows None) |
| `chat/commands/admin/AdminEnchant.java` | 240 | audited, round 19 | game_loop/admin/character.rs, items.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §7: Java lines, OverEnchantProtection cap, target rules fixed |
| `chat/commands/admin/AdminEvents.java` | 168 | audited, round 21 | game_loop/admin/events.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §5: matching for TvT. Left: CtF, Deathmatch, Elpies, Rabbits, Race not ported (PLAN R14b) |
| `chat/commands/admin/AdminExpSp.java` | 209 | audited, round 19 | game_loop/admin/character.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §6: SP int parse, class name fixed |
| `chat/commands/admin/AdminFakePlayers.java` | 88 | audited, round 21 | game_loop/admin/gm_util.rs | Round 21 (`parity-audit-2026-12-24-round21-shiftclick-user-actions.md`) §4.1: registered whatever `EnableFakePlayers` says; Java's usage / not-found / exception replies ported (was n/a); the chat itself, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| `chat/commands/admin/AdminFence.java` | 228 | audited, round 20 | game_loop/admin/fences.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §7: bad-id line (F267 kept) |
| `chat/commands/admin/AdminFightCalculator.java` | 368 | audited, round 21 | game_loop/admin/fight_calculator.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §6: matching (F165 kept). Left: door target |
| `chat/commands/admin/AdminFortSiege.java` | 193 | audited, round 21 | game_loop/admin/fort_siege.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-residences-clans.md`) §2: incorrect-target id, list rows |
| `chat/commands/admin/AdminGeodata.java` | 705 | audited, round 20 | game_loop/admin/geo_editor.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §6: geo_can_move/see lines, silent long forms. Left: `//geomap_reload` |
| `chat/commands/admin/AdminGm.java` | 56 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5: reply fixed |
| `chat/commands/admin/AdminGmChat.java` | 132 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5–6: substring, snoop replies fixed |
| `chat/commands/admin/AdminGmSpeed.java` | 120 | audited, round 19 | game_loop/admin/teleport.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §8: reply format fixed; round 24: NPC target fixed too |
| `chat/commands/admin/AdminGoto.java` | 207 | audited, round 20 | game_loop/admin/teleport.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §4: matching (R14b F161 kept) |
| `chat/commands/admin/AdminGraciaSeeds.java` | 89 | audited, round 21 | scripts/ai/others/energy_seeds.rs (`admin_gracia_seeds`) | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §2: missing number throws, `Date.toString()` time |
| `chat/commands/admin/AdminGrandBoss.java` | 447 | audited, round 21 | game_loop/admin/grand_boss.rs, npc/bosses/{antharas,baium}.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §1: Antharas/Baium buttons drive the scripts, zone counts, Orfen button. Left: stale Antharas wave beat after an abort |
| `chat/commands/admin/AdminHeal.java` | 129 | audited, round 19 | game_loop/admin/vitals.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §5: radius honoured (J), dead skipped |
| `chat/commands/admin/AdminHelp.java` | 114 | audited, round 18 | game_loop/admin/menu.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §12: matching (PLAN R14b F159) |
| `chat/commands/admin/AdminHide.java` | 86 | audited, round 19 | game_loop/admin/flags.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §4: on/off argument fixed |
| `chat/commands/admin/AdminHtml.java` | 121 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §9: loadhtml from the datapack root fixed |
| `chat/commands/admin/AdminHwid.java` | 84 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §6: charhwinfo.htm fixed |
| `chat/commands/admin/AdminInstance.java` | 322 | audited, round 20 | game_loop/admin/instance.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §9: silent bad/unknown ids, pager |
| `chat/commands/admin/AdminInstanceZone.java` | 147 | audited, round 20 | game_loop/admin/instance.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §9: non-player target, clear failure text |
| `chat/commands/admin/AdminInvul.java` | 126 | audited, round 19 | game_loop/admin/flags.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §4: Java lines and target replies fixed; Left: setundying on NPCs |
| `chat/commands/admin/AdminKick.java` | 81 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5: name only, Java replies fixed. Left: kick_non_gm leaves offline shops |
| `chat/commands/admin/AdminKill.java` | 166 | audited, round 19 | game_loop/admin/vitals.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §5: name+radius sweep, Invalid radius fixed; kill_monster kept (J) |
| `chat/commands/admin/AdminLevel.java` | 125 | audited, round 19 | game_loop/admin/character.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §6: targets, range and exp lines fixed; round 24: add_level on pets |
| `chat/commands/admin/AdminLogin.java` | 259 | audited, round 18 | game_loop/admin/world_cmds.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §8: Java replies, list_age (J) fixed |
| `chat/commands/admin/AdminManor.java` | 71 | audited | game_loop/admin/castle.rs | R4 manor §2 "Owner change and `//manor`" |
| `chat/commands/admin/AdminMenu.java` | 332 | audited, round 18 | game_loop/admin/menu.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §4: charmanage panel buttons fixed |
| `chat/commands/admin/AdminMessages.java` | 117 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §9: msgx added |
| `chat/commands/admin/AdminMissingHtmls.java` | 179 | audited, round 18 | game_loop/admin/missing_htmls.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §12: matching |
| `chat/commands/admin/AdminOlympiad.java` | 296 | audited, round 21 | game_loop/admin/olympiad.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §3: matching (F163, F164 kept) |
| `chat/commands/admin/AdminOnline.java` | 114 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §7: Java report fixed. Left: peak count |
| `chat/commands/admin/AdminPForge.java` | 665 | audited, round 20 | game_loop/admin/pforge.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §10: bare forms silent, value/cs failures as Java |
| `chat/commands/admin/AdminPathNode.java` | 77 | audited, round 20 | game_loop/admin/world_cmds.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §6: matching |
| `chat/commands/admin/AdminPcCafePoints.java` | 216 | audited, round 19 | game_loop/admin/points.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §10: negative increase (J) fixed |
| `chat/commands/admin/AdminPetition.java` | 133 | audited, round 18 | game_loop/moderation/petition.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §10: accept order, force_peti (J) fixed |
| `chat/commands/admin/AdminPledge.java` | 266 | audited, round 21 | game_loop/admin/pledge.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-residences-clans.md`) §4: rewritten on Salvation's handler (GM fallback, leader check, panel exits) |
| `chat/commands/admin/AdminPremium.java` | 185 | audited, round 19 | game_loop/admin/premium.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §10: no-account line fixed; premium_info target fallback kept |
| `chat/commands/admin/AdminPrimePoints.java` | 195 | audited, round 19 | game_loop/admin/points.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §10: negative increase and set echo (J), rewardOnline skip fixed |
| `chat/commands/admin/AdminPunishment.java` | 470 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §3: console and shortcuts rewritten on Java. Left: IP DNS/own-host check |
| `chat/commands/admin/AdminQuest.java` | 406 | audited, round 21 | game_loop/admin/gm_util.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §7: `//quest_info` is Java's page, `//show_quests` every listener. Left: quest_reload/script_* (compiled-in scripts), Timers rows |
| `chat/commands/admin/AdminRegions.java` | 117 | audited, round 20 | game_loop/admin/debug_draw.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §7: matching |
| `chat/commands/admin/AdminReload.java` | 377 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §11: GM broadcast, missing sections fixed. Left: compiled-in/unheld sections |
| `chat/commands/admin/AdminRepairChar.java` | 111 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §6: paperdoll only (J) fixed |
| `chat/commands/admin/AdminRes.java` | 174 | audited, round 19 | game_loop/admin/vitals.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §5: any dead target, config share fixed; round 24: dead pets |
| `chat/commands/admin/AdminRide.java` | 147 | audited, round 19 | game_loop/admin/mounts.rs, transforms.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §9: SM and unride fixed; visual refresh kept |
| `chat/commands/admin/AdminScan.java` | 214 | audited, round 20 | game_loop/admin/spawn.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §3: delete link lines, no redraw |
| `chat/commands/admin/AdminServerInfo.java` | 174 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §7: serverinfo.htm fixed. Left: JVM fields |
| `chat/commands/admin/AdminShop.java` | 129 | audited, round 20 | game_loop/admin/world_cmds.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §8: `//multisell`/`//exc_multisell` added, buy ActionFailed |
| `chat/commands/admin/AdminShowQuests.java` | 400 | audited, round 21 | game_loop/admin/editchar.rs | Round 21 (`parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`) §8: target rules, by-number page, `setQuestVar` branches, Create/CC (J) |
| `chat/commands/admin/AdminShutdown.java` | 129 | audited, round 18 | game_loop/admin/world_cmds.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §8: form and usage fixed. Left: heap field |
| `chat/commands/admin/AdminSkill.java` | 849 | audited, round 19 | game_loop/admin/skills.rs, pledge.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §1: add/remove/give/get/reset skills, browser pages, add_clan_skill fixed; Left: cast doCast, setskill persists |
| `chat/commands/admin/AdminSpawn.java` | 929 | audited, round 20 | game_loop/admin/spawn.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §1: name walk, instance/minions, Java lines, `//circlespawn`. Round 24: runtime respawn, `addNewSpawn`/`deleteSpawn` files, `//spawn_misc`. Left: territory `deleteSpawn` |
| `chat/commands/admin/AdminSummon.java` | 84 | audited, round 20 | game_loop/admin/spawn.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §3: Java lines, items via create_item |
| `chat/commands/admin/AdminSuperHaste.java` | 92 | audited, round 19 | game_loop/admin/teleport.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §8: levels 0-4, time, usage fixed |
| `chat/commands/admin/AdminTarget.java` | 75 | audited, round 18 | game_loop/admin/moderation.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §5: substring and replies fixed |
| `chat/commands/admin/AdminTargetSay.java` | 76 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §9: substring, NPC_GENERAL fixed |
| `chat/commands/admin/AdminTeleport.java` | 613 | audited, round 20 | game_loop/admin/teleport.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §4: recall (offline too), teleportToCharacter, sendhome, teleport_character (J), recall_npc, show_teleport |
| `chat/commands/admin/AdminTest.java` | 102 | audited, round 18 | game_loop/admin/gm_util.rs | Round 18 (`parity-audit-2026-12-24-round18-admin-characters.md`) §9: unknown skill silent fixed |
| `chat/commands/admin/AdminTransform.java` | 123 | audited, round 19 | game_loop/admin/transforms.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §9: target, sit/water/mount checks, usage fixed |
| `chat/commands/admin/AdminVitality.java` | 102 | audited, round 19 | game_loop/admin/character.rs | Round 19 (`parity-audit-2026-12-24-round19-admin-stats-items-skills.md`) §6: Java target lines; GM reports kept |
| `chat/commands/admin/AdminZone.java` | 184 | audited, round 20 | game_loop/admin/world_cmds.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §7: `zone.htm` + region lines, `//zones` removed. Left: spawn territories |
| `chat/commands/admin/AdminZoneBuild.java` | 118 | audited, round 20 | game_loop/admin/zone_build.rs | Round 20 (`parity-audit-2026-12-24-round20-admin-world.md`) §7: matching (R14b F162 kept) |

### chat/commands/user

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `chat/commands/user/ChannelDelete.java` | 62 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/ChannelInfo.java` | 60 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/ChannelLeave.java` | 72 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: order fixed |
| `chat/commands/user/ClanPenalty.java` | 94 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/ClanWarsList.java` | 137 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches; id 90 shadowed by InstanceZone, kept as Java |
| `chat/commands/user/Dismount.java` | 58 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches (no rented pets) |
| `chat/commands/user/InstanceZone.java` | 51 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/Loc.java` | 82 | audited, round 12 | game_loop/client/user_commands.rs, data/map_region.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: the RespawnZone region fixed |
| `chat/commands/user/Mount.java` | 49 | audited | game_loop/client/user_commands.rs | R2 pets §2.10 (`/mount` gates) |
| `chat/commands/user/MyBirthday.java` | 62 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/OlympiadStat.java` | 78 | audited | game_loop/client/user_commands.rs | R3 Olympiad "Compared": `/olympiadstat` |
| `chat/commands/user/PartyInfo.java` | 94 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches |
| `chat/commands/user/SiegeStatus.java` | 99 | audited | game_loop/client/user_commands.rs | PC second pass: "Siege kill / death counters and `/siegestatus`" |
| `chat/commands/user/Time.java` | 93 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: matches; `DisplayServerTime` (off) not ported |
| `chat/commands/user/Unstuck.java` | 122 | audited, round 12 | game_loop/client/user_commands.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §1: the refusals and the retail line fixed |

### chat/commands/voiced

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `chat/commands/voiced/AutoPlay.java` | 777 | audited, round 21 | game_loop/automation/play.rs, automation/use_items.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): panel blocks, Java's page filters/paging, login/logout persistence and resume. `EnableAutoPlay = False`. Left: servitor/pet skills not listed |
| `chat/commands/voiced/AutoPotion.java` | 81 | audited, round 21 | game_loop/automation/potions.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): matching. `AutoPotionsEnabled = false` |
| `chat/commands/voiced/Banking.java` | 89 | audited, round 21 | game_loop/social/chat.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): inventory update on the add (J). `BankingEnabled = False` |
| `chat/commands/voiced/CastleHandler.java` | 144 | n/a | - | Commented out of `MasterHandler`, never registered (PLAN R14a) |
| `chat/commands/voiced/ChangePassword.java` | 122 | n/a | game_loop/social/chat.rs | `AllowChangePassword = False`: Java never registers it; ported behind the same gate, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `chat/commands/voiced/ChatAdmin.java` | 187 | audited, round 21 | game_loop/admin/moderation.rs (`voiced_chat_admin`) | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): bare-command access right, Java's checks and replies, NO_CHAT, permanent ban without minutes (J). `ChatAdmin = True`, so live |
| `chat/commands/voiced/ClanHandler.java` | 96 | n/a | - | Commented out of `MasterHandler` (PLAN R14a) |
| `chat/commands/voiced/ExperienceGain.java` | 67 | audited, round 21 | game_loop/social/chat.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): matching; registered unconditionally, so live |
| `chat/commands/voiced/Lang.java` | 100 | n/a | - | `MultiLangEnable = False`; not ported |
| `chat/commands/voiced/Offline.java` | 69 | audited, round 21 | game_loop/commerce/offline_trade.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): registration gate fixed. Live (`EnableOfflineCommand = True`) |
| `chat/commands/voiced/OfflinePlay.java` | 113 | n/a | - | `EnableOfflinePlayCommand = False`; not ported |
| `chat/commands/voiced/Online.java` | 62 | audited, round 21 | game_loop/social/chat.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): matching. `EnableOnlineCommand = False` |
| `chat/commands/voiced/Premium.java` | 107 | audited, round 21 | game_loop/social/chat.rs, admin/premium.rs | Round 21 (`parity-audit-2026-12-24-round21-voiced-commands.md`, round21-voiced-commands): float format and markup. `EnablePremiumSystem = False`. Left: dates in UTC |
| `chat/commands/voiced/Wedding.java` | 456 | n/a | - | `AllowWedding = False`; D7 leaves Wedding off |

### conditions

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `conditions/CategoryTypeCondition.java` | 57 | n/a | - | Dead in Java: nothing asks `ConditionHandler` (PLAN R14a) |
| `conditions/NpcLevelCondition.java` | 43 | n/a | - | Dead in Java (PLAN R14a) |
| `conditions/PlayerLevelCondition.java` | 43 | n/a | - | Dead in Java (PLAN R14a) |

### dailymissions

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `dailymissions/BossDailyMissionHandler.java` | 120 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/CeremonyOfChaosDailyMissionHandler.java` | 91 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/FishingDailyMissionHandler.java` | 102 | audited, round 12 | game_loop/clans/mission.rs | R4 fishing "Compared"; Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/JoinClanDailyMissionHandler.java` | 86 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches (F119 kept) |
| `dailymissions/LevelDailyMissionHandler.java` | 116 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches (F14 kept) |
| `dailymissions/LoginMonthDailyMissionHandler.java` | 67 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/LoginWeekendDailyMissionHandler.java` | 74 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches (F118 kept) |
| `dailymissions/OlympiadDailyMissionHandler.java` | 107 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/QuestDailyMissionHandler.java` | 93 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |
| `dailymissions/SiegeDailyMissionHandler.java` | 95 | audited, round 12 | game_loop/clans/mission.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §5: matches |

### items

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `items/Appearance.java` | 61 | audited, round 10 | game_loop/items/appearance.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/BeastSoulShot.java` | 161 | audited | game_loop/items/shots.rs, servitor/shots.rs | R1 §A Shots; PC "Summon auto-shots … beast shots by hand", second pass |
| `items/BeastSpiritShot.java` | 162 | audited | game_loop/items/shots.rs, servitor/shots.rs | R1 §A Shots; PC "Blessed Beast Spiritshot" |
| `items/BlessedSoulShots.java` | 131 | n/a | - | No item in the dist names it (PLAN R14a) |
| `items/BlessedSpiritShot.java` | 122 | audited | game_loop/items/shots.rs | R1 §A Shots; PC "Shots and enchanting" |
| `items/Book.java` | 63 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Bypass.java` | 58 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Calculator.java` | 42 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/ChangeAttributeCrystal.java` | 74 | audited | game_loop/items/attributes.rs | R2 crafting "Compared" |
| `items/CharmOfCourage.java` | 87 | audited, round 10 | game_loop/items/etc_item.rs, combat/death/player_death.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Elixir.java` | 40 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/EnchantAttribute.java` | 58 | audited | game_loop/items/attributes.rs | R2 crafting "Compared": `EnchantAttribute` handler |
| `items/EnchantScrolls.java` | 65 | audited | game_loop/items/enchant.rs | R1 §A Enchanting; PC "Enchant gates …", "Enchant messages" |
| `items/EventItem.java` | 114 | n/a | - | No item in the dist names it (PLAN R14a) |
| `items/ExtractableItems.java` | 272 | audited, round 10 | game_loop/items/etc_item.rs (`extract_item`) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/FatedSupportBox.java` | 146 | audited, round 10 | game_loop/items/support_boxes.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/FishShots.java` | 99 | audited | game_loop/items/shots.rs | PC second pass "Fishing shots (`FishShots`, gold shot)"; R4 fishing "Compared" |
| `items/Harvester.java` | 69 | audited | game_loop/items/etc_item.rs (`use_harvester`) | R4 manor "Compared": `Harvester.onItemUse` |
| `items/ItemSkills.java` | 45 | audited, round 10 | game_loop/items/etc_item.rs (`use_item_skills`) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/ItemSkillsTemplate.java` | 262 | audited, round 10 | game_loop/items/etc_item.rs, items/item_reuse.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Maps.java` | 46 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/MercTicket.java` | 122 | audited, round 10 | game_loop/siege/mercenaries.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/NicknameColor.java` | 43 | audited, round 10 | game_loop/character/nickname.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/PaulinasSupportBox.java` | 731 | audited, round 10 | game_loop/items/support_boxes.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/PetFood.java` | 103 | audited, round 10 | game_loop/servitor/feeding.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Recipes.java` | 120 | audited | game_loop/commerce/crafting.rs | R2 crafting "Compared": `Recipes` item handler |
| `items/RollingDice.java` | 102 | audited, round 10 | game_loop/items/etc_item.rs (`roll_dice`) | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/Seed.java` | 102 | audited | game_loop/items/etc_item.rs, manor | R4 manor §4.2 and "Compared" |
| `items/SoulShots.java` | 128 | audited | game_loop/items/shots.rs | R1 §A Shots; PC "Shots and enchanting" |
| `items/SpecialXMas.java` | 42 | audited, round 10 | game_loop/items/etc_item.rs | Round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`) |
| `items/SpiritShot.java` | 122 | audited | game_loop/items/shots.rs | R1 §A Shots; PC "Shots and enchanting" |
| `items/SummonItems.java` | 80 | audited | game_loop/items/etc_item.rs (`summon_item_allowed`) | R2 pets "Compared": `SummonItems` guards |

### punishments

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `punishments/BanHandler.java` | 116 | audited, round 12 | game_loop/moderation/punishment.rs | Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §2: the lobby session fixed |
| `punishments/ChatBanHandler.java` | 202 | audited, round 12 | game_loop/moderation/punishment.rs | R2 chat §1.5–1.6; Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §2: the messages fixed |
| `punishments/JailHandler.java` | 285 | audited, round 12 | game_loop/moderation/punishment.rs | PC jail rows; Round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`) §2: the delayed teleport, pages and lines fixed |

### skill/conditions

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `skill/conditions/BuildCampSkillCondition.java` | 107 | audited | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | R3 sieges §5.1 |
| `skill/conditions/CanAddMaxEntranceInzoneSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/CanMountForEventSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/CanSummonMultiSkillCondition.java` | 75 | audited | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions.rs | R2 pets "Compared" |
| `skill/conditions/CanSummonPetSkillCondition.java` | 81 | audited | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | R2 pets "Compared" |
| `skill/conditions/CanSummonSiegeGolemSkillCondition.java` | 80 | audited, round 10 | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | `parity-audit-2026-12-23-round10-skill-conditions.md` |
| `skill/conditions/CanSummonSkillCondition.java` | 58 | audited | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | R2 pets "Compared" |
| `skill/conditions/CanTransformInDominionSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/MaxMpSkillCondition.java` | 46 | n/a | - | Registered under the name `MaxMpSkillCondition`, which no skill XML uses |
| `skill/conditions/NotFearedSkillCondition.java` | 44 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpBaseStatSkillCondition.java` | 86 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpCheckFlagSkillCondition.java` | 77 | audited, round 10 | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | `parity-audit-2026-12-23-round10-skill-conditions.md` |
| `skill/conditions/OpCheckOnGoingEventCampaignSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpCheckPcbangPointSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpFishingCastSkillCondition.java` | 44 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpFishingPumpingSkillCondition.java` | 44 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpFishingReelingSkillCondition.java` | 44 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpInZoneSkillCondition.java` | 48 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpMagicWeaponSkillCondition.java` | 45 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpNonMagicWeaponSkillCondition.java` | 45 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpNotInEventSkillCondition.java` | 43 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpNotTerritorySkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpOlympiadSkillCondition.java` | 43 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpRestartPointSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpTargetAllItemTypeSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpTargetArmorTypeSkillCondition.java` | 120 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpTargetMyPledgeAcademySkillCondition.java` | 46 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpTargetWeaponAttackTypeSkillCondition.java` | 76 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpTerritorySkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/OpUseFirecrackerSkillCondition.java` | 40 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/PossessHolythingSkillCondition.java` | 77 | audited | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions/handlers.rs | R3 sieges "Compared" |
| `skill/conditions/TargetAffectedBySkillSkillCondition.java` | 60 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/conditions/TargetNotAffectedBySkillSkillCondition.java` | 60 | n/a | - | No skill, item or option XML in the dist names it |
| all other 89 files | 4740 | audited, round 10 (`parity-audit-2026-12-23-round10-skill-conditions.md`) | data/skill_data/conditions.rs (condition parser) → game_loop/skills/conditions.rs | BuildAdvanceBaseSkillCondition (40), CanBookmarkAddSlotSkillCondition (56), CanChangeVitalItemCountSkillCondition (40), CanEnchantAttributeSkillCondition (40), CanRefuelAirshipSkillCondition (51), CanSummonCubicSkillCondition (51), CanTransformSkillCondition (95), CanUntransformSkillCondition (58), CanUseInBattlefieldSkillCondition (44), CanUseInDragonLairSkillCondition (40), CanUseSwoopCannonSkillCondition (44), CanUseVitalityIncreaseItemSkillCondition (47), CannotUseInTransformSkillCondition (42), CheckLevelSkillCondition (65), CheckSexSkillCondition (42), ConsumeBodySkillCondition (54), EnergySavedSkillCondition (42), EquipArmorSkillCondition (93), EquipShieldSkillCondition (42), EquipSigilSkillCondition (46), EquipWeaponSkillCondition (54), EquippedCloakEnchantSkillCondition (59), NotInUnderwaterSkillCondition (40), Op1hWeaponSkillCondition (75), Op2hWeaponSkillCondition (75), OpAffectedBySkillSkillCondition (55), OpAgathionEnergySkillCondition (40), OpAlignmentSkillCondition (62), OpBlinkSkillCondition (74), OpCallPcSkillCondition (76), OpCanEscapeSkillCondition (39), OpCanNotUseAirshipSkillCondition (40), OpCannotUseTargetWithPrivateStoreSkillCondition (39), OpChangeWeaponSkillCondition (56), OpCheckAbnormalSkillCondition (65), OpCheckAccountTypeSkillCondition (39), OpCheckCastRangeSkillCondition (49), OpCheckClassListSkillCondition (75), OpCheckClassSkillCondition (64), OpCheckCrtEffectSkillCondition (39), OpCheckResidenceSkillCondition (63), OpCheckSkillListSkillCondition (82), OpCheckSkillSkillCondition (61), OpCompanionSkillCondition (58), OpEnchantRangeSkillCondition (40), OpEncumberedSkillCondition (59), OpEnergyMaxSkillCondition (49), OpEquipItemSkillCondition (111), OpExistNpcSkillCondition (62), OpHaveSummonSkillCondition (39), OpHaveSummonedNpcSkillCondition (55), OpHomeSkillCondition (70), OpInSiegeSkillCondition (80), OpInstantzoneSkillCondition (44), OpMainjobSkillCondition (39), OpNeedAgathionSkillCondition (39), OpNeedSummonOrPetSkillCondition (69), OpNotAffectedBySkillSkillCondition (55), OpNotCursedSkillCondition (39), OpNotInPeacezoneSkillCondition (44), OpNotInstantzoneSkillCondition (39), OpNotOlympiadSkillCondition (39), OpPeacezoneSkillCondition (40), OpPkcountSkillCondition (59), OpPledgeSkillCondition (44), OpResurrectionSkillCondition (116), OpSiegeHammerSkillCondition (44), OpSkillAcquireSkillCondition (50), OpSkillSkillCondition (52), OpSocialClassSkillCondition (55), OpSoulMaxSkillCondition (41), OpStriderSkillCondition (44), OpSubjobSkillCondition (39), OpSweeperSkillCondition (76), OpTargetDoorSkillCondition (49), OpTargetNpcSkillCondition (46), OpTargetPcSkillCondition (39), OpUnlockSkillCondition (40), OpUsePraseedSkillCondition (40), OpWyvernSkillCondition (40), RemainCpPerSkillCondition (45), RemainHpPerSkillCondition (64), RemainMpPerSkillCondition (45), SoulSavedSkillCondition (42), TargetItemCrystalTypeSkillCondition (40), TargetMyMenteeSkillCondition (45), TargetMyPartySkillCondition (67), TargetMyPledgeSkillCondition (46), TargetRaceSkillCondition (49) |

### skill/effects

Rows for every effect that was audited, partly audited, named in an audit's "Not reached" list, or is n/a; then one row per port family for the rest (each name with its line count).

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `skill/effects/AbstractConditionalHpEffect.java` | 112 | audited, round 13 | data/skill_data/build/effect.rs, `EFFECT_REGISTRY` | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): `hpPercent` on the four carriers that declare it; matches |
| `skill/effects/AbstractStatAddEffect.java` | 55 | audited, round 13 | data/skill_data/build/effect.rs, `EFFECT_REGISTRY` | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): `amount` default 0 (F); the declared `armorType` is kept (J, fixed) |
| `skill/effects/AbstractStatEffect.java` | 172 | audited, round 13 | data/skill_data/build/effect.rs, `EFFECT_REGISTRY` | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): mode default, `amount` default 0 (F), item-type masks; `inCombat`/`magicWeapon`/`twoHandWeapon` have no registry carrier |
| `skill/effects/AbstractStatPercentEffect.java` | 59 | audited, round 13 | data/skill_data/build/effect.rs, `PERCENT_EFFECTS` | Round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): always PER, `amount` default 1; the declared `weaponType`/`armorType` is kept (J, fixed) |
| `skill/effects/AddMaxPhysicalCriticalRate.java` | 35 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/ApplySkillEffects.java` | 70 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/BlockTarget.java` | 53 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/CallPc.java` | 185 | audited, round 12 | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | Round 12 (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) CallPc section |
| `skill/effects/ChangeFishingMastery.java` | 31 | audited, round 8 | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | Round 8 (`parity-audit-2026-12-23-round8-effects-heal-buff.md`) "Compared" (a dummy effect) |
| `skill/effects/CpHealOverTime.java` | 95 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/CreateItem.java` | 64 | audited | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | R2 crafting "Compared" |
| `skill/effects/Crystallize.java` | 65 | audited, round 11 | data/skill_data/build/stats.rs → game_loop/stats/ | R2 crafting "Compared" (the crystallize packets and skill 248 grade); round 11 (`parity-audit-2026-12-23-round11-stat-effects.md`) "Compared" (the effect) |
| `skill/effects/DispelCaster.java` | 78 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/DoubleCast.java` | 90 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/Escape.java` | 85 | audited, round 13 | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/effects/escape.rs, game_loop/skills/instant.rs | R1 §A Resurrection (instance exit); PC "Leaving an instance by … Escape"; round 13 (`parity-audit-2026-12-23-round13-utility-effects.md`) §1 and "Compared" (the rest) |
| `skill/effects/FatalBlowRateDefence.java` | 35 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/FishingExpSpBonus.java` | 35 | audited, round 13 | data/skill_data/registry.rs `EFFECT_REGISTRY` (stat modifier) → game_loop/stats/ | R4 fishing "Not reached" (stat wiring); round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`): name → stat → PER matches |
| `skill/effects/GiveClanReputation.java` | 78 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/GiveExpAndSp.java` | 75 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/Harvesting.java` | 149 | audited | data/skill_data/build/gathering.rs → game_loop/skills/effects/gathering.rs | R4 manor "Compared" |
| `skill/effects/HeadquarterCreate.java` | 65 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R3 sieges §5.2 |
| `skill/effects/HpLimit.java` | 35 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/HpToOwner.java` | 89 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/OpenCommonRecipeBook.java` | 72 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R2 crafting "Compared" |
| `skill/effects/OpenDwarfRecipeBook.java` | 72 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R2 crafting "Compared" |
| `skill/effects/RebalanceHPSummon.java` | 112 | audited, round 8 | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | Round 8 (`parity-audit-2026-12-23-round8-effects-heal-buff.md`) RebalanceHP section |
| `skill/effects/ReduceDamage.java` | 65 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/ReplaceSkillBySkill.java` | 199 | audited, round 8 | data/skill_data/build/control.rs → game_loop/skills/effects/control.rs, game_loop/skills/replace.rs | `parity-audit-2026-12-23-round8-effects-control.md` |
| `skill/effects/Resurrection.java` | 77 | audited | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | R1 §A Resurrection; PC "Kills, death, resurrection", second pass (dialog) |
| `skill/effects/ResurrectionSpecial.java` | 108 | audited | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | R1 §A; PC "ResurrectionSpecial's reviver"; instance allow-list left open (R1 status) |
| `skill/effects/SacrificeSummon.java` | 66 | audited, round 8 | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | Round 8 (`parity-audit-2026-12-23-round8-effects-heal-buff.md`) "Compared" |
| `skill/effects/ServitorShare.java` | 98 | audited, round 11 | data/skill_data/build/stats.rs → game_loop/stats/, game_loop/servitor/stats.rs | Round 11 (`parity-audit-2026-12-23-round11-stat-effects.md`) "Compared" |
| `skill/effects/SetCp.java` | 63 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/SetHp.java` | 59 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/ShotsBonus.java` | 35 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/Sow.java` | 136 | audited | data/skill_data/build/gathering.rs → game_loop/skills/effects/gathering.rs | R4 manor §4 and "Compared" |
| `skill/effects/SpeedLimit.java` | 35 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/StatAddForLevel.java` | 69 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/StatMulForLevel.java` | 69 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/Summon.java` | 125 | audited | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | R2 pets §1.3 and "Compared" |
| `skill/effects/SummonMulti.java` | 123 | audited | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | R2 pets §1.3 and "Compared" |
| `skill/effects/SummonPet.java` | 121 | audited | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | R2 pets §1.11 and "Compared" |
| `skill/effects/TakeCastle.java` | 58 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R3 sieges "Compared" |
| `skill/effects/TakeCastleStart.java` | 59 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R3 sieges "Compared" (apart from 1.2) |
| `skill/effects/TakeFort.java` | 57 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R3 sieges "Compared"; PC fortress row |
| `skill/effects/TakeFortStart.java` | 59 | audited | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | R3 sieges "Compared" |
| `skill/effects/TeleportToSummon.java` | 100 | audited, round 12 | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | Round 12 (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) summons section |
| `skill/effects/TriggerSkillWithDelay.java` | 122 | n/a | - | No skill, item or option XML in the dist names it |
| `skill/effects/Unsummon.java` | 92 | audited, round 12 | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | Round 12 (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) summons section |

| Family (all **ported, not audited** unless marked) | Files | Lines | Port location | Files (lines) |
|---|---:|---:|---|---|
| Typed stat effects (`build/stats.rs`): **audited, round 11** (`parity-audit-2026-12-23-round11-stat-effects.md`) | 65 | 3941 | data/skill_data/build/stats.rs → game_loop/stats/ | AgathionSlot (35), AttackAttribute (75), AttackAttributeAdd (91), CraftRate (35), CraftingCritical (31), CriticalDamage (31), CriticalDamagePosition (77), CriticalRatePositionBonus (77), DamageBlock (45), DamageByAttack (83), DamageShield (31), DefenceAttribute (75), DefenceCriticalDamage (31), DefenceCriticalRate (31), DefenceMagicCriticalDamage (31), DefenceMagicCriticalRate (31), DefencePhysicalSkillCriticalDamage (36), EnlargeAbnormalSlot (55), EnlargeSlot (80), ExpModify (31), FocusMaxMomentum (64), FocusMomentum (89), FocusSouls (71), GetMomentum (79), HitNumber (31), InstantKillResist (42), JewelSlot (31), Lucky (39), MagicCriticalDamage (31), MagicMpCost (75), MagicalSkillPower (35), MpConsumePerLevel (67), MpShield (31), MpVampiricAttack (49), NightStatModify (128), NoblesseBless (53), Passive (67), PhysicalShieldAngleAll (37), PhysicalSkillCriticalDamage (31), PhysicalSkillPower (31), PolearmSingleTarget (52), ProtectionBlessing (46), ReduceDropPenalty (77), ReflectSkill (45), ResistAbnormalByCategory (53), ResistDispelByCategory (53), Reuse (75), SkillEvasion (51), SkillMastery (43), SkillTurning (67), SoulEating (95), SpModify (31), Speed (99), SphericBarrier (60), StatBonusSkillCritical (73), StatBonusSpeed (73), StatByMoveType (61), StatUp (75), SummonPoints (31), TalismanSlot (55), TransferDamageToPlayer (53), TwoHandedBluntBonus (250), TwoHandedSwordBonus (250), VampiricAttack (45), VampiricDefence (35) |
| Crowd control, blocks, flags (`build/control.rs`): **audited, round 8** (`parity-audit-2026-12-23-round8-effects-control.md`) | 43 | 3374 | data/skill_data/build/control.rs → game_loop/skills/effects/control.rs | AbnormalShield (63), AirBind (127), Betray (60), Blink (99), BlinkSwap (77), BlockAbnormalSlot (59), BlockAction (89), BlockActions (120), BlockChat (63), BlockControl (46), BlockEscape (38), BlockMove (46), BlockParty (56), BlockResurrection (38), BlockSkill (90), Bluff (66), BuffBlock (38), CallRandomSkill (65), ChangeBody (75), Compelling (86), Confuse (86), ConvertItem (176), DebuffBlock (38), Detection (76), DisableSkill (91), DisableTargeting (51), Disarmor (143), Distrust (88), FakeDeath (91), Fear (106), Hide (80), KnockBack (212), Mute (64), PhysicalDamageMute (47), PhysicalMute (57), PullBack (85), ResistSkill (74), Root (70), SilentMove (41), TransferHate (80), Transformation (75), TriggerSkillByHpPercent (81), Untargetable (61) |
| Heals, restores, buffs (`build/support.rs`): **audited, round 8** (`parity-audit-2026-12-23-round8-effects-heal-buff.md`) | 32 | 3074 | data/skill_data/build/support.rs → game_loop/skills/effects/support.rs | AbsorbDamage (125), AddPcCafePoints (68), AddTeleportBookmarkSlot (58), AttackBehind (37), CallTargetParty (64), CheatDeath (144), Cp (103), CpHeal (96), CpHealPercent (93), CreateCommonItem (64), DetectHiddenObjects (59), Feed (72), FlipBlock (80), GiveItemByExp (92), Heal (164), HealEffect (35), HealPercent (124), Hp (109), HpByLevel (65), HpCpHeal (205), HpCpHealCritical (37), ManaHeal (99), ManaHealByLevel (143), ManaHealPercent (100), Mp (108), ProtectDeathPenalty (37), RebalanceHP (164), Recovery (49), RemoveEquipPenalty (65), Restoration (98), RestorationRandom (190), TeleportToPlayer (127) |
| Plain stat effects in `EFFECT_REGISTRY` (`skill_data/registry.rs`): **audited, round 13** (`parity-audit-2026-12-23-round13-stat-registries.md`); `ImmobileDamageBonus`, `ImmobileDamageResist` and the three `PveRaid*DamageBonus` have no registry entry and no dist carrier | 83 | 2808 | data/skill_data/registry.rs `EFFECT_REGISTRY` (stat modifier) → game_loop/stats/ | Accuracy (31), AddMaxMagicCriticalRate (35), AdditionalPotionCp (35), AdditionalPotionHp (35), AdditionalPotionMp (35), AreaDamage (31), AutoAttackDamageBonus (35), BonusDropAdena (35), BonusDropAmount (35), BonusDropRate (35), BonusRaidPoints (35), BonusSpoilRate (35), Breath (31), CounterPhysicalSkill (31), CpRegen (31), CriticalRate (67), CubicMastery (31), DamageShieldResist (31), DragonWeaponDefence (35), EnchantRate (35), FatalBlowRate (31), FocusEnergy (31), GetDamageLimit (31), HateAttack (31), HpRegen (31), ImmobileDamageBonus (36), ImmobileDamageResist (36), LimitCp (31), LimitHp (31), LimitMp (31), MagicAccuracy (31), MagicCriticalRate (31), MagicalAbnormalResist (31), MagicalAttack (36), MagicalAttackSpeed (31), MagicalDefence (31), MagicalEvasion (31), MagicalSuccessResistance (31), ManaCharge (31), MaxCp (63), MaxHp (66), MaxMp (63), MpRegen (31), PhysicalAbnormalResist (31), PhysicalAttack (36), PhysicalAttackRange (31), PhysicalAttackSpeed (31), PhysicalDefence (31), PhysicalEvasion (31), PhysicalSkillCriticalRate (35), PveMagicalSkillDamageBonus (31), PveMagicalSkillDefenceBonus (31), PvePhysicalAttackDamageBonus (31), PvePhysicalAttackDefenceBonus (31), PvePhysicalSkillDamageBonus (31), PvePhysicalSkillDefenceBonus (31), PveRaidMagicalSkillDamageBonus (35), PveRaidMagicalSkillDefenceBonus (31), PveRaidPhysicalAttackDamageBonus (35), PveRaidPhysicalAttackDefenceBonus (31), PveRaidPhysicalSkillDamageBonus (35), PveRaidPhysicalSkillDefenceBonus (31), PvpMagicalSkillDamageBonus (31), PvpMagicalSkillDefenceBonus (31), PvpPhysicalAttackDamageBonus (31), PvpPhysicalAttackDefenceBonus (31), PvpPhysicalSkillDamageBonus (31), PvpPhysicalSkillDefenceBonus (31), RealDamageResist (35), RearDamage (35), ReduceCancel (31), ReflectMagic (31), SafeFallHeight (31), ShieldDefence (31), ShieldDefenceRate (31), SkillMasteryRate (31), SkillPowerAdd (35), TransferDamageToSummon (31), VitalityExpRate (35), VitalityPointsRate (31), WeightLimit (31), WeightPenalty (31), WorldChatPoints (31) |
| Damage (`build/damage.rs`): **audited, round 7** (`parity-audit-2026-12-23-round7-effects-damage.md`) | 20 | 2578 | data/skill_data/build/damage.rs → game_loop/skills/effects/damage.rs | Backstab (94), DeathLink (85), EnergyDamage (171), FatalBlow (133), HpDrain (102), Lethal (135), MagicalAbnormalDispelDamage (89), MagicalDamage (129), MagicalDamageByAbnormal (88), MagicalDamageByAbnormalSlot (123), MagicalDamageMp (135), MagicalDamageRange (103), MagicalSoulDamage (99), PhysicalDamage (229), PhysicalDamageHpLink (142), PhysicalDamageSaveHp (161), PhysicalDamageWeaponBonus (177), PhysicalSoulDamage (172), RealDamage (112), SoulBlow (99) |
| Utility: teleports, items, rewards, flags (`build/utility.rs`): **audited, round 13** (`parity-audit-2026-12-23-round13-utility-effects.md`) | 33 | 2573 | data/skill_data/build/utility.rs → game_loop/skills/effects.rs, game_loop/skills/instant.rs | AddSkillBySkill (80), CallLearnedSkill (58), CallSkill (122), ChangeFace (57), ChangeHairColor (57), ChangeHairStyle (57), ClassChange (118), CrystalGradeModify (60), EnableCloak (52), Flag (52), FlyAway (71), GiveFame (59), GiveRecommendation (84), GiveSp (54), GiveXp (74), IgnoreDeath (37), KarmaCount (92), LimitSkill (134), OpenChest (73), OpenDoor (73), PkCount (61), RecoverVitalityInPeaceZone (95), RefuelAirship (59), ResetInstanceEntry (74), ReuseSkillById (84), SendSystemMessageToClan (63), SetSkill (63), Teleport (73), TeleportToNpc (107), TeleportToTarget (89), TrackLimitedSkill (176), TriggerSkill (97), VitalityPointUp (68) |
| Summoning and servitors (`build/summoning.rs`): **audited, round 12** (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) | 19 | 1531 | data/skill_data/build/summoning.rs → game_loop/skills/effects/summoning.rs, game_loop/servitor/ | CallParty (60), CheapShot (37), Disarm (109), DuelistFury (49), Faceoff (45), Grow (60), HairAccessorySet (56), ImmobilePetBuff (53), ModifyVital (124), Ride (57), SummonAgathion (72), SummonCubic (120), SummonHallucination (103), SummonNpc (210), SummonTrap (95), TrapDetect (64), TrapRemove (95), UnsummonAgathion (66), UnsummonServitors (56) |
| Triggers (`build/triggers.rs`): **audited, round 7** (`parity-audit-2026-12-23-round7-effects-damage.md`) | 8 | 1229 | data/skill_data/build/triggers.rs → game_loop/skills/effects/triggers.rs | TriggerSkillByAvoid (127), TriggerSkillByDamageDealt (238), TriggerSkillByDamageReceived (200), TriggerSkillByDeathBlow (115), TriggerSkillByKill (80), TriggerSkillByMagicType (165), TriggerSkillBySkill (159), TriggerSkillBySkillDamage (145) |
| Over-time effects (`build/ticks.rs`): **audited, round 8** (`parity-audit-2026-12-23-round8-effects-heal-buff.md`) | 11 | 1078 | data/skill_data/build/ticks.rs → game_loop/skills/effects/ticks.rs | CallSkillOnActionTime (99), ChameleonRest (99), DamOverTime (112), DamOverTimePercent (87), HealOverTime (116), MagicalDamageOverTime (93), ManaDamOverTime (66), ManaHealOverTime (95), Relax (106), SkillTurningOverTime (62), Synergy (143) |
| Dispel (`build/dispel.rs`): **audited, round 7** (`parity-audit-2026-12-23-round7-effects-damage.md`) | 7 | 786 | data/skill_data/build/dispel.rs → game_loop/skills/effects/dispel.rs | AbnormalTimeChange (162), DispelAll (53), DispelByCategory (146), DispelBySlot (105), DispelBySlotMyself (79), DispelBySlotProbability (155), StealAbnormal (86) |
| Aggro and targeting (`build/aggro.rs`): **audited, round 12** (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) | 9 | 653 | data/skill_data/build/aggro.rs → game_loop/skills/effects/aggro.rs | AddHate (76), DeleteHate (73), DeleteHateOfMe (73), DeleteTopAgro (72), GetAgro (82), RandomizeHate (95), TargetCancel (66), TargetMe (57), TargetMeProbability (59) |
| Gathering: sweep, sow, harvest, chests (`build/gathering.rs`): **audited, round 12** (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`) | 4 | 323 | data/skill_data/build/gathering.rs → game_loop/skills/effects/gathering.rs | ConsumeBody (61), Plunder (106), Spoil (71), Sweeper (85) |
| Traits (`build/traits.rs`): **audited, round 7** (`parity-audit-2026-12-23-round7-effects-damage.md`) | 2 | 150 | data/skill_data/build/traits.rs → game_loop/skills/effects/traits.rs | AttackTrait (68), DefenceTrait (82) |

### skill/targets (incl. affectobject, affectscope)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `skill/targets/FortressFlagpole.java` | 55 | audited, round 11 | data/skill_data/build.rs → game_loop/skills/cast/target.rs, game_loop/skills/affect.rs | Round 11 (`parity-audit-2026-12-23-round11-targets-scopes.md`): matches |
| `skill/targets/HolyThing.java` | 54 | audited, round 11 | data/skill_data/build.rs → game_loop/skills/cast/target.rs, game_loop/skills/affect.rs | Round 11 (`parity-audit-2026-12-23-round11-targets-scopes.md`): matches |
| `skill/targets/PcBody.java` | 126 | audited | data/skill_data/build.rs → game_loop/skills/cast/target.rs, game_loop/skills/affect.rs | PC "Resurrection on a siege field (`targethandlers/PcBody`)": matches |
| all other 49 files | 4227 | audited, round 11 | data/skill_data/build.rs → game_loop/skills/cast/target.rs, game_loop/skills/affect.rs | Round 11 (`parity-audit-2026-12-23-round11-targets-scopes.md`): AdvanceBase (54), Artillery (59), DoorTreasure (55), Enemy (153), EnemyNot (104), EnemyOnly (153), Ground (82), Item (42), MyMentor (53), MyParty (53), None (41), NpcBody (101), Others (49), OwnerPet (45), Self (54), Summon (47), Target (99), WyvernTarget (42), affectobject/All (39), affectobject/Clan (59), affectobject/Friend (136), affectobject/FriendPc (130), affectobject/HiddenPlace (40), affectobject/Invisible (40), affectobject/NotFriend (179), affectobject/NotFriendPc (163), affectobject/ObjectDeadNpcBody (44), affectobject/UndeadRealEnemy (46), affectobject/WyvernObject (42), affectscope/DeadParty (106), affectscope/DeadPartyPledge (108), affectscope/DeadPledge (101), affectscope/DeadUnion (118), affectscope/Fan (107), affectscope/FanPB (99), affectscope/Party (164), affectscope/PartyPledge (105), affectscope/Pledge (106), affectscope/PointBlank (120), affectscope/Range (128), affectscope/RangeSortByHp (113), affectscope/RingRange (96), affectscope/Single (63), affectscope/Square (116), affectscope/SquarePB (108), affectscope/StaticObjectScope (95), affectscope/SummonExceptMaster (82), affectscope/ValakasScope (44), affectscope/WyvernScope (44) |

## Suggested next audits

Today 11.6 % of units and 12.7 % of lines are audited. The denominator, n/a
left out, is 747 units and 75,975 lines. More than 90 % by units needs about
590 more units; by lines it needs the admin commands too, which hold 21,197
lines (28 %). Batches 1–11 bring lines to about 70 % and units to about 88 %.
The four admin batches bring both to about 99 %. Ordered by gameplay impact:

| # | Batch | Units | Java lines | Port side to read |
|---|---|---:|---:|---|
| 1 | **Damage, triggers, traits, dispel effects.** Audited, round 7 (`parity-audit-2026-12-23-round7-effects-damage.md`). All of `build/damage.rs` (PhysicalDamage, MagicalDamage, FatalBlow, EnergyDamage, the soul and HpLink variants, DeathLink, Lethal, …), the 8 triggers, both trait effects, the 7 dispels | 37 | 4,743 | `data/skill_data/build/{damage,triggers,traits,dispel}.rs`, `game_loop/skills/effects/` same names, `model/formulas/` |
| 2 | **Crowd control and blocks.** Audited, round 8 (`parity-audit-2026-12-23-round8-effects-control.md`). All of `build/control.rs`: roots, fear, confuse, knock-back, pull-back, air bind, the mute family, the Block* flags, hide, fake death, transformation, disarmor | 44 | 3,573 | `build/control.rs`, `skills/effects/control.rs` |
| 3 | **Heals, restores, buffs, over-time.** Audited, round 8 (`parity-audit-2026-12-23-round8-effects-heal-buff.md`). `build/support.rs` remainder plus the 11 `build/ticks.rs` effects (DoT/HoT, MP drain, ManaHealOverTime) | 46 | 4,361 | `build/{support,ticks}.rs`, `skills/effects/{support,ticks,vitals}.rs` |
| 4 | **Items and clicks a player meets first.** Audited, round 10 (`parity-audit-2026-12-23-round10-item-click-handlers.md`). ItemSkills (4,274 items), ExtractableItems (2,912), ItemSkillsTemplate, Elixir, Appearance, Book, Bypass, MercTicket, the support boxes, RollingDice, NicknameColor, Maps/Calculator/SpecialXMas, the rest of CharmOfCourage and PetFood; the 10 click handlers (NpcClick, DoorClick, PlayerClick, PetClick, SummonClick, …); the remaining user actions (SocialAction, SitStand, PrivateStore, RunWalk, BotReport, AirshipAction, tactical signs); NpcShiftClick | 36 | 4,204 | `items/etc_item.rs`, `items/support_boxes.rs`, `combat/target.rs`, `client/actions.rs`, `admin/npc_info.rs`, `npc/view.rs` |
| 5 | **Skill conditions.** Audited, round 10 (`parity-audit-2026-12-23-round10-skill-conditions.md`). The 91 ported ones not yet compared (the `Op*`, `Remain*`, `Equip*`, `Target*`, `Can*` families); 54 lines on average, so one batch | 91 | 4,897 | `data/skill_data/conditions.rs` condition parser, `game_loop/skills/conditions.rs` |
| 6 | **Targets, affect scopes, affect objects.** Audited, round 11 (`parity-audit-2026-12-23-round11-targets-scopes.md`). All 52 but PcBody (FortressFlagpole is in R3's "Not reached") | 51 | 4,336 | `data/skill_data/build.rs`, `game_loop/skills/cast/target.rs`, `game_loop/skills/affect.rs` |
| 7 | **Typed stat effects.** Audited, round 11 (`parity-audit-2026-12-23-round11-stat-effects.md`). All of `build/stats.rs` (64 effects plus the 3 that also sit in the registry) | 67 | 4,104 | `build/stats.rs`, `game_loop/stats/` |
| 8 | **NPC bypass, board, user commands, missions, punishments.** Audited, round 12 (`parity-audit-2026-12-23-round12-bypass-board-commands.md`). Bypass ChatLink, Link, ScriptLink, NpcViewMod, Observation, PlayerHelp, TerritoryStatus, TutorialClose, EnsoulWindow, Wear, the rest of ReleaseAttribute; boards Friends/Mail/Memo/Homepage; 12 user commands (`/unstuck`, `/loc`, `/partyinfo`, the channel trio, …); the 10 daily-mission handlers; Ban/ChatBan/Jail | 40 | 4,584 | `client/bypass.rs`, `quests/dispatch.rs`, `npc/view.rs`, `community_board/`, `client/user_commands.rs`, `clans/mission.rs`, `moderation/punishment.rs` |
| 9 | **Summoning, gathering, aggro effects.** Audited, round 12 (`parity-audit-2026-12-23-round12-summon-gather-aggro.md`). The 21 summoning effects not audited (CallPc, ServitorShare, RebalanceHPSummon, SacrificeSummon, TeleportToSummon, Unsummon are R2/R3 "Not reached"), the 4 other gathering effects (ConsumeBody, Plunder, Spoil, Sweeper), the 9 aggro effects. The port's summoning parser also holds Disarm, CheapShot, DuelistFury, Faceoff, Grow, Ride, the cubic, agathion, trap and NPC summons | 34 | 2,784 | `build/{summoning,gathering,aggro}.rs`, `skills/effects/` same names, `servitor/` |
| 10 | **Utility effects.** Audited, round 13 (`parity-audit-2026-12-23-round13-utility-effects.md`; TeleportToSummon in round 12). The 35 `build/utility.rs` effects not yet compared: teleports, Escape's remainder, XP/SP/fame/recommendation rewards, CallSkill and limited-skill tracking, class change, open door/chest, fly-away, cloak and grade modifiers | 35 | 2,758 | `build/utility.rs`, `skills/effects.rs`, `skills/instant.rs` |
| 11 | **Plain stat effects and the registries.** Audited, round 13 (`parity-audit-2026-12-23-round13-stat-registries.md`). The 84 `EFFECT_REGISTRY` names (one name, one `Stat`, add/mul mode), the 4 abstract stat bases, and the master handlers (EffectMasterHandler, SkillConditionMasterHandler, DailyMissionMasterHandler, the rest of MasterHandler). Mostly a name → stat → mode table check, so the count is high and the effort low | 92 | 4,615 | `data/skill_data/registry.rs`, `build/effect.rs`, `game_loop/stats/` |
| A1 | **Admin: characters and moderation.** EditChar (1,768), Punishment, ChangeAccessLevel, Menu, Kick, Disconnect, Hwid, RepairChar, Gm, GmChat, Target, TargetSay, ServerInfo, Online, Login, Shutdown, Messages, Petition, Admin, Html, Help, Test, MissingHtmls, Reload | 24 | 5,757 | `admin/{editchar,moderation,menu,gm_util,world_cmds,missing_htmls}.rs` |
| A2 | **Admin: stats, items, skills.** Skill, Buffs, Effects, CreateItem, DestroyItems, Enchant, Element, Augment, ExpSp, Level, Vitality, Heal, Res, Kill, Invul, Hide, SuperHaste, GmSpeed, Transform, Ride, PcCafePoints, PrimePoints, Premium, Camera | 24 | 5,606 | `admin/{skills,effects,items,character,vitals,flags,teleport,transforms,mounts,points,premium}.rs` |
| A3 | **Admin: world.** Spawn, Delete, Scan, Summon, Teleport, Goto, Geodata, PathNode, Zone, ZoneBuild, Regions, Fence, DoorControl, Debug, Instance, InstanceZone, Shop, PForge, Announcements | 19 | 6,155 | `admin/{spawn,teleport,geo_editor,world_cmds,zone_build,fences,debug_draw,instance,pforge,announcements}.rs` |
| A4 | **Admin residences, events, bosses; voiced commands.** Castle, ClanHall, FortSiege, Clan, Pledge, CursedWeapons, GrandBoss, GraciaSeeds, Olympiad, Events, FightCalculator, Quest, ShowQuests; the voiced internals (AutoPlay 777, AutoPotion, Banking, ChatAdmin, Online, Premium, Offline, ExperienceGain; R2 compared only their gates) | 21 | 5,118 | `admin/{castle,pledge,fort_siege,cursed_weapons,grand_boss,gracia_seeds,olympiad,events,fight_calculator}.rs`, `automation/`, `social/chat/voiced.rs`, `commerce/offline_trade.rs` |

**Not ported (8 units, 433 lines), for a port task rather than an audit:**
the GM shift-click windows (DoorShiftClick, ItemShiftClick, PlayerShiftClick,
StaticObjectShiftClick, SummonShiftClick), the `InstanceZoneInfo` and
`TeleportBookmark` player actions (named in `ActionData.xml`; `client/actions.rs`
warns on them), and the `VoiceCommand` bypass.
