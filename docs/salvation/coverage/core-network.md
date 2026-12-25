# Coverage census: core network (`gameserver/network/`)

Part: every Java file under `java/org/l2jmobius/gameserver/network/` (all subpackages) of L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`: client packets, server packets, enums, holders, the login-server link packets and the network infrastructure. Census of 2026-12-23, read-only (no code changed, nothing built).

**Method.** The file list and line counts (`git show … | wc -l`) come from `git ls-tree` at the parity revision. "Ported" means the port wires the Java opcode (the Rust constant for that id in `network/client_packets/{opcodes,ex_opcodes}.rs` or `network/server_packets/opcodes.rs` is used outside the opcode file) or a non-test Rust file names the Java class (doc comments name their Java source). Audit status comes from the audit trail: `docs/salvation/parity-audit-*.md` (R1 = `…2026-12-22`, R2 = `…-round2`, R3 = `…-round3`, R4 = `…-round4-{auction,fishing,manor}`, R5 = `…-round5-*`), `docs/salvation/parity-checked.md`, `docs/salvation/protocol.md` and the F-list in `docs/PLAN_SALVATION.md`. A packet counts as **audited** when an audit section compared that feature's packets (by name or as the area's whole flow); **partial** when only one path, one call site, one F-entry or only the wire layout (`protocol.md`, a Java-vs-Java diff applied in S4) was compared. A server packet that no Java class outside its own file references is **n/a** (Java never sends it). `crates/tools/tests/wire_ids.rs` checks every Rust opcode constant and every `sm_ids` constant against Java's tables, so the three opcode enums and `SystemMessageId` count as audited. Coverage % = (audited + ½ partial) / (all − n/a).

Port paths are under `crates/gameserver/src/` unless they name another crate.

## Summary

| Status | Units | Java lines |
|---|---:|---:|
| audited | 313 | 92,161 |
| partial | 122 | 14,828 |
| ported, not audited | 469 | 33,015 |
| not ported | 0 | 0 |
| n/a | 85 | 4,872 |
| **total** | **989** | **144,876** |

**Audited: 41.4% of units, 71.1% of lines** (partial counted as half, n/a excluded). Round 7 (2026-12-23) checked `NpcStringId` and settled the 18 not-ported units (14 ported, 4 n/a); the census figures before it were 37.6% of units, 38.6% of lines. Round 9 audited batch 2 (the 31 info/status packet units, `parity-audit-2026-12-23-round9-info-packets.md`); before it: 39.2% of units, 69.5% of lines.

Two id tables weigh 59,468 lines (41% of the part): `NpcStringId` (42,317, audited by `npc_string_ids.rs`) and `SystemMessageId` (17,151, audited by `wire_ids.rs`). Without them: **41.2% of units, 49.8% of lines**.

By area:

| Area | Units | Lines | audited | partial | ported, not audited | not ported | n/a | % units | % lines |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Client packets | 400 | 40,330 | 149 | 38 | 190 | 0 | 23 | 45% | 54% |
| Server packets | 529 | 36,931 | 156 | 71 | 246 | 0 | 56 | 40% | 47% |
| Enums | 20 | 1,068 | 3 | 2 | 10 | 0 | 5 | 27% | 35% |
| Holders | 8 | 2,830 | 0 | 4 | 4 | 0 | 0 | 25% | 33% |
| Login-server link | 19 | 1,280 | 0 | 4 | 15 | 0 | 0 | 11% | 16% |
| Infrastructure (root) | 13 | 62,437 | 5 | 3 | 4 | 0 | 1 | 54% | 99% |

Not ported: none since round 7. The 18 units the census found (1,365 lines) are settled: ported, with a test each, `clientpackets/BrEventRankerList`, `clientpackets/RequestNetPing`, `serverpackets/ExBrLoadEventTopRankers`, `serverpackets/ExNotifyPremiumItem`, `serverpackets/NetPing`, `serverpackets/NpcInfoAbnormalVisualEffect`, `serverpackets/PartySpelled`, `serverpackets/PetInventoryUpdate`, `serverpackets/ShopPreviewList`, `serverpackets/ShortBuffStatusUpdate` (audited) and `serverpackets/ExBrPremiumState`, `serverpackets/ExPetInfo`, `serverpackets/PetStatusShow`, `serverpackets/ServerObjectInfo` (partial, gaps in their rows); n/a because Salvation never sends them: `serverpackets/ExBirthdayPopup`, `serverpackets/ExNeedToChangeName`, `serverpackets/ExSubPledgeSkillAdd`. (`serverpackets/VehicleStarted` was on this list; round 15 found the boat scripts send it and ported it.)

## Full table

Grouped by package. A subpackage whose files all share one status and reference is one row.

### `network/` root (13 files, 62,437 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `BlowFishKeygen` | 62 | partial | network/cipher.rs | protocol.md §4 |
| `ClientPackets` | 271 | audited | game_loop/client/dispatch.rs, network/client_packets/mod.rs (+1) | protocol.md §1 + crates/tools/tests/wire_ids.rs (every Rust opcode const = Java's id) |
| `ClientString` | 34 | audited | network/server_packets/system_message.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8 |
| `ConnectionState` | 30 | audited | network/connection_state.rs, network/connection.rs (+6) | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `Disconnection` | 177 | audited | game_loop/net/session.rs, game_loop/net/persistence.rs (+7) | parity-audit-2026-12-23-round9-session §4.3 (audited, round 9) |
| `Encryption` | 147 | partial | network/cipher.rs, network/connection.rs (+1) | protocol.md §4 (algorithm unchanged; Rust cipher not re-read line by line) |
| `ExClientPackets` | 530 | audited | game_loop/client/dispatch.rs, config/auto_play.rs | protocol.md §1 + crates/tools/tests/wire_ids.rs (every Rust opcode const = Java's id) |
| `GameClient` | 700 | partial | network/game_client.rs, network/connection.rs (+12) | parity-audit-2026-12-23-round9-session: session states, character list/delete/restore/select, onDisconnection; not reached: outbound queue, encryption hand-off, IP/HWID bookkeeping (partial, round 9) |
| `GamePacketHandler` | 144 | partial | network/connection.rs, game_loop/client/dispatch.rs | parity-audit-2026-12-23-round9-session: the CONNECTED-state gate (§5.2); not reached: the state sets of the other opcodes (partial, round 9) |
| `NpcStringId` | 42,317 | audited | inline ids in game_loop/npc/**, scripts/** (consts per script) | R7: crates/tools/tests/npc_string_ids.rs `npc_string_consts_carry_javas_ids` (a const named as a Java NpcString carries its id) + `npc_strings_sent_are_javas` (literal/same-file-const ids handed to the npc_say / screen-message / ExSendUIEvent writers exist in Java), against the snapshot tests/data/java_npc_strings.txt. Fixed: Q00420 Little Wing said 1000308 (`ADENA`) for `THE_STONE_THE_ELVEN_STONE_BROKE` (42048), test `quest_q00420_little_wing`. A one-off script audit of every NpcString-valued const against the Java script it ports found no other wrong id |
| `PacketLogger` | 46 | n/a |  | debug hex-dump logger; port logs through tracing (docs/LOGGING.md) |
| `ServerPackets` | 828 | audited | game_loop/client/dispatch.rs, network/server_packets/games.rs | protocol.md §1 + crates/tools/tests/wire_ids.rs (every Rust opcode const = Java's id) |
| `SystemMessageId` | 17,151 | audited | commons/src/system_messages/generated.rs, network/server_packets/system_message.rs (sm_ids) | crates/tools/tests/wire_ids.rs (sm_ids name+id vs Java); PLAN S4 step 12 (table regenerated from SystemMessageId.java) |

### `clientpackets/` (303 files, 31,656 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/AbstractRefinePacket` | 253 | audited | game_loop/items/augment.rs, network/client_packets/items.rs (+2) | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/Action` | 171 | audited | game_loop/combat/target.rs, network/client_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets §1.1-1.7 (audited, round 10) |
| `clientpackets/AddTradeItem` | 118 | audited | game_loop/commerce/trade.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `clientpackets/AllyDismiss` | 103 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `clientpackets/AllyLeave` | 78 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `clientpackets/AnswerCoupleAction` | 91 | audited | game_loop/social/couple_action.rs | parity-audit-2026-12-23-round13-net-b5 §5 |
| `clientpackets/AnswerJoinPartyRoom` | 73 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/AnswerPartyLootModification` | 50 | audited | network/client_packets/party.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/AnswerTradeRequest` | 92 | audited | game_loop/commerce/trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `clientpackets/Appearing` | 57 | audited | game_loop/combat/death/mod.rs, game_loop/combat/death/restart.rs (+5) | parity-audit-2026-12-23-round10-combat-packets §5.1 (audited, round 10) |
| `clientpackets/AttackRequest` | 141 | audited | game_loop/client/probes.rs, game_loop/combat/attack.rs (+7) | parity-audit-2026-12-23-round10-combat-packets §2.1-2.4, §2.8 (audited, round 10) |
| `clientpackets/AuthLogin` | 78 | audited | game_loop/client/lobby.rs, game_loop/client/mod.rs (+6) | parity-audit-2026-12-23-round9-session §5.2 (audited, round 9) |
| `clientpackets/BrEventRankerList` | 52 | audited | game_loop/client/dispatch.rs | R7 port; game_loop/tests/misc_packets_tests.rs `br_event_ranker_list_answers_zero_scores`; parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `clientpackets/BypassUserCmd` | 62 | audited | game_loop/client/user_commands.rs, network/client_packets/social.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (dispatcher; handler bodies are their own units) (audited, round 10) |
| `clientpackets/CannotMoveAnymore` | 60 | audited | game_loop/space/position.rs | parity-audit-2026-12-23-round10-combat-packets §3.5 (audited, round 10) |
| `clientpackets/CannotMoveAnymoreInVehicle` | 60 | audited | game_loop/space/position.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §2.7 |
| `clientpackets/CharacterCreate` | 408 | audited | game_loop/client/lobby.rs, network/client_packets/session.rs (+1) | parity-audit-2026-12-23-round9-session §2 (audited, round 9) |
| `clientpackets/CharacterDelete` | 91 | audited | game_loop/client/lobby.rs, network/client_packets/session.rs | parity-audit-2026-12-23-round9-session §1.6, §2.4 (audited, round 9) |
| `clientpackets/CharacterRestore` | 64 | audited | game_loop/client/lobby.rs, network/client_packets/session.rs | parity-audit-2026-12-23-round9-session §1.6 (audited, round 9) |
| `clientpackets/CharacterSelect` | 236 | audited | game_loop/client/lobby.rs, game_loop/moderation/punishment.rs (+5) | parity-audit-2026-12-23-round9-session §3 (audited, round 9) |
| `clientpackets/ClientPacket` | 82 | n/a |  | abstract base (read helpers); port reads with commons PacketReader |
| `clientpackets/DlgAnswer` | 209 | audited | game_loop/admin/mod.rs, game_loop/admin/zone_build.rs (+7) | parity-audit-2026-12-23-round13-net-b5 §2; parity-checked Second pass: resurrection answer routing only; other dialog kinds not compared |
| `clientpackets/EndScenePlayer` | 53 | audited | game_loop/admin/effects.rs, model/components/space.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §7 |
| `clientpackets/EnterWorld` | 905 | audited | game_loop/admin/flags.rs, game_loop/admin/mod.rs (+30) | parity-audit-2026-12-23-round9-session §6 (config-off branches listed as not reached) (audited, round 9) |
| `clientpackets/ExGetOnAirShip` | 51 | audited | game_loop/space/airships.rs, network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §3.3 (no opcode in Java; nothing to port) |
| `clientpackets/ExPCCafeRequestOpenWindowWithoutNPC` | 48 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `clientpackets/ExRequestAutoFish` | 52 | audited | game_loop/activities/fishing.rs | parity-audit-2026-12-23-round4-fishing §1–7; parity-checked Fourth audit |
| `clientpackets/ExSendSelectedQuestZoneID` | 45 | audited | game_loop/npc/teleporter.rs, game_loop/space/position.rs (+2) | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `clientpackets/FinishRotating` | 63 | audited | game_loop/space/clan_airships.rs, game_loop/space/position.rs | parity-audit-2026-12-23-round10-combat-packets §3.6 (audited, round 10) |
| `clientpackets/GameGuardReply` | 88 | n/a |  | result never read; GameGuardQuery never sent (client_packets/mod.rs) |
| `clientpackets/Logout` | 104 | audited | game_loop/net/session.rs, game_loop/party/rooms.rs (+2) | parity-audit-2026-12-23-round9-session §4 (audited, round 9) |
| `clientpackets/MoveToLocation` | 207 | audited | game_loop/admin/teleport.rs, game_loop/bench_api.rs (+13) | parity-audit-2026-12-23-round10-combat-packets §3.1-3.4, §3.7 (audited, round 10) |
| `clientpackets/MoveToLocationAirShip` | 159 | audited | game_loop/space/clan_airships.rs, network/server_packets/system_message.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §3.2 |
| `clientpackets/MoveToLocationInAirShip` | 96 | audited | game_loop/space/airships.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §3.1 (F), §3.2 |
| `clientpackets/MoveWithDelta` | 45 | n/a |  | Java runImpl is `// TODO` (client_packets/mod.rs) |
| `clientpackets/MultiSellChoose` | 738 | audited | game_loop/commerce/multisell.rs, network/client_packets/items.rs (+4) | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `clientpackets/NewCharacter` | 56 | audited | game_loop/client/lobby.rs, data/player_template.rs (+4) | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `clientpackets/NotifyExitBeautyShop` | 43 | audited | game_loop/character/beauty_shop.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `clientpackets/ObserverReturn` | 50 | audited | game_loop/space/observation.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §5. Left: Olympiad spectator, setBlockActions |
| `clientpackets/ProtocolVersion` | 74 | audited | game_loop/mod.rs, game_loop/net/session.rs (+6) | parity-audit-2026-12-23-round9-session §5.2 (audited, round 9) |
| `clientpackets/RequestAcquireSkill` | 734 | audited | game_loop/character/certification.rs, game_loop/client/shortcuts.rs (+4) | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `clientpackets/RequestAcquireSkillInfo` | 154 | audited | game_loop/clans/ranks.rs, game_loop/skills/acquire.rs (+1) | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `clientpackets/RequestActionUse` | 155 | audited | game_loop/client/actions.rs, game_loop/client/mod.rs (+6) | parity-audit-2026-12-22-round2 pets §2–3 (F127, F131, F134) |
| `clientpackets/RequestAddExpandQuestAlarm` | 51 | audited | game_loop/quests/dispatch.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `clientpackets/RequestAlchemySkillList` | 44 | audited | game_loop/items/alchemy.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1.3, §5 |
| `clientpackets/RequestAllAgitInfo` | 43 | audited | game_loop/clans/hall_auction.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §3 Clan halls ("ExShowAgitInfo layout" not covered; F126) |
| `clientpackets/RequestAllCastleInfo` | 51 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `clientpackets/RequestAllFortressInfo` | 43 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `clientpackets/RequestAllyCrest` | 52 | audited | game_loop/clans/crests.rs, network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestAllyInfo` | 110 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `clientpackets/RequestAnswerJoinAlly` | 84 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `clientpackets/RequestAnswerJoinParty` | 120 | audited | game_loop/party/invite.rs, game_loop/party/mod.rs (+2) | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestAnswerJoinPledge` | 154 | audited | game_loop/clans/academy.rs, game_loop/clans/membership.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestAskJoinPartyRoom` | 67 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2.4: target checks before the room check (audited, round 15) |
| `clientpackets/RequestAutoSoulShot` | 231 | audited | game_loop/items/shots.rs, network/server_packets/manor.rs (+1) | parity-audit-2026-12-22 §A Shots; parity-checked Shots and enchanting |
| `clientpackets/RequestBBSwrite` | 57 | audited | game_loop/community_board/mod.rs, network/client_packets/social.rs | parity-audit-2026-12-22 §C Community board; parity-checked Party, clan, town |
| `clientpackets/RequestBidItemAuction` | 71 | audited | game_loop/items/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 Item auction |
| `clientpackets/RequestBlock` | 139 | audited | game_loop/social/chat/block_list.rs, network/server_packets/system_message.rs (+1) | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/RequestBookMarkSlotInfo` | 41 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestBuyItem` | 266 | audited | game_loop/commerce/multisell.rs, game_loop/commerce/shop.rs (+1) | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `clientpackets/RequestBuySeed` | 207 | audited | game_loop/manor/mod.rs, game_loop/manor/packets.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `clientpackets/RequestBuySellUIClose` | 43 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `clientpackets/RequestBypassToServer` | 359 | audited | game_loop/admin/mod.rs, game_loop/client/bypass.rs (+3) | parity-audit-2026-12-24-round14-npc-dialogs-messages §2; Left: html action cache, empty bypass not a disconnect |
| `clientpackets/RequestCancelPostAttachment` | 214 | audited | game_loop/mail/attachments.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestChangeBookMarkSlot` | 33 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestChangeNicknameColor` | 81 | audited | game_loop/character/nickname.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §2 |
| `clientpackets/RequestChangePartyLeader` | 70 | audited | game_loop/party/membership.rs, game_loop/party/mod.rs (+1) | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestChangePetName` | 97 | audited | game_loop/servitor/pet_name.rs | parity-audit-2026-12-22-round2 pets §2–3 (F127, F131, F134) |
| `clientpackets/RequestChangeToAwakenedClass` | 59 | audited | scripts/ai/areas/talking_island/awakening_master.rs | parity-audit-2026-12-24-round16-skill-progression-windows §5 |
| `clientpackets/RequestCharacterNameCreatable` | 77 | audited | game_loop/client/lobby.rs, network/client_packets/session.rs (+3) | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `clientpackets/RequestClanAskJoinByName` | 76 | audited | game_loop/clans/membership.rs | parity-audit-2026-12-24-round14-clan-admin §6 |
| `clientpackets/RequestConfirmCancelItem` | 84 | audited | game_loop/items/augment.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestConfirmGemStone` | 89 | audited | game_loop/items/augment.rs, network/client_packets/items.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestConfirmRefinerItem` | 72 | audited | game_loop/items/augment.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestConfirmSiegeWaitingList` | 102 | audited | game_loop/siege/packets.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `clientpackets/RequestConfirmTargetItem` | 75 | audited | game_loop/items/augment.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestCrystallizeItem` | 261 | audited | game_loop/items/crystallize.rs, data/item_data/kinds.rs (+1) | parity-audit-2026-12-22-round2 crafting "Compared": Crystallize |
| `clientpackets/RequestCursedWeaponList` | 44 | audited | game_loop/items/cursed_weapon.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §6.1. Left: list order (§6.2) |
| `clientpackets/RequestCursedWeaponLocation` | 70 | audited | game_loop/items/cursed_weapon.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §6.1. Left: list order (§6.2) |
| `clientpackets/RequestDeleteBookMarkSlot` | 46 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestDeleteMacro` | 46 | audited | game_loop/client/shortcuts.rs, network/client_packets/shortcuts.rs | parity-audit-2026-12-24-round16-skill-progression-windows §3 |
| `clientpackets/RequestDeleteReceivedPost` | 93 | audited | network/client_packets/social.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestDeleteSentPost` | 93 | audited | network/client_packets/social.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestDestroyItem` | 244 | audited | game_loop/items/handlers.rs, network/client_packets/items.rs (+4) | parity-audit-2026-12-22-round2 crafting (augmented-item refusals) only; parity-audit-2026-12-23-round11-inventory-packets §1 (audited, round 11) |
| `clientpackets/RequestDismissAlly` | 53 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `clientpackets/RequestDismissPartyRoom` | 54 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestDispel` | 104 | audited | game_loop/skills/mod.rs, network/client_packets/combat.rs (+2) | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `clientpackets/RequestDropItem` | 227 | audited | game_loop/items/ground_items.rs, network/client_packets/items.rs (+4) | parity-audit-2026-12-22-round2 crafting (augmented-item refusals) only; parity-audit-2026-12-23-round11-inventory-packets §2 (audited, round 11) |
| `clientpackets/RequestDuelAnswerStart` | 122 | audited | game_loop/combat/duel.rs, network/client_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §4; Left: refused accept keeps the request (Java) |
| `clientpackets/RequestDuelStart` | 237 | audited | game_loop/combat/duel.rs, network/client_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §4 |
| `clientpackets/RequestDuelSurrender` | 44 | audited | game_loop/combat/duel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §4.1 |
| `clientpackets/RequestEnchantItem` | 497 | audited | game_loop/items/enchant.rs, game_loop/items/item_skills.rs (+3) | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestEx2ndPasswordCheck` | 46 | n/a | game_loop/client/secondary_auth.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `clientpackets/RequestEx2ndPasswordReq` | 70 | n/a | game_loop/client/secondary_auth.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `clientpackets/RequestEx2ndPasswordVerify` | 45 | n/a | game_loop/client/secondary_auth.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `clientpackets/RequestExAcceptJoinMPCC` | 78 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §2.2 |
| `clientpackets/RequestExAddContactToContactList` | 59 | audited | game_loop/social/contacts.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §3 |
| `clientpackets/RequestExAddEnchantScrollItem` | 85 | audited | game_loop/items/enchant.rs, data/enchant_data.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestExAskJoinMPCC` | 181 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §2.1 |
| `clientpackets/RequestExCancelEnchantItem` | 45 | audited | game_loop/items/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestExChangeName` | 45 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §9 (logs only) |
| `clientpackets/RequestExCubeGameChangeTeam` | 82 | audited | game_loop/events/block_checker.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §5 (J F50 stands) |
| `clientpackets/RequestExCubeGameReadyAnswer` | 71 | audited | game_loop/events/block_checker.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §5 (J F50 stands) |
| `clientpackets/RequestExDeleteContactFromContactList` | 57 | audited | game_loop/social/contacts.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §3 |
| `clientpackets/RequestExDismissMpccRoom` | 48 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExEnchantItemAttribute` | 374 | audited | game_loop/items/attributes.rs, network/server_packets/system_message.rs (+1) | parity-audit-2026-12-22-round2 crafting §3 Attributes (F98, F99, F102) |
| `clientpackets/RequestExEnchantSkill` | 297 | audited | game_loop/client/shortcuts.rs, game_loop/skills/enchant.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `clientpackets/RequestExEnchantSkillInfo` | 91 | audited | game_loop/skills/enchant.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `clientpackets/RequestExEnchantSkillInfoDetail` | 62 | audited | game_loop/skills/enchant.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `clientpackets/RequestExEscapeScene` | 49 | audited | game_loop/admin/effects.rs, model/components/space.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §7 |
| `clientpackets/RequestExFishRanking` | 37 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-23-round4-fishing §1–7; parity-checked Fourth audit |
| `clientpackets/RequestExFriendListExtended` | 49 | audited | game_loop/social/friends.rs, network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/RequestExJoinMpccRoom` | 51 | audited | game_loop/party/command_channel.rs, game_loop/party/rooms.rs (+1) | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExListMpccWaiting` | 50 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExMPCCShowPartyMembersInfo` | 52 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §2.4 |
| `clientpackets/RequestExMagicSkillUseGround` | 90 | audited | game_loop/skills/cast/request.rs, network/client_packets/combat.rs (+2) | parity-audit-2026-12-23-round10-combat-packets §4.2 (audited, round 10) |
| `clientpackets/RequestExManageMpccRoom` | 71 | audited | game_loop/party/command_channel.rs, game_loop/party/rooms.rs (+1) | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExMpccPartymasterList` | 55 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExOlympiadMatchListRefresh` | 44 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `clientpackets/RequestExOustFromMPCC` | 70 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §2.3 |
| `clientpackets/RequestExOustFromMpccRoom` | 60 | audited | game_loop/party/command_channel.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §3; Left: the leader naming himself |
| `clientpackets/RequestExPledgeCrestLarge` | 66 | audited | game_loop/clans/crests.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestExRemoveEnchantSupportItem` | 58 | audited | game_loop/items/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestExRemoveItemAttribute` | 209 | audited | game_loop/items/attributes.rs, network/server_packets/system_message.rs | parity-audit-2026-12-22-round2 crafting §3 Attributes (F98, F99, F102) |
| `clientpackets/RequestExRqItemLink` | 57 | audited | game_loop/social/chat/mod.rs, network/enter_world.rs (+1) | parity-audit-2026-12-23-round11-inventory-packets §4 (audited, round 11) |
| `clientpackets/RequestExSetPledgeCrestLarge` | 110 | audited | game_loop/clans/crests.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestExShowContactList` | 50 | audited | game_loop/social/contacts.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §3 |
| `clientpackets/RequestExTryToPutEnchantSupportItem` | 88 | audited | game_loop/items/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestExTryToPutEnchantTargetItem` | 89 | audited | game_loop/items/enchant.rs, model/components/commerce.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `clientpackets/RequestExWithdrawMpccRoom` | 48 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §3 |
| `clientpackets/RequestExitPartyMatchingWaitingRoom` | 43 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestFortressMapInfo` | 58 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `clientpackets/RequestFortressSiegeInfo` | 51 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `clientpackets/RequestGMCommand` | 121 | audited | game_loop/admin/mod.rs, network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `clientpackets/RequestGetBossRecord` | 47 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §9 (logs only) |
| `clientpackets/RequestGetItemFromPet` | 93 | audited | game_loop/servitor/death.rs, game_loop/servitor/feeding.rs | parity-audit-2026-12-22-round2 pets §2–3 (F127, F131, F134) |
| `clientpackets/RequestGetOffVehicle` | 68 | audited | game_loop/space/boats.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §2.1, §2.4 (F) |
| `clientpackets/RequestGetOnVehicle` | 82 | audited | game_loop/space/boats.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §2.1–2.3 (F) |
| `clientpackets/RequestGiveItemToPet` | 133 | audited | game_loop/servitor/feeding.rs, config/character.rs | parity-audit-2026-12-22-round2 pets §2–3 (F127, F131, F134) |
| `clientpackets/RequestGiveNickName` | 93 | audited | game_loop/clans/ranks.rs, network/server_packets/system_message.rs (+1) | parity-audit-2026-12-24-round14-clan-admin §6 |
| `clientpackets/RequestGmList` | 48 | audited | game_loop/admin/mod.rs, network/server_packets/system_message.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §6 |
| `clientpackets/RequestGotoLobby` | 39 | audited | db/commands/mod.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `clientpackets/RequestHardWareInfo` | 83 | audited | game_loop/moderation/punishment.rs, game_loop/net/clients.rs (+4) | parity-audit-2026-12-23-round9-session §5.1 (audited, round 9) |
| `clientpackets/RequestHennaEquip` | 117 | audited | game_loop/character/henna.rs, network/client_packets/combat.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestHennaItemInfo` | 63 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestHennaItemList` | 42 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestHennaItemRemoveInfo` | 58 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestHennaRemove` | 82 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestHennaRemoveList` | 45 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `clientpackets/RequestInfoItemAuction` | 67 | audited | game_loop/items/item_auction.rs, model/components/commerce.rs | parity-audit-2026-12-23-round4-auction §2–5 Item auction |
| `clientpackets/RequestInzoneWaitingTime` | 50 | audited | game_loop/client/user_commands.rs, network/server_packets/party.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §1.1 (F), §1.2 |
| `clientpackets/RequestItemAuctionStatus` | 47 | audited | game_loop/items/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 Item auction |
| `clientpackets/RequestItemList` | 51 | audited | game_loop/items/handlers.rs, world.rs | parity-audit-2026-12-23-round11-inventory-packets §4 (audited, round 11) |
| `clientpackets/RequestJoinAlly` | 79 | audited | game_loop/clans/alliance.rs | parity-audit-2026-12-24-round14-clan-admin §5; Left: offline-shop target |
| `clientpackets/RequestJoinParty` | 289 | audited | game_loop/party/invite.rs, game_loop/party/mod.rs (+1) | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestJoinPledge` | 121 | audited | game_loop/clans/membership.rs, model/components/social.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestJoinSiege` | 92 | audited | game_loop/siege/packets.rs, network/server_packets/system_message.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `clientpackets/RequestLinkHtml` | 77 | audited | game_loop/client/bypass.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §3; Left: html action cache |
| `clientpackets/RequestListPartyMatchingWaitingRoom` | 74 | audited | game_loop/party/rooms.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestMagicSkillList` | 55 | audited | game_loop/skills/mod.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `clientpackets/RequestMagicSkillUse` | 102 | audited | game_loop/combat/spawn_protection.rs, game_loop/skills/cast/mod.rs (+3) | parity-audit-2026-12-23-round10-combat-packets §4.1, §4.6 (audited, round 10) |
| `clientpackets/RequestMakeMacro` | 119 | audited | game_loop/client/shortcuts.rs, network/client_packets/shortcuts.rs (+1) | parity-audit-2026-12-24-round16-skill-progression-windows §3; SHORTCUT-command refusal dropped (round28-backlog-misc §1) |
| `clientpackets/RequestManorList` | 43 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `clientpackets/RequestModifyBookMarkSlot` | 52 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestMoveToLocationInVehicle` | 125 | audited | game_loop/space/boats.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §2.2, §2.5 (F), §2.6 (J). Left: NpcTalkBlockingTime (§2.8) |
| `clientpackets/RequestNetPing` | 48 | audited | game_loop/client/dispatch.rs | R7 port (base 0xB1 → NetPing with the game time); game_loop/tests/misc_packets_tests.rs `net_ping_answers_the_game_time`; parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `clientpackets/RequestOlympiadMatchList` | 51 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `clientpackets/RequestOlympiadObserverEnd` | 46 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `clientpackets/RequestOustFromPartyRoom` | 72 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2.5: J, fixed (both sides read the leader's party) (audited, round 15) |
| `clientpackets/RequestOustPartyMember` | 62 | audited | game_loop/party/membership.rs, game_loop/party/mod.rs (+1) | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestOustPledgeMember` | 108 | audited | game_loop/clans/membership.rs, db/types/command.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestPCCafeCouponUse` | 40 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `clientpackets/RequestPVPMatchRecord` | 33 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §6 |
| `clientpackets/RequestPackageSend` | 203 | audited | game_loop/client/bypass.rs, game_loop/commerce/warehouse.rs (+3) | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `clientpackets/RequestPackageSendableItemList` | 51 | audited | game_loop/commerce/warehouse.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `clientpackets/RequestPartyLootModification` | 59 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestPartyMatchConfig` | 78 | audited | game_loop/party/command_channel.rs, game_loop/party/rooms.rs (+2) | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestPartyMatchDetail` | 64 | audited | game_loop/party/rooms.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestPartyMatchList` | 85 | audited | game_loop/party/rooms.rs, network/client_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §2.3: creation packet order fixed; Left: leader always seated, title cut to 21 (audited, round 15) |
| `clientpackets/RequestPartyMatchingHistory` | 47 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestPetGetItem` | 95 | audited | game_loop/servitor/pet.rs, model/components/summons.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `clientpackets/RequestPetUseItem` | 154 | audited | game_loop/items/conditions.rs, game_loop/items/etc_item.rs (+3) | parity-audit-2026-12-22-round2 pets §2–3 (F127, F131, F134) |
| `clientpackets/RequestPetition` | 115 | audited | game_loop/moderation/petition.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §4 |
| `clientpackets/RequestPetitionCancel` | 87 | audited | game_loop/moderation/petition.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §4 |
| `clientpackets/RequestPetitionFeedback` | 75 | audited | game_loop/moderation/petition.rs, db/types/command.rs (+1) | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §4 |
| `clientpackets/RequestPledgeCrest` | 51 | audited | game_loop/clans/crests.rs, network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestPledgeDraftListApply` | 84 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeDraftListSearch` | 65 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1. Left: offline rows show the registration-time copy |
| `clientpackets/RequestPledgeExtendedInfo` | 35 | n/a | network/client_packets/mod.rs | empty runImpl in Java (client_packets/mod.rs) |
| `clientpackets/RequestPledgeInfo` | 55 | audited | game_loop/clans/mod.rs, network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §1 |
| `clientpackets/RequestPledgeMemberInfo` | 67 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgeMemberList` | 52 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §1 |
| `clientpackets/RequestPledgeMemberPowerInfo` | 65 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgePower` | 77 | audited | game_loop/clans/ranks.rs, model/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgePowerGradeList` | 49 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgeRecruitApplyInfo` | 61 | audited | game_loop/clans/mod.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeRecruitBoardAccess` | 111 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeRecruitBoardDetail` | 54 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeRecruitBoardSearch` | 76 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1. Left: unsorted order is map order |
| `clientpackets/RequestPledgeRecruitInfo` | 54 | audited | game_loop/clans/mod.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeReorganizeMember` | 91 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgeSetAcademyMaster` | 158 | audited | game_loop/clans/academy.rs, model/clan.rs | parity-audit-2026-12-24-round14-clan-admin §3 |
| `clientpackets/RequestPledgeSetMemberPowerGrade` | 88 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `clientpackets/RequestPledgeSignInForOpenJoiningMethod` | 136 | audited | game_loop/clans/recruit.rs, model/clan_entry.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeWaitingApplied` | 48 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeWaitingApply` | 81 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeWaitingList` | 46 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1. Left: any member may read the queue, as in Java |
| `clientpackets/RequestPledgeWaitingUser` | 59 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1. Left: any member may read the queue, as in Java |
| `clientpackets/RequestPledgeWaitingUserAccept` | 131 | audited | game_loop/clans/recruit.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §1 |
| `clientpackets/RequestPledgeWarList` | 57 | audited | game_loop/clans/wars.rs | parity-audit-2026-12-24-round14-clan-admin §6 |
| `clientpackets/RequestPostAttachment` | 261 | audited | game_loop/mail/attachments.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestPostItemList` | 62 | audited | game_loop/mail/mod.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestPreviewItem` | 242 | audited | game_loop/commerce/shop.rs, scheduler.rs | parity-audit-2026-12-23-round11-inventory-packets §5 (audited, round 11) |
| `clientpackets/RequestPrivateStoreBuy` | 170 | audited | game_loop/commerce/offline_trade.rs, game_loop/commerce/private_store.rs (+1) | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestPrivateStoreManageBuy` | 52 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestPrivateStoreManageSell` | 54 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestPrivateStoreQuitBuy` | 49 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestPrivateStoreQuitSell` | 49 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestPrivateStoreSell` | 163 | audited | game_loop/commerce/private_store.rs, network/client_packets/commerce.rs (+1) | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/RequestProcureCropList` | 247 | audited | game_loop/manor/mod.rs, game_loop/manor/packets.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `clientpackets/RequestQuestAbort` | 75 | audited | network/client_packets/quests.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `clientpackets/RequestQuestList` | 47 | audited | game_loop/quests/dispatch.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `clientpackets/RequestReceivedPost` | 78 | audited | game_loop/mail/read.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestReceivedPostList` | 50 | audited | game_loop/mail/mod.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestRecipeBookDestroy` | 73 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeBookOpen` | 67 | audited | game_loop/commerce/crafting.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeItemMakeInfo` | 57 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 crafting §1 reaches the answer packet only |
| `clientpackets/RequestRecipeItemMakeSelf` | 187 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopListSet` | 158 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopMakeInfo` | 76 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopMakeItem` | 269 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopManageList` | 98 | audited | game_loop/commerce/crafting.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopManagePrev` | 60 | audited | game_loop/commerce/crafting.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 crafting §1 reaches the answer packet only |
| `clientpackets/RequestRecipeShopManageQuit` | 49 | audited | game_loop/commerce/crafting.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecipeShopMessageSet` | 59 | audited | game_loop/commerce/crafting.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `clientpackets/RequestRecordInfo` | 64 | n/a |  | opcode 0x6E is `null` in ClientPackets: never dispatched |
| `clientpackets/RequestRefine` | 135 | audited | game_loop/items/augment.rs, game_loop/items/equip.rs (+1) | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestRefineCancel` | 109 | audited | game_loop/items/augment.rs, game_loop/items/equip.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `clientpackets/RequestRefundItem` | 210 | audited | game_loop/commerce/shop.rs, network/client_packets/commerce.rs (+2) | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `clientpackets/RequestRegistBeauty` | 139 | audited | game_loop/character/beauty_shop.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 (PLAN F154 kept: the worn colour is not charged again) |
| `clientpackets/RequestRejectPostAttachment` | 98 | audited | game_loop/mail/attachments.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestReplyStartPledgeWar` | 81 | n/a | game_loop/client/dispatch.rs | unreachable: nothing sets the active requester for wars (client_packets/mod.rs; PLAN F122) |
| `clientpackets/RequestReplyStopPledgeWar` | 68 | n/a | network/client_packets/mod.rs | unreachable: nothing sets the active requester for wars (client_packets/mod.rs; PLAN F122) |
| `clientpackets/RequestReplySurrenderPledgeWar` | 65 | n/a | network/client_packets/mod.rs | unreachable: nothing sets the active requester for wars (client_packets/mod.rs; PLAN F122) |
| `clientpackets/RequestResetNickname` | 44 | audited | game_loop/character/nickname.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §2 |
| `clientpackets/RequestRestart` | 116 | audited | game_loop/net/session.rs, network/server_packets/lobby.rs (+1) | parity-audit-2026-12-23-round9-session §4 (audited, round 9) |
| `clientpackets/RequestRestartPoint` | 298 | audited | game_loop/combat/death/mod.rs, game_loop/combat/death/restart.rs (+3) | parity-audit-2026-12-22 §A Resurrection and restart; parity-checked Kills, death, resurrection |
| `clientpackets/RequestSaveBookMarkSlot` | 50 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestSaveInventoryOrder` | 81 | audited | game_loop/items/handlers.rs, network/client_packets/items.rs (+2) | parity-audit-2026-12-23-round11-inventory-packets §4 (audited, round 11) |
| `clientpackets/RequestSeedPhase` | 47 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `clientpackets/RequestSellItem` | 190 | audited | game_loop/commerce/shop.rs, network/client_packets/commerce.rs (+3) | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `clientpackets/RequestSendPost` | 382 | audited | game_loop/mail/send.rs, game_loop/social/chat/block_list.rs (+3) | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestSentPost` | 75 | audited | game_loop/mail/read.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestSentPostList` | 50 | audited | game_loop/mail/mod.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `clientpackets/RequestSetAllyCrest` | 102 | audited | game_loop/clans/crests.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestSetCastleSiegeTime` | 124 | audited | game_loop/siege/packets.rs, network/server_packets/system_message.rs (+1) | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `clientpackets/RequestSetCrop` | 112 | audited | game_loop/manor/mod.rs, game_loop/manor/packets.rs (+1) | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `clientpackets/RequestSetPledgeCrest` | 114 | audited | game_loop/clans/crests.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `clientpackets/RequestSetSeed` | 111 | audited | game_loop/manor/mod.rs, game_loop/manor/packets.rs (+1) | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `clientpackets/RequestShortcutDel` | 58 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-skill-progression-windows §2 |
| `clientpackets/RequestShortcutReg` | 74 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-skill-progression-windows §2 |
| `clientpackets/RequestShowBeautyList` | 46 | audited | game_loop/character/beauty_shop.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `clientpackets/RequestShowBoard` | 46 | audited | game_loop/community_board/mod.rs, config/community_board.rs | parity-audit-2026-12-22 §C Community board; parity-checked Party, clan, town |
| `clientpackets/RequestShowMiniMap` | 48 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §3 |
| `clientpackets/RequestShowResetShopList` | 107 | audited | game_loop/character/beauty_shop.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `clientpackets/RequestSiegeAttackerList` | 58 | audited | game_loop/siege/packets.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `clientpackets/RequestSiegeDefenderList` | 58 | audited | game_loop/siege/packets.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `clientpackets/RequestSiegeInfo` | 34 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 (empty in Java) |
| `clientpackets/RequestSkillCoolTime` | 44 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `clientpackets/RequestSkillList` | 46 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `clientpackets/RequestStartPledgeWar` | 181 | audited | game_loop/clans/wars.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestStopMove` | 44 | audited | game_loop/space/position.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `clientpackets/RequestStopPledgeWar` | 123 | audited | game_loop/clans/wars.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestSurrenderPledgeWar` | 105 | audited | game_loop/clans/wars.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestTargetActionMenu` | 77 | audited | game_loop/combat/target.rs | parity-audit-2026-12-23-round10-combat-packets §1.10-1.11 (audited, round 10) |
| `clientpackets/RequestTargetCanceld` | 75 | audited | game_loop/combat/target.rs, network/client_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets §1.8-1.9 (audited, round 10) |
| `clientpackets/RequestTeleportBookMark` | 45 | audited | game_loop/character/bookmarks.rs | parity-audit-2026-12-23-round13-net-b5 §5; PLAN F44 (teleportBookmarkGo) only |
| `clientpackets/RequestTutorialClientEvent` | 52 | audited | game_loop/client/dispatch.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `clientpackets/RequestTutorialLinkHtml` | 64 | audited | network/client_packets/quests.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `clientpackets/RequestTutorialPassCmdToServer` | 71 | audited | network/client_packets/quests.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `clientpackets/RequestTutorialQuestionMark` | 57 | audited | network/client_packets/quests.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `clientpackets/RequestUnEquipItem` | 129 | audited | game_loop/items/handlers.rs, game_loop/items/mod.rs (+1) | protocol.md §3 read changes; handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §1.1 (audited, round 11) |
| `clientpackets/RequestVoteNew` | 121 | audited | game_loop/character/reco.rs, network/server_packets/system_message.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §8; fake-player arm, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| `clientpackets/RequestWithDrawPremiumItem` | 109 | audited | game_loop/items/premium_items.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §7.1 (F), §7.4. Left: herb arm of addItem |
| `clientpackets/RequestWithDrawalParty` | 66 | audited | game_loop/party/membership.rs, game_loop/party/mod.rs (+1) | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `clientpackets/RequestWithdrawPartyRoom` | 62 | audited | game_loop/party/rooms.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `clientpackets/RequestWithdrawalPledge` | 81 | audited | game_loop/clans/membership.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `clientpackets/RequestWriteHeroWords` | 52 | audited | game_loop/olympiad/heroes.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `clientpackets/Say2` | 298 | audited | game_loop/clans/mod.rs, game_loop/client/bypass.rs (+13) | parity-audit-2026-12-22-round2 chat §1 |
| `clientpackets/SendBypassBuildCmd` | 58 | audited | game_loop/admin/mod.rs, network/client_packets/social.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §6 |
| `clientpackets/SendWareHouseDepositList` | 213 | audited | game_loop/commerce/warehouse.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `clientpackets/SendWareHouseWithDrawList` | 187 | audited | game_loop/commerce/warehouse.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `clientpackets/SetPrivateStoreListBuy` | 209 | audited | game_loop/commerce/private_store.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/SetPrivateStoreListSell` | 195 | audited | game_loop/commerce/private_store.rs, network/client_packets/commerce.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/SetPrivateStoreMsgBuy` | 61 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/SetPrivateStoreMsgSell` | 61 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/SetPrivateStoreWholeMsg` | 57 | audited | game_loop/commerce/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `clientpackets/SnoopQuit` | 53 | audited | game_loop/social/chat/mod.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §7 |
| `clientpackets/StartRotating` | 65 | audited | game_loop/space/clan_airships.rs, game_loop/space/position.rs | parity-audit-2026-12-23-round10-combat-packets §3.6 (audited, round 10) |
| `clientpackets/TradeDone` | 108 | audited | game_loop/commerce/trade.rs, network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `clientpackets/TradeRequest` | 241 | audited | game_loop/client/actions.rs, game_loop/commerce/trade.rs (+3) | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `clientpackets/UseItem` | 387 | audited | game_loop/admin/items.rs, game_loop/combat/spawn_protection.rs (+20) | parity-audit-2026-12-22-round2 pets (summon items gate) only; parity-audit-2026-12-23-round11-inventory-packets §1 (audited, round 11) |
| `clientpackets/ValidatePosition` | 145 | audited | game_loop/combat/death/restart.rs, game_loop/skills/effects/summoning.rs (+7) | parity-audit-2026-12-23-round10-combat-packets §3.8 (audited, round 10) |

### `clientpackets/ability/` (6 files, 589 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/ability/` all 6: RequestAbilityList, RequestAbilityWndClose, RequestAbilityWndOpen, RequestAcquireAbilityList, RequestChangeAbilityPoint, RequestResetAbilityPoint | 589 | audited | game_loop/skills/ability.rs, scheduler.rs, game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-skill-progression-windows §6; Left: points-changed event once per learn |

### `clientpackets/adenadistribution/` (3 files, 310 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/adenadistribution/` all 3: RequestDivideAdena, RequestDivideAdenaCancel, RequestDivideAdenaStart | 310 | audited | game_loop/party/divide_adena.rs | parity-audit-2026-12-24-round15-party-window-rooms §3 compared, matching (audited, round 15) |

### `clientpackets/alchemy/` (2 files, 444 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/alchemy/` all 2: RequestAlchemyConversion, RequestAlchemyTryMixCube | 444 | audited | game_loop/items/alchemy.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §5; Left: malformed counts, int saturation |

### `clientpackets/appearance/` (4 files, 618 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/appearance/` all 4: RequestExCancelShape_Shifting_Item, RequestExTryToPutShapeShiftingEnchantSupportItem, RequestExTryToPutShapeShiftingTargetItem, RequestShapeShiftingItem | 618 | audited | game_loop/items/appearance.rs, model/components/commerce.rs | parity-audit-2026-12-23-round11-inventory-packets §7 (audited, round 11) |

### `clientpackets/attendance/` (2 files, 166 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/attendance/` all 2: RequestVipAttendanceCheck, RequestVipAttendanceItemList | 166 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `clientpackets/attributechange/` (3 files, 209 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/attributechange/` all 3: RequestChangeAttributeCancel, RequestChangeAttributeItem, SendChangeAttributeTargetItem | 209 | audited | game_loop/items/attributes.rs, network/server_packets/system_message.rs | parity-audit-2026-12-22-round2 crafting §3 Attributes (F98, F99, F102) |

### `clientpackets/awakening/` (1 files, 55 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/awakening/RequestCallToChangeClass` | 55 | audited | game_loop/quests/dispatch.rs | parity-audit-2026-12-24-round16-skill-progression-windows §5 |

### `clientpackets/ceremonyofchaos/` (4 files, 212 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/ceremonyofchaos/` all 4: RequestCancelCuriousHouse, RequestCuriousHouseHtml, RequestJoinCuriousHouse, RequestLeaveCuriousHouse | 212 | audited | game_loop/events/ceremony_of_chaos.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §7.1. Left: the script's handling (scripts batch 13) |

### `clientpackets/commission/` (9 files, 660 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/commission/` all 9: RequestCommissionBuyInfo, RequestCommissionBuyItem, RequestCommissionCancel, RequestCommissionDelete, RequestCommissionInfo, RequestCommissionList, RequestCommissionRegister, RequestCommissionRegisteredItem, RequestCommissionRegistrableItemList | 660 | audited | game_loop/commerce/commission.rs, model/components/commerce.rs | parity-audit-2026-12-23-round4-auction §1 Commission ("matches"); parity-checked Fourth audit |

### `clientpackets/compound/` (7 files, 652 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/compound/` all 7: RequestNewEnchantClose, RequestNewEnchantPushOne, RequestNewEnchantPushTwo, RequestNewEnchantRemoveOne, RequestNewEnchantRemoveTwo, RequestNewEnchantRetryToPutItems, RequestNewEnchantTry | 652 | audited | game_loop/items/compound.rs, game_loop/client/dispatch.rs, model/components/commerce.rs | parity-audit-2026-12-22-round2 crafting "Extra: item compound"; parity-checked "Attributes, item compound" |

### `clientpackets/crystalization/` (2 files, 237 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/crystalization/` all 2: RequestCrystallizeEstimate, RequestCrystallizeItemCancel | 237 | audited | game_loop/items/crystallize.rs, model/components/player.rs | parity-audit-2026-12-22-round2 crafting "Compared": Crystallize |

### `clientpackets/ensoul/` (2 files, 452 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/ensoul/` all 2: RequestItemEnsoul, RequestTryEnSoulExtraction | 452 | audited | game_loop/items/ensoul.rs, network/server_packets/system_message.rs | parity-audit-2026-12-23-round11-inventory-packets §6 (audited, round 11) |

### `clientpackets/faction/` (1 files, 52 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/faction/RequestUserFactionInfo` | 52 | audited | game_loop/character/faction.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §6 |

### `clientpackets/friend/` (9 files, 747 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/friend/RequestAnswerFriendInvite` | 117 | audited | game_loop/social/friends.rs, network/client_packets/social.rs (+1) | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestBlockDetailInfo` | 51 | audited | game_loop/social/friends.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §2 covers the block list, not its detail/memo window; protocol.md §2 wire |
| `clientpackets/friend/RequestBlockMemo` | 54 | audited | game_loop/social/friends.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §2 covers the block list, not its detail/memo window; protocol.md §2 wire |
| `clientpackets/friend/RequestFriendDel` | 108 | audited | db/commands/social.rs, db/types/command.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestFriendDetailInfo` | 47 | audited | game_loop/social/friends.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestFriendInvite` | 151 | audited | game_loop/social/friends.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestFriendList` | 84 | audited | game_loop/client/dispatch.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestSendFriendMsg` | 81 | audited | game_loop/social/friends.rs, network/client_packets/social.rs (+3) | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `clientpackets/friend/RequestUpdateFriendMemo` | 54 | audited | game_loop/social/friends.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |

### `clientpackets/luckygame/` (2 files, 211 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/luckygame/` all 2: RequestLuckyGamePlay, RequestLuckyGameStartInfo | 211 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `clientpackets/mentoring/` (5 files, 435 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/mentoring/ConfirmMenteeAdd` | 172 | audited | game_loop/social/mentoring.rs, db/types/command.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `clientpackets/mentoring/RequestMenteeAdd` | 60 | audited | game_loop/social/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `clientpackets/mentoring/RequestMenteeWaitingList` | 51 | audited | game_loop/social/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `clientpackets/mentoring/RequestMentorCancel` | 108 | audited | game_loop/social/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `clientpackets/mentoring/RequestMentorList` | 44 | audited | game_loop/social/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |

### `clientpackets/monsterbook/` (3 files, 141 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/monsterbook/` all 3: RequestMonsterBookClose, RequestMonsterBookOpen, RequestMonsterBookReward | 141 | audited | game_loop/character/monster_book.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §6 |

### `clientpackets/pledgeV2/` (15 files, 1,110 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/pledgeV2/RequestExPledgeAnnounce` | 57 | audited | game_loop/clans/announce.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §3 |
| `clientpackets/pledgeV2/RequestExPledgeAnnounceSet` | 62 | audited | game_loop/clans/announce.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §3 + PLAN F12 |
| `clientpackets/pledgeV2/RequestExPledgeContributionInfo` | 51 | audited | game_loop/clans/contribution.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §4 |
| `clientpackets/pledgeV2/RequestExPledgeContributionRank` | 58 | audited | game_loop/clans/contribution.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §4 + PLAN F11 |
| `clientpackets/pledgeV2/RequestExPledgeContributionReward` | 70 | audited | game_loop/clans/contribution.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §4 + PLAN F10 |
| `clientpackets/pledgeV2/RequestExPledgeItemBuy` | 109 | audited | game_loop/clans/shop.rs, data/clan_shop_data.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §5 + PLAN F6 |
| `clientpackets/pledgeV2/RequestExPledgeItemList` | 48 | audited | game_loop/clans/shop.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §5 |
| `clientpackets/pledgeV2/RequestExPledgeLevelUp` | 54 | audited | game_loop/clans/ranks.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §3 |
| `clientpackets/pledgeV2/RequestExPledgeMasteryInfo` | 48 | audited | game_loop/clans/mastery.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F1, F4 |
| `clientpackets/pledgeV2/RequestExPledgeMasteryReset` | 72 | audited | game_loop/clans/mastery.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F1, F4 |
| `clientpackets/pledgeV2/RequestExPledgeMasterySet` | 119 | audited | game_loop/clans/mastery.rs, game_loop/skills/acquire.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + parity-audit-2026-12-22-round2 §1 (clan skills route) + PLAN F1 |
| `clientpackets/pledgeV2/RequestExPledgeMissionInfo` | 50 | audited | game_loop/clans/mission.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §7 |
| `clientpackets/pledgeV2/RequestExPledgeMissionReward` | 86 | audited | game_loop/clans/mission.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §7 |
| `clientpackets/pledgeV2/RequestExPledgeSkillActivate` | 123 | audited | game_loop/clans/mastery.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F2, F3 |
| `clientpackets/pledgeV2/RequestExPledgeSkillInfo` | 103 | audited | game_loop/clans/mastery.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F2, F3 |

### `clientpackets/primeshop/` (6 files, 676 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/primeshop/` all 6: RequestBRBuyProduct, RequestBRGamePoint, RequestBRPresentBuyProduct, RequestBRProductInfo, RequestBRProductList, RequestBRRecentProductList | 676 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `clientpackets/raidbossinfo/` (2 files, 112 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/raidbossinfo/` all 2: RequestRaidBossSpawnInfo, RequestRaidServerInfo | 112 | audited | game_loop/npc/bosses/boss_respawn.rs, game_loop/client/dispatch.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §6 |

### `clientpackets/sayune/` (2 files, 144 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/sayune/` all 2: RequestFlyMove, RequestFlyMoveStart | 144 | audited | game_loop/space/sayune.rs, network/server_packets/system_message.rs | parity-audit-2026-12-24-round16-skill-progression-windows §7 |

### `clientpackets/settings/` (2 files, 117 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/settings/` all 2: RequestKeyMapping, RequestSaveKeyMapping | 117 | audited | game_loop/client/settings.rs, config/character.rs | parity-audit-2026-12-24-round16-skill-progression-windows §9 |

### `clientpackets/shuttle/` (4 files, 262 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/shuttle/` all 4: CannotMoveAnymoreInShuttle, MoveToLocationInShuttle, RequestShuttleGetOff, RequestShuttleGetOn | 262 | audited | game_loop/space/shuttles.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §4.1 (F), §4.2–4.4. Left: re-sent GetOn while aboard (§4.5) |

### `clientpackets/training/` (1 files, 63 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `clientpackets/training/NotifyTrainingRoomEnd` | 63 | audited | game_loop/character/training_camp.rs | parity-audit-2026-12-24-round16-skill-progression-windows §9 |

### `enums/` (20 files, 1,068 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `enums/CeremonyOfChaosResult` | 27 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.4–1.5 (folded into ExCuriousHouseResult: 0 tie, 1 won, 2 lost) |
| `enums/CharacterDeleteFailType` | 33 | audited | game_loop/client/lobby.rs, network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `enums/ChatType` | 83 | audited | game_loop/activities/monster_race.rs, game_loop/admin/announcements.rs (+30) | parity-audit-2026-12-24-round14-npc-dialogs-messages §5 |
| `enums/ExBrProductReplyType` | 52 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `enums/ExManagePartyRoomMemberType` | 27 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round15-party-window-rooms §2.11 compared, matching (audited, round 15) |
| `enums/HtmlActionScope` | 29 | n/a |  | html-action bypass cache not ported by design: recorded deviation in game_loop/client/bypass.rs (distance re-check instead; config/general.rs html_action_cache_debug) |
| `enums/InventorySlot` | 87 | audited | network/enter_world.rs, network/server_packets/mod.rs (+3) | protocol.md §2 "Masked packets" (Java enums compared; Rust masks tests); parity-audit-2026-12-23-round11-inventory-packets §3 (audited, round 11) |
| `enums/ItemListType` | 44 | audited | network/enter_world.rs | protocol.md §2 "Masked packets" (Java enums compared; Rust masks tests); parity-audit-2026-12-23-round11-inventory-packets §3 (audited, round 11) |
| `enums/LuckyGameItemType` | 39 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `enums/LuckyGameResultType` | 40 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `enums/LuckyGameType` | 27 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `enums/MailType` | 32 | audited | game_loop/client/lobby.rs, game_loop/commerce/commission.rs (+7) | parity-audit-2026-12-23-round13-net-b5 §3 |
| `enums/Movie` | 174 | audited | game_loop/admin/effects.rs, game_loop/quests/ctx_ai.rs (+27) | parity-audit-2026-12-24-round14-npc-dialogs-messages §7 |
| `enums/NpcInfoType` | 89 | audited, round 9 | network/server_packets/npc.rs, enums.rs | parity-audit-2026-12-23-round9-info-packets.md (ids and block lengths match); earlier: protocol.md §2 "Masked packets" (Java enums compared; Rust masks tests) |
| `enums/PartySmallWindowUpdateType` | 49 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1.3 compared, matching (audited, round 15) |
| `enums/SayuneType` | 27 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §8.2 |
| `enums/StatusUpdateType` | 76 | audited, round 9 | game_loop/commerce/crafting.rs, network/server_packets/status.rs (+1) | parity-audit-2026-12-23-round9-info-packets.md (ids match); earlier: protocol.md §2 "Masked packets" (Java enums compared; Rust masks tests) |
| `enums/TryMixCubeResultType` | 27 | audited | network/server_packets/alchemy.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `enums/TryMixCubeType` | 30 | audited | network/server_packets/alchemy.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `enums/UserInfoType` | 76 | audited, round 9 | game_loop/character/vitality.rs, game_loop/clans/wars.rs (+5) | parity-audit-2026-12-23-round9-info-packets.md (ids and block lengths match); earlier: protocol.md §2 "Masked packets" (Java enums compared; Rust masks tests) |

### `holders/` (8 files, 2,830 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `holders/AlchemyResult` | 39 | audited | game_loop/items/alchemy.rs | folded into the TryMixCube handler; parity-audit-2026-12-24-round16-cc-duels-side-systems §5 |
| `holders/CharacterInfoHolder` | 442 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session §1 (audited, round 9) |
| `holders/ClientHardwareInfoHolder` | 302 | partial | network/client_packets/session.rs | parity-audit-2026-12-23-round9-session: the fields the port stores (§5.1); not reached: the rest, used only by the off HardwareInfo limits (partial, round 9) |
| `holders/MailMessage` | 454 | audited | game_loop/commerce/commission.rs, db/queries/social.rs | parity-audit-2026-12-23-round13-net-b5 §3; parity-audit-2026-12-22 §B Mail (expiry, COD) |
| `holders/RequestPartner` | 151 | audited | game_loop/character/requests.rs, model/components/social.rs | parity-audit-2026-12-24-round15-party-window-rooms §4: busy-check order fixed; Left: party/clan/ally invites share one request slot (audited, round 15) |
| `holders/RequestTrade` | 91 | audited |  | parity-audit-2026-12-23-round13-net-b5 §4; parity-audit-2026-12-22 §B Private store (store buy/sell lines); NB: no port code found |
| `holders/TradeItem` | 279 | audited | game_loop/clans/shop.rs, game_loop/commerce/private_store.rs (+5) | parity-audit-2026-12-23-round13-net-b5 §4; PLAN F6; protocol.md §2 (writeItem(TradeItem)) |
| `holders/TradeList` | 1,072 | audited | game_loop/commerce/private_store.rs, game_loop/commerce/trade.rs (+4) | parity-audit-2026-12-23-round13-net-b5 §4; parity-audit-2026-12-22 §B Trade/Private store reach it; PLAN F129, F130 |

### `loginserverpackets/game/` (12 files, 956 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `loginserverpackets/game/AuthRequest` | 98 | partial | config/ipconfig.rs, loginlink/mod.rs (+1) | protocol.md §4 ("GS↔LS link: same wire"); Java-vs-Java diff only |
| `loginserverpackets/game/BlowFishKey` | 94 | partial | loginlink/mod.rs, loginlink/packets.rs (+1) | protocol.md §4 ("GS↔LS link: same wire"); Java-vs-Java diff only |
| `loginserverpackets/game/ChangeAccessLevel` | 63 | ported, not audited | loginlink/packets.rs, loginserver/src/gs_link/connection.rs (+1) |  |
| `loginserverpackets/game/ChangePassword` | 70 | ported, not audited | game_loop/social/chat/mod.rs, loginserver/src/controller.rs (+1) |  |
| `loginserverpackets/game/PlayerAuthRequest` | 67 | ported, not audited | game_loop/client/lobby.rs, loginserver/src/network/client_connection.rs (+5) |  |
| `loginserverpackets/game/PlayerInGame` | 78 | partial | game_loop/net/session.rs, loginlink/mod.rs (+3) | protocol.md §4 ("GS↔LS link: same wire"); Java-vs-Java diff only |
| `loginserverpackets/game/PlayerLogout` | 58 | ported, not audited | game_loop/commerce/offline_trade.rs, game_loop/net/session.rs (+4) |  |
| `loginserverpackets/game/PlayerTracert` | 79 | ported, not audited | loginserver/src/gs_link/connection.rs, models/src/repo/accounts.rs |  |
| `loginserverpackets/game/ReplyCharacters` | 74 | ported, not audited | game_loop/net/db_events.rs, loginserver/src/network/client_connection.rs (+7) |  |
| `loginserverpackets/game/SendMail` | 71 | ported, not audited | game_loop/client/flood.rs, game_loop/mail/send.rs (+1) |  |
| `loginserverpackets/game/ServerStatus` | 135 | partial | game_loop/admin/world_cmds.rs, dashboard_api/src/routes/status.rs (+5) | protocol.md §4 ("GS↔LS link: same wire"); Java-vs-Java diff only |
| `loginserverpackets/game/TempBan` | 69 | ported, not audited | loginserver/src/controller.rs |  |

### `loginserverpackets/login/` (7 files, 324 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `loginserverpackets/login/` all 7: AuthResponse, ChangePasswordResponse, InitLS, KickPlayer, LoginServerFail, PlayerAuthResponse, RequestCharacters | 324 | ported, not audited | loginlink/mod.rs, loginlink/packets.rs, loginserver/src/controller.rs |  |

### `serverpackets/` (422 files, 30,771 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/AbnormalStatusUpdate` | 65 | partial | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md: time via writeOptionalInt fixed; sub-level (not on ActiveBuff) and aura -1 time not reached; earlier: protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/AbstractHtmlPacket` | 167 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §1; Left: html action cache (buildHtmlActionCache); protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/AbstractInventoryUpdate` | 136 | audited |  | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; NB: no port code found; parity-audit-2026-12-23-round11-inventory-packets §3.5 (audited, round 11; port is network/enter_world.rs item_changes_packet) |
| `serverpackets/AbstractItemPacket` | 309 | partial | network/enter_world.rs, network/trade.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §3: not reached: T1 location (§3.2), the trade-row writeItem(ItemInfo, count) (partial, round 11); isAvailable written on ItemList/ExQuestItemList/InventoryUpdate (parity-audit-2026-12-23-round12-items-b §1; other ItemInfo(Item) rows still 1, §1.3) |
| `serverpackets/AbstractMaskPacket` | 82 | audited, round 9 | network/enter_world.rs, network/masks.rs | parity-audit-2026-12-23-round9-info-packets.md (masks.rs matches) |
| `serverpackets/AcquireSkillDone` | 37 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `serverpackets/AcquireSkillInfo` | 135 | audited | network/server_packets/skill.rs, network/enter_world.rs | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `serverpackets/AcquireSkillList` | 107 | audited | network/enter_world.rs | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `serverpackets/ActionFailed` | 76 | audited | network/mod.rs, network/server_packets/movement.rs (+1) | parity-audit-2026-12-23-round10-combat-packets §3.9 (audited, round 10) |
| `serverpackets/AdminForgePacket` | 106 | audited | game_loop/admin/pforge.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §8 |
| `serverpackets/AgitDecoInfo` | 201 | audited | game_loop/clans/hall_function.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §3 Clan halls ("ExShowAgitInfo layout" not covered; F126) |
| `serverpackets/AllianceInfo` | 115 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `serverpackets/AllyCrest` | 67 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `serverpackets/AskJoinAlly` | 57 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §5 |
| `serverpackets/AskJoinParty` | 50 | audited | network/server_packets/party.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `serverpackets/AskJoinPledge` | 56 | audited | network/server_packets/clan.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `serverpackets/Attack` | 140 | audited | network/server_packets/combat.rs, network/client_packets/items.rs (+1) | parity-audit-2026-12-23-round10-combat-packets §2.5-2.7, §2.9 (audited, round 10) |
| `serverpackets/AutoAttackStart` | 48 | audited | network/mod.rs, network/server_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/AutoAttackStop` | 51 | audited | network/mod.rs, network/server_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/BlockListPacket` | 49 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/BuyList` | 70 | audited | network/trade.rs | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `serverpackets/BuyListSeed` | 89 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/CameraMode` | 46 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ChairSit` | 50 | audited | game_loop/character/sit_stand.rs | parity-audit-2026-12-23-round10-combat-packets §5.2 (audited, round 10) |
| `serverpackets/ChangeMoveType` | 50 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/ChangeWaitType` | 60 | audited | network/server_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/CharCreateFail` | 51 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/CharCreateOk` | 41 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/CharDeleteFail` | 43 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/CharDeleteSuccess` | 34 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/CharInfo` | 265 | audited, round 9 | network/server_packets/char_info.rs, game_loop/space/visibility.rs, game_loop/character/player_info.rs | parity-audit-2026-12-23-round9-info-packets.md: invisible byte + GM variant + party visibility, non-visual transforms, fly byte, large crest gate; earlier: parity-audit-2026-12-23-round3/parity-audit-2026-12-23-round4-fishing (dead byte, fishing bob) + protocol.md §2 wire; field-by-field not compared |
| `serverpackets/CharSelected` | 83 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/CharSelectionInfo` | 497 | audited | network/server_packets/lobby.rs, network/server_packets/mod.rs | parity-audit-2026-12-23-round9-session §1 (audited, round 9) |
| `serverpackets/ChooseInventoryItem` | 42 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/ClientSetTime` | 43 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ConfirmDlg` | 140 | audited | network/server_packets/system_message.rs, network/client_packets/social.rs | parity-checked Second pass ("ConfirmDlg parameter encoding") |
| `serverpackets/CreatureSay` | 172 | audited | network/server_packets/chat.rs | parity-audit-2026-12-22-round2 chat §1 |
| `serverpackets/DeleteObject` | 52 | audited | network/server_packets/char_info.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/Dice` | 65 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.3 |
| `serverpackets/Die` | 135 | audited | network/server_packets/combat.rs | parity-audit-2026-12-22 §A Resurrection and restart; parity-checked Kills, death, resurrection |
| `serverpackets/DoorInfo` | 44 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/DoorStatusUpdate` | 49 | audited, round 9 | network/server_packets/door.rs, game_loop/npc/doors.rs | parity-audit-2026-12-23-round9-info-packets.md: isEnemy, residence-only damage grade |
| `serverpackets/DropItem` | 67 | partial | network/server_packets/ground_item.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §2.1-2.2: the toss of a player drop still writes 0/0 for augment and soul crystals (partial, round 11) |
| `serverpackets/Earthquake` | 77 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8; parity-audit-2026-12-23-round5-bosses-a §0/§6 (one call site) |
| `serverpackets/EnchantResult` | 78 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/EtcStatusUpdate` | 57 | audited, round 9 | network/enter_world.rs, game_loop/helpers/send.rs, game_loop/space/zones.rs | parity-audit-2026-12-23-round9-info-packets.md: danger-area bit 0x02 from effect zones; earlier: parity-audit-2026-12-22-round2 chat (block-all icon) / parity-audit-2026-12-22 §F only |
| `serverpackets/Ex2ndPasswordAck` | 49 | n/a | network/server_packets/lobby.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `serverpackets/Ex2ndPasswordCheck` | 47 | n/a | network/server_packets/lobby.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `serverpackets/Ex2ndPasswordVerify` | 49 | n/a | network/server_packets/lobby.rs | config-disabled; ported for when it is on, round 41 (`parity-audit-2026-12-24-round41-backlog-misc.md`) |
| `serverpackets/ExAbnormalStatusUpdateFromTarget` | 70 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md: toggle filter, permanent time, effector id |
| `serverpackets/ExAcquirableSkillListByClass` | 61 | audited | network/server_packets/skill.rs | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `serverpackets/ExAcquireSkillInfo` | 91 | audited | network/server_packets/skill.rs | parity-audit-2026-12-22-round2 §1 Skill learning (+F93); parity-checked Second audit |
| `serverpackets/ExAdenaInvenCount` | 43 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExAirShipInfo` | 90 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExAirShipStopMove` | 56 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExAirShipTeleportList` | 65 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExAlchemySkillList` | 64 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1.3 |
| `serverpackets/ExAlterSkillRequest` | 70 | audited | network/server_packets/skill.rs | parity-audit-2026-12-23-round13-net-b5 §6; protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/ExAskCoupleAction` | 44 | audited | network/server_packets/combat.rs | parity-audit-2026-12-23-round13-net-b5 §5 |
| `serverpackets/ExAskJoinMPCC` | 49 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExAskJoinPartyRoom` | 49 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/ExAskModifyPartyLooting` | 45 | audited | network/server_packets/party.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `serverpackets/ExAttributeEnchantResult` | 64 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-22-round2 crafting §3 Attributes (F98, F99, F102) |
| `serverpackets/ExAutoSoulShot` | 56 | audited | network/server_packets/manor.rs, network/enter_world.rs | parity-audit-2026-12-22 §A Shots; parity-checked Shots and enchanting |
| `serverpackets/ExBaseAttributeCancelResult` | 45 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22-round2 §3 (removal flow); F97 |
| `serverpackets/ExBasicActionList` | 52 | audited | network/enter_world.rs | parity-audit-2026-12-24-round16-skill-progression-windows §4; Left: id order |
| `serverpackets/ExBeautyItemList` | 105 | audited | network/server_packets/beauty.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `serverpackets/ExBirthdayPopup` | 39 | n/a |  | Java's only send (EnterWorld) is commented out ("Removed in H5?"); confirmed parity-audit-2026-12-24-round17-map-info-premium-packets §9 |
| `serverpackets/ExBrBroadcastEventState` | 79 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/ExBrBuffEventState` | 57 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExBrLoadEventTopRankers` | 57 | audited | network/server_packets/games.rs | R7 port; game_loop/tests/misc_packets_tests.rs `br_event_ranker_list_answers_zero_scores`; parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `serverpackets/ExBrPremiumState` | 43 | audited | network/server_packets/status.rs, game_loop/admin/premium.rs | R7 port: sent at login and on premium add/remove; game_loop/tests/misc_packets_tests.rs `entering_with_premium_sends_the_premium_state`, `premium_granted_and_removed_online_sends_the_state`; parity-audit-2026-12-24-round17-map-info-premium-packets §7.3: the expiry timer (`PremiumExpire`) sends it at expiry online, test `premium_running_out_online_sends_the_state` |
| `serverpackets/ExBuySellList` | 103 | audited | network/trade.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22 §B NPC shops; parity-audit-2026-12-22-round2 crafting "Not reached": augmented-item filtering |
| `serverpackets/ExCastleState` | 46 | audited | network/server_packets/siege.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `serverpackets/ExChangeClientEffectInfo` | 60 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/ExChangeNpcState` | 44 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExChangePostState` | 61 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExChangeToAwakenedClass` | 41 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round16-skill-progression-windows §5 |
| `serverpackets/ExChooseInventoryAttributeItem` | 83 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/ExCloseMPCC` | 40 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExClosePartyRoom` | 39 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/ExColosseumFenceInfo` | 66 | audited | network/server_packets/door.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.3 |
| `serverpackets/ExConfirmAddingContact` | 44 | audited | network/server_packets/friend.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §3.1 |
| `serverpackets/ExCubeGameAddPlayer` | 53 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameChangePoints` | 54 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameChangeTeam` | 52 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameChangeTimeToStart` | 46 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameCloseUI` | 41 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameEnd` | 47 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2, §5.3 (J PLAN F52 stands) |
| `serverpackets/ExCubeGameExtendedChangePoints` | 67 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameRemovePlayer` | 52 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameRequestReady` | 41 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCubeGameTeamList` | 72 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.2 |
| `serverpackets/ExCursedWeaponList` | 45 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.3 |
| `serverpackets/ExCursedWeaponLocation` | 74 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.3 |
| `serverpackets/ExDissmissMPCCRoom` | 39 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExDuelAskStart` | 44 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExDuelEnd` | 44 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExDuelReady` | 44 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExDuelStart` | 44 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExDuelUpdateUserInfo` | 51 | audited | network/server_packets/combat.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1, §4.2 |
| `serverpackets/ExEnchantRetryToPutItemFail` | 39 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/ExEnchantRetryToPutItemOk` | 39 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/ExEnchantSkillInfo` | 69 | audited | network/enter_world.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `serverpackets/ExEnchantSkillInfoDetail` | 75 | audited | network/enter_world.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `serverpackets/ExEnchantSkillList` | 63 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExEnchantSkillResult` | 44 | audited | network/enter_world.rs | parity-audit-2026-12-22-round2 §2 Skill enchant |
| `serverpackets/ExEventMatchMessage` | 49 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExGetBookMarkInfoPacket` | 55 | audited | network/enter_world.rs | parity-audit-2026-12-23-round13-net-b5 §5 |
| `serverpackets/ExGetBossRecord` | 66 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExGetOffAirShip` | 55 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExGetOnAirShip` | 53 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExGetPremiumItemList` | 61 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §7.4 |
| `serverpackets/ExHeroList` | 57 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExInzoneWaiting` | 65 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §1.1 (F) |
| `serverpackets/ExIsCharNameCreatable` | 41 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/ExItemAuctionInfoPacket` | 74 | audited | game_loop/items/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 Item auction |
| `serverpackets/ExItemAuctionStatus` | 74 | audited | network/server_packets/residence.rs | parity-audit-2026-12-23-round4-auction §2–5 Item auction |
| `serverpackets/ExListMpccWaiting` | 73 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExListPartyMatchingWaitingRoom` | 88 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/ExMPCCPartyInfoUpdate` | 55 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMPCCPartymasterList` | 44 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMPCCRoomInfo` | 48 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMPCCRoomMember` | 57 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMPCCShowPartyMemberInfo` | 49 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMagicAttackInfo` | 57 | partial | network/server_packets/combat.rs | parity-audit-2026-12-23-round10-combat-packets: wire layout matching; not reached: the EVADED send in Player.sendDamageMessage (partial, round 10) |
| `serverpackets/ExMailArrived` | 40 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExManageMpccRoomMember` | 56 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMoveToLocationAirShip` | 61 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExMoveToLocationInAirShip` | 55 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExMultiPartyCommandChannelInfo` | 55 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExMultiSellResult` | 51 | audited | network/server_packets/multisell.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §4. Left: count is the amount given, Java writes the stack size |
| `serverpackets/ExNeedToChangeName` | 50 | n/a |  | only named in RequestExChangeName's Javadoc; that handler only logs; confirmed parity-audit-2026-12-24-round17-map-info-premium-packets §9 |
| `serverpackets/ExNevitAdventEffect` | 41 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExNevitAdventPointInfoPacket` | 41 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExNevitAdventTimeChange` | 48 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExNewSkillToLearnByLevelUp` | 39 | audited | network/server_packets/char_info.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `serverpackets/ExNoticePostArrived` | 49 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExNoticePostSent` | 49 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExNotifyPremiumItem` | 35 | audited | network/server_packets/npc.rs, game_loop/items/premium_items.rs | R7 port (EnterWorld, when premium items wait); game_loop/tests/misc_packets_tests.rs `entering_with_premium_items_sends_the_notice`; parity-audit-2026-12-24-round17-map-info-premium-packets §7.4 |
| `serverpackets/ExOlympiadMatchEnd` | 39 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOlympiadMatchList` | 88 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOlympiadMatchResult` | 92 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOlympiadMode` | 44 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOlympiadSpelledInfo` | 87 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOlympiadUserInfo` | 100 | audited | network/server_packets/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad §3 Client packets / "packets"; parity-checked Third audit |
| `serverpackets/ExOpenMPCC` | 40 | audited | network/server_packets/command_channel.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPCCafePointInfo` | 66 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F39, F142 |
| `serverpackets/ExPVPMatchCCMyRecord` | 45 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPVPMatchCCRecord` | 68 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPVPMatchCCRetire` | 36 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPVPMatchRecord` | 132 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPVPMatchUserDie` | 46 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/ExPartyPetWindowAdd` | 53 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/ExPartyPetWindowDelete` | 48 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/ExPartyPetWindowUpdate` | 53 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/ExPartyRoomMember` | 70 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/ExPetInfo` | 432 | audited, round 9 | network/server_packets/npc.rs (summon_info, pet flag), game_loop/servitor/lifetime.rs | parity-audit-2026-12-23-round9-info-packets.md: per-viewer SummonInfo body (see SummonInfo); water/fly/transform blocks not modelled; earlier: R7 port: same body as SummonInfo under EX_PET_INFO, to everyone but the owner; game_loop/tests/servitor_tests/pet_packets.rs `others_see_a_summoned_pet_as_ex_pet_info`, `a_pet_coming_into_view_is_introduced_with_ex_pet_info`. Shares the SummonInfo writer's gaps (teleport flag on the visibility path, clan/team/abnormal blocks) |
| `serverpackets/ExPlayScene` | 39 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExPledgeCount` | 42 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeDraftListSearch` | 52 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeEmblem` | 63 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `serverpackets/ExPledgeRecruitApplyInfo` | 42 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeRecruitBoardDetail` | 47 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeRecruitBoardSearch` | 83 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeRecruitInfo` | 56 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeWaitingList` | 52 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2. Left: offline rows show the registration-time copy |
| `serverpackets/ExPledgeWaitingListAlarm` | 35 | audited | network/server_packets/clan.rs, network/enter_world.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeWaitingListApplied` | 57 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPledgeWaitingUser` | 43 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §2 |
| `serverpackets/ExPrivateStoreBuyingResult` | 48 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/ExPrivateStoreSellingResult` | 48 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/ExPrivateStoreSetWholeMsg` | 56 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/ExPutCommissionResultForVariationMake` | 57 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExPutEnchantScrollItemResult` | 41 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/ExPutEnchantSupportItemResult` | 41 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/ExPutEnchantTargetItemResult` | 41 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/ExPutIntensiveResultForVariationMake` | 54 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExPutItemResultForVariationCancel` | 56 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExPutItemResultForVariationMake` | 46 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExQuestItemList` | 76 | audited | network/enter_world.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §3.1 (audited, round 11) |
| `serverpackets/ExQuestNpcLogList` | 69 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4; parity-audit-2026-12-22 §F (startQuest log list) only |
| `serverpackets/ExRedSky` | 41 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/ExRegenMax` | 49 | audited, round 9 | network/server_packets/status.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExRemoveEnchantSupportItemResult` | 39 | audited | network/server_packets/enchant.rs | parity-audit-2026-12-22 §A Enchanting; parity-checked Shots and enchanting |
| `serverpackets/ExReplyPostItemList` | 62 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExReplyReceivedPost` | 107 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExReplySentPost` | 86 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExRequestChangeNicknameColor` | 41 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §2 |
| `serverpackets/ExRequestHackShield` | 40 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExRequestPartyMatchingHistory` | 54 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/ExResponseBeautyList` | 73 | audited | network/server_packets/beauty.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `serverpackets/ExResponseBeautyRegistReset` | 57 | audited | network/server_packets/beauty.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `serverpackets/ExResponseResetList` | 50 | audited | network/server_packets/beauty.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `serverpackets/ExRestartClient` | 39 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExRotation` | 44 | audited | network/server_packets/combat.rs, network/enter_world.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/ExRpItemLink` | 46 | audited | network/enter_world.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §3 (audited, round 11) |
| `serverpackets/ExSearchOrc` | 39 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExSendManorList` | 55 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExSendUIEvent` | 150 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §6 |
| `serverpackets/ExServerPrimitive` | 534 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §8 |
| `serverpackets/ExSetCompassZoneCode` | 53 | audited, round 9 | network/server_packets/manor.rs, game_loop/space/zones.rs | parity-audit-2026-12-23-round9-info-packets.md: ALTERED/SIEGEWARZONE2/PVPZONE codes; NOPVPZONE has no zone in data |
| `serverpackets/ExSetPartyLooting` | 45 | audited | network/server_packets/party.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `serverpackets/ExShowAdventurerGuideBook` | 39 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExShowAgitInfo` | 98 | audited | network/server_packets/residence.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §3 Clan halls ("ExShowAgitInfo layout" not covered; F126) |
| `serverpackets/ExShowBaseAttributeCancelWindow` | 109 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22-round2 §3 (removal flow); F97 |
| `serverpackets/ExShowBeautyMenu` | 51 | audited | network/server_packets/beauty.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §1 |
| `serverpackets/ExShowCastleInfo` | 77 | audited | game_loop/siege/residence_info.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `serverpackets/ExShowChannelingEffect` | 48 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/ExShowContactList` | 45 | audited | network/server_packets/friend.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §3 |
| `serverpackets/ExShowCropInfo` | 82 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowCropSetting` | 116 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowFortressInfo` | 56 | audited | game_loop/siege/residence_info.rs | parity-audit-2026-12-23-round3 fortress sieges ("matches"); parity-checked Third audit |
| `serverpackets/ExShowFortressMapInfo` | 119 | audited | game_loop/siege/residence_info.rs | parity-audit-2026-12-23-round3 fortress sieges ("matches"); parity-checked Third audit |
| `serverpackets/ExShowFortressSiegeInfo` | 130 | audited | game_loop/siege/residence_info.rs | parity-audit-2026-12-23-round3 fortress sieges ("matches"); parity-checked Third audit |
| `serverpackets/ExShowManorDefaultInfo` | 59 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowProcureCropDetail` | 67 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowQuestInfo` | 39 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `serverpackets/ExShowQuestMark` | 48 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4 |
| `serverpackets/ExShowReceivedPostList` | 88 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExShowScreenMessage` | 350 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §6; Left: no SystemMessageId/13-arg builders (no caller); protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/ExShowSeedInfo` | 84 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowSeedMapInfo` | 52 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §2 |
| `serverpackets/ExShowSeedSetting` | 112 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowSellCropList` | 96 | audited | network/server_packets/manor.rs | parity-audit-2026-12-23-round4-manor §3 Client packets; parity-checked Fourth audit |
| `serverpackets/ExShowSentPostList` | 65 | audited | network/server_packets/mail.rs | parity-audit-2026-12-22 §B Mail; parity-checked "Mail send, read, cancel, lists" |
| `serverpackets/ExShowTerritory` | 61 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExShowTrace` | 59 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExShowUsm` | 50 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8; parity-audit-2026-12-23-round5-quests-b (quest call sites only) |
| `serverpackets/ExShowVariationCancelWindow` | 39 | audited | network/server_packets/variation.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/ExShowVariationMakeWindow` | 40 | audited | network/server_packets/variation.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/ExSpawnEmitter` | 52 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8 |
| `serverpackets/ExStartScenePlayer` | 42 | audited | network/enter_world.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §7 |
| `serverpackets/ExStopMoveAirShip` | 54 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/ExStopMoveInAirShip` | 55 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExStopScenePlayer` | 42 | audited | network/enter_world.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §7 |
| `serverpackets/ExStorageMaxCount` | 87 | audited | network/enter_world.rs | parity-audit-2026-12-24-round16-skill-progression-windows §4; Left: subclass-lock gate, 300 ms debounce |
| `serverpackets/ExSubPledgeSkillAdd` | 47 | n/a |  | only from Clan.addNewSkill with a squad sub-type; Salvation's datapack has no sub-pledge skill tree, so no squad skill is ever learned; confirmed parity-audit-2026-12-24-round17-map-info-premium-packets §9 |
| `serverpackets/ExSubjobInfo` | 113 | audited | network/enter_world.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22 §D (class-change packets) only |
| `serverpackets/ExTacticalSign` | 45 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `serverpackets/ExTeleportToLocationActivate` | 51 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/ExTutorialShowId` | 45 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8; parity-audit-2026-12-23-round5-quests-b (quest call sites only) |
| `serverpackets/ExUnReadMailCount` | 43 | audited | network/server_packets/mail.rs | parity-audit-2026-12-23-round13-net-b5 §3; parity-audit-2026-12-22 §B Mail touches it; layout not listed |
| `serverpackets/ExUseSharedGroupItem` | 50 | audited | network/server_packets/skill.rs | PLAN F135; parity-audit-2026-12-23-round11-inventory-packets §4 (audited, round 11) |
| `serverpackets/ExUserInfoAbnormalVisualEffect` | 58 | audited, round 9 | network/user_info.rs | parity-audit-2026-12-23-round9-info-packets.md: transform id, not display id |
| `serverpackets/ExUserInfoCubic` | 45 | audited, round 9 | network/user_info.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExUserInfoEquipSlot` | 88 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches); earlier: protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/ExUserInfoInvenWeight` | 44 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExValidateLocationInAirShip` | 55 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/ExVariationCancelResult` | 45 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExVariationResult` | 48 | audited | network/server_packets/variation.rs | parity-audit-2026-12-22-round2 crafting §2 Augmentation ("all six variation server packets"; F133) |
| `serverpackets/ExVitalityEffectInfo` | 55 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExVitalityPointInfo` | 41 | audited, round 9 | network/enter_world.rs | parity-audit-2026-12-23-round9-info-packets.md (matches) |
| `serverpackets/ExVoteSystemInfo` | 55 | audited | network/server_packets/char_info.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §8.2 |
| `serverpackets/ExWorldChatCnt` | 43 | audited | network/server_packets/chat.rs | parity-audit-2026-12-22-round2 chat §1 |
| `serverpackets/FakePlayerInfo` | 215 | partial | network/server_packets/char_info.rs, game_loop/npc/fake_player.rs | parity-audit-2026-12-23-round9-info-packets.md "Not reached"; writer and its `sendInfo`/`broadcastInfo`/`updateAbnormalVisualEffects` uses ported behind `EnableFakePlayers`, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| `serverpackets/FlyToLocation` | 108 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/FriendAddRequest` | 46 | n/a | network/server_packets/friend.rs | duplicate of friend/FriendAddRequest; Java uses only the friend/ one |
| `serverpackets/GMHennaInfo` | 87 | audited | network/server_packets/gm_view.rs, network/server_packets/henna.rs | parity-audit-2026-12-24-round16-skill-progression-windows §4 |
| `serverpackets/GMHide` | 44 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/GMViewCharacterInfo` | 178 | audited | network/server_packets/gm_view.rs, network/server_packets/mod.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `serverpackets/GMViewItemList` | 86 | audited | network/enter_world.rs, network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `serverpackets/GMViewPledgeInfo` | 85 | audited | network/server_packets/clan.rs, network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `serverpackets/GMViewSkillInfo` | 63 | audited | network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 (Left: displayId/displayLevel, custom skills only) |
| `serverpackets/GMViewWarehouseWithdrawList` | 80 | audited | network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `serverpackets/GameGuardQuery` | 44 | n/a | network/client_packets/mod.rs | result never read; GameGuardQuery never sent (client_packets/mod.rs) |
| `serverpackets/GetItem` | 49 | audited | network/server_packets/ground_item.rs | parity-audit-2026-12-23-round11-inventory-packets §2 (audited, round 11) |
| `serverpackets/GetOffVehicle` | 60 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/GetOnVehicle` | 55 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/GmViewQuestInfo` | 58 | audited | network/server_packets/gm_view.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §5 |
| `serverpackets/HennaEquipList` | 74 | audited | network/server_packets/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `serverpackets/HennaInfo` | 95 | audited | network/server_packets/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `serverpackets/HennaItemDrawInfo` | 72 | audited | network/server_packets/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `serverpackets/HennaItemRemoveInfo` | 72 | audited | network/server_packets/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `serverpackets/HennaRemoveList` | 62 | audited | network/server_packets/henna.rs | parity-audit-2026-12-22-round2 §3 Hennas ("all five packet layouts") |
| `serverpackets/InventoryUpdate` | 52 | audited | network/enter_world.rs | protocol.md §2 Tier 1 header; parity-audit-2026-12-22-round2 (one-update batching, F131); parity-audit-2026-12-23-round11-inventory-packets §3 (audited, round 11) |
| `serverpackets/ItemList` | 77 | audited | network/enter_world.rs, network/server_packets/npc.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §3 (audited, round 11) |
| `serverpackets/JoinParty` | 43 | audited | network/server_packets/party.rs | parity-audit-2026-12-22 §C Party; parity-checked Party, clan, town |
| `serverpackets/JoinPledge` | 42 | audited | network/server_packets/clan.rs | parity-audit-2026-12-22 §C Clan; parity-checked Party, clan, town |
| `serverpackets/KeyPacket` | 58 | audited | network/server_packets/lobby.rs, network/cipher.rs (+4) | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/L2FriendSay` | 49 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/LeaveWorld` | 40 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/ListPartyWaiting` | 88 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2: layout matching; J, fixed party member count (audited, round 15) |
| `serverpackets/LoginFail` | 68 | audited | network/server_packets/lobby.rs, loginserver/src/network/client_connection.rs (+1) | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/MagicSkillCanceled` | 42 | audited | network/server_packets/skill.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/MagicSkillLaunched` | 80 | audited | network/server_packets/skill.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/MagicSkillUse` | 106 | audited | network/server_packets/effect.rs, network/server_packets/skill.rs | parity-audit-2026-12-23-round10-combat-packets §4.3-4.5 (audited, round 10) |
| `serverpackets/ManagePledgePower` | 49 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/MonRaceInfo` | 79 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.3 |
| `serverpackets/MoveToLocation` | 67 | audited | network/mod.rs, network/server_packets/movement.rs (+3) | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/MoveToLocationInVehicle` | 61 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/MoveToPawn` | 74 | audited | network/mod.rs, network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/MultiSellList` | 154 | audited | network/server_packets/multisell.rs | parity-audit-2026-12-22 §B NPC shops; parity-checked Economy (multisell, buy/sell/refund) |
| `serverpackets/MyTargetSelected` | 57 | audited | network/server_packets/target.rs | parity-audit-2026-12-23-round10-combat-packets §1.12-1.13 (audited, round 10) |
| `serverpackets/NetPing` | 45 | audited | network/server_packets/lobby.rs | R7 port; game_loop/tests/misc_packets_tests.rs `net_ping_answers_the_game_time`; parity-audit-2026-12-24-round17-map-info-premium-packets §4.2 |
| `serverpackets/NewCharacterSuccess` | 75 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/NicknameChanged` | 45 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §2 |
| `serverpackets/NormalCamera` | 40 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/NpcHtmlMessage` | 92 | audited | network/server_packets/npc.rs, network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §1 |
| `serverpackets/NpcInfo` | 534 | audited, round 9 | network/server_packets/npc.rs, commons/src/network/packet.rs (+1) | parity-audit-2026-12-23-round9-info-packets.md: live attack speeds and multipliers, UTF-16 block sizes; NPC water/invisibility not modelled; earlier: protocol.md §2 wire ("no wire change"); fields not compared |
| `serverpackets/NpcInfoAbnormalVisualEffect` | 52 | audited, round 9 | network/server_packets/npc.rs, game_loop/npc/object_info.rs | parity-audit-2026-12-23-round9-info-packets.md (re-checked, matches); earlier: R7 port (Npc.updateAbnormalVisualEffects); game_loop/tests/effect_icon_packets_tests.rs `npc_info_abnormal_visual_effect_follows_an_npcs_visual_set` |
| `serverpackets/NpcQuestHtmlMessage` | 52 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §1 |
| `serverpackets/NpcSay` | 170 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §5; Left: broadcastPacket-vs-broadcastSay sites not told apart |
| `serverpackets/ObservationMode` | 47 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §5.3 |
| `serverpackets/ObservationReturn` | 45 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §5.3 |
| `serverpackets/OnEventTrigger` | 44 | audited | network/enter_world.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8 |
| `serverpackets/PackageSendableList` | 71 | audited | network/server_packets/warehouse.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `serverpackets/PackageToList` | 50 | audited | network/server_packets/warehouse.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `serverpackets/PartyMemberPosition` | 70 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1 compared, matching (audited, round 15) |
| `serverpackets/PartyRoomInfo` | 48 | audited | network/server_packets/party_room.rs | parity-audit-2026-12-24-round15-party-window-rooms §2 compared, matching (audited, round 15) |
| `serverpackets/PartySmallWindowAdd` | 63 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1 compared, matching (audited, round 15) |
| `serverpackets/PartySmallWindowAll` | 98 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1: layout matching; pet row level/name fixed (audited, round 15) |
| `serverpackets/PartySmallWindowDelete` | 44 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1 compared, matching (audited, round 15) |
| `serverpackets/PartySmallWindowDeleteAll` | 40 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1 compared, matching (audited, round 15) |
| `serverpackets/PartySmallWindowUpdate` | 123 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §1: layout matching; Left: Java's needCp/Hp/MpUpdate gating (backlog) (audited, round 15) |
| `serverpackets/PartySpelled` | 88 | audited, round 9 | network/server_packets/party.rs, game_loop/skills/effects/icons.rs, game_loop/party/membership.rs | parity-audit-2026-12-23-round9-info-packets.md (re-checked, matches); earlier: R7 port (EffectList.updateEffectIcons, Party.addPartyMember); game_loop/tests/effect_icon_packets_tests.rs `party_spelled_shows_a_members_buffs_to_the_party_without_toggles`, `party_spelled_goes_out_when_a_buffed_player_joins`, `party_spelled_is_not_sent_for_a_player_out_of_a_party`, `party_spelled_shows_a_servitors_buffs_to_its_owner` |
| `serverpackets/PetDelete` | 45 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/PetInventoryUpdate` | 52 | audited | network/enter_world.rs, game_loop/servitor/feeding.rs | R7 port (pet food, item taken from the pet, pet item skills); game_loop/tests/servitor_tests/pet_packets.rs `a_pet_eating_from_its_bag_sends_pet_inventory_update`, `taking_from_the_pet_sends_pet_inventory_update`; parity-audit-2026-12-23-round11-inventory-packets §3 (layout re-compared, round 11) |
| `serverpackets/PetItemList` | 49 | audited | network/enter_world.rs, network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/PetStatusShow` | 49 | audited | network/server_packets/npc.rs, game_loop/combat/target.rs | parity-audit-2026-12-23-round13-net-b5 §1; R7 port (PetClick, SummonClick); game_loop/tests/servitor_tests/pet_packets.rs `clicking_your_servitor_opens_its_status_window`, `clicking_your_pet_opens_its_status_window_within_150`. Writes the port's servitor::summon_type, which swaps Java's 1 (servitor) / 2 (pet) pending a client check |
| `serverpackets/PetStatusUpdate` | 78 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/PetSummonInfo` | 196 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1; parity-audit-2026-12-22-round2 pets §1 (spawn packets sent); layouts "Not reached" |
| `serverpackets/PetitionVotePacket` | 39 | audited | network/server_packets/chat.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §4 |
| `serverpackets/PlaySound` | 80 | audited | network/server_packets/quest.rs, network/server_packets/effect.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8; parity-audit-2026-12-23-round3/parity-audit-2026-12-23-round4-fishing call sites only |
| `serverpackets/PledgeCrest` | 67 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §4 |
| `serverpackets/PledgeInfo` | 50 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §1 |
| `serverpackets/PledgePowerGradeList` | 50 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeReceiveMemberInfo` | 51 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeReceivePowerInfo` | 44 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeReceiveSubPledgeCreated` | 67 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §7 (Java never sends it) |
| `serverpackets/PledgeReceiveWarList` | 69 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §6; Left: WIN/LOSS for a surrendered war's last 5 s (kept) |
| `serverpackets/PledgeShowInfoUpdate` | 66 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §1; Left: rank live, not 20-min cached |
| `serverpackets/PledgeShowMemberListAdd` | 67 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeShowMemberListAll` | 102 | audited | game_loop/clans/roster.rs | parity-audit-2026-12-24-round14-clan-admin §1 |
| `serverpackets/PledgeShowMemberListDelete` | 42 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeShowMemberListDeleteAll` | 40 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §1 |
| `serverpackets/PledgeShowMemberListUpdate` | 68 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeSkillList` | 80 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §7 |
| `serverpackets/PledgeSkillListAdd` | 44 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §2 |
| `serverpackets/PledgeStatusChanged` | 53 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/PrivateStoreListBuy` | 67 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/PrivateStoreListSell` | 67 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/PrivateStoreManageListBuy` | 88 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/PrivateStoreManageListSell` | 90 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/PrivateStoreMsgBuy` | 55 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/PrivateStoreMsgSell` | 55 | audited | network/server_packets/private_store.rs | parity-audit-2026-12-22 §B Private store; parity-checked Economy |
| `serverpackets/QuestList` | 74 | audited | network/enter_world.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §4; Left: started-quest order; parity-audit-2026-12-23-round5-quests-b (quest call sites only) |
| `serverpackets/RadarControl` | 54 | audited | network/server_packets/community_board.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §6; Left: Radar marker set |
| `serverpackets/RecipeBookItemList` | 65 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RecipeItemMakeInfo` | 92 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RecipeShopItemInfo` | 70 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RecipeShopManageList` | 98 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RecipeShopMsg` | 52 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RecipeShopSellList` | 64 | audited | network/server_packets/recipe.rs | parity-audit-2026-12-22-round2 crafting §1; parity-checked Second audit |
| `serverpackets/RelationChanged` | 137 | audited, round 9 | network/server_packets/status.rs, game_loop/combat/pvp.rs | parity-audit-2026-12-23-round9-info-packets.md: SEND_MULTI with the summons, per-viewer pvp-flag relation; earlier: parity-audit-2026-12-22-round2 pets/parity-audit-2026-12-23-round3 siege bits only |
| `serverpackets/RequestEnchant` | 41 | n/a | network/server_packets/private_store.rs | server packet nothing in Java sends |
| `serverpackets/RestartResponse` | 45 | audited | network/server_packets/lobby.rs | parity-audit-2026-12-23-round9-session compared, matching (audited, round 9) |
| `serverpackets/Revive` | 43 | audited | network/server_packets/combat.rs | parity-audit-2026-12-22 §A Resurrection and restart; parity-checked Kills, death, resurrection |
| `serverpackets/Ride` | 58 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §8.2 |
| `serverpackets/SellListProcure` | 72 | n/a |  | Java never sends it (R4 manor "Compared") |
| `serverpackets/SendMacroList` | 73 | audited | network/server_packets/shortcut.rs | parity-audit-2026-12-24-round16-skill-progression-windows §3 |
| `serverpackets/SendTradeRequest` | 42 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/ServerClose` | 39 | audited | game_loop/client/lobby.rs, game_loop/commerce/offline_trade.rs | parity-audit-2026-12-23-round9-session §3.2 (audited, round 9) |
| `serverpackets/ServerObjectInfo` | 76 | audited, round 9 | network/server_packets/npc.rs, game_loop/npc/object_info.rs, game_loop/space/visibility.rs | parity-audit-2026-12-23-round9-info-packets.md (re-checked, matches); earlier: R7 port: replaces NpcInfo for an NPC at run speed 0 (Npc.sendInfo, broadcast, visual-effect update); game_loop/tests/effect_icon_packets_tests.rs `server_object_info_replaces_npc_info_at_run_speed_zero`. Only reachable through an admin speed override, which the port cannot set on NPCs; the setRunning / broadcastModifiedStats / WaterZone sends are not wired (the port sends no NpcInfo there either) |
| `serverpackets/ServerPacket` | 153 | partial | network/enter_world.rs, network/server_packets/char_info.rs (+2) | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/SetSummonRemainTime` | 45 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §1 |
| `serverpackets/SetupGauge` | 63 | audited | network/server_packets/skill.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/ShopPreviewInfo` | 70 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round11-inventory-packets §5 (audited, round 11) |
| `serverpackets/ShopPreviewList` | 95 | audited | network/trade.rs, game_loop/commerce/shop.rs, game_loop/client/bypass.rs | R7 port (bypass Wear); game_loop/tests/misc_packets_tests.rs `the_wear_bypass_sends_the_try_on_list`; parity-audit-2026-12-23-round11-inventory-packets §5 (re-compared, round 11) |
| `serverpackets/ShortBuffStatusUpdate` | 56 | audited, round 9 | network/server_packets/skill.rs, game_loop/skills/effects/icons.rs | parity-audit-2026-12-23-round9-info-packets.md (re-checked, matches); earlier: R7 port (HP_RECOVER buff icon and its reset); game_loop/tests/effect_icon_packets_tests.rs `short_buff_status_update_shows_and_clears_a_healing_potion` |
| `serverpackets/ShortcutInit` | 112 | audited | network/server_packets/shortcut.rs | parity-audit-2026-12-24-round16-skill-progression-windows §2 |
| `serverpackets/ShortcutRegister` | 113 | audited | network/server_packets/shortcut.rs | parity-audit-2026-12-24-round16-skill-progression-windows §2 |
| `serverpackets/ShowBoard` | 74 | audited | network/server_packets/community_board.rs | parity-audit-2026-12-22 §C Community board; parity-checked Party, clan, town |
| `serverpackets/ShowCalculator` | 42 | audited | network/server_packets/manor.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §3 |
| `serverpackets/ShowMiniMap` | 43 | audited | network/server_packets/manor.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §3 |
| `serverpackets/ShowPCCafeCouponShowUI` | 39 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |
| `serverpackets/ShowTownMap` | 48 | audited | network/server_packets/door.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §3 |
| `serverpackets/ShowXMasSeal` | 41 | audited | network/server_packets/manor.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §3 |
| `serverpackets/SiegeAttackerList` | 106 | audited | network/server_packets/siege.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `serverpackets/SiegeDefenderList` | 145 | audited | network/server_packets/siege.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `serverpackets/SiegeInfo` | 113 | audited | network/server_packets/siege.rs | parity-audit-2026-12-23-round3 castle sieges §1–2; parity-checked Third audit |
| `serverpackets/SkillCoolTime` | 68 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1 |
| `serverpackets/SkillList` | 95 | audited | network/enter_world.rs | parity-audit-2026-12-24-round16-skill-progression-windows §1; Left: display id, 300 ms debounce |
| `serverpackets/Snoop` | 56 | audited | network/server_packets/chat.rs | parity-audit-2026-12-24-round17-beauty-contacts-gm-packets §7 (Left: NPC lines and announcements are not mirrored) |
| `serverpackets/SocialAction` | 55 | audited | network/mod.rs, network/server_packets/combat.rs (+1) | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/SpawnItem` | 58 | audited | network/server_packets/ground_item.rs | protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited; parity-audit-2026-12-23-round11-inventory-packets §2.1 (audited, round 11) |
| `serverpackets/SpecialCamera` | 126 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §8 |
| `serverpackets/StartPledgeWar` | 45 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/StartRotation` | 51 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/StaticObjectInfo` | 88 | audited, round 9 | network/server_packets/door.rs, game_loop/npc/doors.rs | parity-audit-2026-12-23-round9-info-packets.md: isEnemy, residence damage grade, targetable variant for GMs and residence doors |
| `serverpackets/StatusUpdate` | 101 | audited, round 9 | network/mod.rs, network/server_packets/status.rs (+1) | parity-audit-2026-12-23-round9-info-packets.md: isVisible + caster for a playable's vitals (heal numbers); earlier: protocol.md §2 wire layout (Interlude→Salvation diff applied in S4); handler logic not audited |
| `serverpackets/StopMove` | 67 | audited | network/server_packets/movement.rs, network/mod.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/StopMoveInVehicle` | 54 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/StopPledgeWar` | 45 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/StopRotation` | 49 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/SummonInfo` | 427 | audited, round 9 | network/server_packets/npc.rs, game_loop/servitor/lifetime.rs, game_loop/space/visibility.rs | parity-audit-2026-12-23-round9-info-packets.md: per-viewer attackable/relation, value byte, owner flag/reputation/team/clan, abnormals, pet equipment, in-combat bit; water/fly/transform not modelled; earlier: parity-audit-2026-12-22-round2 pets "Not reached" (field-by-field); protocol.md §2 wire only |
| `serverpackets/SunRise` | 40 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/SunSet` | 40 | audited | network/server_packets/effect.rs | parity-audit-2026-12-24-round17-map-info-premium-packets §6 |
| `serverpackets/SurrenderPledgeWar` | 45 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round14-clan-admin §6 |
| `serverpackets/SystemMessage` | 495 | audited | network/server_packets/system_message.rs, network/enter_world.rs | parity-audit-2026-12-24-round14-npc-dialogs-messages §6; Left: skill-name sub-level and display-id text |
| `serverpackets/TargetSelected` | 62 | audited | network/server_packets/target.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/TargetUnselected` | 56 | audited | network/server_packets/target.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/TeleportToLocation` | 57 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/TradeDone` | 42 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TradeOtherAdd` | 55 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TradeOtherDone` | 40 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TradeOwnAdd` | 55 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TradeStart` | 109 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TradeUpdate` | 60 | audited | network/server_packets/player_trade.rs | parity-audit-2026-12-22 §B Trade; parity-checked Economy |
| `serverpackets/TutorialCloseHtml` | 40 | audited | network/server_packets/quest.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `serverpackets/TutorialEnableClientEvent` | 42 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/TutorialShowHtml` | 65 | audited | network/server_packets/quest.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `serverpackets/TutorialShowQuestionMark` | 48 | audited | network/server_packets/quest.rs | parity-checked Quests ("Tutorial (login hook, pages, voice) matches"); parity-audit-2026-12-22 §F |
| `serverpackets/UserInfo` | 418 | audited, round 9 | commons/src/network/packet.rs, network/masks.rs (+4) | parity-audit-2026-12-23-round9-info-packets.md: [Invisible] title, raw clan block, large crest gate, fly byte, float exp; always-full mask left (superset); earlier: protocol.md §2 Tier 1 wire (mask 24, SLOTS 11 bytes) + spot checks in parity-audit-2026-12-22-round2/parity-audit-2026-12-23-round3; field values not compared |
| `serverpackets/ValidateLocation` | 51 | audited | network/server_packets/movement.rs | parity-audit-2026-12-23-round10-combat-packets compared, matching (audited, round 10) |
| `serverpackets/ValidateLocationInVehicle` | 55 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/VehicleCheckLocation` | 46 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/VehicleDeparture` | 57 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/VehicleInfo` | 54 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/VehicleStarted` | 49 | audited | network/server_packets/vehicle.rs, game_loop/space/boats.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1; BoatAI.moveTo sends `VehicleStarted(1)` at each `executePath` (the first point of every ferry path): parity-audit-2026-12-24-round15-lifecycle-vehicles §3.2. The stop half (clientStopMoving, Boat.stopMove) is unreachable |
| `serverpackets/WareHouseDepositList` | 99 | audited | network/server_packets/warehouse.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |
| `serverpackets/WareHouseWithdrawalList` | 109 | audited | network/server_packets/warehouse.rs | parity-audit-2026-12-22 §B Warehouse; parity-checked Economy (F128 deposit fee) |

### `serverpackets/ability/` (3 files, 161 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/ability/` all 3: ExAcquireAPSkillList, ExCloseAPListWnd, ExShowAPListWnd | 161 | audited | network/server_packets/skill.rs | parity-audit-2026-12-24-round16-skill-progression-windows §6 |

### `serverpackets/adenadistribution/` (3 files, 138 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/adenadistribution/` all 3: ExDivideAdenaCancel, ExDivideAdenaDone, ExDivideAdenaStart | 138 | audited | network/server_packets/party.rs | parity-audit-2026-12-24-round15-party-window-rooms §3 compared, matching (audited, round 15) |

### `serverpackets/alchemy/` (2 files, 106 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/alchemy/` all 2: ExAlchemyConversion, ExTryMixCube | 106 | audited | network/server_packets/alchemy.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |

### `serverpackets/appearance/` (5 files, 256 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/appearance/` all 5: ExChooseShapeShiftingItem, ExCuriousHouseMemberUpdate, ExPutShapeShiftingExtractionItemResult, ExPutShapeShiftingTargetItemResult, ExShapeShiftingResult | 256 | audited | network/server_packets/appearance.rs, network/server_packets/games.rs | parity-audit-2026-12-23-round11-inventory-packets §7 (audited, round 11) |

### `serverpackets/attendance/` (2 files, 123 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/attendance/` all 2: ExConfirmVipAttendanceCheck, ExVipAttendanceItemList | 123 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `serverpackets/attributechange/` (4 files, 213 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/attributechange/ExChangeAttributeFail` | 40 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/attributechange/ExChangeAttributeInfo` | 74 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22-round2 "Not reached" lists the layouts; F100 / protocol.md §2 |
| `serverpackets/attributechange/ExChangeAttributeItemList` | 59 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6; parity-audit-2026-12-22-round2 "Not reached" lists the layouts; F100 / protocol.md §2 |
| `serverpackets/attributechange/ExChangeAttributeOk` | 40 | audited | network/server_packets/attribute.rs | parity-audit-2026-12-23-round13-net-b5 §6 |

### `serverpackets/awakening/` (1 files, 46 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/awakening/ExCallToChangeClass` | 46 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round16-skill-progression-windows §5 |

### `serverpackets/ceremonyofchaos/` (7 files, 338 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/ceremonyofchaos/` all 7: ExCuriousHouseEnter, ExCuriousHouseLeave, ExCuriousHouseMemberList, ExCuriousHouseObserveMode, ExCuriousHouseRemainTime, ExCuriousHouseResult, ExCuriousHouseState | 338 | audited | network/server_packets/games.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.4, §1.5 (J: per-challenger result) |

### `serverpackets/commission/` (9 files, 536 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/commission/` all 9: ExCloseCommission, ExResponseCommissionBuyInfo, ExResponseCommissionBuyItem, ExResponseCommissionDelete, ExResponseCommissionInfo, ExResponseCommissionItemList, ExResponseCommissionList, ExResponseCommissionRegister, ExShowCommission | 536 | audited | network/server_packets/commission.rs | parity-audit-2026-12-23-round4-auction §1 Commission ("matches"); parity-checked Fourth audit |

### `serverpackets/compound/` (12 files, 485 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/compound/ExEnchantFail` | 47 | audited | network/server_packets/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F112; parity-audit-2026-12-22-round2 "Not reached": compound server layouts |
| `serverpackets/compound/ExEnchantOneFail` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F112; parity-audit-2026-12-22-round2 "Not reached": compound server layouts |
| `serverpackets/compound/ExEnchantOneOK` | 36 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/compound/ExEnchantOneRemoveFail` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F112; parity-audit-2026-12-22-round2 "Not reached": compound server layouts |
| `serverpackets/compound/ExEnchantOneRemoveOK` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/compound/ExEnchantRetryToPutItemFail` | 40 | n/a | game_loop/items/compound.rs | duplicate of serverpackets/ExEnchantRetryToPutItemFail, which Java imports |
| `serverpackets/compound/ExEnchantRetryToPutItemOk` | 40 | n/a | game_loop/items/compound.rs | duplicate of serverpackets/ExEnchantRetryToPutItemOk, which Java imports |
| `serverpackets/compound/ExEnchantSucess` | 42 | audited | network/server_packets/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/compound/ExEnchantTwoFail` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F112; parity-audit-2026-12-22-round2 "Not reached": compound server layouts |
| `serverpackets/compound/ExEnchantTwoOK` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |
| `serverpackets/compound/ExEnchantTwoRemoveFail` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6; PLAN F112; parity-audit-2026-12-22-round2 "Not reached": compound server layouts |
| `serverpackets/compound/ExEnchantTwoRemoveOK` | 40 | audited | game_loop/items/compound.rs | parity-audit-2026-12-23-round13-net-b5 §6 |

### `serverpackets/crystalization/` (1 files, 51 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/crystalization/ExGetCrystalizingEstimation` | 51 | audited | network/server_packets/npc.rs | parity-audit-2026-12-23-round13-net-b5 §6 |

### `serverpackets/ensoul/` (4 files, 215 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/ensoul/` all 4: ExEnSoulExtractionResult, ExEnsoulResult, ExShowEnsoulExtractionWindow, ExShowEnsoulWindow | 215 | audited | network/server_packets/ensoul.rs | parity-audit-2026-12-23-round11-inventory-packets §6 (audited, round 11) |

### `serverpackets/faction/` (1 files, 58 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/faction/ExFactionInfo` | 58 | audited | network/server_packets/faction.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |

### `serverpackets/fishing/` (4 files, 218 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/fishing/` all 4: ExAutoFishAvailable, ExFishingEnd, ExFishingStart, ExUserInfoFishing | 218 | audited | network/server_packets/fishing.rs | parity-audit-2026-12-23-round4-fishing §1–7; parity-checked Fourth audit |

### `serverpackets/friend/` (9 files, 784 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/friend/ExBlockDetailInfo` | 141 | audited | network/server_packets/friend.rs | parity-audit-2026-12-23-round13-net-b5 §5; parity-audit-2026-12-22-round2 §2 covers the block list, not its detail/memo window; protocol.md §2 wire |
| `serverpackets/friend/ExFriendDetailInfo` | 137 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/friend/FriendAddRequest` | 47 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list |
| `serverpackets/friend/FriendAddRequestResult` | 62 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/friend/FriendList` | 117 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/friend/FriendRemove` | 45 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/friend/FriendStatus` | 77 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |
| `serverpackets/friend/L2Friend` | 60 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/friend/L2FriendList` | 98 | audited | network/server_packets/friend.rs | parity-audit-2026-12-22-round2 chat §2 Friends and block list (F123) |

### `serverpackets/luckygame/` (2 files, 131 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/luckygame/` all 2: ExBettingLuckyGameResult, ExStartLuckyGame | 131 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `serverpackets/mentoring/` (3 files, 201 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/mentoring/ExMentorAdd` | 45 | audited | network/server_packets/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `serverpackets/mentoring/ExMentorList` | 80 | audited | network/server_packets/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |
| `serverpackets/mentoring/ListMenteeWaiting` | 76 | audited | network/server_packets/mentoring.rs | parity-audit-2026-12-24-round16-skill-progression-windows §8 |

### `serverpackets/monsterbook/` (5 files, 226 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/monsterbook/ExMonsterBook` | 66 | audited | network/server_packets/monster_book.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/monsterbook/ExMonsterBookCloseForce` | 38 | audited | game_loop/character/monster_book.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/monsterbook/ExMonsterBookFactionUI` | 38 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/monsterbook/ExMonsterBookOpenResult` | 46 | audited | network/server_packets/monster_book.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/monsterbook/ExMonsterBookRewardIcon` | 38 | audited | game_loop/character/monster_book.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |

### `serverpackets/pledgeV2/` (11 files, 782 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/pledgeV2/ExPledgeAnnounce` | 54 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §3 |
| `serverpackets/pledgeV2/ExPledgeContributionInfo` | 98 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §4 |
| `serverpackets/pledgeV2/ExPledgeContributionRank` | 94 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §4 + PLAN F11 |
| `serverpackets/pledgeV2/ExPledgeItemBuy` | 46 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §5 |
| `serverpackets/pledgeV2/ExPledgeItemList` | 71 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §5. Left: no row guard for a missing item template (never loaded) |
| `serverpackets/pledgeV2/ExPledgeMasteryInfo` | 87 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F1, F4 |
| `serverpackets/pledgeV2/ExPledgeMissionInfo` | 121 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §7 |
| `serverpackets/pledgeV2/ExPledgeMissionRewardCount` | 51 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §7 |
| `serverpackets/pledgeV2/ExPledgeShowInfoUpdate` | 59 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §3 |
| `serverpackets/pledgeV2/ExPledgeSkillActivate` | 46 | n/a |  | Java never sends it (no reference outside its own class) |
| `serverpackets/pledgeV2/ExPledgeSkillInfo` | 55 | audited | network/server_packets/clan.rs | parity-audit-2026-12-24-round15-clan-recruit-pledge-v2 §6 + PLAN F2, F3 |

### `serverpackets/primeshop/` (4 files, 276 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/primeshop/` all 4: ExBRBuyProduct, ExBRGamePoint, ExBRProductInfo, ExBRProductList | 276 | n/a |  | config-disabled (docs/SCOPE.md "Measured, and correctly out of scope"; PLAN "Stay out") |

### `serverpackets/raidbossinfo/` (2 files, 90 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/raidbossinfo/ExRaidBossSpawnInfo` | 52 | audited | network/server_packets/npc.rs | parity-audit-2026-12-24-round16-cc-duels-side-systems §1 |
| `serverpackets/raidbossinfo/ExRaidServerInfo` | 38 | n/a |  | Java never sends it (no reference outside its own class) |

### `serverpackets/sayune/` (3 files, 167 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/sayune/` all 3: ExFlyMove, ExFlyMoveBroadcast, ExNotifyFlyMoveStart | 167 | audited | network/server_packets/movement.rs | parity-audit-2026-12-24-round16-skill-progression-windows §7 |

### `serverpackets/settings/` (1 files, 65 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/settings/ExUISetting` | 65 | audited | network/server_packets/manor.rs | parity-audit-2026-12-24-round16-skill-progression-windows §9 |

### `serverpackets/shuttle/` (7 files, 405 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/shuttle/ExMoveToLocationInShuttle` | 64 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/shuttle/ExShuttleGetOff` | 56 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/shuttle/ExShuttleGetOn` | 53 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1, §4.2 (J) |
| `serverpackets/shuttle/ExShuttleInfo` | 68 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/shuttle/ExShuttleMove` | 54 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/shuttle/ExStopMoveInShuttle` | 55 | audited | network/server_packets/vehicle.rs | parity-audit-2026-12-24-round16-vehicle-minigame-packets §1.1 |
| `serverpackets/shuttle/ExValidateLocationInShuttle` | 55 | n/a |  | Java never sends it (no reference outside its own class) |

### `serverpackets/training/` (2 files, 89 lines)

| Java path | Lines | Status | Port location | Audit ref / note |
|---|---:|---|---|---|
| `serverpackets/training/` all 2: ExTrainingZone_Admission, ExTrainingZone_Leaving | 89 | audited | network/server_packets/training.rs | parity-audit-2026-12-24-round16-skill-progression-windows §9 |

## Suggested next audits

Ordered by gameplay impact, after a mechanical first step. Each batch lists every unit not yet fully audited in its area (ported-not-audited, partial, and the few not ported, which need porting before they can match). "After" is the coverage once that batch and all earlier ones are audited, by lines and by units, with partial counted as half as above. Batches 5, 7, 8 and 10–13 run past 40 units because their packets are small (mostly 40–60 lines each); split them if a batch should stay under 40 units.

Starting point: 38.6% of lines, 37.6% of units. More than 90% of lines is reached after batch 10; more than 90% of units after batch 13. Without batch 0 the line figures are about 30 points lower until the end.

### Batch 0: NpcStringId: a wire check, not a reading

**Done in round 7** (`crates/tools/tests/npc_string_ids.rs`: `npc_string_consts_carry_javas_ids`, `npc_strings_sent_are_javas`; one wrong id fixed, Q00420's `THE_STONE_THE_ELVEN_STONE_BROKE` 1000308 → 42048). Was: 1 units, 42,317 Java lines (1 ported, not audited). After: **68.8% of lines, 37.7% of units**. Why: one unit but 42,317 lines (30% of the part): the port inlines NpcString ids at each call site; a test like wire_ids.rs that collects every id the port sends and checks it against the Java enum covers it mechanically.

`NpcStringId`

### Batch 1: Session, character select and entering the world

**Done in round 9** (`parity-audit-2026-12-23-round9-session.md`): 30 units audited, 3 partial (`GameClient`, `GamePacketHandler`, `holders/ClientHardwareInfoHolder`; their rows name what was not reached). The summary figures above are not yet recounted.

33 units, 5,274 Java lines (6 partial, 27 ported, not audited). After: **71.6% of lines, 41.0% of units**. Why: every login runs it; EnterWorld alone is 905 lines.

`C:EnterWorld`, `C:CharacterSelect`, `C:CharacterDelete`, `C:CharacterRestore`, `C:NewCharacter`, `C:CharacterCreate`, `C:AuthLogin`, `C:Logout`, `C:RequestRestart`, `C:RequestGotoLobby`, `C:RequestCharacterNameCreatable`, `GameClient`, `Disconnection`, `GamePacketHandler`, `ConnectionState`, `S:CharSelectionInfo`, `S:CharSelected`, `S:CharCreateOk`, `S:CharCreateFail`, `S:CharDeleteSuccess`, `S:CharDeleteFail`, `S:NewCharacterSuccess`, `S:ExIsCharNameCreatable`, `S:LeaveWorld`, `S:RestartResponse`, `S:ServerClose`, `S:LoginFail`, `S:KeyPacket`, `C:ProtocolVersion`, `holders/CharacterInfoHolder`, `holders/ClientHardwareInfoHolder`, `C:RequestHardWareInfo`, `enums/CharacterDeleteFailType`

### Batch 2: What the client sees: player, NPC and summon info packets

31 units, 3,973 Java lines (12 partial, 14 ported, not audited, 5 not ported). After: **73.6% of lines, 43.7% of units**. Why: UserInfo/CharInfo/NpcInfo/SummonInfo go out constantly; only their wire layout was diffed; the unported pet/party-buff packets sit here.

`S:UserInfo`, `S:CharInfo`, `S:NpcInfo`, `S:SummonInfo`, `S:AbstractMaskPacket`, `S:StatusUpdate`, `S:EtcStatusUpdate`, `S:AbnormalStatusUpdate`, `S:ExAbnormalStatusUpdateFromTarget`, `S:ExUserInfoAbnormalVisualEffect`, `S:ExUserInfoCubic`, `S:ExUserInfoInvenWeight`, `S:ExUserInfoEquipSlot`, `S:ExVitalityPointInfo`, `S:ExVitalityEffectInfo`, `S:ExAdenaInvenCount`, `S:ExRegenMax`, `S:RelationChanged`, `S:StaticObjectInfo`, `S:DoorStatusUpdate`, `S:ExChangeNpcState`, `S:ExPetInfo`, `S:PartySpelled`, `S:ShortBuffStatusUpdate`, `S:NpcInfoAbnormalVisualEffect`, `S:ServerObjectInfo`, `S:FakePlayerInfo`, `S:ExSetCompassZoneCode`, `enums/UserInfoType`, `enums/NpcInfoType`, `enums/StatusUpdateType`

### Batch 3: Movement, targeting, attack and casting packets

**Done in round 10** (`parity-audit-2026-12-23-round10-combat-packets.md`): 41 units audited, 1 partial (`serverpackets/ExMagicAttackInfo`; its row names what was not reached). The summary figures above are not yet recounted.

42 units, 3,187 Java lines (35 ported, not audited, 7 partial). After: **75.7% of lines, 48.0% of units**. Why: the combat loop's inputs and broadcasts.

`C:Action`, `C:AttackRequest`, `C:MoveToLocation`, `C:ValidatePosition`, `C:CannotMoveAnymore`, `C:RequestStopMove`, `C:RequestTargetCanceld`, `C:RequestMagicSkillUse`, `C:RequestExMagicSkillUseGround`, `C:RequestDispel`, `C:Appearing`, `C:StartRotating`, `C:FinishRotating`, `C:RequestTargetActionMenu`, `C:BypassUserCmd`, `S:Attack`, `S:MoveToLocation`, `S:MoveToPawn`, `S:StopMove`, `S:ValidateLocation`, `S:TeleportToLocation`, `S:MyTargetSelected`, `S:TargetSelected`, `S:TargetUnselected`, `S:MagicSkillUse`, `S:MagicSkillLaunched`, `S:MagicSkillCanceled`, `S:SetupGauge`, `S:FlyToLocation`, `S:AutoAttackStart`, `S:AutoAttackStop`, `S:ChangeMoveType`, `S:ChangeWaitType`, `S:SocialAction`, `S:StartRotation`, `S:StopRotation`, `S:ExRotation`, `S:DeleteObject`, `S:ActionFailed`, `S:ExMagicAttackInfo`, `S:ExTeleportToLocationActivate`, `S:ChairSit`

### Batch 4: Items and inventory outside the shops

38 units, 4,227 Java lines (15 partial, 21 ported, not audited, 2 not ported). After: **78.0% of lines, 51.3% of units**. Why: use/equip/drop/destroy and the inventory packets every item change sends; ensoul and appearance stones.

`C:UseItem`, `C:RequestUnEquipItem`, `C:RequestDropItem`, `C:RequestDestroyItem`, `C:RequestItemList`, `C:RequestSaveInventoryOrder`, `C:RequestPreviewItem`, `S:ShopPreviewInfo`, `S:ShopPreviewList`, `S:ItemList`, `S:ExQuestItemList`, `S:InventoryUpdate`, `S:AbstractInventoryUpdate`, `S:AbstractItemPacket`, `S:PetInventoryUpdate`, `S:GetItem`, `S:SpawnItem`, `S:DropItem`, `S:ExUseSharedGroupItem`, `C:RequestExRqItemLink`, `S:ExRpItemLink`, `enums/ItemListType`, `enums/InventorySlot`, `C:ensoul/RequestItemEnsoul`, `C:ensoul/RequestTryEnSoulExtraction`, `S:ensoul/ExEnSoulExtractionResult`, `S:ensoul/ExEnsoulResult`, `S:ensoul/ExShowEnsoulExtractionWindow`, `S:ensoul/ExShowEnsoulWindow`, `C:appearance/RequestExCancelShape_Shifting_Item`, `C:appearance/RequestExTryToPutShapeShiftingEnchantSupportItem`, `C:appearance/RequestExTryToPutShapeShiftingTargetItem`, `C:appearance/RequestShapeShiftingItem`, `S:appearance/ExChooseShapeShiftingItem`, `S:appearance/ExCuriousHouseMemberUpdate`, `S:appearance/ExPutShapeShiftingExtractionItemResult`, `S:appearance/ExPutShapeShiftingTargetItemResult`, `S:appearance/ExShapeShiftingResult`

**Done in round 11** (`parity-audit-2026-12-23-round11-inventory-packets.md`): 36 units audited, 2 partial (`serverpackets/AbstractItemPacket`, `serverpackets/DropItem`; their rows name what was not reached). The two "not ported" units (`PetInventoryUpdate`, `ShopPreviewList`) had been ported in round 7. The summary figures above are not yet recounted.

### Batch 5: Finish the half-audited areas: trade and mail holders, pets, compound and attribute layouts, bookmarks, dialogs

**Audited in round 13** (`parity-audit-2026-12-23-round13-net-b5.md`): all 60 units compared; the rows below are marked audited. The summary counts above are left as they were.

60 units, 5,468 Java lines (41 partial, 18 ported, not audited, 1 not ported). After: **80.2% of lines, 55.7% of units**. Why: each sits in an area an audit already walked, which listed it as "Not reached" or touched one path.

`holders/TradeList`, `holders/TradeItem`, `holders/RequestTrade`, `holders/MailMessage`, `enums/MailType`, `S:ExUnReadMailCount`, `S:ExBuySellList`, `C:DlgAnswer`, `C:AnswerCoupleAction`, `S:ExAskCoupleAction`, `C:RequestPetGetItem`, `S:PetSummonInfo`, `S:PetItemList`, `S:PetStatusUpdate`, `S:PetStatusShow`, `S:PetDelete`, `S:ExPartyPetWindowAdd`, `S:ExPartyPetWindowDelete`, `S:ExPartyPetWindowUpdate`, `S:SetSummonRemainTime`, `C:RequestRecipeItemMakeInfo`, `C:RequestRecipeShopManagePrev`, `C:RequestBookMarkSlotInfo`, `C:RequestChangeBookMarkSlot`, `C:RequestDeleteBookMarkSlot`, `C:RequestModifyBookMarkSlot`, `C:RequestSaveBookMarkSlot`, `C:RequestTeleportBookMark`, `S:ExGetBookMarkInfoPacket`, `C:friend/RequestBlockDetailInfo`, `C:friend/RequestBlockMemo`, `S:friend/ExBlockDetailInfo`, `C:RequestAllAgitInfo`, `S:AgitDecoInfo`, `S:ExShowAgitInfo`, `S:ExShowBaseAttributeCancelWindow`, `S:ExBaseAttributeCancelResult`, `S:ExChooseInventoryAttributeItem`, `S:ExShowVariationCancelWindow`, `S:ExShowVariationMakeWindow`, `S:crystalization/ExGetCrystalizingEstimation`, `S:ExEnchantRetryToPutItemFail`, `S:ExEnchantRetryToPutItemOk`, `S:ExSubjobInfo`, `S:ExAlterSkillRequest`, `S:ExPCCafePointInfo`, `S:compound/ExEnchantFail`, `S:compound/ExEnchantOneFail`, `S:compound/ExEnchantOneOK`, `S:compound/ExEnchantOneRemoveFail`, `S:compound/ExEnchantOneRemoveOK`, `S:compound/ExEnchantSucess`, `S:compound/ExEnchantTwoFail`, `S:compound/ExEnchantTwoOK`, `S:compound/ExEnchantTwoRemoveFail`, `S:compound/ExEnchantTwoRemoveOK`, `S:attributechange/ExChangeAttributeFail`, `S:attributechange/ExChangeAttributeInfo`, `S:attributechange/ExChangeAttributeItemList`, `S:attributechange/ExChangeAttributeOk`

### Batch 6: NPC dialogs, quests, html, messages and scenes

32 units, 3,365 Java lines (24 ported, not audited, 8 partial). After: **82.3% of lines, 58.8% of units**. Why: every NPC talk and quest step goes through these; SystemMessage and ExShowScreenMessage carry most feedback.

`C:RequestBypassToServer`, `C:RequestLinkHtml`, `S:NpcHtmlMessage`, `S:NpcQuestHtmlMessage`, `S:AbstractHtmlPacket`, `C:RequestQuestList`, `C:RequestQuestAbort`, `S:QuestList`, `S:ExQuestNpcLogList`, `S:ExShowQuestInfo`, `S:ExShowQuestMark`, `C:RequestAddExpandQuestAlarm`, `C:ExSendSelectedQuestZoneID`, `S:RadarControl`, `S:ExShowScreenMessage`, `S:SystemMessage`, `S:ExSendUIEvent`, `S:PlaySound`, `S:Earthquake`, `S:SpecialCamera`, `S:ExStartScenePlayer`, `S:ExStopScenePlayer`, `C:EndScenePlayer`, `C:RequestExEscapeScene`, `S:OnEventTrigger`, `S:ExShowUsm`, `S:ExTutorialShowId`, `S:NpcSay`, `enums/Movie`, `enums/ChatType`, `ClientString`, `S:ExSpawnEmitter`

### Batch 7: Clan administration, crests and alliances

45 units, 3,233 Java lines (41 ported, not audited, 4 partial). After: **84.5% of lines, 63.5% of units**. Why: the clan window beyond what R1 §C compared (join/leave/war).

`C:RequestPledgeInfo`, `C:RequestPledgeMemberInfo`, `C:RequestPledgeMemberList`, `C:RequestPledgeMemberPowerInfo`, `C:RequestPledgePower`, `C:RequestPledgePowerGradeList`, `C:RequestPledgeReorganizeMember`, `C:RequestPledgeSetAcademyMaster`, `C:RequestPledgeSetMemberPowerGrade`, `C:RequestPledgeWarList`, `C:RequestPledgeCrest`, `C:RequestSetPledgeCrest`, `C:RequestExPledgeCrestLarge`, `C:RequestExSetPledgeCrestLarge`, `C:RequestGiveNickName`, `C:RequestClanAskJoinByName`, `C:AllyDismiss`, `C:AllyLeave`, `C:RequestAllyCrest`, `C:RequestAllyInfo`, `C:RequestAnswerJoinAlly`, `C:RequestDismissAlly`, `C:RequestJoinAlly`, `C:RequestSetAllyCrest`, `S:PledgeInfo`, `S:PledgeCrest`, `S:PledgePowerGradeList`, `S:PledgeReceivePowerInfo`, `S:PledgeReceiveSubPledgeCreated`, `S:PledgeReceiveWarList`, `S:PledgeShowMemberListAll`, `S:PledgeShowMemberListAdd`, `S:PledgeShowMemberListDelete`, `S:PledgeShowMemberListDeleteAll`, `S:PledgeShowMemberListUpdate`, `S:PledgeReceiveMemberInfo`, `S:PledgeSkillList`, `S:PledgeSkillListAdd`, `S:ManagePledgePower`, `S:AllianceInfo`, `S:AllyCrest`, `S:AskJoinAlly`, `S:ExPledgeEmblem`, `S:SurrenderPledgeWar`, `S:PledgeShowInfoUpdate`

### Batch 8: Clan recruitment board and pledge V2 (level, mastery, shop, missions, contribution)

48 units, 3,361 Java lines (36 ported, not audited, 12 partial). After: **86.6% of lines, 68.1% of units**. Why: pledge V2 has only the F1–F12 quirk fixes; the recruitment board was never compared.

`C:RequestPledgeRecruitApplyInfo`, `C:RequestPledgeRecruitBoardAccess`, `C:RequestPledgeRecruitBoardDetail`, `C:RequestPledgeRecruitBoardSearch`, `C:RequestPledgeRecruitInfo`, `C:RequestPledgeSignInForOpenJoiningMethod`, `C:RequestPledgeWaitingApplied`, `C:RequestPledgeWaitingApply`, `C:RequestPledgeWaitingList`, `C:RequestPledgeWaitingUser`, `C:RequestPledgeWaitingUserAccept`, `C:RequestPledgeDraftListApply`, `C:RequestPledgeDraftListSearch`, `S:ExPledgeRecruitApplyInfo`, `S:ExPledgeRecruitBoardDetail`, `S:ExPledgeRecruitBoardSearch`, `S:ExPledgeRecruitInfo`, `S:ExPledgeWaitingList`, `S:ExPledgeWaitingListAlarm`, `S:ExPledgeWaitingListApplied`, `S:ExPledgeWaitingUser`, `S:ExPledgeDraftListSearch`, `S:ExPledgeCount`, `C:pledgeV2/RequestExPledgeAnnounce`, `C:pledgeV2/RequestExPledgeAnnounceSet`, `C:pledgeV2/RequestExPledgeContributionInfo`, `C:pledgeV2/RequestExPledgeContributionRank`, `C:pledgeV2/RequestExPledgeContributionReward`, `C:pledgeV2/RequestExPledgeItemBuy`, `C:pledgeV2/RequestExPledgeItemList`, `C:pledgeV2/RequestExPledgeLevelUp`, `C:pledgeV2/RequestExPledgeMasteryInfo`, `C:pledgeV2/RequestExPledgeMasteryReset`, `C:pledgeV2/RequestExPledgeMasterySet`, `C:pledgeV2/RequestExPledgeMissionInfo`, `C:pledgeV2/RequestExPledgeMissionReward`, `C:pledgeV2/RequestExPledgeSkillActivate`, `C:pledgeV2/RequestExPledgeSkillInfo`, `S:pledgeV2/ExPledgeAnnounce`, `S:pledgeV2/ExPledgeContributionInfo`, `S:pledgeV2/ExPledgeContributionRank`, `S:pledgeV2/ExPledgeItemBuy`, `S:pledgeV2/ExPledgeItemList`, `S:pledgeV2/ExPledgeMasteryInfo`, `S:pledgeV2/ExPledgeMissionInfo`, `S:pledgeV2/ExPledgeMissionRewardCount`, `S:pledgeV2/ExPledgeShowInfoUpdate`, `S:pledgeV2/ExPledgeSkillInfo`

### Batch 9: Party window, party rooms and adena distribution

33 units, 2,268 Java lines (32 ported, not audited, 1 partial). After: **88.1% of lines, 71.7% of units**. Why: party HUD packets and party matching; R1 §C compared invites and loot only.

`S:PartySmallWindowAll`, `S:PartySmallWindowAdd`, `S:PartySmallWindowDelete`, `S:PartySmallWindowDeleteAll`, `S:PartySmallWindowUpdate`, `S:PartyMemberPosition`, `enums/PartySmallWindowUpdateType`, `C:AnswerJoinPartyRoom`, `C:RequestAskJoinPartyRoom`, `C:RequestDismissPartyRoom`, `C:RequestOustFromPartyRoom`, `C:RequestWithdrawPartyRoom`, `C:RequestExitPartyMatchingWaitingRoom`, `C:RequestListPartyMatchingWaitingRoom`, `C:RequestPartyMatchConfig`, `C:RequestPartyMatchDetail`, `C:RequestPartyMatchList`, `C:RequestPartyMatchingHistory`, `S:PartyRoomInfo`, `S:ExPartyRoomMember`, `S:ListPartyWaiting`, `S:ExListPartyMatchingWaitingRoom`, `S:ExAskJoinPartyRoom`, `S:ExClosePartyRoom`, `S:ExRequestPartyMatchingHistory`, `enums/ExManagePartyRoomMemberType`, `holders/RequestPartner`, `C:adenadistribution/RequestDivideAdena`, `C:adenadistribution/RequestDivideAdenaCancel`, `C:adenadistribution/RequestDivideAdenaStart`, `S:adenadistribution/ExDivideAdenaCancel`, `S:adenadistribution/ExDivideAdenaDone`, `S:adenadistribution/ExDivideAdenaStart`

### Batch 10: Skills, shortcuts, macros, abilities, awakening and progression windows

49 units, 3,437 Java lines (40 ported, not audited, 9 partial). After: **90.3% of lines, 76.6% of units**. Why: skill bar and progression UI; ability points, Sayune, mentoring, training camp.

`C:RequestSkillList`, `C:RequestMagicSkillList`, `C:RequestSkillCoolTime`, `S:SkillList`, `S:SkillCoolTime`, `S:AcquireSkillDone`, `S:ExNewSkillToLearnByLevelUp`, `S:ShortcutInit`, `S:ShortcutRegister`, `C:RequestShortcutReg`, `C:RequestShortcutDel`, `C:RequestMakeMacro`, `C:RequestDeleteMacro`, `S:SendMacroList`, `S:ExBasicActionList`, `S:ExStorageMaxCount`, `C:RequestChangeToAwakenedClass`, `S:ExChangeToAwakenedClass`, `S:GMHennaInfo`, `C:ability/RequestAbilityList`, `C:ability/RequestAbilityWndClose`, `C:ability/RequestAbilityWndOpen`, `C:ability/RequestAcquireAbilityList`, `C:ability/RequestChangeAbilityPoint`, `C:ability/RequestResetAbilityPoint`, `S:ability/ExAcquireAPSkillList`, `S:ability/ExCloseAPListWnd`, `S:ability/ExShowAPListWnd`, `C:awakening/RequestCallToChangeClass`, `S:awakening/ExCallToChangeClass`, `C:sayune/RequestFlyMove`, `C:sayune/RequestFlyMoveStart`, `S:sayune/ExFlyMove`, `S:sayune/ExFlyMoveBroadcast`, `S:sayune/ExNotifyFlyMoveStart`, `C:mentoring/ConfirmMenteeAdd`, `C:mentoring/RequestMenteeAdd`, `C:mentoring/RequestMenteeWaitingList`, `C:mentoring/RequestMentorCancel`, `C:mentoring/RequestMentorList`, `S:mentoring/ExMentorAdd`, `S:mentoring/ExMentorList`, `S:mentoring/ListMenteeWaiting`, `C:training/NotifyTrainingRoomEnd`, `S:training/ExTrainingZone_Admission`, `S:training/ExTrainingZone_Leaving`, `C:settings/RequestKeyMapping`, `C:settings/RequestSaveKeyMapping`, `S:settings/ExUISetting`

### Batch 11: Command channel, duels, alchemy, monster book, factions, raid info

58 units, 3,716 Java lines (58 ported, not audited). After: **93.0% of lines, 83.0% of units**. Why: group PvP and the Salvation side systems.

`C:RequestExAcceptJoinMPCC`, `C:RequestExAskJoinMPCC`, `C:RequestExDismissMpccRoom`, `C:RequestExJoinMpccRoom`, `C:RequestExListMpccWaiting`, `C:RequestExManageMpccRoom`, `C:RequestExMPCCShowPartyMembersInfo`, `C:RequestExMpccPartymasterList`, `C:RequestExOustFromMPCC`, `C:RequestExOustFromMpccRoom`, `C:RequestExWithdrawMpccRoom`, `S:ExAskJoinMPCC`, `S:ExCloseMPCC`, `S:ExOpenMPCC`, `S:ExMPCCPartyInfoUpdate`, `S:ExMPCCPartymasterList`, `S:ExMPCCRoomInfo`, `S:ExMPCCRoomMember`, `S:ExMPCCShowPartyMemberInfo`, `S:ExListMpccWaiting`, `S:ExManageMpccRoomMember`, `S:ExDissmissMPCCRoom`, `S:ExMultiPartyCommandChannelInfo`, `C:RequestPVPMatchRecord`, `S:ExPVPMatchCCMyRecord`, `S:ExPVPMatchCCRecord`, `S:ExPVPMatchCCRetire`, `S:ExPVPMatchRecord`, `S:ExPVPMatchUserDie`, `C:RequestDuelStart`, `C:RequestDuelAnswerStart`, `C:RequestDuelSurrender`, `S:ExDuelAskStart`, `S:ExDuelEnd`, `S:ExDuelReady`, `S:ExDuelStart`, `S:ExDuelUpdateUserInfo`, `C:RequestAlchemySkillList`, `S:ExAlchemySkillList`, `enums/TryMixCubeResultType`, `enums/TryMixCubeType`, `holders/AlchemyResult`, `C:alchemy/RequestAlchemyConversion`, `C:alchemy/RequestAlchemyTryMixCube`, `S:alchemy/ExAlchemyConversion`, `S:alchemy/ExTryMixCube`, `C:monsterbook/RequestMonsterBookClose`, `C:monsterbook/RequestMonsterBookOpen`, `C:monsterbook/RequestMonsterBookReward`, `S:monsterbook/ExMonsterBook`, `S:monsterbook/ExMonsterBookCloseForce`, `S:monsterbook/ExMonsterBookOpenResult`, `S:monsterbook/ExMonsterBookRewardIcon`, `C:faction/RequestUserFactionInfo`, `S:faction/ExFactionInfo`, `C:raidbossinfo/RequestRaidBossSpawnInfo`, `C:raidbossinfo/RequestRaidServerInfo`, `S:raidbossinfo/ExRaidBossSpawnInfo`

### Batch 12: Vehicles, mini-games and events

62 units, 3,774 Java lines (58 ported, not audited, 1 not ported, 3 partial). After: **95.6% of lines, 89.6% of units**. Why: boats, airships, shuttles, Block Checker, Ceremony of Chaos, Monster Race, cursed weapons.

**Done in round 16** (`parity-audit-2026-12-24-round16-vehicle-minigame-packets.md`): all 62 units audited. None was still unported (the "1 not ported" above is stale); the three partial rows were deliberate J departures (F50, F52). The summary figures above are not yet recounted.

`C:RequestGetOnVehicle`, `C:RequestGetOffVehicle`, `C:RequestMoveToLocationInVehicle`, `C:CannotMoveAnymoreInVehicle`, `S:GetOnVehicle`, `S:GetOffVehicle`, `S:MoveToLocationInVehicle`, `S:StopMoveInVehicle`, `S:VehicleInfo`, `S:VehicleDeparture`, `S:VehicleStarted`, `C:ExGetOnAirShip`, `S:ExGetOnAirShip`, `C:MoveToLocationAirShip`, `C:MoveToLocationInAirShip`, `S:ExAirShipInfo`, `S:ExAirShipTeleportList`, `S:ExGetOffAirShip`, `S:ExMoveToLocationAirShip`, `S:ExMoveToLocationInAirShip`, `S:ExStopMoveAirShip`, `C:RequestExCubeGameChangeTeam`, `C:RequestExCubeGameReadyAnswer`, `S:ExCubeGameAddPlayer`, `S:ExCubeGameChangePoints`, `S:ExCubeGameChangeTeam`, `S:ExCubeGameChangeTimeToStart`, `S:ExCubeGameCloseUI`, `S:ExCubeGameEnd`, `S:ExCubeGameExtendedChangePoints`, `S:ExCubeGameRemovePlayer`, `S:ExCubeGameRequestReady`, `S:ExCubeGameTeamList`, `enums/CeremonyOfChaosResult`, `S:MonRaceInfo`, `S:Dice`, `S:ExColosseumFenceInfo`, `C:RequestCursedWeaponList`, `C:RequestCursedWeaponLocation`, `S:ExCursedWeaponList`, `S:ExCursedWeaponLocation`, `C:shuttle/CannotMoveAnymoreInShuttle`, `C:shuttle/MoveToLocationInShuttle`, `C:shuttle/RequestShuttleGetOff`, `C:shuttle/RequestShuttleGetOn`, `S:shuttle/ExMoveToLocationInShuttle`, `S:shuttle/ExShuttleGetOff`, `S:shuttle/ExShuttleGetOn`, `S:shuttle/ExShuttleInfo`, `S:shuttle/ExShuttleMove`, `S:shuttle/ExStopMoveInShuttle`, `C:ceremonyofchaos/RequestCancelCuriousHouse`, `C:ceremonyofchaos/RequestCuriousHouseHtml`, `C:ceremonyofchaos/RequestJoinCuriousHouse`, `C:ceremonyofchaos/RequestLeaveCuriousHouse`, `S:ceremonyofchaos/ExCuriousHouseEnter`, `S:ceremonyofchaos/ExCuriousHouseLeave`, `S:ceremonyofchaos/ExCuriousHouseMemberList`, `S:ceremonyofchaos/ExCuriousHouseObserveMode`, `S:ceremonyofchaos/ExCuriousHouseRemainTime`, `S:ceremonyofchaos/ExCuriousHouseResult`, `S:ceremonyofchaos/ExCuriousHouseState`

### Batch 13: Beauty shop, nicknames, contacts, petitions, GM tools, map and info windows

78 units, 5,180 Java lines (64 ported, not audited, 5 partial, 9 not ported). After: **99.1% of lines, 98.0% of units**. Why: low gameplay weight.

`C:RequestShowBeautyList`, `C:RequestRegistBeauty`, `C:RequestShowResetShopList`, `C:NotifyExitBeautyShop`, `S:ExBeautyItemList`, `S:ExShowBeautyMenu`, `S:ExResponseBeautyList`, `S:ExResponseBeautyRegistReset`, `S:ExResponseResetList`, `C:RequestChangeNicknameColor`, `C:RequestResetNickname`, `S:ExRequestChangeNicknameColor`, `S:NicknameChanged`, `C:RequestExAddContactToContactList`, `C:RequestExDeleteContactFromContactList`, `C:RequestExShowContactList`, `S:ExShowContactList`, `S:ExConfirmAddingContact`, `C:RequestPetition`, `C:RequestPetitionCancel`, `C:RequestPetitionFeedback`, `S:PetitionVotePacket`, `C:RequestGMCommand`, `C:RequestGmList`, `C:SendBypassBuildCmd`, `C:SnoopQuit`, `S:Snoop`, `S:GMViewCharacterInfo`, `S:GMViewItemList`, `S:GMViewPledgeInfo`, `S:GMViewWarehouseWithdrawList`, `S:GmViewQuestInfo`, `S:GMViewSkillInfo`, `S:AdminForgePacket`, `S:ExServerPrimitive`, `C:RequestExChangeName`, `C:RequestInzoneWaitingTime`, `S:ExInzoneWaiting`, `C:RequestGetBossRecord`, `C:RequestAllCastleInfo`, `C:RequestAllFortressInfo`, `C:RequestFortressMapInfo`, `C:RequestFortressSiegeInfo`, `C:RequestSiegeInfo`, `C:RequestSeedPhase`, `S:ExShowSeedMapInfo`, `C:RequestShowMiniMap`, `S:ShowMiniMap`, `S:ShowTownMap`, `S:ShowCalculator`, `S:ExTacticalSign`, `C:RequestBuySellUIClose`, `S:ExMultiSellResult`, `C:RequestNetPing`, `S:NetPing`, `C:BrEventRankerList`, `C:ObserverReturn`, `S:ObservationMode`, `S:ObservationReturn`, `S:ExRedSky`, `S:SunRise`, `S:SunSet`, `S:ShowXMasSeal`, `S:ExBrBroadcastEventState`, `S:ExGetPremiumItemList`, `C:RequestWithDrawPremiumItem`, `C:RequestVoteNew`, `S:ExVoteSystemInfo`, `S:ExChangeClientEffectInfo`, `S:ExShowChannelingEffect`, `S:Ride`, `enums/SayuneType`, `S:ExBirthdayPopup`, `S:ExBrLoadEventTopRankers`, `S:ExBrPremiumState`, `S:ExNeedToChangeName`, `S:ExNotifyPremiumItem`, `S:ExSubPledgeSkillAdd`

### Batch 14: Login-server link and crypto

22 units, 1,642 Java lines (7 partial, 15 ported, not audited). After: **100.0% of lines, 100.0% of units**. Why: internal GS–LS packets and the cipher; protocol.md §4 diffed Java against Java only.

`Encryption`, `BlowFishKeygen`, `S:ServerPacket`, `loginS:game/AuthRequest`, `loginS:game/BlowFishKey`, `loginS:game/ChangeAccessLevel`, `loginS:game/ChangePassword`, `loginS:game/PlayerAuthRequest`, `loginS:game/PlayerInGame`, `loginS:game/PlayerLogout`, `loginS:game/PlayerTracert`, `loginS:game/ReplyCharacters`, `loginS:game/SendMail`, `loginS:game/ServerStatus`, `loginS:game/TempBan`, `loginS:login/AuthResponse`, `loginS:login/ChangePasswordResponse`, `loginS:login/InitLS`, `loginS:login/KickPlayer`, `loginS:login/LoginServerFail`, `loginS:login/PlayerAuthResponse`, `loginS:login/RequestCharacters`

`C:` = `clientpackets/`, `S:` = `serverpackets/`.
