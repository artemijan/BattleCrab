# Network protocol: Salvation (p140) → Essence 10.1 Samurai Crow (p542)

Trees compared:
- **S** = Salvation as the Rust port followed it: `git show 368d1d560b0:L2J_Mobius_05.0_Salvation/java/org/l2jmobius/gameserver/...` (`AllowedProtocolRevisions = 140`).
- **E** = `/Users/artem/dev/l2/gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow/java/org/l2jmobius/gameserver/...` as on disk (`dist/game/config/Server.ini:72 AllowedProtocolRevisions = 542`).
- **R** = this repo, branch `essense-samurai-crow`. Paths are relative to `crates/gameserver/src/` unless they say otherwise.

Java paths below are relative to `.../gameserver/network/` unless they say otherwise.

**Headline.**
- **Unchanged:** the transport (game cipher, Blowfish keygen) and the **whole login server**.
- **KeyPacket** gains 2 bytes and a server-type byte.
- **Opcode tables** grow a lot but shift in a few predictable blocks. Server ex ops `≥ 0xB6` move **+3**. Client ex ops move +3 or +2 by block.
- **Main single-byte server opcodes are identical.** The one exception: `CharInfo` (0x31) is no longer used. Other players are sent as **`ExCharInfo` (FE:0x257)**, a completely new layout.
- **Layout changes on the core path:**
  - the item encoding: mask `byte→short`, enchant `byte→short`, +1 byte, 3 augment ints, renumbered mask bits;
  - UserInfo: 29 components, 4 mask bytes, 10 resized blocks, 6 new blocks;
  - CharSelectionInfo: 60 paperdoll ints, 3 augment ints, +57-byte tail;
  - ExUserInfoEquipSlot: 60 slots, 8-byte mask, 26-byte blocks;
  - NpcInfo/SummonInfo: 40 mask bits; relation, HP and max HP become `long`; new SHOW_NAME block;
  - StatusUpdate: HP values become `long`, **type ids ≥ P_ATK renumbered −1**, so CUR_CP/MAX_CP/PVP_FLAG move;
  - EtcStatusUpdate: +2 bytes;
  - MagicSkillUse: +4 bytes;
  - Die: rewritten;
  - CreatureSay: a player-sender tail.
- About 14 new packets go out unconditionally from `EnterWorld`.
- **Client reads:** 24 classes change their bytes. Most visible are `RequestShortcutReg` (+1 byte), `Say2` (+1 byte), `MultiSellChoose`, private-store lists and `RequestRefine`.

---

## 1. Handshake, crypto, login

| Item | E file | Verdict | Detail |
|---|---|---|---|
| Game cipher | `Encryption.java` | **byte-identical** | Normalized diff against S working tree is empty. S-old vs S-new differs only in a masked-int optimization; same XOR chain and key[8..11] roll. |
| Blowfish keygen | `BlowFishKeygen.java` | **identical** | 8 random bytes + `C8 27 93 01 A1 6C 31 97`. |
| `ProtocolVersion` (client 0x0E) | `clientpackets/ProtocolVersion.java` | **identical read** | Accept list from config: `542`. R reads it at `network/connection.rs:422`. |
| `KeyPacket` (0x2E) | `serverpackets/KeyPacket.java:56-70` | **changes (+2 bytes, one value)** | S: `… int 0 (obfuscation), byte isClassic`. E: `… int 0, byte serverType, byte 0, byte 0`. `serverType` = `4` if `SERVER_LIST_TYPE & (0x1000\|0x2000)` (Essence/Eva), `1` if `&0x400` (Classic), else `0`. R: `network/server_packets/lobby.rs:16-36` (`is_classic: bool` → `u8 server_type` + 2 zero bytes); call sites `network/connection.rs:437,456`. Flag computed at `main.rs:315`. |
| Opcode obfuscation / shuffling | `KeyPacket` obfuscation key | **none** | Still `writeInt(0)`; `GamePacketHandler.java` has no opcode table remap (normalized diff vs S empty). |
| `PacketEncryption` | `dist/game/config/Server.ini:39` | config | `False` (same as S). |
| `ServerListType` | `Server.ini:78`, `config/ServerConfig.java:345-410` | **config + parser** | Default `Essence` = **0x1000** (`Eva` = 0x2000). R's `config/server.rs:224-242 parse_server_type` stops at `classic`; add `"essence" => 0x1000, "eva" => 0x2000`. |
| Login server | `loginserver/network/**` | **byte-identical** | Recursive normalized diff E vs S working tree: no differences. Covers `Init` (protocol `0x0000c621`, RSA modulus 128, 4 GG ints, BF key, `0`), `RequestAuthLogin` (128 or 256-byte RSA blocks), `RequestCmdLogin 0x0B`, `ServerList` (incl. trailing `short 0xA4` + chars-per-server), `PlayOk`, `LoginOk`, `PIAgreementCheck/Ack`, `AccountKicked`, `LoginOtpFail`. |
| Login crypt | `commons/crypt/*` | **identical** | `BlowfishEngine`, `NewCrypt`, `ScrambledKeyPair`: no normalized diff. R `crates/commons/src/crypt/*` and `crates/loginserver/src/network/*` need **no change**. The only change is the server-type value R's login side relays from the GS (`server_list.server_type`, `crates/loginserver/src/network/server_packets.rs:93`). |
| GS↔LS link | `loginserver/network/gameserverpackets/**` | **identical** | No normalized diff. |
| New pre-auth client packet | `ExClientPackets.java` `EX_BR_VERSION(0x24D, RequestBRVersion, CONNECTED/AUTHENTICATED)` | **new** | Empty body. Answer `ExBRVersion` (FE:0x30B: `byte 0, byte attendanceEnabled, int serverId, byte 0`), sent **only if** `WorldExchangeConfig.ENABLE_WORLD_EXCHANGE`. R must at least accept a `0xD0` packet in `Connected`/`Authenticated` state without dropping the connection (`network/connection.rs:420` routing). |

---

## 2. Opcode tables

### 2a. Counts (entries excluding `EX_MAX`)
| Table | S | E | Notes |
|---|---|---|---|
| `ClientPackets` (1-byte) | 170 (156 with handler) | 206 (155) | Range 0x00–0xD0 both. E lists the `NOT_USE_*` filler explicitly. |
| `ExClientPackets` (0xD0 + u16) | 342 (234), max 0x15E | 727 (460), max 0x2D7 | +375 new ops above 0x160 (240 with handler). |
| `ServerPackets` main | 255 | 255 | **Identical opcode→meaning.** 31 renames only (e.g. `LOGIN_FAIL→LOGIN_RESULT`, `AUTO_ATTACK_START→COMBAT_MODE_START`, `SHORT_CUT_*→SHORTCUT_*`, `PARTY_SPELLED→PARTY_SPELLED_INFO`). |
| `ServerPackets` ex (0xFE + u16) | 508, max 0x1FB | 969, max 0x3C7 | +461. |

### 2b. Client 1-byte opcodes (`ClientPackets.java`)
| Opcode | S | E | R impact |
|---|---|---|---|
| 0x02 | (absent) | `MOVE_BACKWARD_TO_LOCATION`, null | none |
| 0x32 | `ATTACK_REQUEST` → `AttackRequest` | `PRIVATE_STORE_MANAGE_CANCEL`, **null** | R `client_packets/opcodes.rs:94` + `game_loop/client/dispatch.rs:91,181` route 0x32 to attack: drop it (E only uses 0x01). |
| 0x33 | `REQUEST_TELEPORT`, null | `STOP_MOVE_TOWARD` → **`StopMoveToward`** | new (keyboard/WASD movement) |
| 0x4A | (absent) | `MOVE_TOWARD` → **`MoveToward`** | new |
| 0x6F / 0x72 | `RequestHennaEquip` / `RequestHennaRemove` | null | Henna moved to the "new henna" ex ops `D0:0x21B–0x220` (+`0x255`). R `opcodes.rs:199,202`, `dispatch.rs:591,596`. |
| everything else | | | same handler class at the same opcode (152 handlers); only enum names differ |

### 2c. Client ex opcodes (`0xD0 xx xx`, `ExClientPackets.java`)
Rule, derived by mapping each S handler class to its E opcode:

| S range | Shift | Cause |
|---|---|---|
| 0x01–0x6C | **0** | |
| 0x6D–0xEF | **+3** | E inserts `EX_POST_ITEM_FEE 0x6D`, `EX_POST_TRADE_FEE 0x6F`, `EX_POST_TRADE_COUNT 0x70` |
| 0xF0 | removed | `EX_PC_CAFE_REQUEST_OPEN_WINDOW_WITHOUT_NPC` gone from the table |
| 0xF1–0x15E | **+2** | |
| — | new 0x161–0x2D7 | 375 ops |

The R consts that move (file `client_packets/ex_opcodes.rs`). The other 76 R ex consts (all < 0x6D, e.g. mail 0x62–0x6C, MPCC, enchant-skill, duel, pledge-crest) are unchanged.

| Const (R) | S | E |
|---|---|---|
| `REQUEST_REFUND_ITEM` | 0x72 | 0x75 |
| `REQUEST_BUY_SELL_UI_CLOSE` | 0x73 | 0x76 |
| `REQUEST_PARTY_LOOT_MODIFICATION` / `ANSWER_…` | 0x75 / 0x76 | 0x78 / 0x79 |
| `REQUEST_VOTE_NEW` | 0x7B | 0x7E |
| `REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH` | 0x85 | 0x88 |
| `REQUEST_EX_ESCAPE_SCENE` | 0x90 | 0x93 |
| `REQUEST_FLY_MOVE` | 0x91 | 0x94 |
| `REQUEST_CHANGE_TO_AWAKENED_CLASS` | 0xA2 | 0xA5 |
| `REQUEST_CHARACTER_NAME_CREATABLE` | 0xA9 | **0xAC** (lobby path) |
| `REQUEST_FLY_MOVE_START` | 0xAD | 0xB0 |
| `REQUEST_HARDWARE_INFO` | 0xAE | **0xB1** (any state) |
| `REQUEST_PLEDGE_RECRUIT_INFO`…`REQUEST_PLEDGE_RECRUIT_APPLY_INFO` (12 consts) | 0xD3–0xDE | 0xD6–0xE1 |
| `REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM` / `REQUEST_EX_REMOVE_ENCHANT_SUPPORT_ITEM` | 0xE3 / 0xE4 | 0xE6 / 0xE7 |
| `REQUEST_STOP_MOVE` | 0xED | 0xF0 |
| `EX_SEND_SELECTED_QUEST_ZONE_ID` | 0xFF | 0x101 |
| `EX_SEND_CLIENT_INI` (null, swallowed) | 0x104 | **0x106** (AUTHENTICATED) |
| `REQUEST_EX_AUTO_FISH` | 0x105 | 0x107 |
| `REQUEST_ITEM_ENSOUL` | 0x108 | 0x10A |
| `REQUEST_PLEDGE_SIGN_IN_FOR_OPEN_JOINING_METHOD` | 0x111 | 0x113 |
| `REQUEST_TRY_EN_SOUL_EXTRACTION` | 0x128 | 0x12A |
| `REQUEST_USER_BAN_INFO` (null, swallowed) | 0x15E | 0x160 |

**Why the stale consts are dangerous:** a stale const now catches a *different* E packet. For example, `0xA9` is now `EX_2ND_PASSWORD_CHECK`, `0xAE` is `EX_REQUEST_USE_GOODS_INVENTORY_ITEM` and `0x104` is `C_REQUEST_ALCHEMY_CONVERSION`. So every row in the table must move together.

### 2d. Server ex opcodes (`0xFE xx xx`, `ServerPackets.java`)
| S range | Shift | Cause |
|---|---|---|
| 0x000–0x0B5 | **0** | |
| 0x0B6–0x1F8 | **+3** | E inserts `EX_POST_ITEM_FEE 0xB6`, `EX_POST_TRADE_FEE 0xB7`, `EX_POST_TRADE_COUNT 0xB8`; 234 names checked |
| `EX_DRESS_ROOM_UI_OPEN 0x1F9`, `EX_DRESS_HANGER_LIST 0x1FA` | removed | |
| `EX_USER_BAN_INFO 0x1FB` | → 0x204 | |
| — | new 0x1FC–0x3C7 | |

`FakePlayerInfo` moved 0x31 → FE:0x257 (it shares `EX_CHAR_INFO`).

**R impact.** Every R ex sub-opcode `≥ 0xB6` gets +3: **35 consts** in `network/server_packets/opcodes.rs` plus 9 inline literals:
- `EX_BUY_SELL_LIST` 0xB8→0xBB: `network/trade.rs:12`
- `ex(0xBF)` ExChangeNpcState: `network/enter_world.rs:276`
- `ex(0xC2)` ExRotation: `:853`
- `ex(0xC7)` ExQuestItemList: `:648`
- `ex(0xE6)` ExAbnormalStatusUpdateFromTarget: `:540`
- `ex(0xE7)` ExStopScenePlayer: `:294`
- `ex(0xEA)` ExSubjobInfo: `:705`
- `ex(0x118)` ExVitalityEffectInfo: `:611`
- `ex(0x13E)` ExAdenaInvenCount: `:807`
- `ex(0x147)` ExPledgeWaitingListAlarm: `:848`
- `ex(0x156)` ExUserInfoEquipSlot: `:819`
- `ex(0x166)` ExUserInfoInvenWeight: `:744`
- `ex(0x13F/0x140/0x141)` pledge recruit: `server_packets/clan.rs:359,304,333`
- `0xD5` olympiad: `server_packets/olympiad.rs:65`

The 35 consts:
- party looting `0xC0/0xC1`
- `EX_QUEST_NPC_LOG_LIST 0xC6`
- `EX_VOTE_SYSTEM_INFO 0xCA`
- `EX_FLY_MOVE 0xE8`
- `EX_ACQUIRABLE_SKILL_LIST_BY_CLASS 0xFA`
- `EX_MAGIC_ATTACK_INFO 0xFB`
- `EX_CHANGE_TO_AWAKENED_CLASS 0xFF`
- `EX_TACTICAL_SIGN 0x100`
- `EX_FLY_MOVE_BROADCAST 0x108`
- `EX_SHOW_USM 0x109`
- `EX_IS_CHAR_NAME_CREATABLE 0x10B` (lobby path)
- `EX_NOTIFY_FLY_MOVE_START 0x110`
- `EX_INZONE_WAITING_INFO 0x11E`
- `EX_UN_READ_MAIL_COUNT 0x13C`
- `EX_PLEDGE_COUNT 0x13D`
- pledge recruit/waiting `0x142–0x147`
- `EX_TELEPORT_TO_LOCATION_ACTIVATE 0x14A`
- enchant scroll/support results `0x152/0x153`
- `EX_USER_INFO_ABNORMAL_VISUAL_EFFECT 0x158`
- `EX_USER_INFO_FISHING 0x159`
- `EX_WORLD_CHAT_CNT 0x175`
- `EX_AUTO_FISH_AVAILABLE 0x17B`
- ensoul `0x180/0x181/0x1B4/0x1B5`
- `EX_MULTISELL_RESULT 0x182`

The other 232 R server opcode consts are unchanged (main table + ex < 0xB6). The mapping is reproducible by mapping each S enum → class → E enum.

The main-table opcode `CHAR_INFO 0x31` (`server_packets/opcodes.rs`, `server_packets/char_info.rs:109`) must be replaced by `ExCharInfo` (§3).

---

## 3. Server packet layouts (packets R implements)

### 3a. Critical path: character list → enter world

**Item encoding: `serverpackets/AbstractItemPacket.writeItem(ItemInfo)`, lines 78–160.** R: `network/enter_world.rs:41 write_item_entry`, 22 call sites in 9 files.

| # | S field | E field | Δ |
|---|---|---|---|
| 1 | `byte mask` | **`short mask`** | +1 |
| 2–9 | objId d, itemId d, T1 c, count q, type2 c, customType1 c, equipped h, bodyPart q | same | E: bodyPart is `getPetBodyPart()` when pet-equipped (value) |
| 10–11 | `byte enchant, byte customType2` | **`short enchant`** | 0 |
| 12 | `int mana` | `int max(0,mana)` | 0 |
| — | — | **`byte 0` ("270 protocol")** | **+1**, after mana and before time |
| 13–14 | time d, available c | same | |
| 15 | `byte 0, byte 0` | `short 0` ("locked") | 0 |
| | **base 43 B** | **base 45 B** | **+2** |

Masked blocks:

| Bit | S `ItemListType` | E `ItemListType` |
|---|---|---|
| 1 | AUGMENT_BONUS: 2×d | AUGMENT_BONUS: **3×d** (`option3`) |
| 2 | ELEMENTAL_ATTRIBUTE: 8×h | same |
| 4 | ENCHANT_EFFECT: 3×d | **VISUAL_ID**: d (ENCHANT_EFFECT removed, "362") |
| 8 | VISUAL_ID: d | **SOUL_CRYSTAL**: c n, d[n], c m, d[m] |
| 16 | SOUL_CRYSTAL | **REUSE_DELAY** (never set: TODO in E) |
| 64 | — | **PET_EVOLVE**: 5×d + q (pet control items with pet data) |
| 128 | — | **BLESSED**: c 1 |

R constants: `ITEM_MASK_AUGMENT_BONUS = 0x01` stays, but its block becomes 3 ints. `ITEM_MASK_SOUL_CRYSTAL = 0x10` must become **0x08** (`network/enter_world.rs:28-31`).

`writeItem(ItemInfo, long count)` has the same layout. `calculatePacketSize` (new) mirrors it.

**`ItemList` (0x11), `ExQuestItemList` (FE:0xC7→0xCA), `AbstractInventoryUpdate` (0x21/pet).** The headers are **identical** to S, including the two-phase sendType, `byte 0, int 0, int n` and the `short change` per entry. The size changes only through `writeItem`. R: `network/enter_world.rs:115,640,187`.

**`CharSelectionInfo` (0x09), `serverpackets/CharSelectionInfo.java:196-351`.** R: `network/server_packets/lobby.rs:158-283`.

| Part | S (R today) | E |
|---|---|---|
| header | d n, d max, c full, c 1, d 2, c gift, c balthus | **same** |
| per char → ... pvpKills | same | same |
| 9×d reserved/Ertheia | same | same |
| paperdoll item ids | 33 ids (`PAPERDOLL_ORDER` without agathions) + **5×d 0** ("Salvation") = 38 d | **60 d** (`PAPERDOLL_ITEM_SLOTS`, lines 57-120): 19 base, **AGATHION1–5 inline** (after LBRACELET), DECO1–6, BELT, BROOCH, JEWEL1–6, **ARTIFACT_BOOK, ARTIFACT1–21**. +22 d. The agathion position moves (non-zero ids would land elsewhere). |
| visual ids | 9 d | 9 d. E substitutes `armorVisualId`/`weaponVisualId` for chest/rhand (value) |
| 5×h enchant, hair/color/face, maxHp/Mp f, delete timer, classId, active, c rhandEnchant | same | same |
| augmentation | 2×d | **3×d** (+4) |
| transform … vitality, active, c noble | same | same |
| c hero | `bool` | **`2` or `0`** (value) |
| c hairAccessory | same | same |
| **tail (new)** | — | `d banTimeLeft(0)`, `d lastAccess/1000`, `c 0`, `d hairColor+1` (−1 for Warg/BloodRose classes 247–254), `c` (class 217..220 → 1..4 else 0), `c 0 ×3`, `q 0 ×4`, `d 0`, `d 0` = **+57 B** |

**`CharSelected` (0x0B).** The layout is **same**. Value: E writes classId `260` for Samurai (`isSamurai()`). R `lobby.rs:367`.

**`NewCharacterSuccess` (0x0D), `CharCreateOk/Fail`, `CharDelete*`: same.** The template list content changes; that is data, not layout.

**`UserInfo` (0x32), `serverpackets/UserInfo.java` writeImpl, `network/enums/UserInfoType.java`.** R: `network/user_info.rs:55-350`, enum `enums.rs:197` (`block_length` at :226).

Header: S `d objId, d initSize, h 24, 3 mask bytes`. E: `d, d, **h 30**, **4 mask bytes**`. `initSize` is still 5 + Σ blockLength (+name/title UTF-16).

| Comp (id) | S len → E len | E content change |
|---|---|---|
| RELATION 0 | 4 → 4 | same |
| BASIC_INFO 1 | 16 → **23** | `c level` → **`d level`, + `d classId`** (dup). Name: E writes `getName()` (mercenary name if mercenary). |
| BASE_STATS 2 | 18 → 18 | LUC/CHA → `h 0, h 0` |
| MAX_HPCPMP 3 | 14 → 14 | same |
| CURRENT_HPMPCP_EXP_SP 4 | 38 → **39** | + `c 0` at end |
| ENCHANTLEVEL 5 | 4 → **7** | + `c 0 ×3` |
| APPAREANCE 6 | 15 → **19** | + `d hairColor±1` (DK color, as in lobby) |
| STATUS 7 | 6 → 6 | byte 3: crystallize-grade → `hasDwarvenCraft \|\| skill 248`; byte 4 ability points → 0 |
| STATS 8 | 56 → **76** | pAtk **`q`**, mAtk **`q`**; + `d weaponBonusPAtk, d weaponBonusMAtk, d pSkillCritRate` |
| ELEMENTALS 9 | 14 → 14 | values → 0 |
| POSITION…COL_RADIUS_HEIGHT A–D | same | same |
| ATK_ELEMENTAL E | 5 → 5 | values → 0 |
| CLAN F | 32 → 32 | same |
| SOCIAL 0x10 | 22 → **34** | noble `c isNoble` (was noble level), hero `2/0`; + `d afkAnimation (castle owner 100/101)`, `d 0`, `d 0` |
| VITA_FAME 0x11 | 15 → **19** | fame/raid pts → 0; + `c 0, h 0 (henna seal), c 0` |
| SLOTS 0x12 | 11 (R writes `h 11`) → **16** | + `c artifactSlots`, `d 0` |
| MOVEMENTS, COLOR | same | same |
| INVENTORY_LIMIT 0x15 | 9 → **17** | S `h0 h0 h limit c cursed` → E **`h 0, d limit, c cursed, d 0, d 0`** |
| TRUE_HERO 0x16 | 9 → 9 | same |
| **ATT_SPIRITS 0x17** | new, 34 | `h 34`, 4×d spirit atk + 4×d spirit def |
| **RANKING 0x18** | new, 6 | `h 6`, `d rank` (1 = global #1, 2 = race #1) |
| **STAT_POINTS 0x19** | new, 28 | `h 28`, `h usablePoints`, 6×h added stats, 6×h again |
| **STAT_ABILITIES 0x1A** | new, 18 | `h 18`, 6×h (stat − base − added), 2×h 0 |
| **ELIXIR_USED 0x1B** | new, len 1 | **no size prefix**: `h elixirs, h 0` (4 B written, `blockLength` says 1; mirror Java exactly) |
| **VANGUARD_MOUNT 0x1C** | new, len 1 | **no size prefix**: `c classLevel+1` |

**`ExUserInfoEquipSlot` (FE:0x156→0x159), `serverpackets/ExUserInfoEquipSlot.java`.** R: `network/enter_world.rs:815-845`.
- S: `d objId, h 38, 5-byte mask, per slot {h 22, d objId, d itemId, d aug1, d aug2, d visual}`.
- E: `h **60**`, **8-byte mask**, per slot `{h **26**, d objId, d itemId, d aug1, d aug2, **d aug3**, d visual}` (24 bytes follow the `26`; mirror it).
- `InventorySlot` gains `ARTIFACT_BOOK, ARTIFACT1..21` after BROOCH_JEWEL6 (`entity/item/enums/InventorySlot`).
- Paperdoll indices 0–36 are **unchanged**. E appends `PAPERDOLL_ARTIFACT_BOOK=37 … ARTIFACT21=58`, so `PAPERDOLL_TOTALSLOTS` goes 37 → **59** (`entity/itemcontainer/Inventory.java:104-164`). This is an append only, with no DB `loc_data` renumbering. R: `model/inventory.rs:111 PAPERDOLL_TOTAL_SLOTS = 37`, `enums.rs:101 InventorySlot` (38 → 60).

**`SkillList` (0x5F), `AcquireSkillList` (0x90): same layout.**
- E AcquireSkillList writes `getReplacementSkill(id)` and `c 0` for dual-class level (values).
- `getRequiredItems()` becomes a list of alternatives, and the first one is written (data).
- R: `network/enter_world.rs:225,377`.

**`EtcStatusUpdate` (0xF9).** S: `c charges, d weight, c wpnPen, c armPen, c 0, c souls, c mask`. E: `c, d, **c 0, c 0**, c 0, **c 0** (old souls), c mask, **+c shadowSouls, +c lightSouls**`, so +2 B. R: `network/enter_world.rs:439-458`.

**`StatusUpdate` (0x18), `serverpackets/StatusUpdate.java`, `network/enums/StatusUpdateType.java`.**
- Value type: for `CUR_HP(0x09)` and `MAX_HP(0x0A)` the value is **`q`**; all others stay `d`.
- **Type ids renumbered from P_ATK on (−1):**

| Type | S → E |
|---|---|
| P_ATK | 0x11→0x10 |
| ATK_SPD | 0x12→0x11 |
| P_DEF | 0x13→0x12 |
| EVASION | 0x14→0x13 |
| ACCURACY | 0x15→0x14 |
| CRITICAL | 0x16→0x15 |
| M_ATK | 0x17→0x16 |
| CAST_SPD | 0x18→0x17 |
| M_DEF | 0x19→0x18 |
| **PVP_FLAG** | **0x1A→0x19** |
| REPUTATION | 0x1B→0x1A |
| **CUR_CP** | **0x21→0x20** |
| **MAX_CP** | **0x22→0x21** |

- New: CUR/MAX_DP 0x27/28, BP 0x2A/2B, AP 0x2C/2D, LP 0x2E/2F, WP 0x32/33.
- R: `network/server_packets/status.rs:9-36`. The consts `PVP_FLAG/CUR_CP/MAX_CP` are wrong for E, and `status_update(&[(u8,i32)])` needs `i64` for HP.

**`NpcInfo` (0x0C) / `SummonInfo` (0x8B), `network/enums/NpcInfoType.java`.** R: `network/server_packets/npc.rs:199-450` (mask count `:333`), `:471-600` (`:547`).
- Mask-bit count `h 37` → **`h 40`**. There are still 5 mask bytes, and the default mask is the same (`00 0C 0C 00 00`).
- RELATIONS (0x02): `d` → **`q`** (block length 4→8). NpcInfo writes `q 0`; SummonInfo writes `q relation`. R `npc.rs:338,555`.
- CURRENT_HP 0x18 and MAX_HP 0x1A: `d` → **`q`** (len 4→8). R `npc.rs:384,390,582,588`.
- New **SHOW_NAME 0x26** (`c 1`, set when `template.isShowName()`). It is written after VISUAL_STATE and before ABNORMALS.
- `STOP_MODE/MOVE_MODE` are renamed `ALIVE/RUNNING` (same bits).
- ABNORMALS: if the team-AVE config is set, +1 entry for team blue/red (value).
- `initSize` and `blockSize` follow the new lengths.

**`CharInfo` (0x31) → `ExCharInfo` (FE:0x257), `serverpackets/ExCharInfo.java`.** There is **no CharInfo class in E**; every former `new CharInfo(...)` sends `ExCharInfo`. R `network/server_packets/char_info.rs:109` must be rewritten, not patched. Layout:

```
FE 57 02
h blockSize = 417 + title*2 + cubics*2 + (aves)*2 + …            ── "CachedParameters"
  d objId, h race, c female, d rootClassId
  h 50, 12×d paperdoll display ids  {UNDER,HEAD,RHAND,LHAND,GLOVES,CHEST,LEGS,FEET,CLOAK,RHAND,HAIR,HAIR2}
  6× {h 14, d opt1, d opt2, d opt3}  {RHAND,LHAND,RHAND,HAIR,HAIR2,CLOAK}
  c armorEnchant
  h 42, 10×d visual ids  {RHAND,LHAND,RHAND,GLOVES,CHEST,LEGS,FEET,HAIR,HAIR2,CLOAK}
  c pvpFlag, d reputation, d mAtkSpd, d pAtkSpd, 8×d speeds (run,walk,swimRun,swimWalk,flyRun,flyWalk,flyRun,flyWalk)
  f moveMul, f atkSpdMul, f colRadius, f colHeight
  d hair, d hairColor, d face, S(sized) title
  d clanId, d clanCrest, d allyId, d allyCrest
  c !sitting, c running, c inCombat, c mountType(0 if mounted), c storeType
  d nCubics, h[n] cubicIds, c inMatchingRoom, c water/fly, h recHave, d mountNpcId+1e6, d classId, d 0
  c weaponEnchant, c 0, c 0, c 0, c team, d clanLargeCrest, c noble, c hero(2/0), c fishing, 3×d bait xyz
  d nameColor, d heading, c pledgeClass, h pledgeType, d titleColor, c cursedLvl, d clanRep
  d transformId, d agathionId, c 0, d curCp, d curHp, d maxHp, d curMp, d maxMp, c 0
  d nAve, h[nAve], c trueHero, c hairAcc, c abilityPointsUsed, d 0, d afk, d rank, h 0
  d classId, d hairColor±1, d serverId, d 0
h 32 + name*2                                                     ── "RealtimeParameters"
  c 0, c 0, d x, d y, d z, d vehicleId, S(sized) name, c alikeDead, c classLevel+1, d 0, d 0
```

`FakePlayerInfo` shares the opcode.

**`MagicSkillUse` (0x48).** It is the same up to `d actionId`, then **+`d -1`** when there is no ground location ("306"). The ground flag `h 65535` is now real. So +4 B in the usual case. R `network/server_packets/skill.rs:16-31`.

**`Attack` (0x33), `MoveToLocation` (0x2F), `SystemMessage` (0x62): byte-identical** (normalized `writeImpl`/`writeHit` diff empty; SM param type ids and encodings unchanged).

**`Die` (0x00), rewritten.** R `network/server_packets/combat.rs:107`.
- S: `d obj, d village, d clanHall, d castle, d outpost, d sweep, d feather, d fortress, d 0, d 0, c hideAnim, d itemsEnabled, d n, d[n]`.
- E: `d obj, **q flags** (1 = village, +2 clan hall, +4 castle, +8 fortress, …), d sweep, d featherDelay, c 0, d 0, then 5×d resurrect-by-payment block (free count, adena, adena %, lcoin, lcoin %; default `1,0,-1,0,-1`), d 0`.

**`CreatureSay` (0x4A).** R `network/server_packets/chat.rs:27`.
- Same up to the text/params.
- When the sender is a player, E appends:
  - `[c 0 if clan/ally chat]`
  - `c rankTier`
  - `c castleId`
  - then either `c 1, h shareId` (share location) or `d 0`
  - `c isMentee`
  - `d chatBackground`
- For other senders it appends `c 0`. Every chat line from a player therefore changes size.

**System message ids (data).**
- S 5606 ids → E 7070. **0 of the 706 ids R uses are gone.** The texts are mostly re-worded (118 differ materially, e.g. 31, 98, 1669 changed meaning).
- 7 change their `$s` count: 106, 263, 1200, 1815–1817, 2105.
- R's hand-kept `sm_ids` (memory note) and `crates/commons/src/system_messages/generated.rs` must be regenerated from the E client `SystemMsg*.dat` and spot-checked.

### 3b. Other R-implemented server packets
Paths are under `network/`. Ex +3 shifts and the `writeItem` change are omitted here.

**Layout changes.** Rows marked **★** are in the enter-world burst or the first minutes of play.

| Java class | R | Byte-level change |
|---|---|---|
| ★ `ShortcutInit` / `ShortcutRegister` | `server_packets/shortcut.rs:23,64` | per shortcut **+`c autoUse` after `d slot`**; ITEM augment 2×d → 3×d |
| ★ `ExStorageMaxCount` | `enter_world.rs:782` | 3rd `d freight` **removed**, trailing **`d 0x64`** (artifact) added. Same length, but every field after the warehouse count moves up one slot |
| ★ `MyTargetSelected` | `server_packets/target.rs:12` | trailing **`c isDead`** |
| ★ `NpcHtmlMessage` | `server_packets/npc.rs:428` | trailing **`c windowSize`** (0) |
| ★ `RelationChanged` | `server_packets/status.rs:53` | relation `d` → **`q`** |
| ★ `DropItem` | `server_packets/ground_item.rs:46` | after `q count`: `c 0` → **`d 0, c isEnchanted, d 0`**, then enchant/aug/soul bytes, **+`c 0`** at end |
| ★ `SpawnItem` | `ground_item.rs:28` | **+`c 0`** at end |
| ★ `ExRpItemLink` | `enter_world.rs:679` | prefix **`c online, d ownerObjId, d 0`** before the item |
| `BuyList` → `ExBuySellList` type 0 | `trade.rs:38` | E merchants send `ExBuySellList(0)`: `d 0, q adena, d listId, h n, …`. The `d inventorySlots` is gone. Also new type 3 (castle tax) after the sell list. The sell body (type 1) is unchanged (`trade.rs:99`). |
| `EnchantResult` | `server_packets/enchant.rs:75` | `d res, d crystal, q cnt, d lvl, 3×h opt` → `d res, d crystal, q cnt, **d addId, q addCnt**, d lvl` (option shorts removed) |
| `MultiSellList` | `server_packets/multisell.rs:52` | augment 3×d; **+`c 0` after every ensoul block** (entry/product/ingredient); header c3 = list type; chance `d` = chance×1e6 |
| `PartySmallWindowAll` / `Add` | `server_packets/party.rs:105,126` | **+`d 0` after `h race`** per member |
| `PledgeShowMemberListAll` | `server_packets/clan.rs:73` | **+3×S** (ally master leader, ally master, ally clans) after `d allyCrestId`; 1st d = `!isSubPledge` |
| `AskJoinPledge` | `clan.rs:153` | optional trailing `d pledgeType` → always **`d 0, S ""`** |
| `PledgeCrest` | `clan.rs:520` | `d clanId, d crestId, d len, **d len**, data` |
| `AllyCrest` | `clan.rs:537` | `d serverId, d crest, d len, data` → **`d crest, d clanId, d len, d len, data`** |
| `SendTradeRequest` | `server_packets/player_trade.rs:16` | **+`d senderLevel`** |
| `HennaEquipList` | `server_packets/henna.rs:58` | entry `d dye, d item, q wear→**d**, q fee`, **no `d allowed, d duration`** |
| `HennaItemDrawInfo` | `henna.rs:105` | LUC/CHA (d,h)×2 **removed** (−12 B) |
| `HennaRemoveList` | `henna.rs:77` | **empty body** |
| `GMViewCharacterInfo` | `server_packets/gm_view.rs:47` | paperdoll loops 38 → 60; augment 38×(d,d) → 11×(d,d) + 98×d + `c c`; `d 0` → `c 0` after cloak |
| `ExHeroList` | `server_packets/olympiad.rs:34` | per hero **+`c 0`** |
| `ExPutIntensiveResultForVariationMake` | `server_packets/variation.rs:27` | → `d lifestone, d refinerOid, c result` |
| `ExPutItemResultForVariationCancel` / `ExVariationResult` | `variation.rs:94,38` | +`d option3` (result: + `q 0, q 0`) |
| `PetSummonInfo` | `game_loop/servitor/mod.rs:282` | level `c` → `h`; **+`d petType, d evolve, d npcId/-1`** at end |
| `RecipeItemMakeInfo` / `RecipeShopItemInfo` / `RecipeShopSellList` | `server_packets/recipe.rs:39,114,91` | + `F rate, c crit, F critRate[, c 0]` |
| (not in R) `ExPetInfo`, `ExUserInfoCubic`, `ExOlympiadMatchResult`, `ExGetCrystalizingEstimation` | — | NpcInfo-style changes / count `h` → `d` / damage `q` / chance `d` |

**Value-only changes** (constants R hard-codes):

| Item | Change | R location |
|---|---|---|
| `ExSetCompassZoneCode` codes | renumbered: ALTERED 7, SIEGE 10, **PEACE 11** (R `0x0C`), SEVENSIGNS 12, NOPVP 13, PVP 14, GENERAL 15 | `server_packets/manor.rs:11` |
| `ExMagicAttackInfo` | **CRITICAL = 7** (R 1), EVADED 2, BLOCKED 3, RESISTED 4, IMMUNE 5 | `server_packets/combat.rs:202` |
| `ExEnchantSkillResult` | success → `d 0`, failure → `d 1` (inverted) | `enter_world.rs:362` |
| `DeleteObject` | trailing `c 1` | `server_packets/char_info.rs:27` |
| `ExOlympiadMode` | side 1/2 instead of fixed 2 | `olympiad.rs:13` |
| `JoinParty` | extra `d 0, d 0` only when contribution type ≠ 0 | `party.rs:77` |
| `WareHouseDepositList` | header `q` = L-Coin for clan/castle warehouses | `server_packets/warehouse.rs:30` |
| `HennaInfo`, `GMHennaInfo`, `HennaItemRemoveInfo`, `PledgeShowMemberListUpdate`, `PledgeReceiveMemberInfo`, `AcquireSkillInfo`/`ExEnchantSkillInfo` (replacement skill id), `ExUserInfoAbnormalVisualEffect` (team AVE) | value-only | — |

**Inherit only the `writeItem` change:**
- Warehouse: WareHouseWithdrawalList, PackageSendableList.
- Trade: TradeStart/OwnAdd/OtherAdd/Update.
- Private store: PrivateStoreManageListSell/Buy, PrivateStoreListSell/Buy.
- Mail: ExReplyPostItemList, ExReplySentPost/ReceivedPost.
- GM: GMViewItemList, GMViewWarehouseWithdrawList.
- PetItemList, ExItemAuctionInfo.

**Unchanged** (normalized writeImpl identical, renames/casts only):
- Combat and status: ActionFailed, AutoAttackStart/Stop, ChangeMoveType/WaitType, MoveToPawn, StopMove, TeleportToLocation, ValidateLocation, Revive, SocialAction, TargetSelected/Unselected, MagicSkillLaunched/Canceled, SetupGauge, SkillCoolTime.
- Enter-world and UI: ExBasicActionList, ExAdenaInvenCount, ExUserInfoInvenWeight, ExVitalityPointInfo/EffectInfo, ExSubjobInfo, ExRotation, ExAutoSoulShot, QuestList, ExShowScreenMessage, PlaySound, ExRedSky, Earthquake.
- Social: L2FriendList/Say, Friend*, BlockList, SendMacroList.
- Clan: PledgeInfo, PledgeShowInfoUpdate, PledgeSkillList, PledgePowerGradeList, PledgeShowMemberListAdd/Delete, GMViewPledgeInfo, the ExPledge recruit family.
- Party: PartySmallWindowUpdate/Delete, PartyMemberPosition, party rooms, MPCC, duel.
- Mail notices/lists, manor, siege lists, vehicles/boats, fishing, Sayune, ensoul/variation windows, cursed weapons, RecipeBookItemList, StaticObjectInfo, DoorStatusUpdate.
- Not in R but checked: AbnormalStatusUpdate, PartySpelled, ShortBuffStatusUpdate, ExCastleState, DoorInfo.

### 3c. Client packet reads that change (R parses these)
Method: diff of every `readImpl` read sequence in S vs E. 24 classes differ; the rest of the 76 textual diffs are logic-only.

| Java class (opcode) | R parse site | Byte-level change | Effect if unfixed |
|---|---|---|---|
| `Say2` (0x49) | `network/client_packets/social.rs:82` | **+`c shareLocation` after `d type`**, before the whisper target | whisper target misread |
| `RequestShortcutReg` (0x3D) | `network/client_packets/shortcuts.rs:19` | **+`c active` after `d slot+page`** | id/level/subLevel/charType misread: **every shortcut breaks** |
| `RequestAcquireSkill` (0x7C) | `network/client_packets/combat.rs:76` | `d level` → **`h level, h subLevel`** | wrong level when subLevel≠0 |
| `MultiSellChoose` (0xB0) | `network/client_packets/items.rs:153` | **+`d augOption3` after option2** | attributes/ensoul misread |
| `SetPrivateStoreListBuy` (0x9A) | `network/client_packets/commerce.rs:132` | per item **+`d option3`**, and after the ensoul arrays **+5×c + S** | desync from item 1 |
| `SetPrivateStoreListSell` (0x31) | `commerce.rs:115,217` | per item `d q q` **+ S** | desync from item 2 |
| `RequestRefine` (D0:0x3E) | `network/client_packets/items.rs:118` | `d d d q` (24 B) → **`d d c`** (9 B) | read fails → refine dead |
| `RequestPledgeCrest` (0x67) | `game_loop/clans/crests.rs:172` | `d crestId, d ?` → **`d clanId, d crestId`** | wrong crest |
| `RequestAllyCrest` (0x92) | `game_loop/clans/crests.rs:389` | 3×d → **4×d `?, crestId, ?, clanId`** | wrong crest |
| `RequestJoinAlly` (0x8C) | `game_loop/clans/alliance.rs:437` | `d objectId` → **`S clanName`** (invite that clan's leader) | broken |
| `RequestRestartPoint` (0x7D) | `network/client_packets/combat.rs:145` | optional trailing `d resItemId, d resCount` | safe (ignored) |
| `RequestSetPledgeCrest` (0x09) | `game_loop/clans/crests.rs:108` | size cap 256 → 384 | larger crests dropped |
| `CharacterCreate` (0x0C) | `network/client_packets/session.rs:142`; checks `game_loop/client/lobby.rs:121,133` | bytes same. E **ignores the race int** (race from class template); hair caps male ≤ 8, female ≤ 11 | creation of new-race classes rejected by R's race check |
| `RequestExAddEnchantScrollItem` (D0:E3→E6) | `game_loop/items/enchant.rs:83` | bytes same; E ignores 2nd int | none |
| `RequestRecipeItemMakeSelf` (0xB8) / `RequestRecipeShopMakeItem` (0xBF) | `dispatch.rs:536`, `commerce.rs:323,339` | S's trailing offerings list is gone | none (R never read it) |

**Unchanged on the wire** (R parses):
- Session and lobby: ProtocolVersion, AuthLogin, CharacterSelect, CharacterDelete/Restore, NewCharacter.
- **EnterWorld**: `20 B tracert + 4×d + 64 B + d`, same.
- RequestManorList.
- Movement: **MoveToLocation, ValidatePosition**. The bytes are the same, but E snaps the position (`setSyncedXYZ`) in keyboard mode.
- Combat and actions: Action, AttackRequest (0x01), RequestMagicSkillUse, UseItem, RequestBypassToServer, Restart/Logout, RequestSkillList/ItemList, ShortcutDel, AcquireSkillInfo, EnchantItem, DlgAnswer, TargetCancel, ActionUse.
- Warehouse and trade: WarehouseDeposit/Withdraw, PrivateStoreBuy/Sell (requests), BuyItem/SellItem, TradeRequest/AddTradeItem.
- Other: JoinParty, KeyMapping/SaveKeyMapping, ExRqItemLink, HardWareInfo, CharacterNameCreatable, Dispel.

Unknown, null or wrong-state packets are **dropped silently** by E `GamePacketHandler`, not disconnected.

---

## 4. Essence-only packets on the login / enter-world path

### 4a. Client → server, new or relevant before IN_GAME
| Opcode | Class | State | Handler | Server answer |
|---|---|---|---|---|
| D0:0x24D | `RequestBRVersion` (empty) | CONNECTED, AUTHENTICATED | yes | `ExBRVersion` FE:0x30B, **only if** `ENABLE_WORLD_EXCHANGE`; else nothing |
| D0:0x106 | `EX_CLIENT_INI` | AUTHENTICATED | null | — |
| D0:0x33 | `RequestGotoLobby` | AUTHENTICATED | yes | CharSelectionInfo (unchanged opcode) |
| D0:0xA9–0xAB | 2nd password check/verify/req | AUTHENTICATED | yes | not in R (secondary auth off) |
| D0:0xAC | `RequestCharacterNameCreatable` | AUTHENTICATED | yes | `ExIsCharNameCreatable` (FE:0x10E) |
| D0:0x21 | `RequestKeyMapping` | ENTERING, IN_GAME | yes | `ExUISetting` |
| D0:0xB1 | `RequestHardWareInfo` | any | yes | — |
| D0:0x287 / 0x2C3 / 0x1BB / 0x223 / 0x1D6 / 0x15F | `EX_PREPARE_LOGIN`, `EX_CHECK_CLIENT_INFO`, `EX_NET_LATENCY`, `EX_PACKETREADCOUNTPERSECOND`, `EX_TIMER_CHECK`, `EX_BLOCK_PACKET_FOR_AD` | IN_GAME | null | — (swallow, don't log as unknown) |
| 0x4A | `MoveToward` (`d heading`) | IN_GAME | yes | Destination = pos + speed·heading, geo-checked → `MoveToLocation` broadcast (needs `KeyboardMovement`, default true) |
| 0x33 | `StopMoveToward` (empty) | IN_GAME | yes | `MoveToLocation` then `StopMove` broadcast |
| 0x52 | `MoveWithDelta` (3×d) | IN_GAME | yes, TODO no-op | — |

### 4b. Server → client, sent **unconditionally** by E `clientpackets/EnterWorld.java` (S does not send these)
| Packet | Opcode | Layout | EnterWorld line |
|---|---|---|---|
| `ExEnterWorld` | FE:0x1CA | `d epochSec, d -tzOffsetSec, d daylight, d MAX_FREE_TELEPORT_LEVEL` | 387 |
| `ExBloodyCoinCount` | FE:0x20A | `q count` | 471 |
| `ExPledgeCoinInfo` | FE:0x2B8 | `q count` | 474 |
| `ExBrPremiumState` | FE:0xDD | `d objId, c premium` | 477 |
| `ExEnchantChallengePointInfo` | FE:0x2E7 | `d n, n×{d group, d points, 6×d ticketOpt}` (n=0 ok) | 480 |
| `ExOlympiadInfo` | FE:0x1FD | `c open, d remain, c 1` (sent in both branches) | 721-727 |
| `ExConnectedTimeAndGettableReward` | FE:0x1AC | `d 0, d available, 10×d 0` (skipped if daily missions unavailable) | 744 |
| `ExOneDayReceiveRewardList` | FE:0x1AB | `d day, d week, d month, c 0x17, d classId, d dow, d n, n×{h id, c status, c multi, d progress, d required}` (same gate) | 745 |
| `ExItemAnnounceSetting` | FE:0x24D | `c disabled` | 759 |
| `ExCollectionActiveEvent` | FE:0x29C | `d n, h[n]` | 835 |
| `ExSubjugationSidebar` | FE:0x2AB | `d category, d points, d keys, d 0` | 837 |
| `ItemDeletionInfo` | FE:0x27D | `d n, n×{d item, d date}, d 0` | 846 |
| `ExCollectionInfo` ×7 | FE:0x291 | `d n, …, d nFav, h[nFav], d 0, c category, h 0`, once per category 1–7, unconditional (the level ≥ 40 gate above it is `initElementalSpirits`) | 830-833 |

Also note:
- `QuestList` is **not** sent by E EnterWorld. Its `sendQuestList()` (gated on `!DISABLE_TUTORIAL`) sends `ExQuestNotificationAll` and the new-quest list, which belong to the quest milestone.
- The two daily-mission packets write nothing when `DailyMissionData` is unavailable; R does not port daily missions, so it sends neither.
- Packets kept from S: UserInfo, ExGetBookMarkInfo, ItemList×2, ExQuestItemList×2, ShortcutInit, ExBasicActionList, SkillList, HennaInfo, EtcStatusUpdate, ExSubjobInfo, InvenWeight, AdenaInvenCount, ExRotation, StorageMaxCount, EquipSlot, L2FriendList, welcome SM 34 (same id), SkillCoolTime, ExVoteSystemInfo, ExAutoSoulShot×4, ExVitalityEffectInfo, ExWorldChatCnt. Their opcodes and layouts are as in §2/§3.

### 4c. Optional systems on the same path: gated by config (E default)
| Packet | Gate (default) |
|---|---|
| `ExUiFeatures` FE:0x114 (EX2 sub 0x09: `c 9, q flags`) | `ClientUiFeatureFlags = 32` → **sent** |
| `ExCraftInfo` | `RandomCraftEnabled = True` → sent |
| `ExSteadyBoxUiInit` | `EnabledAchievementBox = True` → sent |
| `ExRelicsList`, `ExRelicsCollectionInfo` | `RelicSystemEnabled = True` → sent |
| AdenLab restore (no packet at login) | `AdenLabEnabled = True` |
| `ExMagicLampInfo` | `MagicLampEnabled = False` |
| `HuntPassSimpleInfo` | `EnabledHuntPass = False` |
| `ExVipAttendance*` | `EnableAttendanceRewards = False` |
| `ExMableGameUILauncher` | mable data enabled |
| `ExPledgeContributionList` | in clan |

For a port these can be disabled in R's config, so they are not on the critical path. The minimal client probably tolerates their absence; verify on a live client.

---

## 5. Implementation order (gates) and Rust file map

| Gate | Work | Done when |
|---|---|---|
| **G0 Login + handshake** | `parse_server_type` += essence/eva (`config/server.rs:224`); `key_packet` server-type byte + 2 zero bytes (`server_packets/lobby.rs:16`, `network/connection.rs:437,456`, `main.rs:315`); config `AllowedProtocolRevisions=542`, `ServerListType=Essence`; accept/ignore D0:0x24D and D0:0x106 pre-IN_GAME (`network/connection.rs:420`, `dispatch.rs:715`) | E client reaches server list → char select connection without disconnect |
| **G1 Character list** | `CharSelectionInfo` 60-slot paperdoll + 3 augment ints + 57-byte tail (`lobby.rs:158`); `PaperdollSlot`/`InventorySlot` + artifact slots 37–58 (`model/inventory.rs:16,111`, `enums.rs:101`); ex client renumber of `REQUEST_CHARACTER_NAME_CREATABLE` 0xAC, `EX_IS_CHAR_NAME_CREATABLE` 0x10E; `CharacterCreate` race-from-template (`lobby.rs:121,133`) | lobby lists and creates characters |
| **G2 Enter world (no crash)** | `write_item_entry` (short mask, short enchant, +byte, short locked, 3 augment ints, bit renumber; `enter_world.rs:28-95`); `UserInfo` 30 bits / 4-byte mask / block table above (`user_info.rs`, `enums.rs:197-260`); `ExUserInfoEquipSlot` 60 slots / 8-byte mask / 26-byte blocks; `EtcStatusUpdate` +2; `ShortcutInit` +`c autoUse`; `ExStorageMaxCount` field shift; `ExSetCompassZoneCode` PEACE 0x0B; every ex server op ≥0xB6 +3 (`server_packets/opcodes.rs` + 14 literals in §2d); unconditional E packets of §4b (at least ExEnterWorld, ExBrPremiumState, ExOlympiadInfo, ExItemAnnounceSetting, ItemDeletionInfo, ExSubjugationSidebar, ExCollectionActiveEvent, coin counts); drop QuestList from the burst | char appears in world, inventory/paperdoll/stat window correct |
| **G3 World visibility + combat** | `NpcInfo`/`SummonInfo` (40 bits, q relation, q HP); `ExCharInfo` rewrite; `StatusUpdate` q HP + id renumber (`status.rs`); `MagicSkillUse` +d; `Die` rewrite; `CreatureSay` tail; `MyTargetSelected`/`NpcHtmlMessage` trailing byte; `RelationChanged` q; `DropItem`/`SpawnItem`; `ExMagicAttackInfo` ids; client 0x32 drop; MoveToward/StopMoveToward (0x4A/0x33) | NPCs/players visible, HP bars, cast, die/revive, chat |
| **G4 Client reads** | `RequestShortcutReg`, `Say2`, `RequestAcquireSkill`, `MultiSellChoose`, `SetPrivateStoreListBuy/Sell`, `RequestRefine`, crest/ally reads (§3c); remaining ex client renumbers (§2c) | shortcuts, whisper, skill learn, stores, multisell |
| **G5 Long tail** | the §3b packets; henna via new-henna ex ops (replaces 0x6F/0x72); regenerate SM/NpcString tables; byte-level tests (`tests/handshake.rs`, `tests/e2e_create.rs`, `tests/user_info_packet.rs`, `masks.rs` tests, `enter_world.rs` equip-slot tests, `game_loop/tests/*` decoders) | full parity sweep against an E client |

### Rust file map
| Area | File(s) |
|---|---|
| handshake / KeyPacket | `network/connection.rs`, `network/server_packets/lobby.rs:16`, `config/server.rs`, `main.rs:303-315` |
| login server | `crates/loginserver/src/network/*`: no change |
| crypto | `network/cipher.rs`, `crates/commons/src/crypt/*`: no change |
| client opcodes | `network/client_packets/{opcodes,ex_opcodes}.rs`, `game_loop/client/dispatch.rs` |
| server opcodes | `network/server_packets/opcodes.rs`, inline `ex(..)` in `network/enter_world.rs`, `network/trade.rs:12`, `server_packets/{clan,olympiad}.rs` |
| item encoding | `network/enter_world.rs:28-95` (+22 callers) |
| lobby | `network/server_packets/lobby.rs`, `network/client_packets/session.rs`, `game_loop/client/lobby.rs` |
| self info | `network/user_info.rs`, `enums.rs` (`UserInfoType`, `InventorySlot`), `network/masks.rs` |
| enter-world burst | `game_loop/client/lobby.rs:555-900`, `network/enter_world.rs` |
| others in world | `network/server_packets/{npc,char_info,status,skill,combat,chat}.rs` |
| paperdoll model | `model/inventory.rs` |
| system messages | `network/server_packets/system_message.rs` (`sm_ids`), `crates/commons/src/system_messages/generated.rs` |

### Effort (protocol axis only, no new Essence features)
| Block | Days |
|---|---|
| G0 handshake/config | 0.5 |
| G1 lobby + paperdoll append | 1 |
| G2 item encoding, UserInfo, EquipSlot, ex renumber, EnterWorld extras | 2–3 |
| G3 NpcInfo/ExCharInfo/StatusUpdate/Die/Say/MagicSkillUse/keyboard move | 2–3 |
| G4 client reads + ex client renumber | 1 |
| G5 long tail (§3b) | 2–3 |
| test fixture churn + live-client verification | 2–3 |
| **Total** | **≈ 11–15 dev-days** |

Not included in the total: Essence feature systems (collections, relics, subjugation, random craft, new henna, artifacts, world exchange, L-coin shop), roughly 375 new client and 461 new server ex ops.
